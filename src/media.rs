//! OSの「再生中」表示とメディアキー
//! (LinuxはMPRIS、WindowsはSMTC、macOSはNow Playing)

use futures::channel::mpsc::UnboundedSender;
use gpui::Window;
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use std::time::Duration;

use crate::model::Track;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Stopped,
    Playing,
    Paused,
}

pub struct Media {
    controls: MediaControls,
    /// 通知済みの曲IDと長さ(秒)
    track: Option<(String, u64)>,
    state: State,
    position: f64,
    #[cfg(target_os = "linux")]
    volume: f32,
}

#[cfg(windows)]
fn hwnd(window: &Window) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as *mut _),
        _ => None,
    }
}

#[cfg(not(windows))]
fn hwnd(_: &Window) -> Option<*mut std::ffi::c_void> {
    None
}

/// 秒単位で変化した時だけ再通知する。MPRISは通知した位置をそのまま返すため
fn moved(last: f64, now: f64) -> bool {
    (now - last).abs() >= 1.0
}

impl Media {
    pub fn new(window: &Window, events: UnboundedSender<MediaControlEvent>) -> Option<Self> {
        let hwnd = hwnd(window);
        // Windowsはウィンドウがないとpanicする
        if cfg!(windows) && hwnd.is_none() {
            return None;
        }
        // 複数起動してもバス名が衝突しないようにする
        let name = format!("aburio.instance{}", std::process::id());
        let config = PlatformConfig {
            dbus_name: &name,
            display_name: "aburio",
            hwnd,
        };
        let attach = || {
            let mut controls = MediaControls::new(config)?;
            controls.attach(move |event| {
                let _ = events.unbounded_send(event);
            })?;
            Ok::<_, souvlaki::Error>(controls)
        };
        match attach() {
            Ok(controls) => Some(Self {
                controls,
                track: None,
                state: State::Stopped,
                position: 0.0,
                #[cfg(target_os = "linux")]
                volume: -1.0,
            }),
            Err(e) => {
                eprintln!("メディアコントロールを利用できません: {e}");
                None
            }
        }
    }

    /// 変化があった項目だけをOSへ通知する
    pub fn update(&mut self, track: Option<&Track>, state: State, position: f64, duration: f64) {
        let key = track.map(|t| (t.id.clone(), duration.round() as u64));
        let changed = key != self.track;
        if changed {
            self.track = key;
            let artists = track.map(Track::artist_names);
            let _ = self.controls.set_metadata(MediaMetadata {
                title: track.map(|t| t.title.as_str()),
                artist: artists.as_deref(),
                album: track
                    .and_then(|t| t.album.as_ref())
                    .map(|a| a.name.as_str()),
                cover_url: track.map(|t| t.thumb.as_str()).filter(|u| !u.is_empty()),
                duration: (duration > 0.0).then(|| Duration::from_secs_f64(duration)),
            });
        }
        if changed || state != self.state || moved(self.position, position) {
            self.state = state;
            self.position = position;
            let progress = Some(MediaPosition(Duration::from_secs_f64(position.max(0.0))));
            let _ = self.controls.set_playback(match state {
                State::Stopped => MediaPlayback::Stopped,
                State::Playing => MediaPlayback::Playing { progress },
                State::Paused => MediaPlayback::Paused { progress },
            });
        }
    }

    /// 音量の表示はMPRISのみ対応
    pub fn set_volume(&mut self, volume: f32) {
        #[cfg(target_os = "linux")]
        if volume != self.volume && self.controls.set_volume(volume.into()).is_ok() {
            self.volume = volume;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = volume;
    }
}
