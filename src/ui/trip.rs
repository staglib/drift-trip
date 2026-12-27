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

pub(super) fn draw_trip(f: &mut Frame, app: &mut App, area: Rect) {
    if area.width < 4 || area.height < 2 {
        f.render_widget(Clear, area);
        return;
    }
    let params = app.trip_begin(Instant::now());
    let (w, rows) = (area.width as usize, area.height as usize);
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
    let first = format!(
        " {}/{} · ×{:.2} ",
        app.trip.effect.name(),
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
