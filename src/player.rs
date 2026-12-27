//! Joins the queue, the audio engine and the tracks held in memory.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use sc_audio::{Crossfade, Curve, Engine, EngineConfig, Event, Input, LoadOptions};
use tokio::sync::broadcast::{Receiver, error::TryRecvError};

use crate::api::Audio;
use crate::api::model::Track;
use crate::queue::Queue;
use crate::store::Settings;

pub const BARS: usize = 64;
/// With crossfade off, the next track starts this long before the end, which hides the
/// time it takes to open it.
const JOIN: f64 = 0.2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
}

/// Shared with a running download.
#[derive(Debug, Clone, Default)]
pub struct Progress(Arc<AtomicU32>);

impl Progress {
    pub fn set(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

pub enum Signal {
    Ended,
    Failed(String),
}

/// Everything `Engine::load` needs, so it can run off the UI thread.
pub struct Load {
    engine: Engine,
    audio: Audio,
    options: LoadOptions,
    pub generation: u64,
}

/// So many of the next tracks are kept in memory.
const AHEAD: usize = 3;

impl Load {
    pub async fn run(self) -> Result<Option<f64>, String> {
        match self
            .engine
            .load(Input::Bytes(self.audio), self.options)
            .await
        {
            Ok(loaded) => Ok(loaded.duration),
            Err(error) => Err(error.to_string()),
        }
    }
}

pub struct Player {
    pub engine: Engine,
    events: Receiver<Event>,
    spectrum: Option<Receiver<sc_audio::Frame>>,
    /// Smoothed bar heights from 0 to 1.
    pub bars: [f32; BARS],
    pub queue: Queue,
    pub phase: Phase,
    pub duration: f64,
    pub generation: u64,
    /// The user paused while the track was still loading.
    hold: bool,
    /// Where the current song goes on once it plays: after a restart, or moved there meanwhile.
    resume: Option<(String, f64)>,
    ready: HashMap<String, Audio>,
    loading: HashMap<String, Progress>,
}

impl Player {
    pub fn new(settings: &Settings, silent: bool) -> Self {
        let engine = Engine::start(EngineConfig {
            cache_dir: None,
            silent,
        });
        let events = engine.subscribe();
        let player = Self {
            engine,
            events,
            spectrum: None,
            bars: [0.0; BARS],
            queue: Queue::default(),
            phase: Phase::Idle,
            duration: 0.0,
            generation: 0,
            hold: false,
            resume: None,
            ready: HashMap::new(),
            loading: HashMap::new(),
        };
        player.apply(settings);
        player
    }

    pub fn apply(&self, settings: &Settings) {
        // Squared, because hearing is logarithmic: half the slider should sound like half.
        self.engine.set_volume(settings.volume * settings.volume);
        self.engine.set_normalization(settings.normalize);
        let gains = settings.equalizer.gains();
        let flat = gains.iter().all(|gain| *gain == 0.0);
        self.engine.set_eq(!flat, &gains, None);
    }

    /// Makes the queue's current track the one to play. Returns the load to run if its
    /// audio is already here; otherwise it has to be fetched first.
    pub fn start(&mut self, fade: Option<f64>) -> Option<Load> {
        let track = self.queue.current()?;
        self.generation += 1;
        self.phase = Phase::Loading;
        self.hold = false;
        self.duration = track.duration as f64 / 1000.0;
        self.resume = self.resume.take().filter(|(urn, _)| *urn == track.urn);
        if !self.ready.contains_key(&track.urn) {
            self.engine.stop();
            return None;
        }
        self.load(fade)
    }

    /// The load for the current track, once its audio is in memory.
    pub fn load(&mut self, fade: Option<f64>) -> Option<Load> {
        let audio = self.ready.get(&self.queue.current()?.urn)?.clone();
        Some(Load {
            engine: self.engine.clone(),
            audio,
            options: LoadOptions {
                // Nothing of the beginning is heard before it moves on.
                start_paused: self.hold || self.resume.is_some(),
                cache_key: None,
                crossfade: fade.map(|seconds| Crossfade {
                    ms: (seconds * 1000.0) as u64,
                    curve: Curve::EqualPower,
                }),
            },
            generation: self.generation,
        })
    }

    pub fn loaded(&mut self, duration: Option<f64>) {
        if let Some(duration) = duration.filter(|duration| *duration > 0.0) {
            self.duration = duration;
        }
        self.phase = if self.hold {
            Phase::Paused
        } else {
            Phase::Playing
        };
        if let Some((_, seconds)) = self.resume.take() {
            let end = (self.duration - 0.5).max(0.0);
            if let Err(error) = self.engine.seek(seconds.min(end)) {
                tracing::warn!("resume: {error}");
            }
            if !self.hold {
                self.engine.play();
            }
        }
        if self.hold {
            self.engine.pause();
        }
        self.trim();
    }

    /// Shows the current song at this second, without playing it.
    pub fn resume_at(&mut self, seconds: f64) {
        if let Some(track) = self.queue.current() {
            if self.phase == Phase::Idle {
                self.duration = track.duration as f64 / 1000.0;
            }
            let seconds = seconds.clamp(0.0, (self.duration - 0.5).max(0.0));
            self.resume = Some((track.urn.clone(), seconds));
        }
    }

    /// Lets a song begin at this second when it starts next.
    pub fn begin_at(&mut self, track: &Track, seconds: f64) {
        self.resume = Some((track.urn.clone(), seconds.max(0.0)));
    }

    /// Whether there is a song on the timeline.
    pub fn is_shown(&self) -> bool {
        self.phase != Phase::Idle || self.resume.is_some()
    }

    /// Keeps only audio that may be needed soon.
    pub fn trim(&mut self) {
        let keep = self.near();
        self.ready.retain(|urn, _| keep.contains(urn));
    }

    /// The current track and the next few.
    fn near(&self) -> Vec<String> {
        let current = self.queue.current().into_iter().cloned();
        let near = current.chain(self.queue.ahead(AHEAD));
        near.map(|track| track.urn).collect()
    }

    pub fn is_near(&self, urn: &str) -> bool {
        self.near().iter().any(|near| near == urn)
    }

    /// The first of the next tracks that isn't here yet, unless one is on its way: they come one
    /// after the other, so the very next one is there first.
    pub fn wanted(&self) -> Option<Track> {
        self.queue
            .ahead(AHEAD)
            .into_iter()
            .find(|track| !self.ready.contains_key(&track.urn))
            .filter(|track| !self.loading.contains_key(&track.urn))
    }

    /// Registers a download, unless the audio is here or on its way.
    pub fn claim(&mut self, track: &Track) -> Option<Progress> {
        if self.ready.contains_key(&track.urn) || self.loading.contains_key(&track.urn) {
            return None;
        }
        let progress = Progress::default();
        self.loading.insert(track.urn.clone(), progress.clone());
        Some(progress)
    }

    pub fn fetched(&mut self, urn: &str, audio: Option<Audio>) {
        self.loading.remove(urn);
        if let Some(audio) = audio {
            self.ready.insert(urn.to_owned(), audio);
        }
    }

    pub fn is_current(&self, urn: &str) -> bool {
        self.queue.current().is_some_and(|track| track.urn == urn)
    }

    /// Download progress of the current track while it is not playing yet.
    pub fn buffering(&self) -> Option<f32> {
        let track = self
            .queue
            .current()
            .filter(|_| self.phase == Phase::Loading)?;
        Some(self.loading.get(&track.urn).map_or(1.0, Progress::get))
    }

    pub fn position(&self) -> f64 {
        match self.phase {
            Phase::Playing | Phase::Paused => self.engine.position().min(self.duration.max(0.0)),
            _ => self.resume.as_ref().map_or(0.0, |(_, seconds)| *seconds),
        }
    }

    pub fn is_paused(&self) -> bool {
        self.phase == Phase::Paused || self.hold
    }

    pub fn toggle(&mut self) {
        match self.phase {
            Phase::Playing => {
                self.engine.pause();
                self.phase = Phase::Paused;
            }
            Phase::Paused => {
                self.engine.play();
                self.phase = Phase::Playing;
                self.hold = false;
            }
            Phase::Loading => self.hold = !self.hold,
            Phase::Idle => {}
        }
    }

    pub fn stop(&mut self) {
        self.generation += 1;
        self.engine.stop();
        self.resume = None;
        self.phase = Phase::Idle;
    }

    /// How to blend into the next track, when it is time to and its audio is ready.
    pub fn due(&self, crossfade: f64) -> Option<f64> {
        let next = self.queue.peek()?;
        if self.phase != Phase::Playing || !self.ready.contains_key(&next.urn) {
            return None;
        }
        // Short tracks would be mostly fade.
        let fade = if self.duration > crossfade * 4.0 {
            crossfade
        } else {
            0.0
        };
        let lead = if fade > 0.0 { fade } else { JOIN };
        let left = self.duration - self.engine.position();
        (self.duration > 2.0 && left <= lead).then_some(if fade > 0.0 { fade } else { 0.06 })
    }

    pub fn signals(&mut self) -> Vec<Signal> {
        let mut signals = Vec::new();
        loop {
            match self.events.try_recv() {
                // While loading, an end can only belong to the track being replaced.
                Ok(Event::Ended { .. }) if self.phase == Phase::Playing => {
                    signals.push(Signal::Ended)
                }
                Ok(Event::Error { message }) => signals.push(Signal::Failed(message)),
                Ok(_) | Err(TryRecvError::Lagged(_)) => {}
                Err(_) => return signals,
            }
        }
    }

    /// The analyser only runs while something on screen uses it.
    pub fn watch_spectrum(&mut self, on: bool) {
        if on != self.spectrum.is_some() {
            self.spectrum = on.then(|| self.engine.subscribe_spectrum());
            self.bars = [0.0; BARS];
        }
    }

    pub fn animate(&mut self) {
        let Some(receiver) = self.spectrum.as_mut() else {
            return;
        };
        let mut latest = None;
        loop {
            match receiver.try_recv() {
                Ok(frame) => latest = Some(frame),
                Err(TryRecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
        if let Some(frame) = latest.filter(|_| self.phase == Phase::Playing) {
            for (bar, value) in self.bars.iter_mut().zip(frame.iter()) {
                let target = value.clamp(0.0, 1.0);
                *bar += (target - *bar) * if target > *bar { 0.6 } else { 0.25 };
            }
        } else {
            self.bars.iter_mut().for_each(|bar| *bar *= 0.965);
        }
    }

    pub fn bass(&self) -> f32 {
        self.bars[..8].iter().sum::<f32>() / 8.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn player(count: u32) -> Player {
        let mut player = Player::new(&Settings::default(), true);
        let tracks: Vec<Track> = (0..count)
            .map(|n| Track {
                urn: n.to_string(),
                ..Track::default()
            })
            .collect();
        player.queue.set(&tracks, 0);
        player
    }

    fn arrive(player: &mut Player, urn: &str, seconds: f32) {
        player.fetched(urn, Some(demo::tone(3, seconds)));
    }

    #[tokio::test]
    async fn a_track_flows_into_the_next_one_without_a_pause() {
        let mut player = player(2);
        assert!(player.start(None).is_none(), "nothing is fetched yet");
        arrive(&mut player, "0", 3.0);
        let duration = player.load(None).unwrap().run().await.unwrap();
        player.loaded(duration);
        assert_eq!(player.due(0.0), None, "the next track is not here yet");
        arrive(&mut player, "1", 3.0);

        let mut silent_gap = std::time::Duration::ZERO;
        let begun = std::time::Instant::now();
        let mut switched = false;
        while begun.elapsed().as_secs_f32() < 4.5 {
            if let Some(fade) = player.due(0.0).filter(|_| !switched) {
                player.queue.advance(false);
                let duration = player.start(Some(fade)).unwrap().run().await.unwrap();
                player.loaded(duration);
                switched = true;
            }
            if !player.engine.is_playing() {
                silent_gap += std::time::Duration::from_millis(5);
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert!(switched);
        assert!(silent_gap.as_millis() < 20, "{silent_gap:?} of silence");
        assert!(player.engine.position() > 0.5);
    }

    #[tokio::test]
    async fn pausing_while_loading_starts_paused() {
        let mut player = player(1);
        player.start(None);
        player.toggle();
        arrive(&mut player, "0", 2.0);
        let duration = player.load(None).unwrap().run().await.unwrap();
        player.loaded(duration);
        assert_eq!(player.phase, Phase::Paused);
        assert!(!player.engine.is_playing());
        player.toggle();
        assert_eq!(player.phase, Phase::Playing);
        assert!(player.engine.is_playing());
    }

    #[tokio::test]
    async fn a_song_goes_on_where_it_was_left() {
        let mut player = player(2);
        player.queue.restore(
            ["0", "1"]
                .map(|urn| Track {
                    urn: urn.into(),
                    duration: 6000,
                    ..Track::default()
                })
                .to_vec(),
            0,
            false,
            crate::queue::Repeat::Off,
        );
        player.resume_at(3.5);
        assert!(player.is_shown() && player.phase == Phase::Idle);
        assert_eq!((player.position(), player.duration), (3.5, 6.0));
        arrive(&mut player, "0", 6.0);
        let load = player.start(None).unwrap();
        assert_eq!(player.position(), 3.5, "it doesn't jump back while loading");
        let duration = load.run().await.unwrap();
        player.loaded(duration);
        assert_eq!(player.phase, Phase::Playing);
        assert!(player.engine.is_playing());
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        let position = player.position();
        assert!((3.4..4.6).contains(&position), "{position}");
        // Another song starts at its beginning.
        player.resume_at(5.0);
        player.queue.advance(true);
        player.start(None);
        assert_eq!(player.position(), 0.0);
    }

    #[test]
    fn a_download_is_claimed_once_and_old_audio_is_dropped() {
        let mut player = player(6);
        let first = player.queue.current().unwrap().clone();
        assert!(player.claim(&first).is_some());
        assert!(player.claim(&first).is_none());
        for urn in ["0", "1", "5"] {
            arrive(&mut player, urn, 0.1);
        }
        player.trim();
        assert_eq!(player.ready.len(), 2);
        assert!(!player.ready.contains_key("5"));
        // One after the other, the nearest first.
        let next = player.wanted().unwrap();
        assert_eq!(next.urn, "2");
        assert!(player.claim(&next).is_some());
        assert!(player.wanted().is_none());
    }
}
