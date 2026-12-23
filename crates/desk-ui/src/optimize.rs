// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Optimizing movies and sounds, as Pages 15.4 does for iPhone and iPad
//! (W119): a movie coded again at most 1280 × 720 into MPEG-4, and a sound
//! of samples (WAVE, AIFF) into MP3, by the encoders of GStreamer that
//! the computer has. The file is kept only when it comes out a quarter
//! smaller at least.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use desk_model::{Media, MediaFormat};
use gstreamer as gst;
use gstreamer::prelude::*;
use gtk::glib;

use crate::media::MemoryFile;

/// How a movie is coded again: as large as it may be, in pixels, the
/// long side and the short side, or as large as it is; and in HEVC, when
/// the computer has its encoder, rather than H.264 (W119, W029).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    pub largest: Option<(f64, f64)>,
    pub hevc: bool,
}

impl Quality {
    /// As Pages makes a movie for iPhone and iPad: 720p, in H.264.
    pub const PHONE: Quality = Quality {
        largest: Some((1280.0, 720.0)),
        hevc: false,
    };

    /// The bits a second that pictures of `width` by `height` take, in
    /// kilobits.
    fn kilobits(self, width: i32, height: i32) -> u32 {
        let pixels = f64::from(width) * f64::from(height);
        let base = if pixels <= 854.0 * 480.0 {
            1200
        } else if pixels <= 1280.0 * 720.0 {
            2500
        } else if pixels <= 1920.0 * 1080.0 {
            5000
        } else {
            8000
        };
        // HEVC keeps the same pictures in about two thirds.
        if self.hevc { base * 2 / 3 } else { base }
    }

    /// The bytes that a movie of `size` pixels and `length` milliseconds
    /// takes in this quality, with its sound; none when that does not save
    /// enough over the `old` bytes to be kept.
    pub fn smaller(self, (width, height): (i32, i32), length: u32, old: usize) -> Option<usize> {
        let (width, height) = optimized_size(width, height, self.largest);
        // Bits a millisecond are kilobits a second.
        let bits = u64::from(self.kilobits(width, height) + 128) * u64::from(length);
        usize::try_from(bits / 8)
            .ok()
            .filter(|new| worth_it(*new, old))
    }
}

/// The HEVC encoder, with its settings but the bit rate.
const HEVC_ENCODER: Encoder = ("x265enc", &[("speed-preset", "veryfast")]);

/// The encoders of pictures that MPEG-4 holds, with their settings, best
/// first; the first the computer has is used.
const VIDEO_ENCODERS: [(&str, &[(&str, &str)]); 3] = [
    (
        "x264enc",
        &[("bitrate", "2500"), ("speed-preset", "veryfast")],
    ),
    ("avenc_mpeg4", &[("bitrate", "2500000")]),
    (
        "vp9enc",
        &[
            ("target-bitrate", "2500000"),
            ("deadline", "1"),
            ("cpu-used", "8"),
        ],
    ),
];

/// The encoders of sound that MPEG-4 holds, best first.
const AUDIO_ENCODERS: [(&str, &[(&str, &str)]); 4] = [
    ("avenc_aac", &[("bitrate", "128000")]),
    ("fdkaacenc", &[("bitrate", "128000")]),
    ("voaacenc", &[("bitrate", "128000")]),
    ("opusenc", &[("bitrate", "128000")]),
];

/// The encoder of an optimized sound.
const SOUND_ENCODER: (&str, &[(&str, &str)]) = (
    "lamemp3enc",
    &[("target", "bitrate"), ("bitrate", "128"), ("cbr", "true")],
);

/// An encoder with its settings.
type Encoder = (&'static str, &'static [(&'static str, &'static str)]);

/// The first of `encoders` that the computer has.
fn found(encoders: &[Encoder]) -> Option<Encoder> {
    gst::init().ok()?;
    encoders
        .iter()
        .copied()
        .find(|(name, _)| gst::ElementFactory::find(name).is_some())
}

/// What a file is coded into, or none when it cannot be optimized.
#[derive(Clone, Copy)]
enum Plan {
    Movie {
        video: Encoder,
        audio: Option<Encoder>,
        quality: Quality,
    },
    Sound(Encoder),
}

