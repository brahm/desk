// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What plays a movie or a sound of a document (OBJ-18, OBJ-19): a
//! [`gtk::MediaStream`] over the playbin of GStreamer.
//!
//! GTK has one in `gtk::MediaFile`. That one drops its player just after it
//! tells it to stop, while a thread of the player may still report, and the
//! program goes down with it now and then (L-014). This one waits for the
//! threads of its pipeline to stop before it goes. It is not over the newer
//! playbin3, which in GStreamer 1.28 now and then stops for good as it opens
//! or closes a file.

use desk_model::Media;
use gst::prelude::*;
use gstreamer as gst;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

use crate::media::MemoryFile;

/// A picture of a movie: its texture, and the size it shows at when its
/// pixels are not square.
struct Frame {
    texture: gdk::Texture,
    size: (i32, i32),
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::time::Duration;

    use super::*;

    /// How often it tells where it is while it plays.
    const TICK: Duration = Duration::from_millis(100);

    /// The pictures that GTK draws as they are, and the plain one for the
    /// rest. The planes of a movie of an odd size have no simple measure.
    const PICTURES: &str = "video/x-raw,format={I420,I420_10LE},\
         width=[2,2147483646,2],height=[2,2147483646,2];video/x-raw,format=RGBA";

    #[derive(Default)]
    pub struct Player {
        pub(super) pipeline: OnceCell<gst::Element>,
        pub(super) pictures: OnceCell<gst::Element>,
        /// What it reads, which lives as long as it does.
        pub(super) file: OnceCell<MemoryFile>,
        watch: RefCell<Option<gst::bus::BusWatchGuard>>,
        tick: RefCell<Option<glib::SourceId>>,
        frame: RefCell<Option<Frame>>,
        /// Whether it is going somewhere.
        going: Cell<bool>,
        /// Where it was asked to go while it was going somewhere else.
        next: Cell<Option<i64>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Player {
        const NAME: &'static str = "DeskPlayer";
        type Type = super::Player;
        type ParentType = gtk::MediaStream;
        type Interfaces = (gdk::Paintable,);
    }

    impl ObjectImpl for Player {
        fn dispose(&self) {
            self.stop();
        }
    }

    impl MediaStreamImpl for Player {
        fn play(&self) -> bool {
            let to = |state| self.pipeline.get().map(|p| p.set_state(state));
            if !matches!(to(gst::State::Playing), Some(Ok(_))) {
                return false;
            }
            let weak = self.obj().downgrade();
            let tick = glib::timeout_add_local(TICK, move || {
                if let Some(this) = weak.upgrade() {
                    this.imp().tell();
                }
                glib::ControlFlow::Continue
            });
            if let Some(old) = self.tick.replace(Some(tick)) {
                old.remove();
            }
            true
        }

        fn pause(&self) {
            self.rest();
        }

        fn seek(&self, timestamp: i64) {
            // One at a time: each waits for the picture of the one before.
            if self.going.get() {
                self.next.set(Some(timestamp));
            } else {
                self.go(timestamp);
            }
        }

        fn update_audio(&self, muted: bool, volume: f64) {
            if let Some(pipeline) = self.pipeline.get() {
                pipeline.set_property("mute", muted);
                // As loud as the ear hears it, as GTK does.
                pipeline.set_property("volume", volume.powi(3));
            }
        }

        // The pictures need no surface.
        fn realize(&self, _: gdk::Surface) {}

        fn unrealize(&self, _: gdk::Surface) {}
    }

    impl PaintableImpl for Player {
        fn current_image(&self) -> gdk::Paintable {
            match &*self.frame.borrow() {
                Some(frame) => frame.texture.clone().upcast(),
                None => gdk::Paintable::new_empty(0, 0),
            }
        }

        fn intrinsic_width(&self) -> i32 {
            self.frame.borrow().as_ref().map_or(0, |f| f.size.0)
        }

        fn intrinsic_height(&self) -> i32 {
            self.frame.borrow().as_ref().map_or(0, |f| f.size.1)
        }

        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            if let Some(frame) = &*self.frame.borrow() {
                frame.texture.snapshot(snapshot, width, height);
            }
        }
    }

