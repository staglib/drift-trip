# Vendored asciiwm renderer

Self-contained C renderer borrowed from the asciiwm project
(https://github.com/Euroysx/asciiwm, GPL-3.0-or-later) and the KDE Plasma
wallpaper plugin `io.github.dmitthedazed.asciiwm`. Vendored on 2027-01-01 from
the local source tree at `~/ProtonDrive/Documents/opencode-projects/asciiwm/`
(upstream commit unknown; refresh by re-copying `plasma/renderer/` and bumping
this note).

Files:
- `renderer.c` — the renderer (stdin/stdout frame protocol).
- `scenes/` — scene definitions (scenes.h, ascii.h, paint.h, *.h).

Build: see `build.rs` at the crate root. Produces `asciiwm-renderer`, embedded
into the drift binary and extracted at runtime.

License: GPL-3.0-or-later. See `LICENSE`. Keep the copyright headers intact.

## Local modifications

- scenes/ascii.h: in CELLS_ONLY mode, copy the global `cells` buffer into
  `s->cells` after `cells_render` (the upstream relies on `blit()` to do this,
  which is compiled out under CELLS_ONLY). Without this, all non-EYE scenes
  rendered as blank/monochrome cells.