fn plan(media: &Media, quality: Quality) -> Option<Plan> {
    match media.format() {
        // Sounds of samples become MP3; MP3 and AAC are small already.
        MediaFormat::Wav | MediaFormat::Aiff => found(&[SOUND_ENCODER]).map(Plan::Sound),
        MediaFormat::QuickTime | MediaFormat::Mp4 | MediaFormat::WebM => Some(Plan::Movie {
            video: (quality.hevc && codes_hevc())
                .then_some(HEVC_ENCODER)
                .or_else(|| found(&VIDEO_ENCODERS))?,
            audio: found(&AUDIO_ENCODERS),
            quality,
        }),
        // An Ogg file may be a sound or a movie, and an M4A or MP3 sound
        // is small already.
        MediaFormat::Ogg | MediaFormat::M4a | MediaFormat::Mp3 => None,
    }
}

/// Whether this computer codes movies in HEVC, which are only offered then.
pub fn codes_hevc() -> bool {
    found(&[HEVC_ENCODER]).is_some() && gst::ElementFactory::find("h265parse").is_some()
}

/// Whether the movie or sound can be optimized on this computer.
pub fn optimizable(media: &Media) -> bool {
    plan(media, Quality::PHONE).is_some()
}

/// Whether an optimized file of `new` bytes saves enough over the `old`
/// to replace it: a quarter at least, so that a file optimized already is
/// not coded again, losing more each time.
fn worth_it(new: usize, old: usize) -> bool {
    new.saturating_mul(4) <= old.saturating_mul(3)
}

/// The size a movie of `width` by `height` is made, in even pixels, no
/// larger than `largest` when there is one.
fn optimized_size(width: i32, height: i32, largest: Option<(f64, f64)>) -> (i32, i32) {
    let (w, h) = (f64::from(width.max(2)), f64::from(height.max(2)));
    let scale = largest.map_or(1.0, |largest| {
        let (long, short) = if w >= h {
            largest
        } else {
            (largest.1, largest.0)
        };
        (long / w).min(short / h).min(1.0)
    });
    let even = |v: f64| ((v * scale / 2.0).round() as i32 * 2).max(2);
    (even(w), even(h))
}

/// The encoder of pictures, at the bit rate of its size and quality: x264enc and
/// x265enc take kilobits, the others bits.
fn video_encoder(
    video: Encoder,
    quality: Quality,
    (width, height): (i32, i32),
) -> Result<gst::Element, glib::BoolError> {
    let encoder = element(video.0, video.1)?;
    let kilobits = quality.kilobits(width, height);
    match video.0 {
        "x264enc" | "x265enc" => encoder.set_property_from_str("bitrate", &kilobits.to_string()),
        "avenc_mpeg4" => encoder.set_property_from_str("bitrate", &(kilobits * 1000).to_string()),
        "vp9enc" => {
            encoder.set_property_from_str("target-bitrate", &(kilobits * 1000).to_string());
        }
        _ => {}
    }
    Ok(encoder)
}

fn element(name: &str, settings: &[(&str, &str)]) -> Result<gst::Element, glib::BoolError> {
    let element = gst::ElementFactory::make(name).build()?;
    for (key, value) in settings {
        element.set_property_from_str(key, value);
    }
    Ok(element)
}

/// Links the elements one after another, the first from `pad` and the
/// last into `into`, and starts them with the pipeline.
fn branch(
    pipeline: &gst::Pipeline,
    pad: &gst::Pad,
    elements: &[gst::Element],
    into: &gst::Element,
) -> Result<(), glib::BoolError> {
    pipeline.add_many(elements)?;
    gst::Element::link_many(elements)?;
    let (Some(first), Some(last)) = (elements.first(), elements.last()) else {
        return Ok(());
    };
    last.link(into)?;
    for element in elements {
        element.sync_state_with_parent()?;
    }
    let sink = first
        .static_pad("sink")
        .ok_or_else(|| glib::bool_error!("no sink"))?;
    pad.link(&sink)
        .map(|_| ())
        .map_err(|_| glib::bool_error!("cannot link"))
}

