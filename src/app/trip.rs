/* The fullscreen trip visualizer: psychedelic effects driven by audio band
energies (bass / mids / highs) from cava when enabled, or from a built-in
animated level source otherwise. Pure pixel math lives here so it can be
unit-tested; `src/ui/trip.rs` only rasterises it into terminal cells. */

use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::{App, Mode, PlayState};
use crate::app::command::{Amount, DownloadTarget};
use crate::config::{Palette, TripEffect};

pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameParams {
    pub effect: TripEffect,
    pub palette: Palette,
    pub phase: f64,
    /// Smoothed [bass, mids, highs], each roughly 0..=1.
    pub bands: [f32; 3],
    /// Beat pulse, 1.0 right after a bass hit, decaying towards 0.
    pub pulse: f32,
}

/// Seconds of trip time between automatic palette rotations.
const PALETTE_CYCLE_SECS: f64 = 10.0;

#[derive(Debug, Clone)]
pub struct TripState {
    pub effect: TripEffect,
    pub palette: Palette,
    pub speed: f64,
    phase: f64,
    last: Option<Instant>,
    prev: Vec<Rgb>,
    prev_dims: (usize, usize),
    decay: f32,
    pulse: f32,
    prev_bass: f32,
    smooth: [f32; 3],
    palette_timer: f64,
}

impl Default for TripState {
    fn default() -> Self {
        TripState::new(TripEffect::Tunnel, Palette::Rainbow, 1.0)
    }
}

impl TripState {
    pub fn new(effect: TripEffect, palette: Palette, speed: f64) -> TripState {
        TripState {
            effect,
            palette,
            speed: speed.clamp(0.25, 4.0),
            phase: 0.0,
            last: None,
            prev: Vec::new(),
            prev_dims: (0, 0),
            decay: 0.85,
            pulse: 0.0,
            prev_bass: 0.0,
            smooth: [0.0; 3],
            palette_timer: 0.0,
        }
    }

    pub fn reset_clock(&mut self) {
        self.last = None;
    }

    /// Forget the previous frame (effect change / resize): no more trails.
    pub fn clear_frame(&mut self) {
        self.prev.clear();
        self.prev_dims = (0, 0);
    }

    pub fn prepare(&mut self, w: usize, h: usize) {
        if self.prev_dims != (w, h) {
            self.prev = vec![[0, 0, 0]; w * h];
            self.prev_dims = (w, h);
        }
    }

    /// Blend a fresh pixel with the retained previous frame (motion trails).
    pub fn blended(&mut self, idx: usize, new: Rgb) -> Rgb {
        let out = blend_trail(new, self.prev[idx], self.decay);
        self.prev[idx] = out;
        out
    }

    fn begin(&mut self, now: Instant, playing: bool, live: Option<&[f32]>) -> FrameParams {
        let dt = self
            .last
            .map(|l| now.saturating_duration_since(l).as_secs_f64())
            .unwrap_or(0.016)
            .clamp(0.0, 0.1);
        self.last = Some(now);

        let target = match live {
            Some(levels) => bands_from_levels(levels),
            None => bands_from_levels(&synthetic_levels(self.phase, playing)),
        };

        self.pulse *= (-dt * 3.2).exp() as f32;
        if target[0] > self.prev_bass + 0.12 && target[0] > 0.35 {
            self.pulse = 1.0;
        }
        self.prev_bass = target[0];

        let k = (1.0 - (-dt * 9.0).exp()) as f32;
        for i in 0..3 {
            self.smooth[i] += (target[i] - self.smooth[i]) * k;
        }
        self.decay = (-dt * 6.0).exp() as f32;

        self.palette_timer += dt;
        if self.palette_timer >= PALETTE_CYCLE_SECS {
            self.palette_timer -= PALETTE_CYCLE_SECS;
            self.palette = self.palette.cycle(1);
            self.clear_frame();
        }

        let energy = band_energy(self.smooth);
        self.phase += dt * self.speed * (0.75 + 0.9 * f64::from(energy));

        FrameParams {
            effect: self.effect,
            palette: self.palette,
            phase: self.phase,
            bands: self.smooth,
            pulse: self.pulse,
        }
    }
}

fn band_energy(bands: [f32; 3]) -> f32 {
    (bands[0] * 0.55 + bands[1] * 0.30 + bands[2] * 0.15).clamp(0.0, 1.0)
}

