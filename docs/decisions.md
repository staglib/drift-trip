# Decisions

Append-only. Newest first. One entry per decision.

## 2026-12-26 — Angle-seam fix, Fractal/Mandelbrot/Julia sets, auto palette cycling
- Why: the owner spotted a line left of centre in Tunnel — the polar-angle hue term jumps at the atan2 wrap (+/-pi); periodic cosine/sine hue terms blend across it (regression test `angle_effects_have_no_left_seam`). The owner then asked for a fractal effect, clearer Mandelbrot sets, and colour-set cycling: a dendrite Julia (Fractal), the whole Mandelbrot set, and a spiral Julia set were added as effects 5-7, and palettes auto-rotate every ~10 seconds while tripping (`p` switches immediately and resets the timer).
- Alternatives considered: a cyclic Mandelbrot zoom (long flat mid-zoom regions) and a uniform filled Julia blob (reads as an oval) — rejected after ASCII-dump tuning; the dendrite, spiral and whole-set forms read clearly at terminal size.
- Revisit if: a set's contrast or the auto-cycle interval wants tuning; both are single constants/coefficients in `src/app/trip.rs`.

## 2026-12-26 — Trip renderer rebuilt as ASCII glyphs
- Why: the owner found the half-block rendering harsh and preferred ASCII. Same effects, palettes, controls and audio feed; one glyph per cell, density from the strongest colour channel, average colour as foreground.
- Alternatives considered: toning down the half-blocks, or removing trip mode — both rejected by the owner in favour of an ASCII rebuild.
- Revisit if: the glyph field reads too sparse or dark in a real terminal; the ramp or subpixel averaging can be tuned without touching the effect math.

## 2026-12-26 — Fork upstream Drift into this project; add fullscreen trip visualizer
- Why: Drift v1.8.0 (drift-hq/drift @ cb202b5) was security-audited and installed locally; the owner wants a substantial fullscreen trip visualizer (tunnel/vortex/kaleidoscope, audio-reactive, smooth) that upstream's small panel bars don't provide. Maintaining it as a local project keeps the source durable instead of in /tmp.
- Alternatives considered: (1) panel-only trippy bars reusing cava levels — rejected as too small once a fullscreen mode was requested; (2) pixel-graphics rendering via Kitty/iTerm2/Sixel protocols — rejected for now as much heavier machinery; half-block cells keep it terminal-native; (3) analysing mpv's own PCM with an FFT — rejected: cava's system-wide spectrum is already integrated and sufficient for band energy.
- Revisit if: cava's system-wide capture (reacts to all audio) becomes a problem, or a pixel-protocol effect is wanted later.