/// The pipeline that codes the file `from` into `to`, with `moved` for the
/// samples of a movie until its header is known.
fn pipeline(
    plan: Plan,
    [from, to, moved]: [&MemoryFile; 3],
) -> Result<gst::Pipeline, glib::BoolError> {
    let pipeline = gst::Pipeline::new();
    let source = gst::ElementFactory::make("filesrc")
        .property("location", from.path().to_string_lossy().as_ref())
        .build()?;
    let decode = gst::ElementFactory::make("decodebin").build()?;
    let sink = gst::ElementFactory::make("filesink")
        .property("location", to.path().to_string_lossy().as_ref())
        .build()?;
    pipeline.add_many([&source, &decode, &sink])?;
    source.link(&decode)?;
    let mux = match plan {
        Plan::Movie { .. } => {
            let mux = gst::ElementFactory::make("mp4mux").build()?;
            mux.set_property_from_str("faststart", "true");
            // In /tmp unless it is told where (B-187).
            mux.set_property("faststart-file", moved.path().to_string_lossy().as_ref());
            pipeline.add(&mux)?;
            mux.link(&sink)?;
            mux
        }
        Plan::Sound(_) => sink.clone(),
    };
    // One stream of pictures and one of sound, the first of each.
    let taken = Arc::new(Mutex::new((false, false)));
    let weak = pipeline.downgrade();
    decode.connect_pad_added(move |_, pad| {
        let Some(pipeline) = weak.upgrade() else {
            return;
        };
        let Some(caps) = pad.current_caps().or_else(|| Some(pad.query_caps(None))) else {
            return;
        };
        let Some(structure) = caps.structure(0) else {
            return;
        };
        let name = structure.name().to_string();
        let Ok(mut taken) = taken.lock() else { return };
        let made = match plan {
            Plan::Movie { video, quality, .. } if name.starts_with("video/") && !taken.0 => {
                taken.0 = true;
                (|| {
                    // As it shows: its pixels may not be square.
                    let (Ok(width), Ok(height)) = (
                        structure.get::<i32>("width"),
                        structure.get::<i32>("height"),
                    ) else {
                        return Err(glib::bool_error!("a movie of no size"));
                    };
                    let shown = structure
                        .get::<gst::Fraction>("pixel-aspect-ratio")
                        .ok()
                        .filter(|par| par.numer() > 0 && par.denom() > 0)
                        .map_or(width, |par| {
                            (i64::from(width) * i64::from(par.numer()) / i64::from(par.denom()))
                                .clamp(2, i64::from(i32::MAX)) as i32
                        });
                    let (w, h) = optimized_size(shown, height, quality.largest);
                    // 4:2:0, which phones and tablets decode.
                    let caps = gst::Caps::builder("video/x-raw")
                        .field("format", "I420")
                        .field("width", w)
                        .field("height", h)
                        .field("pixel-aspect-ratio", gst::Fraction::new(1, 1))
                        .build();
                    let filter = gst::ElementFactory::make("capsfilter")
                        .property("caps", &caps)
                        .build()?;
                    branch(
                        &pipeline,
                        pad,
                        &[
                            element("queue", &[])?,
                            element("videoconvert", &[])?,
                            element("videoscale", &[])?,
                            filter,
                            video_encoder(video, quality, (w, h))?,
                            // MPEG-4 holds HEVC as hvc1, not as the byte
                            // stream of x265enc.
                            element(
                                if video.0 == HEVC_ENCODER.0 {
                                    "h265parse"
                                } else {
                                    "identity"
                                },
                                &[],
                            )?,
                            element("queue", &[])?,
                        ],
                        &mux,
                    )
                })()
            }
            Plan::Movie {
                audio: Some(audio), ..
            } if name.starts_with("audio/") && !taken.1 => {
                taken.1 = true;
                (|| {
                    branch(
                        &pipeline,
                        pad,
                        &[
                            element("queue", &[])?,
                            element("audioconvert", &[])?,
                            element("audioresample", &[])?,
                            element(audio.0, audio.1)?,
                            element("queue", &[])?,
                        ],
                        &mux,
                    )
                })()
            }
            Plan::Sound(encoder) if name.starts_with("audio/") && !taken.1 => {
                taken.1 = true;
                (|| {
                    branch(
                        &pipeline,
                        pad,
                        &[
                            element("audioconvert", &[])?,
                            element("audioresample", &[])?,
                            element(encoder.0, encoder.1)?,
                        ],
                        &mux,
                    )
                })()
            }
            // A second picture or sound, or a sound with no encoder, would
            // be lost: the movie is left as it is.
            _ if name.starts_with("video/") || name.starts_with("audio/") => {
                Err(glib::bool_error!("a stream that cannot be kept"))
            }
            _ => Ok(()),
        };
        if let Err(error) = made {
            gst::element_error!(pipeline, gst::CoreError::Negotiation, ("{}", error));
        }
    });
    Ok(pipeline)
}

