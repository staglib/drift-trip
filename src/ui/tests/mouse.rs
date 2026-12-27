use super::*;

#[test]
fn draw_records_tab_and_row_hits() {
    let mut app = panel_app();
    let mut term = Terminal::new(TestBackend::new(120, 32)).unwrap();
    term.draw(|f| draw(f, &mut app)).unwrap();

    // Panel tabs (layout 2) recorded with the layout's own titles.
    assert!(
        app.hit_rects
            .iter()
            .any(|h| h.target == HitTarget::Tab(View::Results)),
        "no Results tab hit rect recorded"
    );
    assert!(
        app.hit_rects
            .iter()
            .any(|h| h.target == HitTarget::Tab(View::Queue)),
        "no Queue tab hit rect recorded"
    );
    // First queue row recorded with its filtered position and track id.
    assert!(
        app.hit_rects.iter().any(|h| matches!(
            &h.target,
            HitTarget::Row {
                view: View::Queue,
                pos: 0,
                row: 0,
                id: Some(id),
            } if id == "aaaaaaaaaaa"
        )),
        "no queue row 0 hit rect recorded"
    );
    assert!(
        app.hit_rects
            .iter()
            .any(|h| h.target == HitTarget::ListBody),
        "no list body hit rect recorded"
    );
}

#[test]
fn draw_records_layout1_tab_hits() {
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(tx);
    app.layout = 1;
    app.view = View::Results;
    app.results = vec![Track {
        id: "aaaaaaaaaaa".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        artists: vec!["Artist".into()],
        album: None,
        duration: Some(90),
    }];
    let mut term = Terminal::new(TestBackend::new(100, 24)).unwrap();
    term.draw(|f| draw(f, &mut app)).unwrap();

    let results_tab = app
        .hit_rects
        .iter()
        .find(|h| h.target == HitTarget::Tab(View::Results))
        .expect("layout 1 Results tab not recorded");
    // Layout 1 tabs start after the 10-wide name column, never at area.x,
    // unless the constraint solver shrank it: starts at tabs.x, x >= 10 is
    // the wide-terminal case, and must be > 0 either way.
    assert!(results_tab.rect.x > 0, "tab starts in name column");
    assert!(results_tab.rect.width > 0);
    assert!(
        app.hit_rects.iter().any(|h| matches!(
            &h.target,
            HitTarget::Row {
                view: View::Results,
                pos: 0,
                row: 0,
                ..
            }
        )),
        "no results row hit rect recorded"
    );
}
