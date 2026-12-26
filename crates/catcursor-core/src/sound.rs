//! Original short WAV cues, synthesized at startup.

use crate::brain::SoundCue;

const RATE: u32 = 22050;

pub fn wav_for(cue: SoundCue) -> Vec<u8> {
    match cue {
        SoundCue::Meow => meow(520.0, 0.28, 0.55),
        SoundCue::MeowSoft => meow(610.0, 0.22, 0.38),
        SoundCue::Purr => purr(0.7),
        SoundCue::Hiss => hiss(0.32),
        SoundCue::Chirp => chirp(),
        SoundCue::Thump => thump(),
        SoundCue::Wake => meow(480.0, 0.18, 0.28),
    }
}

fn meow(base: f32, dur: f32, vol: f32) -> Vec<u8> {
    let n = (RATE as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let env = envelope(t, dur, 0.03, 0.08);
        let freq = base + 180.0 * (t / dur) - 90.0 * (t / dur).powi(2);
        let vibr = 1.0 + 0.012 * (t * 28.0 * std::f32::consts::TAU).sin();
        let s = (t * freq * vibr * std::f32::consts::TAU).sin()
            + 0.35 * (t * freq * 2.0 * std::f32::consts::TAU).sin()
            + 0.12 * (t * freq * 3.01 * std::f32::consts::TAU).sin();
        samples.push(s * env * vol);
    }
    encode_wav(&samples)
}

fn purr(dur: f32) -> Vec<u8> {
    let n = (RATE as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    let mut rng = 0xC0FFEE_u32;
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = (rng >> 16) as f32 / 32768.0 - 1.0;
        let rumble = (t * 26.0 * std::f32::consts::TAU).sin();
        let env = envelope(t, dur, 0.05, 0.12) * (0.55 + 0.45 * rumble.abs());
        samples.push((0.22 * rumble + 0.08 * noise) * env);
    }
    encode_wav(&samples)
}

fn hiss(dur: f32) -> Vec<u8> {
    let n = (RATE as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    let mut rng = 0xBADC0DE_u32;
    let mut lp = 0.0;
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        rng = rng.wrapping_mul(1103515245).wrapping_add(12345);
        let noise = (rng >> 16) as f32 / 32768.0 - 1.0;
        lp = lp * 0.35 + noise * 0.65;
        let env = envelope(t, dur, 0.01, 0.08);
        samples.push(lp * env * 0.45);
    }
    encode_wav(&samples)
}

fn chirp() -> Vec<u8> {
    let dur = 0.16;
    let n = (RATE as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let env = envelope(t, dur, 0.01, 0.05);
        let freq = 880.0 - 260.0 * (t / dur);
        samples.push((t * freq * std::f32::consts::TAU).sin() * env * 0.32);
    }
    encode_wav(&samples)
}

fn thump() -> Vec<u8> {
    let dur = 0.12;
    let n = (RATE as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let env = (-t * 28.0).exp();
        samples.push((t * 90.0 * std::f32::consts::TAU).sin() * env * 0.4);
    }
    encode_wav(&samples)
}

fn envelope(t: f32, dur: f32, attack: f32, release: f32) -> f32 {
    let a = (t / attack).min(1.0);
    let r = ((dur - t) / release).clamp(0.0, 1.0);
    a * r
}

fn encode_wav(samples: &[f32]) -> Vec<u8> {
    let mut pcm = Vec::with_capacity(samples.len() * 2);
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        pcm.extend_from_slice(&v.to_le_bytes());
    }
    let data_len = pcm.len() as u32;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&pcm);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_is_riff() {
        let wav = wav_for(SoundCue::Meow);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert!(wav.len() > 100);
    }
}