/// A movie or a sound that is being coded, which goes on without it.
pub struct Coding(Box<dyn Fn()>);

impl Coding {
    /// Stops it, unless it has ended.
    pub fn stop(&self) {
        (self.0)();
    }
}

/// Codes a movie or a sound again, the movie in the size and the format
/// of `quality` (W119, W029), calling `done` with the optimized one, which
/// plays as `media` does, or none when it cannot be optimized or would
/// not come out smaller. What it returns can stop it.
pub fn optimize_with(
    media: &Media,
    quality: Quality,
    done: impl FnOnce(Option<Media>) + 'static,
) -> Coding {
    let Some((pipeline, files)) = prepared(media, quality) else {
        done(None);
        return Coding(Box::new(|| ()));
    };
    let Some(bus) = pipeline.bus() else {
        done(None);
        return Coding(Box::new(|| ()));
    };
    // The watch lives until the end, which drops it.
    let watch: Rc<RefCell<Option<gst::bus::BusWatchGuard>>> = Rc::default();
    let finish = {
        let media = media.clone();
        let pipeline = pipeline.clone();
        let watch = watch.clone();
        let mut done = Some(done);
        move |ok: bool| {
            let _ = pipeline.set_state(gst::State::Null);
            watch.replace(None);
            let Some(done) = done.take() else { return };
            let optimized = ok
                .then(|| files[1].read().ok())
                .flatten()
                .filter(|bytes| !bytes.is_empty() && worth_it(bytes.len(), media.data().len()))
                .and_then(|bytes| media.with_data(bytes));
            done(optimized);
        }
    };
    let finish = Rc::new(RefCell::new(finish));
    let guard = {
        let finish = finish.clone();
        bus.add_watch_local(move |_, message| {
            let ok = match message.view() {
                gst::MessageView::Eos(_) => true,
                gst::MessageView::Error(_) => false,
                _ => return glib::ControlFlow::Continue,
            };
            (finish.borrow_mut())(ok);
            glib::ControlFlow::Break
        })
    };
    match guard {
        Ok(guard) => {
            watch.replace(Some(guard));
            if pipeline.set_state(gst::State::Playing).is_err() {
                (finish.borrow_mut())(false);
            }
        }
        Err(_) => (finish.borrow_mut())(false),
    }
    Coding(Box::new(move || (finish.borrow_mut())(false)))
}

