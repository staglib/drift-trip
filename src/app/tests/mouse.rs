use std::time::Duration;

use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use super::*;
use crate::app::{HitRect, HitTarget, LyricsState, SearchKind};
use crate::media::lyrics::{Line, Lyrics};

fn at(base: Instant, ms: u64) -> Instant {
    base + Duration::from_millis(ms)
}

fn send(app: &mut App, kind: MouseEventKind, col: u16, row: u16, now: Instant) {
    app.on_mouse_at(
        MouseEvent {
            kind,
            column: col,
            row,
            modifiers: KeyModifiers::NONE,
        },
        now,
    );
}

fn left(app: &mut App, col: u16, row: u16, now: Instant) {
    send(app, MouseEventKind::Down(MouseButton::Left), col, row, now);
}

/// An app with 20 results and hit rects laid out as a draw would leave them:
/// the list body everywhere, row i at y = 2 + i, a Queue tab at the top.
fn mouse_app() -> App {
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(tx);
    app.results = (0..20)
        .map(|i| track(&format!("{i:011}"), &format!("Song {i}")))
        .collect();
    app.view = View::Results;
    app.select_position(0);
    app.hit_rects.push(HitRect {
        rect: Rect::new(0, 0, 80, 24),
        target: HitTarget::ListBody,
    });
    app.hit_rects.push(HitRect {
        rect: Rect::new(0, 0, 30, 1),
        target: HitTarget::Tab(View::Queue),
    });
    for i in 0..20u16 {
        app.hit_rects.push(HitRect {
            rect: Rect::new(1, 2 + i, 60, 1),
            target: HitTarget::Row {
                view: View::Results,
                pos: i as usize,
                row: i as usize,
                id: Some(format!("{i:011}")),
            },
        });
    }
    app
}

#[test]
fn mouse_click_selects_double_click_plays() {
    let mut app = mouse_app();
    let t = Instant::now();

    left(&mut app, 5, 4, t); // row 2
    assert_eq!(app.selected(), 2);
    assert!(app.play_state == PlayState::Stopped);

    left(&mut app, 5, 4, at(t, 200)); // double-click: play, like Enter
    assert!(app.play_state == PlayState::Loading);
    assert_eq!(now_title(&app), Some("Song 2"));

    // A slow second click is just another single click.
    app.play_state = PlayState::Stopped;
    app.on_radio = false;
    app.current = None;
    left(&mut app, 5, 5, at(t, 300)); // row 3
    left(&mut app, 5, 5, at(t, 900)); // 600ms later: no activation
    assert_eq!(app.selected(), 3);
    assert!(app.play_state == PlayState::Stopped);

    // A click on a different row is not a double-click either.
    left(&mut app, 5, 6, at(t, 1000)); // row 4
    left(&mut app, 5, 7, at(t, 1100)); // row 5
    assert_eq!(app.selected(), 5);
    assert!(app.play_state == PlayState::Stopped);
}

#[test]
fn mouse_double_click_rejects_changed_row_identity() {
    let mut app = mouse_app();
    let t = Instant::now();
    left(&mut app, 5, 4, t); // row 2, id recorded at draw time
                             // Results refresh between clicks: a different song now sits at row 2.
    app.results[2] = track("zzzzzzzzzzz", "Replacement");
    left(&mut app, 5, 4, at(t, 100));
    assert!(app.play_state == PlayState::Stopped);
}

#[test]
fn mouse_wheel_moves_selection_three_and_clamps() {
    let mut app = mouse_app();
    let t = Instant::now();
    send(&mut app, MouseEventKind::ScrollDown, 5, 5, t);
    assert_eq!(app.selected(), 3);
    send(&mut app, MouseEventKind::ScrollDown, 5, 5, t);
    assert_eq!(app.selected(), 6);
    for _ in 0..4 {
        send(&mut app, MouseEventKind::ScrollUp, 5, 5, t);
    }
    assert_eq!(app.selected(), 0);
}

#[test]
fn mouse_tab_click_switches_view_but_not_while_filtering() {
    let mut app = mouse_app();
    let t = Instant::now();
    left(&mut app, 5, 0, t);
    assert_eq!(app.view, View::Queue);

    let mut app = mouse_app();
    app.mode = Mode::Filter;
    left(&mut app, 5, 0, t);
    assert_eq!(app.view, View::Results);
    assert_eq!(app.mode, Mode::Filter);
}

