//! Audio that is played while it is still being downloaded.
//!
//! The download appends to a [`Stream`]; one decoder reads from it. The audio thread never waits
//! for the network: when the decoder gets close to the end of what is here, it gives silence, and
//! the engine pauses well before that.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{Decoder, Source};

use super::Bytes;
use crate::error::Error;
use crate::types::{ChannelCount, SampleRate};

/// Enough to begin with: six to eight seconds of music.
const START: usize = 128 * 1024;
/// Playback pauses when less than this is left, and goes on once there is `PLENTY` again.
const LOW: usize = 64 * 1024;
const PLENTY: usize = 192 * 1024;
/// The decoder is not asked for more when less than this is left.
const DRY: usize = 16 * 1024;
const PIECE: usize = 1024 * 1024;
const POLL: Duration = Duration::from_millis(15);
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    data: Vec<u8>,
    whole: Option<Bytes>,
    failed: bool,
}

impl State {
    fn bytes(&self) -> &[u8] {
        self.whole.as_deref().unwrap_or(&self.data)
    }

    fn is_over(&self) -> bool {
        self.whole.is_some() || self.failed
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    grown: Condvar,
    progress: AtomicU32,
    read: AtomicUsize,
    cancelled: AtomicBool,
}

/// A download that can be listened to while it grows. Clones share it.
#[derive(Clone, Default)]
pub struct Stream(Arc<Shared>);

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Stream({} bytes)", self.len())
    }
}

impl Stream {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap()
    }

    /// Makes room for the rest, so the data doesn't have to move while it plays.
    pub fn expect(&self, total: usize) {
        let mut state = self.state();
        let more = total.saturating_sub(state.data.len());
        state.data.reserve_exact(more);
    }

    pub fn push(&self, bytes: &[u8]) {
        self.state().data.extend_from_slice(bytes);
        self.0.grown.notify_all();
    }

    pub fn len(&self) -> usize {
        self.state().bytes().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn begins_with(&self, bytes: &[u8]) -> bool {
        self.state().bytes().starts_with(bytes)
    }

    /// Throws away what is here, unless somebody has begun to listen.
    pub fn restart(&self) -> bool {
        let mut state = self.state();
        let unheard = self.0.read.load(Ordering::Acquire) == 0 && state.data.len() < START;
        if unheard {
            state.data.clear();
        }
        unheard || state.data.is_empty()
    }

    /// Everything has arrived.
    pub fn finish(&self) -> Bytes {
        // Copied in pieces: the audio thread may want to read meanwhile.
        let mut copy = Vec::with_capacity(self.len());
        loop {
            let mut state = self.state();
            if let Some(whole) = &state.whole {
                return whole.clone();
            }
            let left = &state.data[copy.len()..];
            if left.is_empty() {
                drop(state);
                break;
            }
            copy.extend_from_slice(&left[..left.len().min(PIECE)]);
            state.failed = false;
        }
        self.finish_with(copy.into())
    }

    /// Everything has arrived at once.
    pub fn finish_with(&self, bytes: Bytes) -> Bytes {
        self.set_progress(1.0);
        let old = {
            let mut state = self.state();
            state.whole = Some(bytes.clone());
            std::mem::take(&mut state.data)
        };
        drop(old);
        self.0.grown.notify_all();
        bytes
    }

    /// Nothing more will come.
    pub fn fail(&self) {
        self.state().failed = true;
        self.0.grown.notify_all();
    }

    pub fn has_failed(&self) -> bool {
        self.state().failed
    }

    /// The whole file, once it is here.
    pub fn whole(&self) -> Option<Bytes> {
        self.state().whole.clone()
    }

    pub fn set_progress(&self, progress: f32) {
        self.0.progress.store(progress.to_bits(), Ordering::Relaxed);
    }

    /// How much is here, from 0 to 1.
    pub fn progress(&self) -> f32 {
        f32::from_bits(self.0.progress.load(Ordering::Relaxed))
    }

    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Release);
    }

    /// Returns once nobody wants this download any more.
    pub async fn cancelled(&self) {
        while !self.0.cancelled.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Returns once there is enough to begin, or nothing more to come.
    pub(crate) async fn playable(&self) {
        while !{
            let state = self.state();
            state.is_over() || state.data.len() >= START
        } {
            tokio::time::sleep(POLL).await;
        }
    }

    /// Returns once the download is over, with the file if it is complete.
    pub(crate) async fn over(&self) -> Option<Bytes> {
        while !self.state().is_over() {
            tokio::time::sleep(POLL).await;
        }
        self.whole()
    }

    fn ahead(&self) -> Option<usize> {
        let state = self.state();
        (!state.is_over()).then(|| {
            let read = self.0.read.load(Ordering::Acquire);
            state.data.len().saturating_sub(read)
        })
    }

    pub(crate) fn is_low(&self) -> bool {
        self.ahead().is_some_and(|ahead| ahead < LOW)
    }

    pub(crate) fn has_plenty(&self) -> bool {
        self.ahead().is_none_or(|ahead| ahead >= PLENTY)
    }

    fn is_dry(&self) -> bool {
        self.ahead().is_some_and(|ahead| ahead < DRY)
    }

    /// What is here so far, as a file of its own.
    pub(crate) fn beginning(&self) -> Self {
        let part = Self::default();
        part.finish_with(self.state().bytes().into());
        part
    }

    pub(crate) fn open(&self) -> Result<Box<dyn Source + Send>, Error> {
        let reader = Reader {
            stream: self.clone(),
            at: 0,
        };
        // Not seekable: otherwise the decoder looks through the whole file first.
        let decoder = Decoder::builder()
            .with_data(reader)
            .with_seekable(false)
            .build()
            .map_err(|error| Error::Decode(error.to_string()))?;
        Ok(Box::new(Gated {
            decoder,
            stream: self.clone(),
            left: 0,
            dry: false,
        }))
    }
}

struct Reader {
    stream: Stream,
    at: usize,
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let shared = &self.stream.0;
        let mut state = shared.state.lock().unwrap();
        while state.bytes().len() <= self.at && !state.is_over() {
            let (next, timeout) = shared.grown.wait_timeout(state, PATIENCE).unwrap();
            if timeout.timed_out() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            state = next;
        }
        let rest = state.bytes().get(self.at..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        self.at += count;
        shared.read.store(self.at, Ordering::Release);
        Ok(count)
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => i64::try_from(at).ok(),
            SeekFrom::Current(by) => (self.at as i64).checked_add(by),
            SeekFrom::End(_) => None,
        };
        let at = at
            .and_then(|at| usize::try_from(at).ok())
            .ok_or(io::ErrorKind::Unsupported)?;
        self.at = at;
        Ok(at as u64)
    }
}

/// Gives silence instead of making the audio thread wait for the network.
struct Gated {
    decoder: Decoder<Reader>,
    stream: Stream,
    left: usize,
    dry: bool,
}

impl Iterator for Gated {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.left == 0 {
            self.left = 256 * self.decoder.channels().get() as usize;
            self.dry = self.stream.is_dry();
        }
        self.left -= 1;
        if self.dry {
            return Some(0.0);
        }
        self.decoder.next()
    }
}

impl Source for Gated {
    fn current_span_len(&self) -> Option<usize> {
        self.decoder.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.decoder.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.decoder.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }

    fn try_seek(&mut self, _: Duration) -> Result<(), SeekError> {
        Err(SeekError::NotSupported {
            underlying_source: "a download that is still running",
        })
    }
}
