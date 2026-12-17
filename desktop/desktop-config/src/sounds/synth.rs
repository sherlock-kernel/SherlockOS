//! SherlockOS's sound theme (lot PZ-12), made from nothing but arithmetic: no recording to
//! license or to store. `sound-theme <dir>` writes `<dir>/sherlockos/index.theme` and its
//! `stereo/*.wav` (48 kHz, 16 bits, two channels), which the `sherlockos-themes` package
//! installs in `/usr/share/sounds`.
//!
//! The sounds are short and soft, as the motion of the desktop: a chime of two notes a fifth
//! apart for a notification, a drop of water for the volume, two muffled clicks for the
//! shutter, a rustle of paper for the trash. Each fades in over 3 ms and out to silence, never
//! louder than half the full scale.

use std::f32::consts::TAU;
use std::io;
use std::path::Path;

/// Samples per second.
pub const RATE: u32 = 48_000;

/// The loudest a sound gets, out of 1.
pub const PEAK: f32 = 0.5;

/// The sounds of the theme: their file name and their samples, one channel, from -1 to 1.
pub fn sounds() -> Vec<(&'static str, Vec<f32>)> {
    vec![
        ("message-new-instant", chime()),
        ("audio-volume-change", drop()),
        ("screen-capture", shutter()),
        ("trash-empty", rustle()),
    ]
}

/// `index.theme` of the theme: freedesktop's for every other sound.
pub const INDEX: &str = "[Sound Theme]\nName=SherlockOS\nComment=The sounds of SherlockOS\nInherits=freedesktop\nDirectories=stereo\n\n[stereo]\nOutputProfile=stereo\n";

/// Writes the theme in `dir/sherlockos`.
pub fn write_theme(dir: &Path) -> io::Result<()> {
    let theme = dir.join(super::HOUSE_THEME);
    std::fs::create_dir_all(theme.join("stereo"))?;
    std::fs::write(theme.join("index.theme"), INDEX)?;
    for (name, samples) in sounds() {
        std::fs::write(
            theme.join("stereo").join(format!("{name}.wav")),
            wav(&samples),
        )?;
    }
    Ok(())
}

fn seconds(s: f32) -> usize {
    (s * RATE as f32) as usize
}

/// A bell-like note: the fundamental and two softer partials, struck, then fading.
fn note(frequency: f32, length: f32, decay: f32) -> Vec<f32> {
    (0..seconds(length))
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let tone = (TAU * frequency * t).sin()
                + 0.35 * (TAU * 2.0 * frequency * t).sin()
                + 0.12 * (TAU * 3.01 * frequency * t).sin();
            tone / 1.47 * (-t / decay).exp()
        })
        .collect()
}

/// Two notes a fifth apart, the second over the first: E6 then B6.
fn chime() -> Vec<f32> {
    let first = note(1318.5, 0.6, 0.14);
    let second = note(1975.5, 0.6, 0.18);
    let offset = seconds(0.11);
    let mut out = vec![0.0; offset + second.len()];
    for (i, s) in first.iter().enumerate() {
        out[i] += 0.8 * s;
    }
    for (i, s) in second.iter().enumerate() {
        out[offset + i] += 0.7 * s;
    }
    finish(out)
}

/// A drop: a sine that glides up quickly and fades.
fn drop() -> Vec<f32> {
    let length = seconds(0.09);
    let mut phase = 0.0_f32;
    let out = (0..length)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let frequency = 700.0 + 900.0 * (t / 0.09);
            phase += TAU * frequency / RATE as f32;
            phase.sin() * (-t / 0.03).exp()
        })
        .collect();
    finish(out)
}

/// A small generator of noise, the same at every build.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        // xorshift32
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Noise through a one-pole low-pass of `cut` (0 to 1: the share of the new sample kept).
fn muffled(noise: &mut Noise, length: usize, cut: f32, envelope: impl Fn(f32) -> f32) -> Vec<f32> {
    let mut low = 0.0;
    (0..length)
        .map(|i| {
            low += cut * (noise.next() - low);
            low * envelope(i as f32 / RATE as f32)
        })
        .collect()
}

