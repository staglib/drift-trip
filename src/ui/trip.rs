/* Fullscreen trip visualizer drawn as ASCII: one glyph per terminal
cell. The two vertical subpixels are averaged; the average colour is
the foreground (hue from the palette) and its strongest channel picks
the glyph density, so saturated colours stay dense at every hue, all
on a black background matching the HUD. Cells
are written straight into the ratatui buffer (no per-frame Line/Span
allocations) to keep large terminals smooth at ~30fps. */

use std::time::Instant;

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::*;
use crate::app::pixel_rgb;

pub(super) const ASCII_GLYPHS: [&str; 10] = [" ", ".", ":", "-", "=", "+", "*", "#", "%", "@"];

/// Glyph density from the strongest channel, not luminance: saturated
/// blues would otherwise render sparse next to equally bright yellows.
pub(super) fn ascii_glyph(rgb: [u8; 3]) -> &'static str {
    let value = f64::from(rgb.iter().max().copied().unwrap_or(0)) / 255.0;
    let idx = (value * (ASCII_GLYPHS.len() - 1) as f64).round() as usize;
    ASCII_GLYPHS[idx.min(ASCII_GLYPHS.len() - 1)]
}

/// Density ranking of the renderer's glyph ramp; unknown graphics are treated
/// as mid-density so scene-specific symbols still count.
fn glyph_rank(ch: char) -> u8 {
    const RAMP: &str = " .:-=+?x7$#%&8@M";
    match RAMP.find(ch) {
        Some(i) => i as u8,
        None if ch.is_whitespace() => 0,
        None => 8,
    }
}

/// Collapse one block of the supersampled renderer grid into a terminal cell.
/// The glyph comes from the cell with the strongest visible ink (density x
/// brightness) so thin bright details survive; the colour is their weighted
/// average.
pub(super) fn sample_block(
    cells: &[u32],
    stride: usize,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
) -> (char, [u8; 3]) {
    let mut best_score = 0u64;
    let mut best_ch = ' ';
    let mut sum = [0f64; 3];
    let mut total = 0f64;
    for y in y0..y1 {
        for x in x0..x1 {
            let v = cells[y * stride + x];
            let byte = (v >> 24) as u8;
            let ch = if byte.is_ascii_graphic() || byte == b' ' {
                byte as char
            } else {
                ' '
            };
            let rank = u64::from(glyph_rank(ch));
            if rank == 0 {
                continue;
            }
            let rgb = [
                ((v >> 16) & 0xff) as u8,
                ((v >> 8) & 0xff) as u8,
                (v & 0xff) as u8,
            ];
            let peak = u64::from(rgb[0].max(rgb[1]).max(rgb[2])).max(1);
            let score = rank * peak * peak;
            if score > best_score {
                best_score = score;
                best_ch = ch;
            }
            let w = score as f64;
            for c in 0..3 {
                sum[c] += f64::from(rgb[c]) * w;
            }
            total += w;
        }
    }
    if total <= 0.0 {
        return (' ', [0, 0, 0]);
    }
    (
        best_ch,
        [
            (sum[0] / total).round() as u8,
            (sum[1] / total).round() as u8,
            (sum[2] / total).round() as u8,
        ],
    )
}

