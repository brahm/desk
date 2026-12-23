// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Movies and sounds as GTK plays them (OBJ-18, OBJ-19): the file the
//! player reads, the poster frame and length that it finds, and playing
//! from the start to the stop that the QuickTime inspector sets.

use std::cell::Cell;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use desk_model::{Media, Picture, Repeat};
use gtk::prelude::*;
use gtk::{gdk, glib};

/// How long finding the poster frame of a movie may take before it is
/// left without one.
const PROBE_TIME: Duration = Duration::from_secs(10);

/// The widest or highest a poster frame is kept, in pixels.
pub const POSTER_SIDE: f64 = 1280.0;

/// A file in memory, which goes when it is dropped. The player and the
/// encoders read and write files by their paths, and a movie or a sound of
/// a document with a password is never written on the disk outside its
/// file (B-187, D-097).
pub struct MemoryFile(std::fs::File);

impl MemoryFile {
    /// An empty file, for an encoder to write.
    pub fn new() -> std::io::Result<Self> {
        let file = rustix::fs::memfd_create("desk-media", rustix::fs::MemfdFlags::CLOEXEC)?;
        Ok(Self(file.into()))
    }

    /// A file with the bytes of a movie or a sound.
    pub fn of(media: &Media) -> std::io::Result<Self> {
        let mut file = Self::new()?;
        std::io::Write::write_all(&mut file.0, media.data())?;
        Ok(file)
    }

    /// Its path, good in this process for as long as the file lives.
    pub fn path(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.0.as_raw_fd()))
    }

    /// What was written into it.
    pub fn read(&self) -> std::io::Result<Vec<u8>> {
        std::fs::read(self.path())
    }
}

/// Takes out of `cache`, the folder of the cache of the user, the movies
/// and sounds that Desk wrote there to play them, before it played them
/// from memory: when it stopped badly it left them (S-014).
pub fn remove_old_files(cache: &Path) {
    let folder = cache.join("desk").join("media");
    if let Err(error) = std::fs::remove_dir_all(&folder)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        glib::g_warning!("desk", "cannot remove {}: {error}", folder.display());
    }
}

/// What GTK plays a movie or a sound with, which keeps its file in memory
/// for as long as it lives.
pub fn stream_of(media: &Media) -> Option<gtk::MediaFile> {
    let file = MemoryFile::of(media)
        .inspect_err(|error| glib::g_warning!("desk", "cannot play: {error}"))
        .ok()?;
    let stream = gtk::MediaFile::for_filename(file.path());
    stream.connect_file_notify(move |_| {
        let _kept = &file;
    });
    Some(stream)
}

/// A frame of a movie as a picture in PNG.
fn picture_of(paintable: &gdk::Paintable) -> Option<Picture> {
    let (w, h) = (
        f64::from(paintable.intrinsic_width()),
        f64::from(paintable.intrinsic_height()),
    );
    if w < 1.0 || h < 1.0 {
        return None;
    }
    let scale = (POSTER_SIDE / w).min(POSTER_SIDE / h).min(1.0);
    let (w, h) = ((w * scale).round(), (h * scale).round());
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, w, h);
    let node = snapshot.to_node()?;
    let surface =
        gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, w as i32, h as i32).ok()?;
    {
        let cr = gtk::cairo::Context::new(&surface).ok()?;
        node.draw(&cr);
    }
    surface.flush();
    let mut png = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    Picture::from_png(png)
}

/// What a probe finds in a movie or a sound.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// The frame of a movie at the time asked for.
    pub poster: Option<Picture>,
    /// How long it lasts, in milliseconds.
    pub duration: Option<u32>,
    /// The size of a movie, in pixels.
    pub size: Option<(i32, i32)>,
}

