use std::sync::Arc;
use std::sync::atomic::Ordering;

use tokio::task;

use super::Engine;
use super::clock::now_ms;
use super::core::{Growing, LivePlayer};
use crate::clock::OutputFormat;
use crate::crossfade::{self, Crossfade};
use crate::decode::{
    AnalysisCache, BuiltPlayer, Bytes, Input, Material, SourceTracker, StartAt, beginning_gain,
    create_player, resolve_gain_checked,
};
use crate::error::Error;
use crate::event::Event;
use crate::silence;
use crate::sound::Sound;

const ENDED_SUPPRESS_MS: u64 = 1200;
const STALL_SUPPRESS_MS: u64 = 4_000;

#[derive(Clone, Debug, Default)]
pub struct LoadOptions {
    pub start_paused: bool,
    pub cache_key: Option<String>,
    pub crossfade: Option<Crossfade>,
    /// The length to show until a download is complete.
    pub expected_duration: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loaded {
    pub duration: Option<f64>,
}

struct Built {
    id: u64,
    player: BuiltPlayer,
    duration: Option<f64>,
}

impl Engine {
    pub async fn load(&self, input: Input, options: LoadOptions) -> Result<Loaded, Error> {
        let core = &self.core;
        let generation = core.load_gen.fetch_add(1, Ordering::Relaxed) + 1;
        let material = match input {
            Input::Stream(stream) => {
                stream.playable().await;
                match stream.whole() {
                    Some(bytes) => Material::Whole(bytes),
                    None if stream.has_failed() => return Err(Error::Interrupted),
                    None => Material::Growing(stream),
                }
            }
            input => Material::Whole(input.read().await?),
        };
        self.ensure_current(generation)?;

        let crossfade = options.crossfade.filter(|_| core.is_audible());
        if crossfade.is_none() {
            self.stop_current_player();
        }

        let cache = self.analysis_cache(options.cache_key.clone());
        let (sound, volume) = match crossfade {
            Some(_) => (Sound::new(), 0.0),
            None => (
                core.sound.lock().unwrap().clone(),
                *core.volume.lock().unwrap(),
            ),
        };
        let built = self
            .build(generation, &material, volume, cache.as_ref(), sound.clone())
            .await;
        let mut built = match (built, material.clone()) {
            // Some files can only be read when they are complete.
            (Err(Error::Decode(error)), Material::Growing(stream)) => {
                tracing::debug!("not playable before it is complete: {error}");
                let bytes = stream.over().await.ok_or(Error::Interrupted)?;
                self.ensure_current(generation)?;
                return Box::pin(self.load(Input::Bytes(bytes), options)).await;
            }
            (built, _) => built?,
        };
        built.duration = built.duration.or(options.expected_duration);
        if let Err(error) = self.ensure_current(generation) {
            built.player.player.stop();
            return Err(error);
        }

        if crossfade.is_some() {
            let mut current = core.sound.lock().unwrap();
            sound.copy_from(&current);
            *current = sound;
        }
        let duration = built.duration;
        let previous = self.commit(
            material,
            generation,
            built,
            cache,
            volume,
            options.start_paused,
        );
        match (previous, crossfade) {
            (Some(previous), Some(crossfade)) => {
                previous.seek.cancel();
                crossfade::begin(core, previous.player, crossfade);
            }
            (Some(previous), None) => {
                previous.seek.cancel();
                previous.player.stop();
            }
            _ => {}
        }
        silence::scan(core);

        core.emit(Event::Loaded { duration });
        if !options.start_paused {
            core.emit(Event::Playing);
        }
        Ok(Loaded { duration })
    }

    fn ensure_current(&self, generation: u64) -> Result<(), Error> {
        match self.core.load_gen.load(Ordering::Relaxed) == generation {
            true => Ok(()),
            false => Err(Error::Superseded),
        }
    }

    fn analysis_cache(&self, key: Option<String>) -> Option<AnalysisCache> {
        Some(AnalysisCache::new(self.core.cache_dir.clone()?, key?))
    }

    async fn build(
        &self,
        generation: u64,
        material: &Material,
        volume: f32,
        cache: Option<&AnalysisCache>,
        sound: Sound,
    ) -> Result<Built, Error> {
        let core = &self.core;
        let weak = Arc::downgrade(core);
        let material = material.clone();
        let cache = cache.cloned();
        let mixer = core.mixer.lock().unwrap().clone();
        let format = OutputFormat::unpack(core.output_format.load(Ordering::Acquire));
        let speed_bits = core.speed_bits.clone();
        let analyser = core.analyser.clone();
        let normalize = core.normalization_enabled.load(Ordering::Relaxed);
        let id = core.player_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let tracker = SourceTracker {
            id,
            clock: core.audio_clock.clone(),
            start_secs: 0.0,
        };
        task::spawn_blocking(move || {
            let still_current = || {
                weak.upgrade()
                    .is_some_and(|core| core.load_gen.load(Ordering::Relaxed) == generation)
            };
            let gain = match &material {
                _ if !normalize => 1.0,
                Material::Whole(bytes) => {
                    resolve_gain_checked(bytes, cache.as_ref(), still_current)?
                }
                Material::Growing(stream) => beginning_gain(stream, cache.as_ref()),
            };
            if !still_current() {
                return Err(Error::Superseded);
            }
            let player = create_player(
                &material,
                &mixer,
                format,
                speed_bits,
                volume,
                gain,
                true,
                sound,
                analyser,
                StartAt::Zero,
                true,
                Some(tracker),
            )?;
            Ok(Built {
                id,
                duration: player.duration,
                player,
            })
        })
        .await
        .map_err(|error| Error::Task(error.to_string()))?
    }