pub(super) fn draw_trip(f: &mut Frame, app: &mut App, area: Rect) {
    if area.width < 4 || area.height < 2 {
        f.render_widget(Clear, area);
        return;
    }
    let params = app.trip_begin(Instant::now());
    let (w, rows) = (area.width as usize, area.height as usize);

    // AsciiWm scene path: render the subprocess frame instead of pixel math.
    if app.trip.effect == crate::config::TripEffect::Scene {
        app.ensure_asciiwm(w, rows);
        // auto-cycle
        if let Some(a) = app.asciiwm.as_ref() {
            if a.auto_cycle > 0 && a.scene_started.elapsed().as_secs() >= a.auto_cycle {
                let _ = app.advance_asciiwm_scene();
            }
        }
        app.sync_asciiwm();
        let frame = app.asciiwm_frame();
        let buf = f.buffer_mut();
        if let Some(frame) = frame {
            let vcols = frame.cols.max(1);
            let vrows = frame.rows.max(1);
            for row in 0..rows {
                let y0 = (row * vrows / rows).min(vrows - 1);
                let y1 = (((row + 1) * vrows) / rows).max(y0 + 1).min(vrows);
                for col in 0..w {
                    let x0 = (col * vcols / w).min(vcols - 1);
                    let x1 = (((col + 1) * vcols) / w).max(x0 + 1).min(vcols);
                    let (ch, rgb) = sample_block(&frame.cells, vcols, x0, x1, y0, y1);
                    let cell = &mut buf[(area.x + col as u16, area.y + row as u16)];
                    cell.set_symbol(&ch.to_string());
                    cell.set_fg(Color::Rgb(rgb[0], rgb[1], rgb[2]));
                    cell.set_bg(Color::Rgb(0, 0, 0));
                }
            }
        } else {
            // Fallback: clear
            for row in 0..rows {
                for col in 0..w {
                    let cell = &mut buf[(area.x + col as u16, area.y + row as u16)];
                    cell.set_symbol(" ");
                    cell.set_bg(Color::Rgb(0, 0, 0));
                }
            }
        }
        draw_trip_hud(f, app, area);
        return;
    }

    let h = rows * 2;
    app.trip.prepare(w, h);

    let buf = f.buffer_mut();
    for row in 0..rows {
        for col in 0..w {
            let top = app
                .trip
                .blended((row * 2) * w + col, pixel_rgb(col, row * 2, w, h, &params));
            let bot = app.trip.blended(
                (row * 2 + 1) * w + col,
                pixel_rgb(col, row * 2 + 1, w, h, &params),
            );
            let mut avg = [0u8; 3];
            for c in 0..3 {
                avg[c] = ((u16::from(top[c]) + u16::from(bot[c]) + 1) / 2) as u8;
            }
            let cell = &mut buf[(area.x + col as u16, area.y + row as u16)];
            cell.set_symbol(ascii_glyph(avg));
            cell.set_fg(Color::Rgb(avg[0], avg[1], avg[2]));
            cell.set_bg(Color::Rgb(0, 0, 0));
        }
    }
    draw_trip_hud(f, app, area);
}

fn take_width(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if used + cw > max {
            break;
        }
        used += cw;
        out.push(ch);
    }
    out
}

fn draw_trip_hud(f: &mut Frame, app: &App, area: Rect) {
    let hud = Rect::new(area.x, area.y + area.height - 1, area.width, 1);
    let title = app
        .now_track()
        .map(|t| t.label())
        .unwrap_or_else(|| "Drift Trip".to_string());
    let effect_label = if app.trip.effect == crate::config::TripEffect::Scene {
        app.asciiwm
            .as_ref()
            .map(|a| a.scene.as_str())
            .unwrap_or("scene")
    } else {
        app.trip.effect.name()
    };
    let first = format!(
        " {}/{} · ×{:.2} ",
        effect_label,
        app.trip.palette.name(),
        app.trip.speed
    );
    let width = area.width as usize;
    let bg = Style::new().bg(Color::Rgb(0, 0, 0));
    let line = if width < 40 {
        Line::styled(first, bg.fg(Color::White).add_modifier(Modifier::BOLD))
    } else {
        let right = if width >= 110 {
            " t/1-7 effect · p palette · ,/. speed · space pause · Esc exit "
        } else {
            " t effect · p palette · Esc exit "
        };
        let avail = width.saturating_sub(first.width() + right.width());
        let mid = take_width(&format!(" {title} "), avail);
        let pad = " ".repeat(avail.saturating_sub(mid.width()));
        Line::from(vec![
            Span::styled(first, bg.fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::styled(mid, bg.fg(Color::White)),
            Span::styled(pad, bg),
            Span::styled(right.to_string(), bg.fg(Color::DarkGray)),
        ])
    };
    f.render_widget(Paragraph::new(line), hud);
}
