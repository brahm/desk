// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Recording sound from the microphone, as Insert > Record Audio of Pages
//! 15.4 does (W118), by GStreamer, which plays movies and sounds through
//! GTK already. The samples stay in memory until they go into the document
//! (B-187), as a WAVE file, which Edit Recording opens again and Reduce
//! Media cuts.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use desk_model::Media;
use gstreamer as gst;
use gstreamer::prelude::*;
use gtk::glib;

use crate::media::MemoryFile;

/// Where the sound comes from: the microphone that the desktop chose.
pub const MICROPHONE: &str = "autoaudiosrc";

/// The rate and channels of the sound recorded, as one voice needs.
const RATE: u32 = 44_100;

/// How long the sound of a level of the waveform is, in milliseconds.
pub const LEVEL_TIME: u32 = 20;

/// The program that a WAVE file of the recorder names, by which Edit
/// Recording knows it from the other sounds.
const MADE_BY: &[u8] = b"Desk Record Audio\0";

/// The longest a recording may go on, as a document keeps it whole.
pub const LONGEST: Duration = Duration::from_secs(60 * 60);

/// How long stopping may take before the recording is left as it is.
const STOP_TIME: Duration = Duration::from_secs(5);

/// What a recording tells as it goes.
pub enum Event {
    /// How loud the sound is, from 0 to 1.
    Level(f64),
    /// That it stopped with what it recorded, or with an error.
    Done(Recorded),
}

/// What is told of a recording.
type Told = Rc<dyn Fn(Event)>;

/// What a recording ended with: its samples, or an error.
type Recorded = Result<Vec<i16>, String>;

/// A recording.
pub struct Recorder {
    pipeline: gst::Element,
    file: MemoryFile,
    started: Instant,
    stopping: Cell<bool>,
    finished: Cell<bool>,
    watch: RefCell<Option<gst::bus::BusWatchGuard>>,
    told: RefCell<Option<Told>>,
}

/// The loudness of a `level` message, from the decibels of its channels.
fn loudness(structure: &gst::StructureRef) -> Option<f64> {
    #[allow(deprecated)]
    let rms = structure.get::<glib::ValueArray>("rms").ok()?;
    let db = rms
        .iter()
        .filter_map(|v| v.get::<f64>().ok())
        .fold(f64::NEG_INFINITY, f64::max);
    Some(level_of(db))
}

