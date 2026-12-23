//! Pure-Rust synthesized sound effects for LUDOrust.
//!
//! No audio asset files or third-party crates are needed: each sound effect is
//! generated procedurally as 22.05 kHz signed 16-bit mono PCM and mixed on the
//! fly by [`AudioMixer`].

use std::f32::consts::TAU;

pub const SAMPLE_RATE: u32 = 22_050;

/// High-level sound events emitted by [`crate::app::App`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundEvent {
    /// Die tumbling and settling.
    DiceRoll,
    /// Single tile hop along the path; `step` gently raises the pitch.
    TokenHop(u8),
    /// Capturing (cutting) an opponent token.
    Capture,
    /// A token entering its final home triangle.
    TokenHome,
    /// Match victory fanfare.
    WinFanfare,
    /// Subtle tap tick for menu/toggle buttons.
    UiClick,
}

/// One active synthesized voice being mixed into output buffers.
struct Voice {
    samples: Vec<i16>,
    pos: usize,
}

/// Lightweight multi-voice PCM mixer for overlapping sound effects.
pub struct AudioMixer {
    voices: Vec<Voice>,
    cache: SoundCache,
}

struct SoundCache {
    dice_roll: Vec<i16>,
    hops: [Vec<i16>; 7],
    capture: Vec<i16>,
    token_home: Vec<i16>,
    win_fanfare: Vec<i16>,
    ui_click: Vec<i16>,
}

impl SoundCache {
    fn new() -> Self {
        Self {
            dice_roll: synth_dice_roll(),
            hops: [
                synth_token_hop(0),
                synth_token_hop(1),
                synth_token_hop(2),
                synth_token_hop(3),
                synth_token_hop(4),
                synth_token_hop(5),
                synth_token_hop(6),
            ],
            capture: synth_capture(),
            token_home: synth_token_home(),
            win_fanfare: synth_win_fanfare(),
            ui_click: synth_ui_click(),
        }
    }

    fn get(&self, event: SoundEvent) -> &[i16] {
        match event {
            SoundEvent::DiceRoll => &self.dice_roll,
            SoundEvent::TokenHop(step) => &self.hops[(step as usize).min(self.hops.len() - 1)],
            SoundEvent::Capture => &self.capture,
            SoundEvent::TokenHome => &self.token_home,
            SoundEvent::WinFanfare => &self.win_fanfare,
            SoundEvent::UiClick => &self.ui_click,
        }
    }
}

impl Default for AudioMixer {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioMixer {
    pub fn new() -> Self {
        Self {
            voices: Vec::with_capacity(8),
            cache: SoundCache::new(),
        }
    }

    pub fn trigger(&mut self, event: SoundEvent) {
        // Cap simultaneous voices to keep CPU tiny and avoid muddy clipping.
        if self.voices.len() >= 8 {
            self.voices.remove(0);
        }
        let samples = self.cache.get(event).to_vec();
        self.voices.push(Voice { samples, pos: 0 });
    }

    pub fn clear(&mut self) {
        self.voices.clear();
    }

    pub fn has_active(&self) -> bool {
        !self.voices.is_empty()
    }

