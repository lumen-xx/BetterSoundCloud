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
pub use normalization::resolve_gain_checked;
pub use player::{BuiltPlayer, StartAt, create_player};
pub use resample::SourceTracker;
pub use seek::{InPlaceSeek, SeekControl, TransportState};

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

pub fn scanned_duration(bytes: &[u8]) -> Option<Duration> {
    match is_mpeg_audio(bytes) {
        true => mpeg::duration(bytes),
        false => mp4::fragmented_duration(bytes),
    }
}