#[test]
fn mouse_right_click_opens_menu_for_clicked_row() {
    let mut app = mouse_app();
    let t = Instant::now();
    send(&mut app, MouseEventKind::Down(MouseButton::Right), 5, 6, t);
    assert_eq!(app.selected(), 4);
    assert_eq!(app.mode, Mode::Menu);
    assert_eq!(
        app.menu_track.as_ref().map(|track| track.title.as_str()),
        Some("Song 4")
    );
}

#[test]
fn mouse_filter_double_click_activates_and_exits() {
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(tx);
    app.queue = (0..4)
        .map(|i| track(&format!("{i:011}"), &format!("Queued {i}")))
        .collect();
    app.view = View::Queue;
    app.mode = Mode::Filter;
    app.select_position(0);
    for i in 0..4u16 {
        app.hit_rects.push(HitRect {
            rect: Rect::new(1, 2 + i, 60, 1),
            target: HitTarget::Row {
                view: View::Queue,
                pos: i as usize,
                row: i as usize,
                id: Some(format!("{i:011}")),
            },
        });
    }
    let t = Instant::now();
    left(&mut app, 5, 4, t); // row 2: selects, stays filtering
    assert_eq!(app.selected(), 2);
    assert_eq!(app.mode, Mode::Filter);
    left(&mut app, 5, 4, at(t, 150)); // double: plays it, exits filter
    assert_eq!(app.mode, Mode::Normal);
    assert_eq!(app.current, Some(2));
    assert!(app.play_state == PlayState::Loading);
}

#[test]
fn mouse_help_wheel_scrolls_and_outside_click_closes() {
    let mut app = mouse_app();
    app.mode = Mode::Help;
    app.hit_rects = vec![HitRect {
        rect: Rect::new(10, 5, 40, 10),
        target: HitTarget::HelpBody,
    }];
    let t = Instant::now();
    send(&mut app, MouseEventKind::ScrollDown, 1, 1, t);
    assert_eq!(app.help_scroll, 3);
    left(&mut app, 15, 7, t); // inside the popup: stays open
    assert_eq!(app.mode, Mode::Help);
    left(&mut app, 1, 1, t); // outside: closes like Esc
    assert_eq!(app.mode, Mode::Normal);
}

#[test]
fn mouse_lyrics_wheel_only_scrolls_unsynced() {
    let mut app = mouse_app();
    app.hit_rects = vec![HitRect {
        rect: Rect::new(50, 2, 30, 20),
        target: HitTarget::LyricsBody,
    }];
    let t = Instant::now();
    app.lyrics = LyricsState::Ready(Lyrics {
        lines: vec![Line {
            at: 0.0,
            text: "la".into(),
        }],
        synced: true,
    });
    send(&mut app, MouseEventKind::ScrollDown, 55, 5, t);
    assert_eq!(app.lyrics_scroll, 0); // synced: defined no-op

    app.lyrics = LyricsState::Ready(Lyrics {
        lines: vec![Line {
            at: 0.0,
            text: "la".into(),
        }],
        synced: false,
    });
    send(&mut app, MouseEventKind::ScrollDown, 55, 5, t);
    assert_eq!(app.lyrics_scroll, 3);
}

#[test]
fn mouse_disabled_ignores_everything_and_menu_is_modal() {
    let t = Instant::now();

    let mut app = mouse_app();
    app.ui.mouse = false;
    left(&mut app, 5, 6, t);
    send(&mut app, MouseEventKind::ScrollDown, 5, 5, t);
    assert_eq!(app.selected(), 0);

    let mut app = mouse_app();
    app.mode = Mode::Menu;
    left(&mut app, 5, 6, t);
    assert_eq!(app.selected(), 0); // no fall-through to the list
    assert_eq!(app.mode, Mode::Menu);
}

#[test]
fn mouse_click_clears_pending_keyboard_count() {
    let mut app = mouse_app();
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(app.count, Some(5));
    left(&mut app, 5, 4, Instant::now());
    assert_eq!(app.count, None);
    assert_eq!(app.selected(), 2); // just the clicked row, not 5 down
}

fn hit(app: &mut App, rect: Rect, target: HitTarget) {
    app.hit_rects.push(HitRect { rect, target });
}

