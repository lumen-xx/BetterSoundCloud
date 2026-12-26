//! Media keys and the system's "Now Playing" panel.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};

use crate::api::model::Track;
use crate::player::{Phase, Player};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    SeekTo(f64),
    SeekBy(f64),
}

pub struct MediaKeys {
    controls: MediaControls,
    commands: Receiver<Command>,
    shown: Option<MediaPlayback>,
}

fn command(event: MediaControlEvent) -> Option<Command> {
    let signed = |direction, seconds: f64| match direction {
        SeekDirection::Forward => seconds,
        SeekDirection::Backward => -seconds,
    };
    Some(match event {
        MediaControlEvent::Play => Command::Play,
        MediaControlEvent::Pause | MediaControlEvent::Stop => Command::Pause,
        MediaControlEvent::Toggle => Command::Toggle,
        MediaControlEvent::Next => Command::Next,
        MediaControlEvent::Previous => Command::Previous,
        MediaControlEvent::SetPosition(MediaPosition(at)) => Command::SeekTo(at.as_secs_f64()),
        MediaControlEvent::Seek(direction) => Command::SeekBy(signed(direction, 10.0)),
        MediaControlEvent::SeekBy(direction, by) => {
            Command::SeekBy(signed(direction, by.as_secs_f64()))
        }
        _ => return None,
    })
}

impl MediaKeys {
    /// `window` is the native window handle, which only Windows needs.
    pub fn new(window: Option<usize>) -> Option<Self> {
        let mut controls = MediaControls::new(PlatformConfig {
            dbus_name: "better_soundcloud",
            display_name: "BetterSoundCloud",
            hwnd: window.map(|handle| handle as *mut std::ffi::c_void),
        })
        .ok()?;
        let (sender, commands) = channel();
        controls
            .attach(move |event| {
                if let Some(command) = command(event) {
                    sender.send(command).ok();
                }
            })
            .ok()?;
        Some(Self {
            controls,
            commands,
            shown: None,
        })
    }

    pub fn commands(&self) -> Vec<Command> {
        self.commands.try_iter().collect()
    }

    pub fn show(&mut self, track: &Track) {
        self.shown = None;
        self.controls
            .set_metadata(MediaMetadata {
                title: Some(&track.title),
                artist: Some(track.artist()),
                album: None,
                cover_url: track.artwork().filter(|url| url.starts_with("https://")),
                duration: Some(Duration::from_millis(track.duration)),
            })
            .ok();
    }

    /// Reports state changes and jumps; the system counts the seconds in between itself.
    pub fn sync(&mut self, player: &Player) {
        let progress = Some(MediaPosition(Duration::from_secs_f64(
            player.position().max(0.0),
        )));
        let now = match player.phase {
            Phase::Playing => MediaPlayback::Playing { progress },
            Phase::Paused => MediaPlayback::Paused { progress },
            Phase::Idle | Phase::Loading => MediaPlayback::Stopped,
        };
        let same = matches!(
            (&self.shown, &now),
            (
                Some(MediaPlayback::Playing { .. }),
                MediaPlayback::Playing { .. }
            ) | (
                Some(MediaPlayback::Paused { .. }),
                MediaPlayback::Paused { .. }
            ) | (Some(MediaPlayback::Stopped), MediaPlayback::Stopped)
        );
        if !same {
            self.controls.set_playback(now.clone()).ok();
            self.shown = Some(now);
        }
    }

    /// Makes the next `sync` report the position again.
    pub fn moved(&mut self) {
        self.shown = None;
    }
}