    impl Player {
        /// Opens the file, and stands at its start.
        pub(super) fn open(&self, file: MemoryFile) -> Result<(), glib::Error> {
            let cannot = |error: glib::BoolError| {
                glib::Error::new(gst::CoreError::MissingPlugin, &error.to_string())
            };
            gst::init()?;
            let uri = glib::filename_to_uri(file.path(), None)?;
            let _ = self.file.set(file);
            // Movies of a phone are often turned.
            let shown = gst::parse::bin_from_description(
                "videoconvert ! videoflip video-direction=auto \
                 ! appsink name=pictures max-buffers=1 drop=true emit-signals=true",
                true,
            )?;
            let pictures = shown.by_name("pictures").expect("it was just named");
            let caps: gst::Caps = PICTURES.parse().expect("the caps are right");
            pictures.set_property("caps", caps);
            pictures.connect("new-sample", false, |values| {
                let sink = values[0].get::<gst::Element>().ok()?;
                let told = gst::message::Application::builder(gst::Structure::new_empty("picture"));
                let _ = sink.post_message(told.src(&sink).build());
                Some(gst::FlowReturn::Ok.to_value())
            });
            let pipeline = gst::ElementFactory::make("playbin")
                .property("uri", uri.as_str())
                .property("video-sink", &shown)
                .build()
                .map_err(cannot)?;
            let bus = pipeline.bus().expect("a pipeline has a bus");
            let weak = self.obj().downgrade();
            let watch = bus.add_watch_local(move |_, message| {
                if let Some(this) = weak.upgrade() {
                    this.imp().told(message);
                }
                glib::ControlFlow::Continue
            });
            self.watch.replace(Some(watch.map_err(cannot)?));
            let _ = self.pictures.set(pictures);
            // What it cannot open comes as a message.
            let _ = pipeline.set_state(gst::State::Paused);
            let _ = self.pipeline.set(pipeline);
            Ok(())
        }

        /// Ends the pipeline, and waits for its threads.
        fn stop(&self) {
            if let Some(tick) = self.tick.take() {
                tick.remove();
            }
            self.watch.take();
            if let Some(pipeline) = self.pipeline.get() {
                let _ = pipeline.set_state(gst::State::Null);
            }
        }

        /// Stands where it is.
        fn rest(&self) {
            if let Some(tick) = self.tick.take() {
                tick.remove();
            }
            if let Some(pipeline) = self.pipeline.get() {
                let _ = pipeline.set_state(gst::State::Paused);
            }
        }

        /// Starts going to a time, in microseconds.
        fn go(&self, to: i64) {
            let to = gst::ClockTime::from_useconds(to.max(0) as u64);
            let flags = gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE;
            let goes = (self.pipeline.get()).is_some_and(|p| p.seek_simple(flags, to).is_ok());
            self.going.set(goes);
            if !goes {
                self.obj().seek_failed();
            }
        }

        /// Tells where it is.
        fn tell(&self) {
            let at = (self.pipeline.get()).and_then(|p| p.query_position::<gst::ClockTime>());
            if let Some(at) = at.filter(|_| self.obj().is_prepared() && !self.going.get()) {
                self.obj().update(at.useconds() as i64);
            }
        }

        /// Takes the picture that waits in the sink.
        fn show(&self, pull: &str) {
            let Some(sink) = self.pictures.get() else {
                return;
            };
            let sample = sink.emit_by_name::<Option<gst::Sample>>(pull, &[&0u64]);
            let Some(frame) = sample.and_then(|sample| frame_of(&sample)) else {
                return;
            };
            let size = Some(frame.size);
            let old = self.frame.replace(Some(frame));
            if old.map(|old| old.size) != size {
                self.obj().invalidate_size();
            }
            self.obj().invalidate_contents();
        }

        /// What the pipeline reports.
        fn told(&self, message: &gst::Message) {
            let this = self.obj();
            if this.error().is_some() {
                return;
            }
            match message.view() {
                // GStreamer now and then leaves out the first of these.
                gst::MessageView::AsyncDone(_) => self.arrive(),
                gst::MessageView::StateChanged(changed)
                    if changed.src() == self.pipeline.get().map(|p| p.upcast_ref()) =>
                {
                    self.arrive();
                }
                // One from before it goes somewhere else no longer counts.
                gst::MessageView::Application(_) if !self.going.get() => {
                    self.show("try-pull-sample");
                }
                gst::MessageView::Eos(_) if !self.going.get() => {
                    self.rest();
                    self.tell();
                    this.stream_ended();
                }
                gst::MessageView::Error(error) => {
                    self.stop();
                    this.set_error(error.error());
                }
                _ => (),
            }
        }

