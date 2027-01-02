use super::*;
use crate::ui::trip::sample_block;
use std::collections::HashSet;

#[test]
fn sample_block_keeps_bright_thin_details() {
    let cell = |ch: u8, rgb: [u8; 3]| -> u32 {
        u32::from(ch) << 24 | u32::from(rgb[0]) << 16 | u32::from(rgb[1]) << 8 | u32::from(rgb[2])
    };
    // 2x2 block: one bright '@' roof-edge cell over dim '=' rows.
    let cells = vec![
        cell(b'@', [250, 40, 100]),
        cell(b'=', [30, 30, 80]),
        cell(b'=', [30, 30, 80]),
        cell(b' ', [0, 0, 0]),
    ];
    let (ch, rgb) = sample_block(&cells, 2, 0, 2, 0, 2);
    assert_eq!(ch, '@');
    assert!(rgb[0] > 150, "bright red preserved: {rgb:?}");
    // All-space block stays blank.
    let blank = vec![cell(b' ', [0, 0, 0]); 4];
    assert_eq!(sample_block(&blank, 2, 0, 2, 0, 2), (' ', [0, 0, 0]));
}

#[test]
fn ascii_glyph_uses_strongest_channel() {
    assert_eq!(ascii_glyph([0, 0, 0]), " ");
    assert_eq!(ascii_glyph([255, 255, 255]), "@");
    // Saturated blue is dense even though its luminance is low.
    assert_eq!(ascii_glyph([0, 0, 255]), "@");
    assert_eq!(ascii_glyph([128, 0, 0]), "+");
}

#[test]
fn trip_view_fills_screen_with_ascii_glyphs() {
    let mut app = panel_app();
    app.on_key(KeyEvent::new(KeyCode::Char('V'), KeyModifiers::NONE));
    assert_eq!(app.mode, Mode::Trip);

    let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
    term.draw(|f| draw(f, &mut app)).unwrap();

    let buf = term.backend().buffer().clone();
    let mut colours = HashSet::new();
    let mut glyphs = 0;
    let mut dense = 0;
    let mut black_bg = 0;
    let mut half_blocks = 0;
    for cell in buf.content() {
        if ASCII_GLYPHS.contains(&cell.symbol()) {
            glyphs += 1;
            if cell.symbol() != " " {
                dense += 1;
            }
            if cell.bg == Color::Rgb(0, 0, 0) {
                black_bg += 1;
            }
        }
        if cell.symbol() == "▀" {
            half_blocks += 1;
        }
        colours.insert(format!("{:?}", cell.fg));
    }
    assert!(glyphs > 1000, "only {glyphs} ASCII glyph cells");
    assert!(dense > 1000, "only {dense} non-space glyph cells");
    assert!(black_bg > 1000, "only {black_bg} glyph cells on black");
    assert_eq!(half_blocks, 0, "half-blocks should be gone");
    assert!(
        colours.len() > 100,
        "only {} distinct colours",
        colours.len()
    );

    let rows = screen(&term);
    let hud = rows.last().unwrap();
    assert!(hud.contains("Cover Song"), "HUD names the track: {hud}");
    assert!(hud.contains("tunnel"), "HUD names the effect: {hud}");
    assert!(hud.contains("Esc exit"), "HUD shows the exit key: {hud}");

    // Effect keys redraw with the new effect named in the HUD.
    app.on_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
    term.draw(|f| draw(f, &mut app)).unwrap();
    let rows = screen(&term);
    assert!(
        rows.last().unwrap().contains("vortex"),
        "{}",
        rows.last().unwrap()
    );
}

#[test]
fn trip_view_survives_tiny_sizes() {
    let mut app = panel_app();
    app.on_key(KeyEvent::new(KeyCode::Char('V'), KeyModifiers::NONE));
    for (w, h) in [(1, 1), (3, 2), (4, 2), (10, 3), (20, 5)] {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| draw(f, &mut app)).unwrap();
    }
}