    fn commit(
        &self,
        material: Material,
        generation: u64,
        built: Built,
        cache: Option<AnalysisCache>,
        volume: f32,
        start_paused: bool,
    ) -> Option<LivePlayer> {
        let core = &self.core;
        let mut slot = core.player.lock().unwrap();
        let next = built.player;
        next.player.set_volume(volume);
        let id = built.id;
        let gain = next.gain.get();
        core.audio_clock.reset(id, 0.0, start_paused);
        if !start_paused {
            next.player.play();
        }
        let previous = slot.replace(LivePlayer {
            player: next.player,
            seek: next.seek,
            id,
            gain: next.gain,
            growing: matches!(material, Material::Growing(_)),
        });
        let (bytes, growing) = match material {
            Material::Whole(bytes) => (Some(bytes), None),
            Material::Growing(stream) => (
                None,
                Some(Growing {
                    stream,
                    generation,
                    cache: cache.clone(),
                    waiting: None,
                    seek: None,
                }),
            ),
        };
        *core.source_bytes.lock().unwrap() = bytes;
        *core.normalization_gain.lock().unwrap() = gain;
        *core.duration.lock().unwrap() = built.duration;
        core.silence.lock().unwrap().start_track(cache);
        core.has_track.store(true, Ordering::Relaxed);
        core.ended_notified.store(false, Ordering::Relaxed);
        core.device_error.store(false, Ordering::Relaxed);
        drop(slot);
        *core.growing.lock().unwrap() = growing;
        previous
    }

    pub(super) fn suppress_ended(&self) {
        self.core
            .suppress_ended_until_ms
            .store(now_ms() + ENDED_SUPPRESS_MS, Ordering::Relaxed);
    }

    pub(super) fn suppress_stall(&self) {
        self.core
            .suppress_stall_until_ms
            .store(now_ms() + STALL_SUPPRESS_MS, Ordering::Relaxed);
    }

    pub(super) fn stop_current_player(&self) {
        self.suppress_ended();
        crossfade::finish(&self.core);
        *self.core.growing.lock().unwrap() = None;
        if let Some(old) = self.core.player.lock().unwrap().take() {
            old.seek.cancel();
            old.player.stop();
        }
    }

    pub(super) fn paused_player(
        &self,
        bytes: &Bytes,
        volume: f32,
        start_at: StartAt,
    ) -> Result<(u64, BuiltPlayer), Error> {
        let core = &self.core;
        let mixer = core.mixer.lock().unwrap().clone();
        let format = OutputFormat::unpack(core.output_format.load(Ordering::Acquire));
        let speed_bits = core.speed_bits.clone();
        let sound = core.sound.lock().unwrap().clone();
        let gain = match core.normalization_enabled.load(Ordering::Relaxed) {
            true => *core.normalization_gain.lock().unwrap(),
            false => 1.0,
        };
        let id = core.player_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let tracker = SourceTracker {
            id,
            clock: core.audio_clock.clone(),
            start_secs: 0.0,
        };
        let built = create_player(
            &Material::Whole(bytes.clone()),
            &mixer,
            format,
            speed_bits,
            volume,
            gain,
            true,
            sound,
            core.analyser.clone(),
            start_at,
            false,
            Some(tracker),
        )?;
        Ok((id, built))
    }

    pub(super) fn swap_player(
        &self,
        expected_id: u64,
        next_id: u64,
        next: BuiltPlayer,
        volume: f32,
        anchor: f64,
    ) -> bool {
        let mut slot = self.core.player.lock().unwrap();
        if !slot.as_ref().is_some_and(|old| old.id == expected_id) {
            drop(slot);
            next.player.stop();
            return false;
        }
        let old = slot.take().unwrap();
        let was_paused = old.is_paused();
        old.seek.cancel();
        old.player.stop();
        next.player.set_volume(volume);
        self.core.audio_clock.reset(next_id, anchor, was_paused);
        if !was_paused {
            next.player.play();
        }
        *slot = Some(LivePlayer {
            player: next.player,
            seek: next.seek,
            id: next_id,
            gain: next.gain,
            growing: false,
        });
        true
    }
}