#[test]
fn mouse_now_playing_glyphs_toggle_state() {
    let mut app = mouse_app();
    app.queue = vec![track("aaaaaaaaaaa", "Queued")];
    app.current = Some(0);
    app.play_state = PlayState::Playing;
    app.duration = 100.0;
    hit(&mut app, Rect::new(1, 22, 3, 1), HitTarget::PlayPause);
    hit(&mut app, Rect::new(5, 22, 1, 1), HitTarget::Shuffle);
    hit(&mut app, Rect::new(8, 22, 1, 1), HitTarget::Repeat);
    let t = Instant::now();
    left(&mut app, 2, 22, t);
    assert!(app.play_state == PlayState::Paused);
    left(&mut app, 5, 22, t);
    assert!(app.shuffle);
    left(&mut app, 8, 22, t);
    assert_ne!(app.repeat, RepeatMode::Off);
}

#[test]
fn mouse_seek_bar_click_drag_and_clamp() {
    let mut app = mouse_app();
    app.queue = vec![track("aaaaaaaaaaa", "Queued")];
    app.current = Some(0);
    app.play_state = PlayState::Playing;
    app.duration = 100.0;
    app.position = 0.0;
    hit(&mut app, Rect::new(10, 23, 20, 1), HitTarget::SeekBar);
    let t = Instant::now();
    left(&mut app, 20, 23, t); // halfway along the bar
    assert_eq!(app.position, 50.0);
    // Dragging past the end clamps to the full duration.
    send(
        &mut app,
        MouseEventKind::Drag(MouseButton::Left),
        500,
        23,
        t,
    );
    assert_eq!(app.position, 100.0);
    // Dragging before the start clamps to zero.
    send(&mut app, MouseEventKind::Drag(MouseButton::Left), 0, 23, t);
    assert_eq!(app.position, 0.0);
    send(&mut app, MouseEventKind::Up(MouseButton::Left), 0, 23, t);
    assert!(app.drag.is_none());
    // With the drag over, further drags do nothing.
    send(&mut app, MouseEventKind::Drag(MouseButton::Left), 20, 23, t);
    assert_eq!(app.position, 0.0);
}

#[test]
fn mouse_volume_bar_click_wheel_and_drag() {
    let mut app = mouse_app();
    app.volume = 40;
    hit(&mut app, Rect::new(10, 23, 10, 1), HitTarget::VolumeBar);
    let t = Instant::now();
    left(&mut app, 15, 23, t); // halfway: 50%
    assert_eq!(app.volume, 50);
    send(&mut app, MouseEventKind::ScrollDown, 15, 23, t); // wheel steps up
    assert_eq!(app.volume, 55);
    send(&mut app, MouseEventKind::ScrollUp, 15, 23, t);
    assert_eq!(app.volume, 50);
    send(&mut app, MouseEventKind::Drag(MouseButton::Left), 10, 23, t);
    assert_eq!(app.volume, 0);
    send(&mut app, MouseEventKind::Up(MouseButton::Left), 10, 23, t);
    assert!(app.drag.is_none());
}

#[test]
fn mouse_menu_click_selects_double_click_runs() {
    let mut app = mouse_app();
    press(&mut app, KeyCode::Char('G')); // open the song menu for row 0
    assert_eq!(app.mode, Mode::Menu);
    let idx = app
        .menu_items
        .iter()
        .position(|item| item.label == "Add to queue")
        .expect("queue item present");
    app.hit_rects.clear();
    hit(&mut app, Rect::new(5, 5, 30, 1), HitTarget::MenuRow(idx));
    let t = Instant::now();
    left(&mut app, 6, 5, t);
    assert_eq!(app.menu_sel, idx);
    assert_eq!(app.mode, Mode::Menu);
    assert!(app.queue.is_empty());
    left(&mut app, 6, 5, at(t, 150));
    assert_eq!(app.mode, Mode::Normal);
    assert_eq!(app.queue.len(), 1);
}

#[test]
fn mouse_menu_wheel_wraps_selection() {
    let mut app = mouse_app();
    press(&mut app, KeyCode::Char('G'));
    let len = app.menu_items.len();
    app.menu_sel = len - 1;
    send(&mut app, MouseEventKind::ScrollDown, 5, 5, Instant::now());
    assert_eq!(app.menu_sel, (len - 1 + 3) % len);
}