/// Finds how long a movie or a sound lasts and, for a movie, its size and
/// its frame at `at` milliseconds, then calls `done` with them; with none of
/// them when GTK cannot play the file.
pub fn probe(media: &Media, at: u32, done: impl FnOnce(Found) + 'static) {
    let Some(stream) = stream_of(media) else {
        done(Found::default());
        return;
    };
    stream.set_muted(true);
    let done = Rc::new(Cell::new(Some(done)));
    let duration = Rc::new(Cell::new(None::<u32>));
    let finish = {
        let done = done.clone();
        let duration = duration.clone();
        let stream = stream.clone();
        Rc::new(move |poster: Option<Picture>| {
            if let Some(done) = done.take() {
                stream.pause();
                let size = (stream.intrinsic_width(), stream.intrinsic_height());
                done(Found {
                    poster,
                    duration: duration.get(),
                    size: Some(size).filter(|(w, h)| *w > 0 && *h > 0),
                });
            }
        })
    };
    let sound = media.is_sound();
    let seeked = Rc::new(Cell::new(false));
    {
        let finish = finish.clone();
        let duration = duration.clone();
        let seeked = seeked.clone();
        stream.connect_prepared_notify(move |stream| {
            if !stream.is_prepared() {
                return;
            }
            let length = stream.duration();
            if length > 0 {
                duration.set(Some((length / 1000).min(i64::from(u32::MAX)) as u32));
            }
            if sound || !stream.has_video() {
                finish(None);
                return;
            }
            seeked.set(true);
            stream.seek(i64::from(at) * 1000);
            stream.play();
        });
    }
    {
        let finish = finish.clone();
        let seeked = seeked.clone();
        stream.connect_invalidate_contents(move |stream| {
            // The first frames after the seek can come before the video
            // has a size; the probe waits for one that has.
            if seeked.get()
                && !stream.is_seeking()
                && let Some(poster) = picture_of(stream.upcast_ref())
            {
                finish(Some(poster));
            }
        });
    }
    {
        let finish = finish.clone();
        stream.connect_error_notify(move |stream| {
            if let Some(error) = stream.error() {
                glib::g_debug!("desk", "no poster frame: {error}");
            }
            finish(None);
        });
    }
    // A slow machine may not have drawn the frame by then; whatever frame
    // it has is better than none.
    let stream = stream.downgrade();
    glib::timeout_add_local_once(PROBE_TIME, move || {
        let poster = stream
            .upgrade()
            .filter(|_| seeked.get())
            .and_then(|stream| picture_of(stream.upcast_ref()));
        if poster.is_none() {
            glib::g_debug!("desk", "no poster frame after {PROBE_TIME:?}");
        }
        finish(poster);
    });
}

/// Plays a movie or a sound in a window over `parent`, `size` pixels
/// large, from its start to its stop, repeated as it says, until the
/// window closes.
pub fn play(parent: &impl IsA<gtk::Widget>, size: (i32, i32), media: &Media) {
    let Some(stream) = stream_of(media) else {
        return;
    };
    stream.set_volume(f64::from(media.volume.min(100)) / 100.0);
    let (start, stop, repeat) = (media.start, media.end(), media.repeat);
    stream.connect_prepared_notify(move |stream| {
        if stream.is_prepared() {
            if start > 0 {
                stream.seek(i64::from(start) * 1000);
            }
            stream.play();
        }
    });
    let again = move |stream: &gtk::MediaFile| {
        if repeat == Repeat::None {
            stream.pause();
            stream.seek(i64::from(start) * 1000);
        } else {
            // Back and forth plays forward again, as GTK cannot play back.
            stream.seek(i64::from(start) * 1000);
            stream.play();
        }
    };
    stream.connect_timestamp_notify(move |stream| {
        if let Some(stop) = stop
            && stream.is_playing()
            && stream.timestamp() >= i64::from(stop) * 1000
        {
            again(stream);
        }
    });
    stream.connect_ended_notify(move |stream| {
        if stream.is_ended() && repeat != Repeat::None {
            again(stream);
        }
    });
    let video = gtk::Video::new();
    video.set_media_stream(Some(&stream));
    let (width, height) = if media.is_sound() {
        (320, 64)
    } else {
        (size.0.max(160), size.1.max(90))
    };
    video.set_size_request(width, height);
    let window = gtk::Window::builder()
        .title(if media.is_sound() {
            crate::i18n::tr("Sound")
        } else {
            crate::i18n::tr("Movie")
        })
        .child(&video)
        .modal(false)
        .build();
    if let Some(root) = parent.root().and_downcast::<gtk::Window>() {
        window.set_transient_for(Some(&root));
    }
    window.connect_close_request(move |_| {
        stream.pause();
        glib::Propagation::Proceed
    });
    window.present();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(tag: u8) -> Media {
        let mut bytes = b"RIFF\0\0\0\0WAVE".to_vec();
        bytes.extend([tag; 16]);
        Media::from_bytes(bytes).unwrap()
    }

    #[test]
    fn w118_the_file_of_a_sound_holds_its_own_bytes() {
        let (first, second) = (sound(1), sound(2));
        let files = [&first, &second].map(|m| MemoryFile::of(m).unwrap());
        assert_eq!(files[0].read().unwrap(), first.data());
        assert_eq!(files[1].read().unwrap(), second.data());
        // The file goes with what holds it.
        let path = files[0].path();
        let is_ours = || {
            std::fs::read_link(&path).is_ok_and(|to| to.to_string_lossy().contains("desk-media"))
                && std::fs::read(&path).is_ok_and(|bytes| bytes == first.data())
        };
        assert!(is_ours());
        drop(files);
        assert!(!is_ours());
    }

    #[test]
    fn b187_the_files_that_desk_left_in_the_cache_go() {
        let cache = std::env::temp_dir().join(format!("desk-old-media-{}", std::process::id()));
        let old = cache.join("desk").join("media");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("1-0-1c.wav"), b"RIFF").unwrap();
        std::fs::write(cache.join("desk").join("other"), b"").unwrap();
        remove_old_files(&cache);
        assert!(!old.exists() && cache.join("desk").join("other").exists());
        // With none there it does nothing.
        remove_old_files(&cache);
        std::fs::remove_dir_all(&cache).unwrap();
    }
}
