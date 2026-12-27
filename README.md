# drift-trip
<img width="3299" height="1321" alt="image" src="https://github.com/user-attachments/assets/ed54d6e5-f1ce-48e5-bb2c-e62c7151fc4d" />

A fork of [Drift](https://github.com/drift-hq/drift) — a Vim-style
terminal YouTube Music player (search, queue, play; no account) —
based on upstream v1.8.0 (commit
`cb202b542824944ae98b86b3c21bc14e9e3f13ee`, GPL-3.0-or-later, see
[LICENSE](LICENSE)) with two additions: a fullscreen, audio-reactive
"trip" visualizer drawn as dense coloured ASCII glyphs on a black
background, and mouse navigation (click/wheel support, on by default;
set `[ui] mouse = false` to turn it off and restore terminal text
selection).

This is an unofficial fork and is not affiliated with upstream Drift.
For the full upstream feature set, see the preserved
[upstream README](docs/upstream-README.md) and the upstream
documentation in [docs/configuration.md](docs/configuration.md).

## Why a fork?

Upstream Drift is a great base, but we forked instead of contributing
this work upstream because we disagree with the upstream maintainer's
LLM policy, which effectively rules out submitting features largely
developed with AI assistance. Rather than dilute the work or disguise
how it was made, we publish it here independently as a standalone
alternative for anyone who wants it. All credit for Drift itself
belongs upstream; this fork adds the trip visualizer and mouse
navigation.

## Trip visualizer

Press `V` or type `:trip` for seven effects, drawn as ASCII
characters whose density follows brightness and whose colour follows
the palette:

- `1` tunnel, `2` vortex, `3` kaleidoscope, `4` plasma,
  `5` fractal (morphing dendrite Julia), `6` Mandelbrot set,
  `7` Julia spiral set

`t`/`Tab` cycles effects, `p` cycles colour palettes (rainbow, fire,
ocean, neon — they also auto-cycle about every 10 seconds while
tripping, and `p` restarts that timer), `,`/`.` change speed, and
`Esc` exits. Playback controls keep working while tripping. Levels
come from [cava](https://github.com/karlstav/cava) when
`[visualizer] enabled = true` in config; otherwise a built-in
animated level source drives the effects (calming down while paused).

Starting values live under `[trip]` in `config.toml`:

```toml
[trip]
effect = "tunnel"   # tunnel|vortex|kaleido|plasma|fractal|mandelbrot|julia
palette = "rainbow" # rainbow|fire|ocean|neon
speed = 1.0         # 0.25 to 4
```

See [docs/display.md](docs/display.md) for details.

## Install

Requires `mpv` and `yt-dlp` on PATH (cava optional, above). Build
and install from this folder:

```sh
cargo install --path . --locked --force --root ~/.local
```

Then run `drift` in a terminal. (Avoid upstream's `install.sh` unless
you want its sudo package installs and rustup-via-curl setup.)

To go back to pristine upstream instead:
`cargo install --git https://github.com/drift-hq/drift --locked --force --root ~/.local`.

## Tests

```sh
cargo test --locked
```

Note: one upstream test (`playlist_drill_in`) is flaky under parallel
runs (shared env/temp dirs) and passes with `-- --test-threads=1`.

## Layout and data

- `src/` — the Rust application (upstream code plus the trip visualizer).
- `docs/` — upstream documentation plus local notes (`docs/decisions.md`
  records why the fork's changes were made the way they were).
- Config: `~/.config/drift/config.toml` (may hold Last.fm/ListenBrainz
  secrets — keep it private). State: `~/.local/state/drift/`.
  Audio cache: `~/.cache/drift/`.

## Development note

The trip visualizer was developed with AI assistance under the fork
maintainer's direction, and verified with the unit test suite,
scripted terminal smoke tests on the installed binary, and
independent review rounds. Local changes are listed under
`## [Unreleased]` in [CHANGELOG.md](CHANGELOG.md).