        /// Goes on once it has opened the file, or got where it was going. A
        /// report from before it went there finds the pipeline on its way.
        fn arrive(&self) {
            let Some(pipeline) = self.pipeline.get() else {
                return;
            };
            let (change, state, _) = pipeline.state(gst::ClockTime::ZERO);
            if change != Ok(gst::StateChangeSuccess::Success) || state < gst::State::Paused {
                return;
            }
            let this = self.obj();
            if !this.is_prepared() {
                self.prepare(pipeline);
            } else if let Some(next) = self.next.take() {
                self.go(next);
                return;
            } else if self.going.replace(false) {
                this.seek_success();
            }
            self.tell();
            self.show("try-pull-preroll");
        }

        /// Says that it can play, and what.
        fn prepare(&self, pipeline: &gst::Element) {
            let has = |streams| pipeline.property::<i32>(streams) > 0;
            let length = pipeline.query_duration::<gst::ClockTime>();
            self.obj().stream_prepared(
                has("n-audio"),
                has("n-video"),
                true,
                length.map_or(0, |length| length.useconds() as i64),
            );
        }
    }
}

glib::wrapper! {
    /// Plays a movie or a sound, with its file in memory for as long as it
    /// lives. Its pictures are what it paints.
    pub struct Player(ObjectSubclass<imp::Player>)
        @extends gtk::MediaStream,
        @implements gdk::Paintable;
}

impl Player {
    /// The player of a movie or a sound, which opens its file.
    pub fn new(media: &Media) -> Option<Self> {
        let this: Self = glib::Object::new();
        let file = MemoryFile::of(media)
            .inspect_err(|error| glib::g_warning!("desk", "cannot play: {error}"))
            .ok()?;
        this.imp()
            .open(file)
            .inspect_err(|error| glib::g_warning!("desk", "cannot play: {error}"))
            .ok()?;
        Some(this)
    }
}

