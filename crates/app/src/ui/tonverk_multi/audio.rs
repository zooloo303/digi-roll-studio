//! Fixed 44.1 → 48 kHz polyphase interpolation for the mapping pilot.
//! 160 fractional phases, zero extension, symmetric Blackman-windowed
//! sinc at the source Nyquist. No gain adjustment or filter delay.
use super::super::tonverk_files::{read_wave, WaveInfo};
use std::{f64::consts::PI, io::Cursor, sync::OnceLock};

const RADIUS: usize = 64;
const TAPS: usize = 2 * RADIUS;
const PHASES: usize = 160;

fn kernels() -> &'static [[f64; TAPS]] {
    static TABLE: OnceLock<Vec<[f64; TAPS]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..PHASES)
            .map(|phase| {
                let mut coefficients = std::array::from_fn(|tap| {
                    let x = PI * (tap as f64 - (RADIUS - 1) as f64 - phase as f64 / PHASES as f64);
                    let a = x / RADIUS as f64;
                    let window = 0.42 + 0.5 * a.cos() + 0.08 * (2.0 * a).cos();
                    if x == 0.0 {
                        1.0
                    } else {
                        window * x.sin() / x
                    }
                });
                let sum: f64 = coefficients.iter().sum();
                coefficients.iter_mut().for_each(|c| *c /= sum);
                coefficients
            })
            .collect()
    })
}

pub(super) fn prepare(bytes: Vec<u8>, end: Option<u64>) -> Result<(WaveInfo, Vec<u8>), String> {
    let (info, offset) = read_wave(&mut Cursor::new(&bytes), bytes.len() as u64, true)?;
    // The pilot accepts only full-file endpoints, as found in Buzzard.
    if let Some(end) = end {
        if end != info.frames {
            return Err(format!(
                "SFZ end {end} differs from {} WAV frames",
                info.frames
            ));
        }
    }
    if info.sample_rate == 48_000 {
        return Ok((info, bytes));
    }
    let channels = usize::from(info.channels);
    let frames = info.frames as usize;
    let count = (frames * PHASES + 73) / 147;
    let size = (count * channels * 3) as u32;
    let mut wav = Vec::with_capacity(size as usize + 45);
    wav.extend(b"RIFF");
    wav.extend((36 + size + size % 2).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(info.channels.to_le_bytes());
    wav.extend(48_000u32.to_le_bytes());
    wav.extend((48_000 * channels as u32 * 3).to_le_bytes());
    wav.extend((info.channels * 3).to_le_bytes());
    wav.extend(24u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());

    let width = usize::from(info.bits / 8);
    let data = &bytes[offset as usize..][..frames * channels * width];
    let mut pcm = vec![[0.0; 2]; frames + TAPS];
    for (frame, src) in pcm[RADIUS - 1..]
        .iter_mut()
        .zip(data.chunks_exact(channels * width))
    {
        for (channel, sample) in frame.iter_mut().zip(src.chunks_exact(width)) {
            let mut le = [0; 4];
            le[4 - width..].copy_from_slice(sample);
            *channel = f64::from(i32::from_le_bytes(le) >> 8);
        }
    }
    let filters = kernels();
    for i in 0..count {
        let time = i * 147;
        let kernel = &filters[time % PHASES];
        let input = &pcm[time / PHASES..][..TAPS];
        let mut out = [0.0; 2];
        for (frame, c) in input.iter().zip(kernel) {
            out[0] += frame[0] * c;
            out[1] += frame[1] * c;
        }
        for value in &out[..channels] {
            let sample = value.round() as i32;
            if !(-8388608..=8388607).contains(&sample) {
                return Err(format!("Resampling would clip at frame {i}"));
            }
            wav.extend_from_slice(&sample.to_le_bytes()[..3]);
        }
    }
    if size % 2 != 0 {
        wav.push(0);
    }
    Ok((info, wav))
}
