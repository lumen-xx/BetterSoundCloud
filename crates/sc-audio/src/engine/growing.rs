//! Keeps a song going that plays while it is still being downloaded.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::Engine;
use super::core::Growing;
use crate::crossfade;
use crate::decode::{Bytes, duration, resolve_gain_checked};
use crate::silence;

impl Engine {
    /// Whether playback waits for the download.
    pub fn is_waiting(&self) -> bool {
        let growing = self.core.growing.lock().unwrap();
        growing.as_ref().is_some_and(|it| it.waiting.is_some())
    }

    /// Looks after the download. True while playback waits for it.
    pub(super) fn tend_download(&self) -> bool {
        let core = &self.core;
        if core.growing.lock().unwrap().is_none() {
            return false;
        }
        let transport = core.transport.lock().unwrap();
        let mut slot = core.growing.lock().unwrap();
        let Some(growing) = slot.as_mut() else {
            return false;
        };
        if let Some(bytes) = growing.stream.whole() {
            let done = slot.take().unwrap();
            *core.source_bytes.lock().unwrap() = Some(bytes.clone());
            drop(slot);
            drop(transport);
            self.complete(done, bytes);
            return false;
        }
        if growing.stream.has_failed() {
            // What is here still plays, then the song ends.
            let waiting = growing.waiting.take();
            *slot = None;
            drop(slot);
            if waiting == Some(true) {
                self.go_on();
            }
            return false;
        }
        match growing.waiting {
            None => {
                let (ended, paused) = {
                    let player = core.player.lock().unwrap();
                    match player.as_ref() {
                        Some(player) => (player.empty(), player.is_paused()),
                        None => return false,
                    }
                };
                if ended {
                    // The decoder gave up on the unfinished file; the whole one will do.
                    growing.seek = Some(core.audio_clock.position());
                } else if paused || !growing.stream.is_low() {
                    return false;
                }
                growing.waiting = Some(true);
                drop(slot);
                self.halt();
                true
            }
            Some(play) if growing.seek.is_none() && growing.stream.has_plenty() => {
                growing.waiting = None;
                drop(slot);
                if play {
                    self.go_on();
                }
                false
            }
            Some(_) => true,
        }
    }

    /// Notes a jump that has to wait for the rest of the file.
    pub(super) fn seek_later(&self, position: f64) -> bool {
        let core = &self.core;
        let mut slot = core.growing.lock().unwrap();
        let Some(growing) = slot.as_mut() else {
            return false;
        };
        growing.seek = Some(position);
        if growing.waiting.is_none() {
            let player = core.player.lock().unwrap();
            growing.waiting = Some(player.as_ref().is_some_and(|player| !player.is_paused()));
        }
        drop(slot);
        self.halt();
        let id = core.player.lock().unwrap().as_ref().map(|player| player.id);
        if let Some(id) = id {
            core.audio_clock.reset(id, position, true);
        }
        true
    }

    /// Remembers whether to play once there is enough. False if nothing is waited for.
    pub(super) fn play_later(&self, play: bool) -> bool {
        let mut slot = self.core.growing.lock().unwrap();
        match slot.as_mut().and_then(|growing| growing.waiting.as_mut()) {
            Some(waiting) => {
                *waiting = play;
                true
            }
            None => false,
        }
    }

    fn halt(&self) {
        let core = &self.core;
        if let Some(player) = core.player.lock().unwrap().as_ref() {
            player.pause();
            player.seek.hold();
        }
        core.audio_clock.set_paused(true);
        crossfade::set_paused(core, true);
    }

    fn go_on(&self) {
        let core = &self.core;
        if let Some(player) = core.player.lock().unwrap().as_ref() {
            core.audio_clock.set_paused(false);
            player.seek.release();
            player.play();
        }
        crossfade::set_paused(core, false);
    }

    fn complete(&self, done: Growing, bytes: Bytes) {
        let core = &self.core;
        if let Some(position) = done.seek
            && let Err(error) = self.seek_to(position)
        {
            core.emit(error.into());
        }
        if done.waiting == Some(true) {
            self.go_on();
        }
        let weak = Arc::downgrade(core);
        let normalize = core.normalization_enabled.load(Ordering::Relaxed);
        std::thread::Builder::new()
            .name("audio-measure".into())
            .spawn(move || {
                let current = || {
                    weak.upgrade().is_some_and(|core| {
                        core.load_gen.load(Ordering::Relaxed) == done.generation
                    })
                };
                let length = duration(&bytes);
                let gain = normalize
                    .then(|| resolve_gain_checked(&bytes, done.cache.as_ref(), current).ok())
                    .flatten();
                let Some(core) = weak.upgrade().filter(|_| current()) else {
                    return;
                };
                if length.is_some() {
                    *core.duration.lock().unwrap() = length;
                }
                if let Some(gain) = gain {
                    *core.normalization_gain.lock().unwrap() = gain;
                    if let Some(player) = core.player.lock().unwrap().as_ref() {
                        player.gain.set(gain);
                    }
                }
                silence::scan(&core);
            })
            .ok();
    }
}