/// The picture of a sample of the pipeline, with no copy of its bytes.
fn frame_of(sample: &gst::Sample) -> Option<Frame> {
    let caps = sample.caps()?.structure(0)?;
    let (width, height) = (
        caps.get::<i32>("width").ok()?,
        caps.get::<i32>("height").ok()?,
    );
    // No movie has a side as long as this, and the planes are measured.
    let sides = 1..=1 << 16;
    if !sides.contains(&width) || !sides.contains(&height) {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    // Each plane by its stride and its lines, as GStreamer lays them out
    // for a sink that does not say that it takes `GstVideoMeta`.
    let four = |bytes: usize| bytes.next_multiple_of(4);
    let (format, planes) = match caps.get::<&str>("format").ok()? {
        "I420" => (
            gdk::MemoryFormat::G8B8R8420,
            vec![(four(w), h), (four(w / 2), h / 2), (four(w / 2), h / 2)],
        ),
        "I420_10LE" => (
            gdk::MemoryFormat::X6g10X6b10X6r10420,
            vec![(four(w * 2), h), (four(w), h / 2), (four(w), h / 2)],
        ),
        "RGBA" => (gdk::MemoryFormat::R8g8b8a8, vec![(w * 4, h)]),
        _ => return None,
    };
    let bytes = sample.buffer_owned()?.into_mapped_buffer_readable().ok()?;
    let mut texture = gdk::MemoryTextureBuilder::new()
        .set_format(format)
        .set_width(width)
        .set_height(height);
    let mut end = 0;
    for (plane, (stride, lines)) in planes.into_iter().enumerate() {
        texture = texture
            .set_offset(plane as u32, end)
            .set_stride_for_plane(plane as u32, stride);
        end += stride * lines;
    }
    if bytes.len() < end {
        return None;
    }
    // GStreamer takes a movie that says no colors by its size too.
    let colors =
        caps.get::<&str>("colorimetry")
            .unwrap_or(if height > 576 { "bt709" } else { "bt601" });
    if let Some(colors) = color_state(colors, format == gdk::MemoryFormat::R8g8b8a8) {
        texture = texture.set_color_state(&colors);
    }
    let texture = texture
        .set_bytes(Some(&glib::Bytes::from_owned(bytes)))
        .build();
    // Pixels that are not square make it wider.
    let pixel = caps.get::<gst::Fraction>("pixel-aspect-ratio").ok();
    let wide = pixel
        .filter(|p| p.numer() > 0 && p.denom() > 0)
        .map_or(1.0, |p| f64::from(p.numer()) / f64::from(p.denom()));
    let size = ((f64::from(width) * wide).round() as i32, height);
    Some(Frame { texture, size })
}

/// The colors of a movie, from how GStreamer writes them: by a name, or by
/// four numbers of its own, for which it has no name.
///
/// Those of a plain picture may still say how the movie was coded.
fn color_state(colors: &str, plain: bool) -> Option<gdk::ColorState> {
    // Those of GStreamer by the numbers of the standard (ITU-T H.273); what
    // it does not say is that of HD, with the light of a screen, as in GTK.
    const MATRIX: [u32; 7] = [1, 0, 4, 1, 6, 7, 9];
    const TRANSFER: [u32; 17] = [13, 8, 1, 1, 4, 1, 7, 13, 5, 9, 10, 15, 1, 14, 16, 18, 6];
    const PRIMARIES: [u32; 13] = [1, 1, 4, 5, 6, 7, 8, 9, 1, 10, 11, 12, 22];
    let colors = match colors {
        "bt601" => "2:4:16:4",
        "bt709" => "2:3:5:1",
        "smpte240m" => "2:5:6:5",
        "sRGB" => "1:1:7:1",
        "bt2020" => "2:6:11:7",
        "bt2020-10" => "2:6:13:7",
        "bt2100-pq" => "2:6:14:7",
        "bt2100-hlg" => "2:6:15:7",
        numbers => numbers,
    };
    let mut parts = colors.split(':').map(|part| part.parse::<usize>().ok());
    let mut part = || parts.next().flatten();
    let (mut range, mut matrix, transfer, primaries) = (part()?, part()?, part()?, part()?);
    if plain {
        (range, matrix) = (1, 1);
    }
    let cicp = gdk::CicpParams::new();
    cicp.set_range(match range {
        1 => gdk::CicpRange::Full,
        _ => gdk::CicpRange::Narrow,
    });
    cicp.set_matrix_coefficients(*MATRIX.get(matrix)?);
    cicp.set_transfer_function(*TRANSFER.get(transfer)?);
    cicp.set_color_primaries(*PRIMARIES.get(primaries)?);
    cicp.build_color_state().ok()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::HashSet;
    use std::rc::Rc;
    use std::time::Duration;

    use super::*;
    use crate::optimize::tests::{made, wait};

    /// A movie of one second with a sound.
    fn movie() -> Media {
        let movie = made(
            "videotestsrc num-buffers=10 pattern=green \
             ! video/x-raw,width=160,height=90,framerate=10/1 ! jpegenc ! queue ! mux. \
             audiotestsrc num-buffers=10 samplesperbuffer=4410 \
             ! audio/x-raw,rate=44100 ! audioconvert ! queue ! mux. qtmux name=mux",
            "mov",
        );
        Media::from_bytes(movie).unwrap()
    }

    /// Runs the main loop for some milliseconds.
    fn pass(milliseconds: u64) {
        let over = Rc::new(Cell::new(false));
        let done = over.clone();
        let time = Duration::from_millis(milliseconds);
        glib::timeout_add_local_once(time, move || done.set(true));
        wait(|| over.get());
    }

    /// The first picture of a pipeline.
    fn first(source: &str) -> Frame {
        let line = format!("{source} ! appsink name=sink");
        let pipeline = gst::parse::launch(&line).unwrap();
        pipeline.set_state(gst::State::Paused).unwrap();
        let sink = (pipeline.clone().downcast::<gst::Bin>().unwrap())
            .by_name("sink")
            .unwrap();
        let sample =
            sink.emit_by_name::<Option<gst::Sample>>("try-pull-preroll", &[&10_000_000_000u64]);
        let frame = frame_of(&sample.expect("a picture")).expect("a texture");
        pipeline.set_state(gst::State::Null).unwrap();
        frame
    }

    /// The bytes of a texture, four for each pixel.
    fn pixels(texture: &gdk::Texture) -> Vec<u8> {
        let mut loader = gdk::TextureDownloader::new(texture);
        loader.set_format(gdk::MemoryFormat::R8g8b8a8);
        loader.set_color_state(&gdk::ColorState::srgb());
        loader.download_bytes().0.to_vec()
    }

    #[test]
    fn b322_a_picture_has_the_colors_of_its_movie() {
        crate::with_gtk(|| {
            gst::init().unwrap();
            // The green of each source is that of a screen.
            for (format, width, height, colors) in [
                ("I420", 66, 50, "2:4:16:1"),
                ("I420", 66, 50, "bt709"),
                ("I420", 66, 50, "1:4:7:1"),
                ("I420_10LE", 66, 50, "bt709"),
                ("I420_10LE", 66, 50, "2:6:13:1"),
                ("RGBA", 65, 49, "sRGB"),
                ("RGBA", 65, 49, "2:4:5:1"),
            ] {
                let frame = first(&format!(
                    "videotestsrc num-buffers=1 pattern=green ! video/x-raw,format=RGBA \
                     ! videoconvert ! video/x-raw,format={format},\
                     width={width},height={height},colorimetry=(string){colors},\
                     pixel-aspect-ratio=2/1"
                ));
                assert_eq!(frame.size, (width * 2, height), "{format} {colors}");
                assert_eq!(frame.texture.width(), width);
                for pixel in pixels(&frame.texture).chunks(4) {
                    let near = pixel[0] < 8 && pixel[1] > 247 && pixel[2] < 8;
                    assert!(near, "{format} {colors}: {pixel:?}");
                }
            }
            // One that says nothing, or what no one knows, still shows.
            for colors in ["bt2100-pq", "bt2100-hlg", "0:0:0:0", "2:4:16:4"] {
                assert!(color_state(colors, false).is_some(), "{colors}");
            }
            for colors in ["", "green", "1:2", "2:99:5:1"] {
                assert!(color_state(colors, false).is_none(), "{colors}");
            }
        });
    }

    #[test]
    fn b322_a_movie_plays_to_its_end_and_goes_where_it_is_sent() {
        crate::with_gtk(|| {
            let player = Player::new(&movie()).unwrap();
            wait(|| player.is_prepared() && player.intrinsic_width() > 0);
            assert!(player.has_audio() && player.has_video() && !player.is_playing());
            assert_eq!(
                (player.intrinsic_width(), player.intrinsic_height()),
                (160, 90)
            );
            let near = |to: i64| (player.timestamp() - to).abs() < 110_000;
            assert!((player.duration() - 1_000_000).abs() < 60_000);
            // Of many places in a row, the last one counts.
            for to in [900_000, 100_000, 700_000, 500_000] {
                player.seek(to);
            }
            wait(|| !player.is_seeking() && near(500_000));
            assert!(near(500_000), "{}", player.timestamp());
            for _ in 0..2 {
                player.play();
                wait(|| player.is_ended());
                assert!(player.is_ended() && !player.is_playing());
                assert!(near(1_000_000), "{}", player.timestamp());
                player.seek(0);
                wait(|| !player.is_seeking());
                assert!(near(0), "{}", player.timestamp());
            }
            player.play();
            wait(|| player.timestamp() > 200_000);
            player.pause();
            let at = player.timestamp();
            pass(300);
            let moved = player.timestamp() - at;
            assert!(moved < 50_000, "it stands where it was stopped: {moved}");
        });
    }

    #[test]
    fn b322_a_turned_movie_stands_up_and_a_clear_one_is_clear() {
        crate::with_gtk(|| {
            let of = |line: &str| Media::from_bytes(made(line, "mov")).unwrap();
            let turned = of("videotestsrc num-buffers=5 pattern=green \
                 ! video/x-raw,width=160,height=90 \
                 ! taginject tags=image-orientation=rotate-90 ! jpegenc ! qtmux");
            let clear = of("videotestsrc num-buffers=5 pattern=solid-color \
                 foreground-color=0x8000ff00 \
                 ! video/x-raw,format=RGBA,width=160,height=90 ! pngenc ! qtmux");
            for (movie, size, alpha) in [(turned, (90, 160), 255), (clear, (160, 90), 128)] {
                let player = Player::new(&movie).unwrap();
                wait(|| player.intrinsic_width() > 0);
                assert_eq!((player.intrinsic_width(), player.intrinsic_height()), size);
                let shown = player.current_image().downcast::<gdk::Texture>().unwrap();
                assert_eq!(pixels(&shown)[3], alpha);
            }
        });
    }

    /// A decoder pads the lines of its pictures for itself. It gives them
    /// without the padding, as the player never says that it takes it.
    #[test]
    fn b322_a_picture_of_any_width_has_its_lines_in_place() {
        crate::with_gtk(|| {
            gst::init().unwrap();
            for (coder, mux, kind) in [
                ("avenc_mpeg4 bitrate=4000000", "matroskamux", "mkv"),
                ("vp8enc deadline=1", "webmmux", "webm"),
            ] {
                for width in [166, 1366] {
                    let bars = format!(
                        "videotestsrc num-buffers=5 pattern=smpte100 \
                         ! video/x-raw,format=I420,width={width},height=90"
                    );
                    let movie = made(&format!("{bars} ! {coder} ! {mux}"), kind);
                    let player = Player::new(&Media::from_bytes(movie).unwrap()).unwrap();
                    wait(|| player.intrinsic_width() > 0);
                    let shown = player.current_image().downcast::<gdk::Texture>().unwrap();
                    assert_eq!((shown.width(), shown.height()), (width, 90));
                    let (shown, right) = (pixels(&shown), pixels(&first(&bars).texture));
                    let far = shown
                        .iter()
                        .zip(&right)
                        .filter(|(a, b)| a.abs_diff(**b) > 40);
                    let far = far.count() * 100 / right.len();
                    assert!(far < 3, "{coder} {width}: {far} of 100 bytes are wrong");
                }
            }
        });
    }

    #[test]
    fn b322_a_file_that_is_no_movie_says_so() {
        crate::with_gtk(|| {
            let sound = b"RIFF\0\0\0\0WAVEnothing of a sound".to_vec();
            let player = Player::new(&Media::from_bytes(sound).unwrap()).unwrap();
            wait(|| player.error().is_some());
            assert!(player.error().is_some() && player.intrinsic_width() == 0);
        });
    }

    /// The files in memory that this program has open.
    fn open_files() -> HashSet<u64> {
        use std::os::unix::fs::MetadataExt;
        let open = std::fs::read_dir("/proc/self/fd").unwrap().flatten();
        open.map(|fd| fd.path())
            .filter(|fd| {
                std::fs::read_link(fd).is_ok_and(|to| to.to_string_lossy().contains("desk-media"))
            })
            .filter_map(|fd| Some(std::fs::metadata(fd).ok()?.ino()))
            .collect()
    }

    /// L-014: a player goes with its file as soon as it is let go, whatever
    /// it was doing.
    #[test]
    fn l014_a_player_goes_at_once_whatever_it_does() {
        crate::with_gtk(|| {
            let movie = movie();
            let before = open_files();
            for turn in 0..40 {
                let player = Player::new(&movie).unwrap();
                let own = &open_files() - &before;
                assert!(!own.is_empty());
                // Still opening, just open, playing, and going elsewhere.
                if turn % 4 > 0 {
                    wait(|| player.is_prepared());
                }
                if turn % 4 > 1 {
                    player.play();
                    pass(turn * 2);
                }
                if turn % 4 > 2 {
                    player.seek(300_000);
                }
                let gone = player.downgrade();
                drop(player);
                assert!(gone.upgrade().is_none());
                assert!(own.is_disjoint(&open_files()), "its file goes with it");
            }
            // So does the one that finds a poster frame.
            let found = Rc::new(Cell::new(false));
            let done = found.clone();
            crate::media::probe(&movie, 0, move |of| done.set(of.poster.is_some()));
            wait(|| found.get() && open_files().is_subset(&before));
            assert!(found.get() && open_files().is_subset(&before));
        });
    }
}
