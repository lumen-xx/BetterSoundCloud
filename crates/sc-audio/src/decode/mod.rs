mod cache;
mod envelope;
mod input;
mod mono16k;
mod mp4;
mod mpeg;
mod normalization;
mod player;
mod resample;
#[cfg(test)]
mod resample_tests;
mod seek;
#[cfg(test)]
mod seek_tests;
mod sinc;
mod stream;

use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use rodio::decoder::DecoderError;
use rodio::{Decoder, Source};

use crate::error::Error;
use mpeg::is_mpeg_audio;

pub use cache::AnalysisCache;
pub use envelope::envelope;
pub use input::Input;
pub use mono16k::{DecodeMonoError, MONO_16K_RATE, decode_mono_16k, decode_mono_16k_bytes};
pub use normalization::{beginning_gain, resolve_gain_checked};
pub use player::{BuiltPlayer, StartAt, create_player};
pub use resample::SourceTracker;
pub use seek::{InPlaceSeek, SeekControl, TransportState};
pub use stream::Stream;

pub type Bytes = Arc<[u8]>;

fn open_decoder(bytes: &Bytes) -> Result<Decoder<Cursor<Bytes>>, DecoderError> {
    let builder = Decoder::builder().with_data(Cursor::new(bytes.clone()));
    let builder = if is_mpeg_audio(bytes) {
        builder.with_seekable(true)
    } else {
        builder.with_byte_len(bytes.len() as u64)
    };
    builder
        .build()
        .or_else(|_| Decoder::new(Cursor::new(bytes.clone())))
}

pub fn open_source(bytes: &Bytes) -> Result<Box<dyn Source + Send>, Error> {
    let decoder = open_decoder(bytes).map_err(|error| Error::Decode(error.to_string()))?;
    Ok(Box::new(decoder))
}

/// What a player is built from.
#[derive(Clone)]
pub enum Material {
    Whole(Bytes),
    Growing(Stream),
}

impl Material {
    fn open(&self) -> Result<Box<dyn Source + Send>, Error> {
        match self {
            Self::Whole(bytes) => open_source(bytes),
            Self::Growing(stream) => stream.open(),
        }
    }

    fn duration(&self, source: &dyn Source) -> Option<f64> {
        source
            .total_duration()
            .or_else(|| match self {
                Self::Whole(bytes) => scanned_duration(bytes),
                Self::Growing(_) => None,
            })
            .map(|duration| duration.as_secs_f64())
    }
}

/// How long a whole file plays.
pub fn duration(bytes: &Bytes) -> Option<f64> {
    let source = open_source(bytes).ok()?;
    Material::Whole(bytes.clone()).duration(&*source)
}

pub fn scanned_duration(bytes: &[u8]) -> Option<Duration> {
    match is_mpeg_audio(bytes) {
        true => mpeg::duration(bytes),
        false => mp4::fragmented_duration(bytes),
    }
}