/// The level of a loudness in decibels, from -60 dB, near silence, to 0 dB.
fn level_of(db: f64) -> f64 {
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// The levels of the samples of a recording, one for each
/// [`LEVEL_TIME`], as they were told while it was made.
pub fn levels(samples: &[i16]) -> Vec<f64> {
    samples
        .chunks(sample_at(LEVEL_TIME))
        .map(|chunk| {
            let sum: f64 = chunk.iter().map(|&s| f64::from(s).powi(2)).sum();
            let mean = sum / chunk.len() as f64;
            level_of(10.0 * (mean / f64::from(i16::MAX).powi(2)).log10())
        })
        .collect()
}

/// How long a number of samples lasts, in milliseconds.
pub fn length_of(samples: usize) -> u32 {
    u32::try_from(samples as u64 * 1000 / u64::from(RATE)).unwrap_or(u32::MAX)
}

/// How many samples there are before a time in milliseconds.
pub fn sample_at(ms: u32) -> usize {
    (u64::from(ms) * u64::from(RATE) / 1000) as usize
}

impl Recorder {
    /// Starts recording from `source`, a GStreamer element, as
    /// [`MICROPHONE`], telling `told` how loud it is and when it is done.
    pub fn start(source: &str, told: impl Fn(Event) + 'static) -> Result<Rc<Self>, String> {
        gst::init().map_err(|e| e.to_string())?;
        let file = MemoryFile::new().map_err(|e| e.to_string())?;
        let description = format!(
            "{source} ! audioconvert ! audioresample \
             ! audio/x-raw,format=S16LE,rate={RATE},channels=1 \
             ! level interval={} post-messages=true ! filesink name=sink",
            u64::from(LEVEL_TIME) * 1_000_000
        );
        let pipeline = gst::parse::launch(&description).map_err(|e| e.to_string())?;
        let sink = pipeline
            .downcast_ref::<gst::Bin>()
            .and_then(|bin| bin.by_name("sink"))
            .ok_or("no file to write")?;
        sink.set_property("location", file.path().to_string_lossy().as_ref());
        let this = Rc::new(Self {
            pipeline,
            file,
            started: Instant::now(),
            stopping: Cell::new(false),
            finished: Cell::new(false),
            watch: RefCell::new(None),
            told: RefCell::new(Some(Rc::new(told))),
        });
        let bus = this.pipeline.bus().ok_or("no bus")?;
        let weak = Rc::downgrade(&this);
        let watch = bus
            .add_watch_local(move |_, message| {
                let Some(this) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                match message.view() {
                    gst::MessageView::Element(element) => {
                        if let Some(level) = element
                            .structure()
                            .filter(|s| s.name() == "level")
                            .and_then(loudness)
                        {
                            this.tell(Event::Level(level));
                        }
                    }
                    gst::MessageView::Eos(_) => this.finish(None),
                    gst::MessageView::Error(error) => {
                        this.finish(Some(error.error().to_string()));
                    }
                    _ => {}
                }
                glib::ControlFlow::Continue
            })
            .map_err(|e| e.to_string())?;
        this.watch.replace(Some(watch));
        if this.pipeline.set_state(gst::State::Playing).is_err() {
            let _ = this.pipeline.set_state(gst::State::Null);
            return Err("the microphone cannot be opened".into());
        }
        Ok(this)
    }

    /// How long it has recorded.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// Stops recording: the sound recorded comes with [`Event::Done`].
    pub fn stop(self: &Rc<Self>) {
        if self.stopping.replace(true) || self.finished.get() {
            return;
        }
        self.pipeline.send_event(gst::event::Eos::new());
        // A source that never ends the stream is stopped anyway.
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(STOP_TIME, move || {
            if let Some(this) = weak.upgrade() {
                this.finish(None);
            }
        });
    }

    /// Stops recording and forgets what was recorded.
    pub fn cancel(&self) {
        self.told.replace(None);
        self.finish(None);
    }

    fn tell(&self, event: Event) {
        // Taken out first, as what it does may stop the recording.
        let told = self.told.borrow().clone();
        if let Some(told) = told {
            told(event);
        }
    }

    fn finish(&self, error: Option<String>) {
        if self.finished.replace(true) {
            return;
        }
        let _ = self.pipeline.set_state(gst::State::Null);
        self.watch.replace(None);
        let result = match (error, self.file.read()) {
            (Some(error), _) => Err(error),
            (None, Ok(bytes)) => Ok(samples_in(&bytes)),
            (None, Err(error)) => Err(error.to_string()),
        };
        self.tell(Event::Done(result));
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if !self.finished.get() {
            let _ = self.pipeline.set_state(gst::State::Null);
        }
    }
}

/// Samples as a recording and its WAVE file write them.
fn samples_in(bytes: &[u8]) -> Vec<i16> {
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect()
}

/// The WAVE file of a recording. After its format it says what made it, in
/// the place that the format has for that.
pub fn wave(samples: &[i16]) -> Vec<u8> {
    let mut made_by = b"INFOISFT".to_vec();
    made_by.extend((MADE_BY.len() as u32).to_le_bytes());
    made_by.extend(MADE_BY);
    let size = samples.len() * 2;
    let chunks = [(b"fmt ", format().to_vec()), (b"LIST", made_by)];
    let mut out = Vec::with_capacity(size + 128);
    out.extend(b"RIFF\0\0\0\0WAVE");
    for (id, body) in chunks {
        out.extend(id);
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
    }
    out.extend(b"data");
    out.extend((size as u32).to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    let whole = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&whole.to_le_bytes());
    out
}

/// The format of the sound recorded, as WAVE writes it: samples that are
/// not coded, of 16 bits, of one channel.
fn format() -> [u8; 16] {
    let mut out = [0; 16];
    out[..2].copy_from_slice(&1u16.to_le_bytes());
    out[2..4].copy_from_slice(&1u16.to_le_bytes());
    out[4..8].copy_from_slice(&RATE.to_le_bytes());
    out[8..12].copy_from_slice(&(RATE * 2).to_le_bytes());
    out[12..14].copy_from_slice(&2u16.to_le_bytes());
    out[14..].copy_from_slice(&16u16.to_le_bytes());
    out
}

/// The samples in a WAVE file that [`wave`] made, as bytes; none in another
/// file.
fn recorded(file: &[u8]) -> Option<&[u8]> {
    if file.get(..4)? != b"RIFF" || file.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut made, mut coded) = (12, false, true);
    loop {
        let size = u32::from_le_bytes(file.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let rest = file.get(at + 8..)?;
        let body = &rest[..size.min(rest.len())];
        match file.get(at..at + 4)? {
            b"fmt " => coded = body != format(),
            b"LIST" => made = body.starts_with(b"INFOISFT") && body.ends_with(MADE_BY),
            b"data" => return (made && !coded).then_some(body),
            _ => {}
        }
        at += 8 + size + size % 2;
    }
}

/// Whether Record Audio made a sound, which Edit Recording then opens.
pub fn is_recording(media: &Media) -> bool {
    recorded(media.data()).is_some()
}

/// The samples of a sound that Record Audio made; none of another sound.
pub fn samples_of(media: &Media) -> Option<Vec<i16>> {
    recorded(media.data()).map(samples_in)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac20_a_wave_file_of_the_recorder_opens_again() {
        let samples: Vec<i16> = (0..4_410).map(|i| (i % 200) * 100 - 10_000).collect();
        let bytes = wave(&samples);
        let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        assert_eq!(size as usize, bytes.len() - 8);
        let media = Media::from_bytes(bytes.clone()).unwrap();
        assert_eq!(media.format(), desk_model::MediaFormat::Wav);
        assert!(is_recording(&media));
        assert_eq!(samples_of(&media).unwrap(), samples);
        assert_eq!(length_of(samples.len()), 100);
        // Reduce Media cuts it, and it is still a recording.
        let mut trimmed = media.clone();
        trimmed.duration = Some(100);
        trimmed.start = 50;
        let reduced = trimmed.reduced().unwrap();
        assert_eq!(samples_of(&reduced).unwrap(), samples[2_205..]);
        // Another program made this one, and this one is not whole.
        let at = bytes.windows(4).position(|w| w == b"Desk").unwrap();
        let mut other = bytes.clone();
        other[at] = b'M';
        assert!(recorded(&other).is_none());
        for short in [0, 8, 12, 20, 40, 60] {
            assert!(recorded(&bytes[..short]).is_none(), "{short}");
        }
        // One cut in its samples has those that are left.
        assert_eq!(recorded(&bytes[..bytes.len() - 100]).unwrap().len(), 8_720);
        // One coded in another way is not a recording.
        let mut stereo = bytes;
        stereo[22] = 2;
        assert!(recorded(&stereo).is_none());
    }

    #[test]
    fn ac17_the_levels_go_with_the_samples() {
        assert_eq!(levels(&[]), Vec::<f64>::new());
        let mut samples = vec![0i16; sample_at(LEVEL_TIME)];
        samples.extend(vec![i16::MAX; sample_at(LEVEL_TIME)]);
        samples.extend(vec![i16::MAX / 1000; 10]);
        let levels = levels(&samples);
        assert_eq!(levels[..2], [0.0, 1.0]);
        assert!(levels[2] < 0.01, "{levels:?}");
    }

    #[test]
    fn w118_a_recording_has_the_samples_of_its_length() {
        // On the thread of GTK, which holds the main loop of the tests.
        crate::with_gtk(|| {
            // A tone of a tenth of a second, as the microphone would give.
            let done: Rc<RefCell<Option<Recorded>>> = Rc::default();
            let levels = Rc::new(Cell::new(0));
            let recorder = {
                let (done, levels) = (done.clone(), levels.clone());
                Recorder::start(
                    "audiotestsrc num-buffers=10 samplesperbuffer=441",
                    move |event| match event {
                        Event::Level(level) => {
                            assert!((0.0..=1.0).contains(&level));
                            levels.set(levels.get() + 1);
                        }
                        Event::Done(result) => {
                            done.replace(Some(result));
                        }
                    },
                )
                .unwrap()
            };
            let context = glib::MainContext::default();
            let until = Instant::now() + Duration::from_secs(10);
            while done.borrow().is_none() && Instant::now() < until {
                context.iteration(false);
            }
            let samples = done.take().unwrap().unwrap();
            assert_eq!(length_of(samples.len()), 100);
            assert!(samples.iter().any(|&s| s > 1_000));
            assert!(levels.get() > 0);
            drop(recorder);
        });
    }
}