/// The pipeline of a movie or a sound, ready to start, with the files in
/// memory that it reads and writes: the second is what it makes.
fn prepared(media: &Media, quality: Quality) -> Option<(gst::Pipeline, [MemoryFile; 3])> {
    let plan = plan(media, quality)?;
    let files = || {
        std::io::Result::Ok([
            MemoryFile::of(media)?,
            MemoryFile::new()?,
            MemoryFile::new()?,
        ])
    };
    let files = files()
        .inspect_err(|error| glib::g_warning!("desk", "cannot make a movie smaller: {error}"))
        .ok()?;
    let pipeline = pipeline(plan, files.each_ref()).ok()?;
    Some((pipeline, files))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Runs the main loop until `until` holds, for ten seconds at most.
    pub(crate) fn wait(until: impl Fn() -> bool) {
        let context = glib::MainContext::default();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !until() && std::time::Instant::now() < end {
            context.iteration(true);
        }
    }

    /// The bytes that a pipeline writes into a file.
    pub(crate) fn made(description: &str, extension: &str) -> Vec<u8> {
        gst::init().unwrap();
        let path = std::env::temp_dir().join(format!(
            "desk-optimize-{}-{}.{extension}",
            std::process::id(),
            glib::monotonic_time()
        ));
        let pipeline = gst::parse::launch(&format!("{description} ! filesink name=sink"))
            .unwrap()
            .downcast::<gst::Bin>()
            .unwrap();
        pipeline
            .by_name("sink")
            .unwrap()
            .set_property("location", path.to_string_lossy().as_ref());
        pipeline.set_state(gst::State::Playing).unwrap();
        let bus = pipeline.bus().unwrap();
        let message = bus
            .timed_pop_filtered(
                gst::ClockTime::from_seconds(30),
                &[gst::MessageType::Eos, gst::MessageType::Error],
            )
            .unwrap();
        assert!(
            matches!(message.view(), gst::MessageView::Eos(_)),
            "{message:?}"
        );
        pipeline.set_state(gst::State::Null).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        bytes
    }

    fn optimized(media: &Media) -> Option<Media> {
        let result: Rc<RefCell<Option<Option<Media>>>> = Rc::default();
        {
            let result = result.clone();
            optimize_with(media, Quality::PHONE, move |m| {
                result.replace(Some(m));
            });
        }
        wait(|| result.borrow().is_some());
        result.take().unwrap()
    }

    #[test]
    fn w029_movies_are_made_as_large_and_as_fine_as_the_quality_asks() {
        let hd = Some((1920.0, 1080.0));
        assert_eq!(optimized_size(3840, 2160, hd), (1920, 1080));
        // Standing up, the long side is the height.
        assert_eq!(
            optimized_size(1080, 1920, Quality::PHONE.largest),
            (720, 1280)
        );
        assert_eq!(optimized_size(640, 480, Quality::PHONE.largest), (640, 480));
        assert_eq!(optimized_size(641, 481, None), (642, 482));
        let hevc = Quality {
            hevc: true,
            ..Quality::PHONE
        };
        assert!(hevc.kilobits(1280, 720) < Quality::PHONE.kilobits(1280, 720));
        // A small movie takes fewer bits, whatever the quality allows.
        assert!(Quality::PHONE.kilobits(640, 480) < Quality::PHONE.kilobits(1280, 720));
        assert!(Quality::PHONE.kilobits(1920, 1080) > Quality::PHONE.kilobits(1280, 720));
    }

    #[test]
    fn w119_a_movie_is_made_no_larger_than_720p() {
        let phone = Quality::PHONE.largest;
        assert_eq!(optimized_size(1920, 1080, phone), (1280, 720));
        assert_eq!(optimized_size(1080, 1920, phone), (720, 1280));
        assert_eq!(optimized_size(640, 480, phone), (640, 480));
        assert_eq!(optimized_size(4000, 1000, phone), (1280, 320));
        assert_eq!(optimized_size(333, 201, phone), (334, 202));
        // Keep Current, and 1080p (W029).
        assert_eq!(optimized_size(3840, 2160, None), (3840, 2160));
        assert_eq!(
            optimized_size(3840, 2160, Some((1920.0, 1080.0))),
            (1920, 1080)
        );
        // Low Quality, as Pages 16.0 made a movie of 3840 by 2160 (D-110).
        assert_eq!(optimized_size(3840, 2160, Some((568.0, 320.0))), (568, 320));
        assert_eq!(Quality::PHONE.kilobits(1280, 720), 2500);
        let hevc = Quality {
            largest: Some((1920.0, 1080.0)),
            hevc: true,
        };
        assert!(hevc.kilobits(1920, 1080) < 5000);
        assert!(worth_it(75, 100) && !worth_it(76, 100));
    }

    #[test]
    fn w119_a_sound_of_samples_becomes_a_smaller_mp3() {
        // On the thread of GTK, which holds the main loop of the tests.
        crate::with_gtk(|| {
            let wave = made(
                "audiotestsrc num-buffers=50 samplesperbuffer=4410 \
                 ! audio/x-raw,format=S16LE,rate=44100,channels=2 ! wavenc",
                "wav",
            );
            let mut sound = Media::from_bytes(wave).unwrap();
            sound.volume = 30;
            assert!(optimizable(&sound));
            let mp3 = optimized(&sound).expect("optimized");
            assert_eq!(mp3.format(), MediaFormat::Mp3);
            assert!(mp3.data().len() < sound.data().len() / 4);
            assert_eq!(mp3.volume, 30);
            // An MP3 is small already.
            assert!(!optimizable(&mp3));
        });
    }

    #[test]
    fn w119_a_large_movie_becomes_a_smaller_mpeg_4() {
        // On the thread of GTK, which holds the main loop of the tests.
        crate::with_gtk(|| {
            // A movie of 1920 × 1080 coded with little loss, with sound.
            let movie = made(
                "videotestsrc num-buffers=15 pattern=ball \
                 ! video/x-raw,width=1920,height=1080,framerate=15/1 \
                 ! jpegenc quality=95 ! queue ! mux. \
                 audiotestsrc num-buffers=10 ! audioconvert ! queue ! mux. \
                 qtmux name=mux",
                "mov",
            );
            let movie = Media::from_bytes(movie).unwrap();
            assert_eq!(movie.format(), MediaFormat::QuickTime);
            assert!(optimizable(&movie));
            let optimized = optimized(&movie).expect("optimized");
            assert_eq!(optimized.format(), MediaFormat::Mp4);
            assert!(optimized.data().len() < movie.data().len());
            // With its pictures and its sound.
            let has = |tag: &[u8]| optimized.data().windows(4).any(|w| w == tag);
            assert!(has(b"vide") && has(b"soun"));
        });
    }

    /// The names in the folders of the cache and of temporary files that
    /// hold a movie or a sound of this process.
    fn written_in_the_clear() -> Vec<String> {
        let names = |folder: std::path::PathBuf| {
            std::fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
        };
        let process = std::process::id().to_string();
        names(glib::user_cache_dir().join("desk").join("media"))
            .filter(|name| name.contains(&process))
            .chain(names(std::env::temp_dir()).filter(|name| name.starts_with("qtmux")))
            .collect()
    }

    #[test]
    fn w029_coding_a_movie_can_be_stopped() {
        // On the thread of GTK, which holds the main loop of the tests.
        crate::with_gtk(|| {
            let movie = made(
                "videotestsrc num-buffers=30 pattern=ball \
                 ! video/x-raw,width=1920,height=1080,framerate=15/1 \
                 ! jpegenc quality=95 ! queue ! qtmux",
                "mov",
            );
            let movie = Media::from_bytes(movie).unwrap();
            let told: Rc<RefCell<Vec<bool>>> = Rc::default();
            let coding = {
                let told = told.clone();
                optimize_with(&movie, Quality::PHONE, move |made| {
                    told.borrow_mut().push(made.is_some());
                })
            };
            coding.stop();
            // Told once, with nothing, and stopping again does nothing.
            coding.stop();
            assert_eq!(*told.borrow(), [false]);
        });
    }

    #[test]
    fn b187_a_movie_is_never_written_outside_its_document() {
        // On the thread of GTK, which holds the main loop of the tests.
        crate::with_gtk(|| {
            let movie = made(
                "videotestsrc num-buffers=30 pattern=ball \
                 ! video/x-raw,width=1920,height=1080,framerate=15/1 \
                 ! jpegenc quality=95 ! queue ! qtmux",
                "mov",
            );
            let movie = Media::from_bytes(movie).unwrap();
            // Looked at while it plays and while it is coded, not after,
            // when the files are gone.
            let seen: RefCell<std::collections::BTreeSet<String>> = RefCell::default();
            let played: Rc<RefCell<Option<Option<u32>>>> = Rc::default();
            {
                let played = played.clone();
                crate::media::probe(&movie, 0, move |found| {
                    played.replace(Some(found.duration));
                });
            }
            let coded: Rc<RefCell<Option<Option<Media>>>> = Rc::default();
            {
                let coded = coded.clone();
                optimize_with(&movie, Quality::PHONE, move |made| {
                    coded.replace(Some(made));
                });
            }
            wait(|| {
                seen.borrow_mut().extend(written_in_the_clear());
                played.borrow().is_some() && coded.borrow().is_some()
            });
            assert!(seen.borrow().is_empty(), "{seen:?}");
            assert!(played.take().flatten().is_some(), "the player read it");
            assert!(coded.take().flatten().is_some(), "the encoder read it");
        });
    }
}