/// Two clicks 70 ms apart, the shutter opening and closing.
fn shutter() -> Vec<f32> {
    let mut noise = Noise(0x5eed_1234);
    let click = |noise: &mut Noise| muffled(noise, seconds(0.035), 0.35, |t| (-t / 0.008).exp());
    let (open, close) = (click(&mut noise), click(&mut noise));
    let offset = seconds(0.07);
    let mut out = vec![0.0; offset + close.len()];
    for (i, s) in open.iter().enumerate() {
        out[i] += s;
    }
    for (i, s) in close.iter().enumerate() {
        out[offset + i] += 0.8 * s;
    }
    finish(out)
}

/// Paper crumpled: noise in grains of uneven loudness over a third of a second.
fn rustle() -> Vec<f32> {
    let mut noise = Noise(0x7a5e_0001);
    let length = seconds(0.38);
    let grain = seconds(0.012);
    let mut loudness = 0.0;
    let mut out = Vec::with_capacity(length);
    let mut low = 0.0;
    let mut high_prev = 0.0;
    for i in 0..length {
        if i % grain == 0 {
            loudness = 0.25 + 0.75 * noise.next().abs();
        }
        let t = i as f32 / RATE as f32;
        let swell = (t / 0.05).min(1.0) * (-(t - 0.05).max(0.0) / 0.12).exp();
        // A band of noise: the low-pass of a high-pass.
        let n = noise.next();
        let high = n - high_prev;
        high_prev = n;
        low += 0.45 * (high - low);
        out.push(low * loudness * swell);
    }
    finish(out)
}

/// The sound faded in over 3 ms and out over its last 10 ms, then brought to `PEAK`.
fn finish(mut samples: Vec<f32>) -> Vec<f32> {
    let (fade_in, fade_out) = (seconds(0.003), seconds(0.010));
    let len = samples.len();
    for (i, s) in samples.iter_mut().enumerate() {
        if i < fade_in {
            *s *= i as f32 / fade_in as f32;
        }
        if len - i <= fade_out {
            *s *= (len - i - 1) as f32 / fade_out as f32;
        }
    }
    let peak = samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
    let gain = if peak > 0.0 { PEAK / peak } else { 0.0 };
    samples.iter_mut().for_each(|s| *s *= gain);
    samples
}

/// A WAV file of `samples` on both channels, 16 bits.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let channels = 2_u16;
    let data_len = (samples.len() * 2 * usize::from(channels)) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * u32::from(channels) * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        for _ in 0..channels {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sound is short, soft, starts and ends in silence, and names what an event looks
    /// for (`Event::names`).
    #[test]
    fn the_sounds_are_short_soft_and_named_for_their_events() {
        for (name, samples) in sounds() {
            let length = samples.len() as f32 / RATE as f32;
            assert!((0.05..=0.8).contains(&length), "{name}: {length} s");
            let peak = samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
            assert!(
                (PEAK - 1e-4..=PEAK + 1e-4).contains(&peak),
                "{name}: {peak}"
            );
            assert_eq!(samples[0], 0.0, "{name}");
            assert!(samples.last().unwrap().abs() < 1e-6, "{name}");
            assert!(
                super::super::Event::ALL
                    .iter()
                    .any(|e| e.names().contains(&name)),
                "{name}"
            );
        }
        // Built the same each time.
        assert_eq!(sounds(), sounds());
    }

    #[test]
    fn the_wav_header_says_48_khz_stereo_16_bits() {
        let bytes = wav(&[0.0, 0.5, -0.5]);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 2);
        assert_eq!(
            u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
            48_000
        );
        assert_eq!(bytes.len(), 44 + 3 * 4);
        assert_eq!(i16::from_le_bytes([bytes[48], bytes[49]]), 16383);
    }

    #[test]
    fn the_theme_is_written_and_found() {
        let root = std::env::temp_dir().join(format!("sound-theme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_theme(&root).unwrap();
        let dirs = [root.clone()];
        for event in super::super::Event::ALL {
            let found = super::super::find(&dirs, super::super::HOUSE_THEME, event);
            assert!(
                found.is_some_and(|f| f.extension() == Some("wav".as_ref())),
                "{event:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
