use super::{Bytes, open_source};
use rodio::Source;

const BLOCK: usize = 512;

/// The loudness of a whole track in `count` equal steps, the loudest being 1.
///
/// Decodes as a stream, so even a mix of several hours needs little memory.
pub fn envelope(bytes: &Bytes, count: usize) -> Option<Vec<f32>> {
    let source = open_source(bytes).ok()?;
    let block = BLOCK * usize::from(u16::from(source.channels()));
    let mut blocks = Vec::new();
    let (mut sum, mut filled) = (0.0f32, 0);
    for sample in source {
        sum += sample * sample;
        filled += 1;
        if filled == block {
            blocks.push(sum / block as f32);
            (sum, filled) = (0.0, 0);
        }
    }
    if filled > 0 {
        blocks.push(sum / filled as f32);
    }
    if blocks.is_empty() || count == 0 {
        return None;
    }
    let mut steps: Vec<f32> = (0..count)
        .map(|step| {
            let from = step * blocks.len() / count;
            let to = ((step + 1) * blocks.len() / count).max(from + 1);
            let part = &blocks[from..to];
            (part.iter().sum::<f32>() / part.len() as f32).sqrt()
        })
        .collect();
    let loudest = steps.iter().copied().fold(0.0, f32::max);
    if loudest > 0.0 {
        steps.iter_mut().for_each(|step| *step /= loudest);
    }
    Some(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(samples: &[i16]) -> Bytes {
        let size = samples.len() as u32 * 2;
        let mut file = Vec::new();
        file.extend(b"RIFF");
        file.extend((36 + size).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(8000u32.to_le_bytes());
        file.extend(16000u32.to_le_bytes());
        file.extend(2u16.to_le_bytes());
        file.extend(16u16.to_le_bytes());
        file.extend(b"data");
        file.extend(size.to_le_bytes());
        file.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
        file.into()
    }

    #[test]
    fn loud_parts_land_where_they_are_in_the_song() {
        // Silence, then quiet, then loud, then silence, a quarter each.
        let samples: Vec<i16> = [0, 8000, 16000, 0]
            .into_iter()
            .flat_map(|level| (0..16_384).map(move |at| if at % 2 == 0 { level } else { -level }))
            .collect();
        let steps = envelope(&wav(&samples), 8).unwrap();
        for (step, wanted) in steps.iter().zip([0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 0.0, 0.0]) {
            assert!((step - wanted).abs() < 0.02, "{steps:?}");
        }
    }

    #[test]
    fn garbage_has_no_envelope() {
        assert!(envelope(&Bytes::from(&b"not audio"[..]), 8).is_none());
    }
}