/// Split a spectrum (low to high) into [bass, mids, highs], each 0..=1.
pub fn bands_from_levels(levels: &[f32]) -> [f32; 3] {
    if levels.is_empty() {
        return [0.0; 3];
    }
    let third = (levels.len() / 3).max(1);
    let avg = |from: usize, to: usize| -> f32 {
        let slice = &levels[from.min(levels.len())..to.min(levels.len())];
        if slice.is_empty() {
            return 0.0;
        }
        let sum: f32 = slice
            .iter()
            .map(|v| {
                if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
            .sum();
        sum / slice.len() as f32
    };
    [
        avg(0, third),
        avg(third, 2 * third),
        avg(2 * third, levels.len()),
    ]
}

/// Animated stand-in levels when cava is off: sweeping waves plus a beat
/// pulse weighted to the bass end. `t` is seconds-ish phase; calms down
/// when nothing is playing.
pub fn synthetic_levels(t: f64, playing: bool) -> Vec<f32> {
    let amp = if playing { 1.0 } else { 0.12 } as f32;
    let beat = (0.5 + 0.5 * (t * 12.6).sin()).powi(3);
    (0..32)
        .map(|i| {
            let x = i as f64 / 31.0;
            let sweep = 0.5 + 0.5 * (t * 1.7 - x * 9.0).sin();
            let wave = 0.5 + 0.5 * (t * 3.1 + x * 22.0).sin();
            let bass = beat * (1.0 - x) * if i < 6 { 1.0 } else { 0.3 };
            (0.16 + 0.36 * sweep * wave + 0.5 * bass).clamp(0.0, 1.0) as f32 * amp
        })
        .collect()
}

/// Retention blend: keep whichever is brighter, fading the old frame.
pub fn blend_trail(new: Rgb, prev: Rgb, decay: f32) -> Rgb {
    let d = decay.clamp(0.0, 1.0);
    let mut out = [0u8; 3];
    for c in 0..3 {
        let ghost = (f32::from(prev[c]) * d).round() as u8;
        out[c] = new[c].max(ghost);
    }
    out
}

pub fn hsl_rgb(h: f64, s: f64, l: f64) -> Rgb {
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = if h < 1.0 {
        (c, x, 0.0)
    } else if h < 2.0 {
        (x, c, 0.0)
    } else if h < 3.0 {
        (0.0, c, x)
    } else if h < 4.0 {
        (0.0, x, c)
    } else if h < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c / 2.0;
    [
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    ]
}

/// Smooth escape time for z^2+c iteration from `z`, or None when the
/// point never escapes (interior).
fn escape_smooth(zr0: f64, zi0: f64, cr: f64, ci: f64, max_iter: u32) -> Option<f64> {
    let (mut zr, mut zi): (f64, f64) = (zr0, zi0);
    let mut n = 0u32;
    while n < max_iter {
        let (zr2, zi2) = (zr * zr, zi * zi);
        if zr2 + zi2 > 16.0 {
            let mag = (zr2 + zi2).sqrt().max(1.0001);
            return Some(f64::from(n) + 1.0 - mag.ln().ln() / std::f64::consts::LN_2);
        }
        zi = 2.0 * zr * zi + ci;
        zr = zr2 - zi2 + cr;
        n += 1;
    }
    None
}

fn mandel_smooth(cr: f64, ci: f64, max_iter: u32) -> Option<f64> {
    escape_smooth(0.0, 0.0, cr, ci, max_iter)
}

/// One pixel of the trip frame. Coordinates are pixel indices in a
/// `w` by `h` pixel grid (h is twice the terminal row count; the UI
/// averages each vertical pair into one ASCII glyph).
pub fn pixel_rgb(px: usize, py: usize, w: usize, h: usize, p: &FrameParams) -> Rgb {
    let (w, h) = (w.max(1) as f64, h.max(1) as f64);
    let aspect = w / h;
    let x = ((px as f64 + 0.5) / w - 0.5) * 2.0 * aspect;
    let y = ((py as f64 + 0.5) / h - 0.5) * 2.0;
    let r = x.hypot(y);
    let a = y.atan2(x);
    let rmax = (aspect * aspect + 1.0).sqrt();
    let t = p.phase;
    let energy = f64::from(band_energy(p.bands));
    let highs = f64::from(p.bands[2]);
    let pulse = f64::from(p.pulse);

    let (v, hue): (f64, f64) = match p.effect {
        TripEffect::Tunnel => {
            let rr = r * (1.0 - 0.22 * pulse) + 0.04;
            let rings = (rr * 15.0 - t * 3.2 * (0.75 + 0.6 * energy)
                + (a * 3.0 + rr * 5.0 - t * 1.2).sin() * 1.4)
                .sin();
            let spokes = (a * 8.0 + (rr * 9.0 - t * 2.0).sin() * 2.0).sin();
            (
                0.5 + 0.5 * (rings * 0.62 + spokes * 0.38),
                // Periodic in `a`: a linear angle term seams at the atan2
                // wrap (left of centre); cos blends across it.
                t * 46.0 + rr * 180.0 - 63.0 * a.cos(),
            )
        }
        TripEffect::Vortex => {
            let swirl = a + 1.1 / (r + 0.18) + t * 0.6 * (0.75 + 0.5 * energy);
            let rings =
                (r * 19.0 - t * 3.6 * (0.75 + 0.6 * energy) + (swirl * 3.0).sin() * 1.8).sin();
            let arms = (swirl * 5.0 + (r * 11.0 - t * 1.8).sin() * 1.4).sin();
            (
                0.5 + 0.5 * (rings * 0.58 + arms * 0.42),
                // Periodic in `swirl` for the same atan2-wrap reason as Tunnel.
                t * 52.0 + r * 230.0 + 45.0 * swirl.sin(),
            )
        }
        TripEffect::Kaleido => {
            // Fold the angle into one of 12 mirrored sectors: a mandala.
            let sector = std::f64::consts::PI / 6.0;
            let mut aa = a.rem_euclid(sector);
            if aa > sector / 2.0 {
                aa = sector - aa;
            }
            let (kx, ky) = (aa.cos() * r, aa.sin() * r);
            let plasma = (kx * 13.0 + t * 2.1).sin()
                + (ky * 13.0 - t * 1.8).sin()
                + ((kx + ky) * 9.0 + t).sin()
                + (kx.hypot(ky) * 16.0 - t * 3.0).sin();
            let rings = (r * 17.0 - t * 3.0 * (0.75 + 0.6 * energy)).sin();
            (
                (0.5 + 0.16 * plasma + 0.20 * rings).clamp(0.0, 1.0),
                t * 48.0 + r * 240.0,
            )
        }
        TripEffect::Plasma => {
            // Classic plasma: interference of travelling sine waves.
            let v = (x * 3.1 + t * 1.7).sin()
                + (y * 3.7 - t * 1.3).sin()
                + ((x + y) * 2.3 + t * 0.9).sin()
                + (r * 4.0 - t * 2.2).sin();
            (
                (0.5 + 0.125 * v).clamp(0.0, 1.0),
                t * 44.0 + r * 160.0 + v * 40.0,
            )
        }
        TripEffect::Fractal => {
            // Dendrite Julia set: constant outside the Mandelbrot set, so
            // the filled set is wispy filaments with no solid interior.
            // The constant orbits slowly, morphing the dendrite. Smooth
            // escape time shades the filaments; non-escaping points sit
            // at v=0.
            let orbit = t * 0.13;
            let (cr, ci) = (-0.40 + 0.12 * orbit.cos(), 0.60 + 0.12 * orbit.sin());
            let scale = 0.8 * (1.0 - 0.18 * pulse) * (1.0 + 0.10 * energy);
            let v = match escape_smooth(x * scale, y * scale, cr, ci, 48) {
                None => 0.0,
                // Boundary glows, far field falls dark: sqrt(smooth/48)
                // rises towards the filaments.
                Some(smooth) => (smooth / 48.0).sqrt().clamp(0.0, 1.0),
            };
            (v, t * 42.0 + v * 300.0 + r * 60.0)
        }
        TripEffect::Mandelbrot => {
            // The whole set with a monotonic escape gradient: far field
            // dark, boundary glowing, interior distinct, so the
            // cardioid, bulbs and antenna read clearly. Gentle breathing.
            let reach = 1.18 * (1.0 + 0.05 * (t * 0.25).sin()) * (1.0 - 0.08 * pulse);
            let v = match mandel_smooth(-0.75 + x * reach, y * reach, 80) {
                None => 0.0,
                Some(s) => (s / 80.0).sqrt().clamp(0.0, 1.0),
            };
            (v, t * 36.0 + v * 300.0 + r * 40.0)
        }
        TripEffect::Julia => {
            // Classic spiral-galaxy Julia set, constant slowly orbiting
            // near the seahorse boundary; banded escape colouring draws
            // contour stripes along the spiral arms.
            let orbit = t * 0.11;
            let (cr, ci) = (-0.7269 + 0.035 * orbit.cos(), 0.1889 + 0.035 * orbit.sin());
            let scale = 0.85 * (1.0 - 0.15 * pulse) * (1.0 + 0.08 * energy);
            let v = match escape_smooth(x * scale, y * scale, cr, ci, 64) {
                None => 0.0,
                Some(s) => (s * 0.28).rem_euclid(1.0),
            };
            (v, t * 40.0 + v * 280.0 + r * 50.0)
        }
        TripEffect::Scene => (0.0, 0.0),
    };

    let mut bright = 0.22 + 0.78 * v;
    bright += pulse * (-r * 3.0).exp() * 0.45;
    bright += highs * 0.30 * v * v * v;
    let rn = (r / rmax).clamp(0.0, 1.0);
    let vig = 1.0 - 0.42 * rn * rn;
    bright *= vig;
    let lightness = (0.26 + 0.36 * bright * (0.62 + 0.55 * energy)).clamp(0.05, 0.72);
    let heat = (v * 0.70 + energy * 0.20 + highs * 0.25).clamp(0.0, 1.0);
    let mut rgb = match p.palette {
        Palette::Rainbow => hsl_rgb(hue + pulse * 36.0, 0.82, lightness),
        Palette::Fire => gradient(FIRE_STOPS, (heat * 0.85 + pulse * 0.15).clamp(0.0, 1.0)),
        Palette::Ocean => gradient(OCEAN_STOPS, (v * 0.85 + highs * 0.15).clamp(0.0, 1.0)),
        Palette::Neon => gradient(NEON_STOPS, (hue / 360.0 + v * 0.5).rem_euclid(1.0)),
    };
    if p.palette != Palette::Rainbow {
        // Gradient palettes get the same vignette + energy/highs shaping
        // Rainbow receives through `lightness`, applied as a post-scale.
        let scale = (vig * (0.72 + 0.38 * energy + 0.25 * highs)).clamp(0.15, 1.15);
        rgb = rgb.map(|c| (f64::from(c) * scale).clamp(0.0, 255.0).round() as u8);
    }
    rgb
}

const FIRE_STOPS: &[(f64, Rgb)] = &[
    (0.0, [10, 0, 0]),
    (0.35, [160, 20, 0]),
    (0.65, [255, 110, 0]),
    (0.85, [255, 200, 40]),
    (1.0, [255, 245, 200]),
];

const OCEAN_STOPS: &[(f64, Rgb)] = &[
    (0.0, [0, 8, 40]),
    (0.35, [0, 60, 140]),
    (0.65, [0, 170, 200]),
    (1.0, [170, 245, 255]),
];

const NEON_STOPS: &[(f64, Rgb)] = &[
    (0.0, [255, 0, 180]),
    (0.33, [140, 0, 255]),
    (0.66, [0, 229, 255]),
    (1.0, [120, 255, 0]),
];

/// Linear interpolation over gradient stops (sorted by position, 0..=1).
fn gradient(stops: &[(f64, Rgb)], u: f64) -> Rgb {
    let u = u.clamp(0.0, 1.0);
    let mut i = 0;
    while i + 1 < stops.len() && u > stops[i + 1].0 {
        i += 1;
    }
    if i + 1 >= stops.len() {
        return stops[stops.len() - 1].1;
    }
    let (p0, c0) = stops[i];
    let (p1, c1) = stops[i + 1];
    let f = if p1 > p0 { (u - p0) / (p1 - p0) } else { 0.0 };
    let mut out = [0u8; 3];
    for c in 0..3 {
        out[c] = (f64::from(c0[c]) + (f64::from(c1[c]) - f64::from(c0[c])) * f).round() as u8;
    }
    out
}

impl App {
    /// Redraw cadence: fast (≈30fps) while tripping, lazy otherwise.
    pub fn poll_timeout(&self) -> Duration {
        if self.mode.is_trip() {
            Duration::from_millis(33)
        } else {
            Duration::from_millis(100)
        }
    }

    pub(super) fn toggle_trip(&mut self) {
        if self.mode.is_trip() {
            self.close_trip();
        } else {
            self.open_trip();
        }
    }

    pub(super) fn open_trip(&mut self) {
        self.mode = Mode::Trip;
        self.trip.reset_clock();
        self.trip.clear_frame();
    }

    pub(super) fn close_trip(&mut self) {
        self.mode = Mode::Normal;
        self.trip.reset_clock();
        self.asciiwm = None;
    }

    pub(super) fn cycle_trip(&mut self, delta: isize) {
        self.trip.effect = self.trip.effect.cycle(delta);
        self.trip.clear_frame();
    }

    pub(super) fn set_trip_effect(&mut self, effect: TripEffect) {
        self.trip.effect = effect;
        self.trip.clear_frame();
    }

    pub(super) fn cycle_trip_palette(&mut self) {
        self.trip.palette = self.trip.palette.cycle(1);
        self.trip.palette_timer = 0.0;
        self.trip.clear_frame();
    }

    /// Advance the trip animation to `now` and return this frame's params.
    pub fn trip_begin(&mut self, now: Instant) -> FrameParams {
        let live = self.cava_levels();
        let playing = self.play_state == PlayState::Playing;
        let params = self.trip.begin(now, playing, live.as_deref());
        if self.trip.effect == TripEffect::Scene {
            let levels = live.unwrap_or_else(|| synthetic_levels(params.phase, playing));
            *self
                .asciiwm_levels
                .lock()
                .unwrap_or_else(|p| p.into_inner()) = levels;
        }
        params
    }

    pub(super) fn key_trip(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'V') => self.close_trip(),
            KeyCode::Tab | KeyCode::Char('t') => {
                if self.trip.effect == TripEffect::Scene {
                    let _ = self.advance_asciiwm_scene();
                } else {
                    self.cycle_trip(1);
                }
            }
            KeyCode::BackTab | KeyCode::Char('T') => self.cycle_trip(-1),
            KeyCode::Char('1') => self.set_trip_effect(TripEffect::Tunnel),
            KeyCode::Char('2') => self.set_trip_effect(TripEffect::Vortex),
            KeyCode::Char('3') => self.set_trip_effect(TripEffect::Kaleido),
            KeyCode::Char('4') => self.set_trip_effect(TripEffect::Plasma),
            KeyCode::Char('5') => self.set_trip_effect(TripEffect::Fractal),
            KeyCode::Char('6') => self.set_trip_effect(TripEffect::Mandelbrot),
            KeyCode::Char('7') => self.set_trip_effect(TripEffect::Julia),
            KeyCode::Char('8') => self.set_trip_effect(TripEffect::Scene),
            KeyCode::Char('p') => self.cycle_trip_palette(),
            KeyCode::Char(',') => {
                self.trip.speed = (self.trip.speed / 1.25).clamp(0.25, 4.0);
            }
            KeyCode::Char('.') => {
                self.trip.speed = (self.trip.speed * 1.25).clamp(0.25, 4.0);
            }
            KeyCode::Char(' ') => self.toggle_pause(),
            KeyCode::Char('n') | KeyCode::Char('>') => self.next(),
            KeyCode::Char('N') | KeyCode::Char('<') => self.prev(),
            KeyCode::Char('h') | KeyCode::Left => self.seek(Amount::Delta(-self.seek_step)),
            KeyCode::Char('l') | KeyCode::Right => self.seek(Amount::Delta(self.seek_step)),
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.set_volume(Amount::Delta(self.volume_step))
            }
            KeyCode::Char('-') | KeyCode::Char('_') => {
                self.set_volume(Amount::Delta(-self.volume_step))
            }
            KeyCode::Char('f') => {
                let track = self.now_track().cloned();
                self.set_like(track, None);
            }
            KeyCode::Char('s') => self.toggle_shuffle(),
            KeyCode::Char('r') => self.cycle_repeat(),
            KeyCode::Char('D') => self.download(DownloadTarget::Current),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(effect: TripEffect, phase: f64, bands: [f32; 3], pulse: f32) -> FrameParams {
        FrameParams {
            effect,
            palette: Palette::Rainbow,
            phase,
            bands,
            pulse,
        }
    }

    fn brightness(c: Rgb) -> u32 {
        c.iter().map(|&v| v as u32).sum()
    }

    #[test]
    fn bands_split_thirds() {
        let levels: Vec<f32> = (0..30).map(|i| i as f32 / 30.0).collect();
        let [bass, mids, highs] = bands_from_levels(&levels);
        assert!(bass < mids && mids < highs, "{bass} {mids} {highs}");
        assert_eq!(bands_from_levels(&[]), [0.0; 3]);
        assert_eq!(bands_from_levels(&[f32::NAN, 2.0]), [0.0, 1.0, 0.0]);
    }

    #[test]
    fn synthetic_levels_stay_in_range_and_calm_when_paused() {
        for t in [0.0, 1.3, 7.9, 123.4] {
            for v in synthetic_levels(t, true) {
                assert!((0.0..=1.0).contains(&v), "{v}");
            }
        }
        let loud = synthetic_levels(2.0, true).iter().sum::<f32>();
        let calm = synthetic_levels(2.0, false).iter().sum::<f32>();
        assert!(calm < loud * 0.3, "{calm} vs {loud}");
    }

    #[test]
    fn hsl_primaries() {
        assert_eq!(hsl_rgb(0.0, 1.0, 0.5), [255, 0, 0]);
        assert_eq!(hsl_rgb(120.0, 1.0, 0.5), [0, 255, 0]);
        assert_eq!(hsl_rgb(240.0, 1.0, 0.5), [0, 0, 255]);
        assert_eq!(hsl_rgb(480.0, 1.0, 0.5), [0, 255, 0]);
        assert_eq!(hsl_rgb(0.0, 0.0, 0.0), [0, 0, 0]);
        assert_eq!(hsl_rgb(0.0, 0.0, 1.0), [255, 255, 255]);
    }

    #[test]
    fn trail_keeps_brighter_ghost() {
        assert_eq!(
            blend_trail([10, 200, 30], [100, 100, 100], 0.5),
            [50, 200, 50]
        );
        assert_eq!(
            blend_trail([10, 20, 30], [100, 100, 100], 0.0),
            [10, 20, 30]
        );
    }

    #[test]
    fn pixels_move_with_phase_and_react_to_bass() {
        let quiet = params(TripEffect::Tunnel, 1.0, [0.0, 0.0, 0.0], 0.0);
        let loud = params(TripEffect::Tunnel, 1.0, [1.0, 0.8, 0.4], 0.0);
        let later = params(TripEffect::Tunnel, 2.5, [0.0, 0.0, 0.0], 0.0);
        let mut changed = 0;
        let mut brighter = 0;
        for py in 0..40 {
            for px in 0..80 {
                let a = pixel_rgb(px, py, 80, 40, &quiet);
                if pixel_rgb(px, py, 80, 40, &later) != a {
                    changed += 1;
                }
                if brightness(pixel_rgb(px, py, 80, 40, &loud)) > brightness(a) {
                    brighter += 1;
                }
            }
        }
        assert!(changed > 500, "only {changed} pixels moved with phase");
        assert!(
            brighter > 1500,
            "only {brighter} pixels brightened with bass"
        );
    }

    #[test]
    fn kaleido_is_mirror_symmetric() {
        let p = params(TripEffect::Kaleido, 3.7, [0.4, 0.3, 0.2], 0.0);
        for (px, py) in [(10, 5), (33, 17), (70, 60), (5, 39)] {
            let here = pixel_rgb(px, py, 80, 80, &p);
            let flipped_y = pixel_rgb(px, 79 - py, 80, 80, &p);
            assert_eq!(here, flipped_y, "({px},{py}) vs vertical mirror");
        }
    }

    #[test]
    fn palette_auto_cycles_after_interval() {
        let mut state = TripState::default();
        let start = state.palette;
        let t0 = Instant::now();
        let _ = state.begin(t0, true, None);
        for i in 1..=50u32 {
            let _ = state.begin(t0 + Duration::from_millis(u64::from(i) * 100), true, None);
        }
        assert_eq!(state.palette, start, "cycled too early");
        for i in 51..=110u32 {
            let _ = state.begin(t0 + Duration::from_millis(u64::from(i) * 100), true, None);
        }
        assert_eq!(state.palette, start.cycle(1));
    }

    #[test]
    fn begin_tolerates_a_backward_clock() {
        let mut state = TripState::default();
        let t0 = Instant::now();
        let _ = state.begin(t0, true, None);
        // A step backwards must not panic and must keep the phase sane.
        let p = state.begin(t0 - Duration::from_secs(5), true, None);
        assert!(p.phase.is_finite() && p.phase >= 0.0, "phase {}", p.phase);
        let p = state.begin(t0 + Duration::from_millis(33), true, None);
        assert!(p.phase.is_finite());
    }

    #[test]
    fn prepare_and_blended_survive_resizes() {
        let mut state = TripState::default();
        state.prepare(4, 8);
        for i in 0..32 {
            state.blended(i, [i as u8, 10, 20]);
        }
        state.prepare(2, 2);
        for i in 0..4 {
            state.blended(i, [1, 2, 3]);
        }
        state.clear_frame();
        state.prepare(3, 6);
        assert_eq!(state.blended(17, [9, 9, 9]), [9, 9, 9]);
    }

    #[test]
    fn palettes_produce_different_colours() {
        let mut sets: Vec<std::collections::HashSet<Rgb>> = Vec::new();
        for palette in Palette::ALL {
            let mut p = params(TripEffect::Tunnel, 2.0, [0.7, 0.5, 0.3], 0.4);
            p.palette = palette;
            sets.push(
                (0..20)
                    .flat_map(|py| (0..40).map(move |px| pixel_rgb(px, py, 40, 20, &p)))
                    .collect(),
            );
        }
        for i in 0..sets.len() {
            for j in i + 1..sets.len() {
                let overlap = sets[i].intersection(&sets[j]).count();
                assert!(
                    overlap < sets[i].len() / 2,
                    "{:?} and {:?} too similar ({overlap} shared)",
                    Palette::ALL[i],
                    Palette::ALL[j]
                );
            }
        }
        assert_eq!(gradient(FIRE_STOPS, 0.0), [10, 0, 0]);
        assert_eq!(gradient(FIRE_STOPS, 1.0), [255, 245, 200]);
        assert_eq!(gradient(OCEAN_STOPS, -1.0), [0, 8, 40]);
        assert_eq!(Palette::parse("fire"), Some(Palette::Fire));
        assert_eq!(Palette::parse("bogus"), None);
    }

    #[test]
    fn angle_effects_have_no_left_seam() {
        // Rows 39/40 straddle the centre; at small px both are left of
        // centre, where atan2 wraps at +/-pi. Colours must blend, not jump.
        for effect in [TripEffect::Tunnel, TripEffect::Vortex] {
            for palette in Palette::ALL {
                let mut p = params(effect, 2.3, [0.6, 0.5, 0.3], 0.4);
                p.palette = palette;
                for px in [1usize, 5, 20, 50] {
                    let above = pixel_rgb(px, 39, 160, 80, &p);
                    let below = pixel_rgb(px, 40, 160, 80, &p);
                    for c in 0..3 {
                        let d = (i16::from(above[c]) - i16::from(below[c])).abs();
                        assert!(
                            d <= 24,
                            "{effect:?}/{palette:?} px={px} ch={c} seam diff {d} ({above:?} vs {below:?})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_effect_produces_varied_pixels() {
        for effect in [
            TripEffect::Tunnel,
            TripEffect::Vortex,
            TripEffect::Kaleido,
            TripEffect::Plasma,
            TripEffect::Fractal,
            TripEffect::Mandelbrot,
            TripEffect::Julia,
        ] {
            let p = params(effect, 4.2, [0.6, 0.5, 0.3], 0.5);
            let colors: std::collections::HashSet<Rgb> = (0..30)
                .flat_map(|py| (0..60).map(move |px| pixel_rgb(px, py, 60, 30, &p)))
                .collect();
            assert!(
                colors.len() > 100,
                "{effect:?} produced only {} colours",
                colors.len()
            );
            assert!(colors.iter().all(|c| *c != [0, 0, 0]));
        }
    }
}
