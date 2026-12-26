use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::{DecodeMonoError, decode_mono_16k_bytes};

fn wav_pcm16(sample_rate: u32, channels: u16, frames: usize, freq: f32) -> Vec<u8> {
    let data_bytes = (frames * channels as usize * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * u32::from(channels) * 2).to_le_bytes());
    buf.extend_from_slice(&(channels * 2).to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for frame in 0..frames {
        let t = frame as f32 / sample_rate as f32;
        let sample = (std::f32::consts::TAU * freq * t).sin() * 0.5;
        let s16 = (sample * i16::MAX as f32) as i16;
        for _ in 0..channels {
            buf.extend_from_slice(&s16.to_le_bytes());
        }
    }
    buf
}

#[test]
fn downsamples_stereo_44100_and_upsamples_8000_to_16000() {
    let wav_44k = wav_pcm16(44_100, 2, 44_100, 440.0);
    let pcm = decode_mono_16k_bytes(Arc::from(wav_44k), None, None).unwrap();
    assert!(
        (pcm.len() as isize - 16_000).abs() <= 16,
        "len={}",
        pcm.len()
    );

    let wav_8k = wav_pcm16(8_000, 1, 8_000, 440.0);
    let up = decode_mono_16k_bytes(Arc::from(wav_8k), None, None).unwrap();
    assert!((up.len() as isize - 16_000).abs() <= 16, "len={}", up.len());
    assert!(up.iter().any(|&v| v.abs() > 0.2));
}

#[test]
fn decodes_fragmented_m4a() {
    let m4a: &[u8] = include_bytes!("fixtures/fragmented.m4a");
    let pcm_m4a = decode_mono_16k_bytes(Arc::from(m4a), None, None).unwrap();
    assert!(pcm_m4a.len() > 40_000, "len={}", pcm_m4a.len());
}

#[test]
fn enforces_max_samples_and_cancel() {
    let wav = wav_pcm16(16_000, 1, 32_000, 440.0);
    let too_long = decode_mono_16k_bytes(Arc::from(wav.clone()), Some(8_000), None);
    assert!(matches!(too_long, Err(DecodeMonoError::TooLong)));

    let flag = AtomicBool::new(true);
    let cancelled = decode_mono_16k_bytes(Arc::from(wav), None, Some(&flag));
    assert!(matches!(cancelled, Err(DecodeMonoError::Cancelled)));
}
