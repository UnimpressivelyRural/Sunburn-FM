// Written for VI OpenWorld Radio by an AI (Claude).

//! The bars under the song's title and artist. The audio thread only copies what it plays into a small ring, and only while the
//! panel is up; the spectrum is worked out on the script thread, once a frame.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// The game station whose sound the bars follow (0: ours, tapped where we feed it in).
static STATION: AtomicUsize = AtomicUsize::new(0);
pub fn set_station(station: usize) { STATION.store(station, Ordering::Relaxed); }
pub fn station() -> usize { STATION.load(Ordering::Relaxed) }

pub const BARS: usize = 30;
const N: usize = 1024;
const RATE: f32 = 48000.0;

static ON: AtomicBool = AtomicBool::new(false);
static RING: [AtomicU32; N] = [const { AtomicU32::new(0) }; N];
static AT: AtomicU32 = AtomicU32::new(0);

pub fn set_on(on: bool) {
    if on && !ON.load(Ordering::Relaxed) { for s in &RING { s.store(0, Ordering::Relaxed); } }
    ON.store(on, Ordering::Relaxed);
}
pub fn on() -> bool { ON.load(Ordering::Relaxed) }

/// One mono sample as it goes to the game (the audio thread; no locks).
pub fn tap(sample: f32) {
    let i = AT.fetch_add(1, Ordering::Relaxed) as usize;
    RING[i % N].store(sample.to_bits(), Ordering::Relaxed);
}

/// The bars' heights, 0 to 1. They jump up and fall back gently, and are scaled to the loudest of the last seconds, so
/// a quiet song moves them too.
pub struct Meter { pub heights: [f32; BARS], top: f32 }

const RANGE_DB: f32 = 30.0;
const FLOOR_TOP_DB: f32 = -30.0;

impl Meter {
    pub const fn new() -> Meter { Meter { heights: [0.0; BARS], top: FLOOR_TOP_DB } }

    /// `dt`: seconds since the last frame.
    pub fn frame(&mut self, dt: f32) {
        let at = AT.load(Ordering::Relaxed) as usize;
        let mut samples = [0.0f32; N];
        for (k, s) in samples.iter_mut().enumerate() { *s = f32::from_bits(RING[(at + k) % N].load(Ordering::Relaxed)); }
        self.take(&samples, dt);
    }

    fn take(&mut self, samples: &[f32; N], dt: f32) {
        let db = bands(samples);
        let loudest = db.iter().copied().fold(f32::MIN, f32::max);
        self.top = (self.top - 6.0 * dt).max(loudest).max(FLOOR_TOP_DB);
        for (h, v) in self.heights.iter_mut().zip(db) {
            let want = ((v - (self.top - RANGE_DB)) / RANGE_DB).clamp(0.0, 1.0);
            *h = if want > *h { *h + (want - *h) * (dt * 30.0).min(1.0) } else { (*h - dt * 2.5).max(want) };
        }
    }
}

/// The level (dB, full-scale sine = 0) of BARS bands spaced evenly in pitch from 50 Hz to 14 kHz, tilted up by 3 dB an
/// octave: music has most of its power low, and the right side would hardly move.
fn bands(samples: &[f32; N]) -> [f32; BARS] {
    let mut re = [0.0f32; N];
    let mut im = [0.0f32; N];
    for i in 0..N {
        let window = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos();
        re[i] = samples[i] * window;
    }
    fft(&mut re, &mut im);
    let hz = |b: usize| 50.0 * (14000.0f32 / 50.0).powf(b as f32 / BARS as f32);
    let mut out = [0.0; BARS];
    for (b, o) in out.iter_mut().enumerate() {
        let lo = ((hz(b) / RATE * N as f32) as usize).max(1);
        let hi = ((hz(b + 1) / RATE * N as f32).ceil() as usize).clamp(lo + 1, N / 2);
        let peak = (lo..hi).map(|k| re[k] * re[k] + im[k] * im[k]).fold(0.0f32, f32::max);
        let tilt = 3.0 * (hz(b) / 1000.0).log2();
        *o = 10.0 * (peak / (N as f32 / 4.0).powi(2) + 1e-12).log10() + tilt;
    }
    out
}

fn fft(re: &mut [f32; N], im: &mut [f32; N]) {
    let mut j = 0;
    for i in 1..N {
        let mut bit = N >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j |= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2;
    while len <= N {
        let step = -std::f32::consts::TAU / len as f32;
        for k in 0..len / 2 {
            let (s, c) = (step * k as f32).sin_cos();
            for start in (0..N).step_by(len) {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr; im[b] = im[a] - ti;
                re[a] += tr; im[a] += ti;
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, amp: f32) -> [f32; N] {
        let mut s = [0.0; N];
        for (i, v) in s.iter_mut().enumerate() { *v = amp * (std::f32::consts::TAU * hz * i as f32 / RATE).sin(); }
        s
    }

    #[test]
    fn a_tone_lifts_its_own_bar_and_silence_drops_them() {
        let loudest = |m: &Meter| (0..BARS).max_by(|&a, &b| m.heights[a].total_cmp(&m.heights[b])).unwrap();
        let mut m = Meter::new();
        m.take(&tone(100.0, 0.3), 0.1);
        let low = loudest(&m);
        let mut m = Meter::new();
        m.take(&tone(5000.0, 0.3), 0.1);
        assert!(low < 6 && loudest(&m) > 16, "{low} {}", loudest(&m));
        m.take(&[0.0; N], 1.0);
        assert!(m.heights.iter().all(|&h| h == 0.0));
    }

    #[test]
    fn full_scale_reads_about_zero_db() {
        let top = bands(&tone(1000.0, 1.0)).into_iter().fold(f32::MIN, f32::max);
        assert!(top.abs() < 2.0, "{top}");
    }
}
