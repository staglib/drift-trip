# Decisions

Append-only. Newest first. One entry per decision.

## 2026-12-27 — Project closed out (retired); installed fork remains for manual use
- Why: owner instructed closeout after the mouse manual terminal test passed (search, then right-click on a song row opens the centred G menu; "that works good"). Development is retired; `~/.local/bin/drift` (1.8.0, mouse default on) stays installed for manual use. Phase 3 and the optional `cava` install are dropped in BACKLOG. No code changed in the closeout; shipped code was already published to `staglib/drift-trip` at `e0500a4` (re-verified by `git ls-remote` at closeout), and this folder has no git repo — closeout docs are uncommitted vault records.
- Revisit if: the owner reopens Drift development. That needs a new approval; BACKLOG's dropped Phase 3 / cava items (with the design doc) are the starting points.
- Record: `docs/closeout-2026-12-27.md` (claims table, residual risk including the never-rerun PTY smoke, rollback).

## 2026-12-27 — Phase 2 mouse controls implemented (approved after Phase 1 test)
- Why: testing Phase 1 showed the gaps the owner cared about most were exactly the deferred Phase 2 items — bottom-bar glyphs inert, volume ignoring the wheel, no off-row right-click menu. Owner approved Phase 2 same day. Implemented: play/pause/shuffle/repeat glyphs, seek + volume click/drag and volume wheel across layouts 1/2/3 (all three bar renderings), menu/picker/palette clicking incl. search-kind chips and recents, Help tabs, confirm-delete/info closings, and the off-row right-click global commands menu (new `MenuAction` variants through the existing `run_menu`/centred renderer; keyboard `G` unchanged). 219 tests pass (21 mouse tests).
- Alternatives considered: cursor-anchored right-click popup — deferred polish, needs new placement/clamping and would be the one visual change; centred reuse ships now. Queue-sidebar rows and lyric-line click-to-seek remain deferred (wrap-aware math / missing per-row timestamps, design §9.3/§10.2).
- Revisit if: drag/wheel feel on the owner's terminal, or right-click delivery (terminal may claim the button — PTY harness cannot settle that, owner's Konsole re-test can).

## 2026-12-27 — Phase 1 mouse navigation implemented (not yet installed)
- Why: the owner found keyboard-only control the main barrier to using Drift, and chose improving Drift over switching apps. Phase 1 (wheel ±3, click select, double-click activate with Enter semantics, clickable tabs in layouts 1/2/3, right-click row = G menu, Help wheel + outside-click close) is implemented additively: draw records hit rects into `App` and mouse events call the same helpers as the keyboard (`select_position`, `move_sel`, `activate_at`, `set_view`, `open_menu`). `[ui] mouse = true` is the opt-out/rollback. Design + Qwen4 Max review (GO-WITH-NOTES after restoring a truncated first write): `docs/mouse-navigation-design-2026-12-27.md`.
- Alternatives considered: wheel-only (insufficient); no-hover/no-scrollbars kept; capture-coalescing with a `screen_key()` staleness guard instead of recognising fewer terminal modes; raw 1000+1006-only capture rejected because Phase 2 drag needs 1002 (single coalescing path serves both).
- Revisit if: wheel feel (3/notch), double-click-in-filter semantics, or the terminal wheel→arrow translation probe on the owner's Konsole shows a regression — all single constants/site checks named in the design doc §12–§13. Phase 2 (overlays, now-playing glyphs/seek/volume, off-row right-click global menu) only after Phase 1 is lived with and separately approved; reinstall of the Phase 1 binary is also a separate approval.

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