    /// Mix active voices into `out`, filling with silence when idle.
    /// Returns `true` if any voice contributed samples to this buffer.
    pub fn fill_buffer(&mut self, out: &mut [i16]) -> bool {
        if self.voices.is_empty() {
            out.fill(0);
            return false;
        }
        for sample in out.iter_mut() {
            let mut acc: i32 = 0;
            for v in self.voices.iter_mut() {
                if v.pos < v.samples.len() {
                    acc += v.samples[v.pos] as i32;
                    v.pos += 1;
                }
            }
            // Gentle soft clip so overlapping chords never wrap or harsh-clip.
            let clamped = acc.clamp(-32_000, 32_000);
            *sample = clamped as i16;
        }
        self.voices.retain(|v| v.pos < v.samples.len());
        true
    }
}

// ---------------------------------------------------------------------------
// Deterministic noise helper & waveform builders
// ---------------------------------------------------------------------------

struct Lcg(u64);

impl Lcg {
    fn next_signed(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let bits = ((self.0 >> 40) as u32) as f32 / (1u32 << 24) as f32;
        bits * 2.0 - 1.0
    }
}

fn to_i16(x: f32) -> i16 {
    (x.clamp(-0.98, 0.98) * 32_000.0) as i16
}

fn sr() -> f32 {
    SAMPLE_RATE as f32
}

/// Crisp woody dice rattle followed by a soft landing tap.
fn synth_dice_roll() -> Vec<i16> {
    let dur = 0.48_f32;
    let n = (sr() * dur) as usize;
    let mut out = vec![0.0_f32; n];
    let mut rng = Lcg(0xD1CE_2026_1100);

    // Click timestamps (seconds) mimicking a tumbling die slowing on wood.
    let taps: &[(f32, f32, f32)] = &[
        (0.005, 580.0, 0.55),
        (0.048, 720.0, 0.50),
        (0.095, 510.0, 0.46),
        (0.145, 670.0, 0.44),
        (0.200, 490.0, 0.42),
        (0.265, 610.0, 0.38),
        (0.340, 430.0, 0.40),
        (0.415, 360.0, 0.52), // final settle tap
    ];

    for &(t0, freq, gain) in taps {
        let start = (t0 * sr()) as usize;
        let len = (0.042 * sr()) as usize;
        let mut lp = 0.0_f32;
        for i in 0..len {
            let idx = start + i;
            if idx >= n {
                break;
            }
            let t = i as f32 / sr();
            let env = (-t * 95.0).exp() * (t * 600.0).min(1.0);
            let tone = (TAU * freq * t).sin() + 0.35 * (TAU * freq * 1.9 * t).sin();
            let raw_noise = rng.next_signed();
            lp = lp * 0.62 + raw_noise * 0.38;
            out[idx] += (tone * 0.55 + lp * 0.55) * env * gain;
        }
    }

    out.into_iter().map(|s| to_i16(s * 0.65)).collect()
}

/// Warm wooden pop for a single token hop; rises subtly along a pentatonic curve.
fn synth_token_hop(step: u8) -> Vec<i16> {
    let freqs = [330.0_f32, 370.0, 415.0, 440.0, 494.0, 554.0, 622.0];
    let base_f = freqs[(step as usize).min(freqs.len() - 1)];
    let dur = 0.068_f32;
    let n = (sr() * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0_f32;

    for i in 0..n {
        let t = i as f32 / sr();
        // Slight upward pitch flick gives it a bouncy "bloop" feel.
        let pitch_env = 1.0 + 0.28 * (-t * 75.0).exp();
        let f = base_f * pitch_env;
        phase += TAU * f / sr();
        let env = (t / 0.004).min(1.0) * (-t * 48.0).exp();
        let s = (phase.sin() + 0.22 * (phase * 2.0).sin()) * env * 0.48;
        out.push(to_i16(s));
    }
    out
}

/// Punchy descending thwack + sparkle when cutting an opponent token.
fn synth_capture() -> Vec<i16> {
    let dur = 0.25_f32;
    let n = (sr() * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Lcg(0xCA97_02E5);
    let mut phase = 0.0_f32;
    let mut lp = 0.0_f32;

    for i in 0..n {
        let t = i as f32 / sr();
        // Crisp impact transient.
        let hit_env = (-t * 110.0).exp();
        lp = lp * 0.55 + rng.next_signed() * 0.45;
        let transient = lp * hit_env * 0.55;

        // Dropping punch tone.
        let f = 520.0 * (-t * 11.5).exp() + 125.0;
        phase += TAU * f / sr();
        let body_env = (t / 0.003).min(1.0) * (-t * 16.0).exp();
        let body = (phase.sin() + 0.35 * (phase * 2.0).sin()) * body_env * 0.55;

        // Short bright sting confirming the reward.
        let sting = if t > 0.045 {
            let ts = t - 0.045;
            let se = (ts / 0.004).min(1.0) * (-ts * 22.0).exp();
            (TAU * 784.0 * ts).sin() * se * 0.30
        } else {
            0.0
        };

        out.push(to_i16((transient + body + sting) * 0.72));
    }
    out
}

/// Bright 3-note ascending chime when a token enters the home triangle.
fn synth_token_home() -> Vec<i16> {
    let notes: &[(f32, f32, f32)] = &[
        (0.00, 523.25, 0.28), // C5
        (0.08, 659.25, 0.28), // E5
        (0.16, 783.99, 0.34), // G5
    ];
    let dur = 0.56_f32;
    let n = (sr() * dur) as usize;
    let mut out = vec![0.0_f32; n];

    for &(t0, freq, amp) in notes {
        let start = (t0 * sr()) as usize;
        let len = n.saturating_sub(start);
        for i in 0..len {
            let t = i as f32 / sr();
            let env = (t / 0.008).min(1.0) * (-t * 9.5).exp();
            let s = (TAU * freq * t).sin()
                + 0.32 * (TAU * freq * 2.0 * t).sin() * (-t * 6.0).exp()
                + 0.12 * (TAU * freq * 3.0 * t).sin() * (-t * 14.0).exp();
            out[start + i] += s * env * amp;
        }
    }
    out.into_iter().map(|s| to_i16(s * 0.62)).collect()
}

/// Celebratory 4-note major arpeggio fanfare with a warm final chord.
fn synth_win_fanfare() -> Vec<i16> {
    let notes: &[(f32, f32, f32, f32)] = &[
        (0.00, 523.25, 0.28, 7.5),  // C5
        (0.11, 659.25, 0.28, 7.5),  // E5
        (0.22, 783.99, 0.30, 7.0),  // G5
        (0.35, 1046.50, 0.34, 3.2), // C6 (held)
        (0.35, 659.25, 0.20, 3.6),  // E5 harmony
        (0.35, 783.99, 0.22, 3.4),  // G5 harmony
    ];
    let dur = 1.05_f32;
    let n = (sr() * dur) as usize;
    let mut out = vec![0.0_f32; n];

    for &(t0, freq, amp, decay) in notes {
        let start = (t0 * sr()) as usize;
        let len = n.saturating_sub(start);
        for i in 0..len {
            let t = i as f32 / sr();
            let env = (t / 0.010).min(1.0) * (-t * decay).exp();
            let s = (TAU * freq * t).sin()
                + 0.28 * (TAU * freq * 2.0 * t).sin() * (-t * 5.0).exp()
                + 0.09 * (TAU * freq * 3.0 * t).sin() * (-t * 9.0).exp();
            out[start + i] += s * env * amp;
        }
    }
    out.into_iter().map(|s| to_i16(s * 0.56)).collect()
}

/// Subtle crisp click for UI tabs and toggles.
fn synth_ui_click() -> Vec<i16> {
    let dur = 0.028_f32;
    let n = (sr() * dur) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr();
        let env = (t / 0.002).min(1.0) * (-t * 140.0).exp();
        let s = (TAU * 920.0 * t).sin() * env * 0.24;
        out.push(to_i16(s));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sounds_are_non_empty_and_bounded() {
        let mut mixer = AudioMixer::new();
        for ev in [
            SoundEvent::DiceRoll,
            SoundEvent::TokenHop(0),
            SoundEvent::TokenHop(6),
            SoundEvent::Capture,
            SoundEvent::TokenHome,
            SoundEvent::WinFanfare,
            SoundEvent::UiClick,
        ] {
            let buf = mixer.cache.get(ev);
            assert!(buf.len() > 200, "sound {ev:?} too short: {}", buf.len());
            let peak = buf.iter().map(|&s| s.unsigned_abs()).max().unwrap_or(0);
            assert!(peak > 1_000, "sound {ev:?} too quiet: peak={peak}");
            assert!(peak <= 32_000, "sound {ev:?} clipped: peak={peak}");
        }

        mixer.trigger(SoundEvent::TokenHop(1));
        mixer.trigger(SoundEvent::Capture);
        assert!(mixer.has_active());
        let mut out = vec![0i16; 512];
        assert!(mixer.fill_buffer(&mut out));
        assert!(out.iter().any(|&s| s != 0));
    }
}