#[test]
fn mouse_right_click_off_row_opens_global_menu() {
    let mut app = mouse_app();
    let t = Instant::now();
    send(&mut app, MouseEventKind::Down(MouseButton::Right), 5, 23, t);
    assert_eq!(app.mode, Mode::Menu);
    assert_eq!(app.menu_title, "Drift");
    let idx = app
        .menu_items
        .iter()
        .position(|item| item.label == "Toggle shuffle")
        .expect("shuffle item present");
    app.hit_rects.clear();
    hit(&mut app, Rect::new(5, 5, 30, 1), HitTarget::MenuRow(idx));
    left(&mut app, 6, 5, t);
    left(&mut app, 6, 5, at(t, 120));
    assert_eq!(app.mode, Mode::Normal);
    assert!(app.shuffle);
}

#[test]
fn mouse_palette_click_completes_double_click_runs_and_chip_selects() {
    let mut app = mouse_app();
    press(&mut app, KeyCode::Char(':'));
    assert_eq!(app.mode, Mode::Command);
    let first = app.command_matches()[0].to_string();
    app.hit_rects.clear();
    hit(&mut app, Rect::new(2, 5, 40, 1), HitTarget::PaletteRow(0));
    let t = Instant::now();
    left(&mut app, 3, 5, t);
    assert_eq!(app.cmd_buf, first);
    assert_eq!(app.mode, Mode::Command);
    left(&mut app, 3, 5, at(t, 150));
    assert_eq!(app.mode, Mode::Normal);

    // Search-kind chip switches the search kind.
    let mut app = mouse_app();
    press(&mut app, KeyCode::Char('/'));
    assert_eq!(app.mode, Mode::Command);
    assert!(app.cmd_search);
    app.hit_rects.clear();
    hit(
        &mut app,
        Rect::new(20, 5, 10, 1),
        HitTarget::SearchKindChip(SearchKind::Albums),
    );
    left(&mut app, 21, 5, t);
    assert!(app.search_kind == SearchKind::Albums);
}

#[test]
fn mouse_confirm_delete_yes_span_and_cancel_elsewhere() {
    let t = Instant::now();
    let make = || {
        let (tx, _rx) = mpsc::channel();
        let mut app = App::new(tx);
        app.store.playlists.clear();
        app.store
            .playlists
            .insert("mix".into(), vec![track("aaaaaaaaaaa", "A")]);
        app.pending_delete = Some("mix".into());
        app.mode = Mode::ConfirmDelete;
        app
    };

    let mut app = make();
    hit(&mut app, Rect::new(10, 5, 3, 1), HitTarget::ConfirmYes);
    left(&mut app, 11, 5, t);
    assert_eq!(app.mode, Mode::Normal);
    assert!(!app.store.playlists.contains_key("mix"));

    let mut app = make();
    hit(&mut app, Rect::new(10, 5, 3, 1), HitTarget::ConfirmYes);
    left(&mut app, 1, 1, t); // anywhere else cancels, like another key
    assert_eq!(app.mode, Mode::Normal);
    assert!(app.store.playlists.contains_key("mix"));
}

#[test]
fn mouse_help_tab_and_picker_wheel_and_click() {
    let t = Instant::now();
    let mut app = mouse_app();
    app.mode = Mode::Help;
    app.hit_rects.clear();
    hit(&mut app, Rect::new(30, 2, 12, 1), HitTarget::HelpTab(3));
    left(&mut app, 31, 2, t);
    assert_eq!(app.help_page, 3);
    assert_eq!(app.mode, Mode::Help);

    let mut app = mouse_app();
    app.artist_opts = vec!["A".into(), "B".into(), "C".into(), "D".into()];
    app.mode = Mode::ArtistPick;
    app.artist_sel = 0;
    app.hit_rects.clear();
    hit(&mut app, Rect::new(5, 5, 20, 1), HitTarget::ArtistRow(2));
    send(&mut app, MouseEventKind::ScrollDown, 6, 5, t);
    assert_eq!(app.artist_sel, 3); // +3, clamped to the last option
    left(&mut app, 6, 5, t);
    assert_eq!(app.artist_sel, 2);
    assert_eq!(app.mode, Mode::ArtistPick); // single click only selects
}
