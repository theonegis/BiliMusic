//! Publishes the current desktop track to the OS media session.
use super::{Reply, Window, model::QueueEntry};
use souvlaki::{MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
use std::{sync::mpsc::Sender, time::Duration};

#[derive(Default)]
pub(super) struct MediaSession {
    controls: Option<MediaControls>,
    unavailable: bool,
    metadata: Option<(i64, i64)>,
    playback: Option<MediaPlayback>,
    #[cfg(target_os = "linux")]
    volume: Option<f32>,
}

impl MediaSession {
    pub(super) fn publish(
        &mut self,
        window: &Window,
        replies: &Sender<Reply>,
        current: Option<&QueueEntry>,
        playing: bool,
        position: i64,
        duration: i64,
    ) {
        let Some(entry) = current else {
            self.clear();
            return;
        };
        if self.unavailable {
            return;
        }
        if let Err(error) = self.publish_track(window, replies, entry, playing, position, duration)
        {
            self.clear();
            self.unavailable = true;
            eprintln!("BiliMusic system media controls: {error}");
        }
    }

    fn publish_track(
        &mut self,
        window: &Window,
        replies: &Sender<Reply>,
        entry: &QueueEntry,
        playing: bool,
        position: i64,
        duration: i64,
    ) -> Result<(), souvlaki::Error> {
        if self.controls.is_none() {
            let mut controls = MediaControls::new(PlatformConfig {
                display_name: "BiliMusic",
                dbus_name: "BiliMusic",
                hwnd: native_window(window),
            })?;
            let replies = replies.clone();
            controls.attach(move |event| {
                let _ = replies.send(Reply::MediaControl(event));
            })?;
            #[cfg(target_os = "macos")]
            controls.set_shuffle(None)?;
            #[cfg(target_os = "linux")]
            controls.set_volume(f64::from(
                self.volume.unwrap_or(crate::audio::DEFAULT_VOLUME),
            ))?;
            self.controls = Some(controls);
        }
        let controls = self.controls.as_mut().expect("media session initialized");
        let metadata = (entry.id, duration);
        if self.metadata != Some(metadata) {
            controls.set_metadata(MediaMetadata {
                title: Some(&entry.track.title),
                artist: Some(&entry.track.artist),
                duration: (duration > 0).then(|| Duration::from_millis(duration as u64)),
                ..Default::default()
            })?;
            self.metadata = Some(metadata);
            self.playback = None;
        }

        // The system extrapolates the clock between updates.
        let progress = Some(MediaPosition(Duration::from_secs(
            position.max(0) as u64 / 1000,
        )));
        let playback = if playing {
            MediaPlayback::Playing { progress }
        } else {
            MediaPlayback::Paused { progress }
        };
        if self.playback.as_ref() != Some(&playback) {
            controls.set_playback(playback.clone())?;
            self.playback = Some(playback);
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    pub(super) fn volume(&mut self, volume: f32) {
        self.volume = Some(volume);
        if let Some(controls) = &mut self.controls {
            let _ = controls.set_volume(f64::from(volume));
        }
    }

    fn clear(&mut self) {
        if let Some(mut controls) = self.controls.take() {
            let _ = controls.set_playback(MediaPlayback::Stopped);
            let _ = controls.set_metadata(MediaMetadata::default());
        }
        self.metadata = None;
        self.playback = None;
    }
}

impl Drop for MediaSession {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(target_os = "windows")]
fn native_window(window: &Window) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    Some(handle.hwnd.get() as *mut std::ffi::c_void)
}

#[cfg(not(target_os = "windows"))]
fn native_window(_: &Window) -> Option<*mut std::ffi::c_void> {
    None
}
