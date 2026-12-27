use super::*;
use std::collections::HashSet;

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
