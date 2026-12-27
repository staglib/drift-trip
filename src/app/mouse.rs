/* Mouse input: wheel scrolling, click-to-select, double-click to activate,
clickable tabs, right-click for the song menu. Additive only — every
action calls the same helpers the keyboard handlers call. */

use std::time::{Duration, Instant};

use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::{
    menu_item, App, ClickIdentity, HitRect, HitTarget, LyricsState, MenuAction, Mode, SearchKind,
    NO_KEY,
};
use crate::app::command::Amount;
use crate::media::ytmusic::Kind;

const WHEEL_ROWS: isize = 3;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

impl App {
    pub fn on_mouse(&mut self, ev: MouseEvent) {
        self.on_mouse_at(ev, Instant::now());
    }

    pub(super) fn on_mouse_at(&mut self, ev: MouseEvent, now: Instant) {
        if !self.ui.mouse {
            return;
        }
        match ev.kind {
            MouseEventKind::Down(_)
            | MouseEventKind::ScrollDown
            | MouseEventKind::ScrollUp
            | MouseEventKind::Drag(_)
            | MouseEventKind::Up(_) => {}
            // Moved and horizontal scrolls have no action.
            _ => return,
        }
        if matches!(ev.kind, MouseEventKind::Up(_)) {
            self.drag = None;
            return;
        }
        if matches!(ev.kind, MouseEventKind::Drag(_)) {
            if let Some((target, rect)) = self.drag.clone() {
                self.apply_bar(&target, rect, ev.column);
            }
            return;
        }
        // A mouse gesture must not leave a half-typed count/sequence behind
        // for the next keyboard action to pick up.
        self.count = None;
        self.pending.clear();
        if matches!(
            ev.kind,
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
        ) {
            self.last_click = None;
        }
        let hit = self.hit_at(ev.column, ev.row);

        match self.mode {
            Mode::Help => self.mouse_help(ev),
            Mode::Lyrics | Mode::LyricsArtwork | Mode::LyricsStage | Mode::LyricsCard => {
                self.mouse_lyrics(ev)
            }
            Mode::Trip => {}
            Mode::Filter => self.mouse_filter(ev, hit, now),
            Mode::Normal => self.mouse_normal(ev, hit, now),
            Mode::Menu => self.mouse_menu(ev, hit, now),
            Mode::ArtistPick => self.mouse_picker(ev, hit, now, true),
            Mode::CollectionPick => self.mouse_picker(ev, hit, now, false),
            Mode::Command => self.mouse_command(ev, hit, now),
            Mode::ConfirmDelete => self.mouse_confirm(ev, hit),
            Mode::Info => {
                if matches!(
                    ev.kind,
                    MouseEventKind::Down(MouseButton::Left | MouseButton::Right)
                ) {
                    self.mode = Mode::Normal;
                    self.info_track = None;
                }
            }
        }
    }

    fn hit_at(&self, col: u16, row: u16) -> Option<HitTarget> {
        self.hit_rects
            .iter()
            .rev()
            .find(|h| {
                col >= h.rect.x && col < h.rect.right() && row >= h.rect.y && row < h.rect.bottom()
            })
            .map(|h| h.target.clone())
    }

    fn hit_rect_at(&self, col: u16, row: u16) -> Option<HitRect> {
        self.hit_rects
            .iter()
            .rev()
            .find(|h| {
                col >= h.rect.x && col < h.rect.right() && row >= h.rect.y && row < h.rect.bottom()
            })
            .cloned()
    }

    fn bar_ratio(rect: ratatui::layout::Rect, col: u16) -> f64 {
        if rect.width == 0 {
            return 0.0;
        }
        (col.saturating_sub(rect.x) as f64 / f64::from(rect.width)).clamp(0.0, 1.0)
    }

    fn seek_at(&mut self, rect: ratatui::layout::Rect, col: u16) {
        if !matches!(
            self.play_state,
            super::PlayState::Playing | super::PlayState::Paused
        ) || !self.duration.is_finite()
            || self.duration <= 0.0
        {
            return;
        }
        let pos = Self::bar_ratio(rect, col) * self.duration;
        self.seek(Amount::Abs(pos));
    }

    fn volume_at(&mut self, rect: ratatui::layout::Rect, col: u16) {
        let v = (Self::bar_ratio(rect, col) * 100.0).round();
        self.set_volume(Amount::Abs(v));
    }

    fn apply_bar(&mut self, target: &HitTarget, rect: ratatui::layout::Rect, col: u16) {
        match target {
            HitTarget::SeekBar => self.seek_at(rect, col),
            HitTarget::VolumeBar => self.volume_at(rect, col),
            _ => {}
        }
    }

    fn lyrics_unsynced(&self) -> bool {
        matches!(&self.lyrics, LyricsState::Ready(l) if !l.synced)
    }

    fn scroll_lyrics(&mut self, down: bool) {
        // Synced lyrics recenter on the active line every draw, so a manual
        // offset would snap back; wheel is a defined no-op there.
        if !self.lyrics_unsynced() {
            return;
        }
        self.lyrics_scroll = if down {
            self.lyrics_scroll.saturating_add(WHEEL_ROWS as usize)
        } else {
            self.lyrics_scroll.saturating_sub(WHEEL_ROWS as usize)
        };
    }

    fn mouse_help(&mut self, ev: MouseEvent) {
        match ev.kind {
            MouseEventKind::ScrollDown => {
                self.help_scroll = self.help_scroll.saturating_add(WHEEL_ROWS as usize)
            }
            MouseEventKind::ScrollUp => {
                self.help_scroll = self.help_scroll.saturating_sub(WHEEL_ROWS as usize)
            }
            MouseEventKind::Down(MouseButton::Left) => match self.hit_at(ev.column, ev.row) {
                Some(HitTarget::HelpTab(page)) => self.help_goto(page),
                Some(HitTarget::HelpBody) => {}
                // Clicking outside the popup closes help, like Esc.
                _ => self.mode = Mode::Normal,
            },
            _ => {}
        }
    }

    fn mouse_lyrics(&mut self, ev: MouseEvent) {
        match ev.kind {
            MouseEventKind::ScrollDown => self.scroll_lyrics(true),
            MouseEventKind::ScrollUp => self.scroll_lyrics(false),
            _ => {}
        }
    }

    /// Left-click on a row: select it; a second click on the same row within
    /// the double-click window activates it (Enter semantics). In Filter
    /// mode activation also exits the filter, like an explicit Enter+play.
    fn click_row(&mut self, target: HitTarget, now: Instant) {
        let HitTarget::Row { view, pos, row, id } = target.clone() else {
            return;
        };
        self.select_position(pos);
        let is_double = self.last_click.as_ref().is_some_and(|last| {
            last.target == target
                && now
                    .checked_duration_since(last.at)
                    .is_some_and(|d| d <= DOUBLE_CLICK)
        });
        if is_double && self.row_id_matches(view, row, id.as_deref()) {
            self.last_click = None;
            self.activate_at(view, row);
            if self.mode == Mode::Filter {
                self.mode = Mode::Normal;
            }
        } else {
            self.last_click = Some(ClickIdentity { target, at: now });
        }
    }

    fn row_id_matches(&self, view: super::View, row: usize, id: Option<&str>) -> bool {
        let Some(id) = id else {
            return true;
        };
        let current: Option<String> = match view {
            super::View::Results => self.results.get(row).map(|t| t.id.clone()),
            super::View::Queue => self.queue.get(row).map(|t| t.id.clone()),
            super::View::Playlists if self.in_playlist() => {
                self.open_tracks().get(row).map(|t| t.id.clone())
            }
            super::View::Playlists => self.playlist_name(row),
            super::View::RecentlyPlayed => {
                self.history_tracks(false).get(row).map(|t| t.id.clone())
            }
            super::View::MostPlayed => self.history_tracks(true).get(row).map(|t| t.id.clone()),
        };
        current.as_deref() == Some(id)
    }

    /// Right-click on a row: select it and open the `G` song/playlist menu.
    fn right_click_row(&mut self, target: HitTarget) {
        let HitTarget::Row { pos, .. } = target else {
            return;
        };
        self.last_click = None;
        self.select_position(pos);
        self.open_menu();
    }

    fn mouse_filter(&mut self, ev: MouseEvent, hit: Option<HitTarget>, now: Instant) {
        match ev.kind {
            MouseEventKind::ScrollDown
                if matches!(hit, Some(HitTarget::ListBody | HitTarget::Row { .. })) =>
            {
                self.move_sel(WHEEL_ROWS)
            }
            MouseEventKind::ScrollUp
                if matches!(hit, Some(HitTarget::ListBody | HitTarget::Row { .. })) =>
            {
                self.move_sel(-WHEEL_ROWS)
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(target @ HitTarget::Row { .. }) = hit {
                    self.click_row(target, now);
                }
            }
            MouseEventKind::Down(MouseButton::Right) => {
                if let Some(target @ HitTarget::Row { .. }) = hit {
                    self.right_click_row(target);
                }
            }
            _ => {}
        }
    }

    fn mouse_normal(&mut self, ev: MouseEvent, hit: Option<HitTarget>, now: Instant) {
        match ev.kind {
            MouseEventKind::ScrollDown => match hit {
                Some(HitTarget::ListBody | HitTarget::Row { .. }) => self.move_sel(WHEEL_ROWS),
                Some(HitTarget::LyricsBody) => self.scroll_lyrics(true),
                Some(HitTarget::VolumeBar) => {
                    let step = self.volume_step;
                    self.set_volume(Amount::Delta(step));
                }
                _ => {}
            },
            MouseEventKind::ScrollUp => match hit {
                Some(HitTarget::ListBody | HitTarget::Row { .. }) => self.move_sel(-WHEEL_ROWS),
                Some(HitTarget::LyricsBody) => self.scroll_lyrics(false),
                Some(HitTarget::VolumeBar) => {
                    let step = self.volume_step;
                    self.set_volume(Amount::Delta(-step));
                }
                _ => {}
            },
            MouseEventKind::Down(MouseButton::Left) => match hit {
                Some(HitTarget::Tab(view)) => {
                    self.last_click = None;
                    self.set_view(view);
                }
                Some(target @ HitTarget::Row { .. }) => self.click_row(target, now),
                Some(HitTarget::PlayPause) => {
                    self.last_click = None;
                    self.toggle_pause();
                }
                Some(HitTarget::Shuffle) => {
                    self.last_click = None;
                    self.toggle_shuffle();
                }
                Some(HitTarget::Repeat) => {
                    self.last_click = None;
                    self.cycle_repeat();
                }
                Some(HitTarget::SeekBar) => {
                    self.last_click = None;
                    if let Some(hr) = self.hit_rect_at(ev.column, ev.row) {
                        self.seek_at(hr.rect, ev.column);
                        self.drag = Some((HitTarget::SeekBar, hr.rect));
                    }
                }
                Some(HitTarget::VolumeBar) => {
                    self.last_click = None;
                    if let Some(hr) = self.hit_rect_at(ev.column, ev.row) {
                        self.volume_at(hr.rect, ev.column);
                        self.drag = Some((HitTarget::VolumeBar, hr.rect));
                    }
                }
                _ => {}
            },
            MouseEventKind::Down(MouseButton::Right) => match hit {
                Some(target @ HitTarget::Row { .. }) => self.right_click_row(target),
                // Off-row right-click: the hidden-commands global menu.
                _ => self.open_global_menu(),
            },
            _ => {}
        }
    }

    fn popup_select(&mut self, target: &HitTarget) {
        match target {
            HitTarget::MenuRow(i) if *i < self.menu_items.len() => self.menu_sel = *i,
            HitTarget::ArtistRow(i) if *i < self.artist_opts.len() => self.artist_sel = *i,
            HitTarget::CollectionRow(i) if *i < self.picks.len() => self.pick_sel = *i,
            _ => {}
        }
    }

    fn popup_confirm(&mut self, target: &HitTarget) {
        match target {
            HitTarget::MenuRow(i) => {
                self.menu_sel = *i;
                self.run_menu(*i);
            }
            HitTarget::ArtistRow(i) => {
                self.artist_sel = *i;
                self.confirm_artist();
            }
            HitTarget::CollectionRow(i) => {
                self.pick_sel = *i;
                self.confirm_collection();
            }
            _ => {}
        }
    }

    /// Popup row click: first click selects, a fast second click confirms.
    fn popup_click(&mut self, target: HitTarget, now: Instant) {
        let is_double = self.last_click.as_ref().is_some_and(|last| {
            last.target == target
                && now
                    .checked_duration_since(last.at)
                    .is_some_and(|d| d <= DOUBLE_CLICK)
        });
        if is_double {
            self.last_click = None;
            self.popup_confirm(&target);
        } else {
            self.popup_select(&target);
            self.last_click = Some(ClickIdentity { target, at: now });
        }
    }

    fn mouse_menu(&mut self, ev: MouseEvent, hit: Option<HitTarget>, now: Instant) {
        match ev.kind {
            MouseEventKind::ScrollDown if !self.menu_items.is_empty() => {
                let len = self.menu_items.len();
                self.menu_sel = (self.menu_sel + WHEEL_ROWS as usize) % len;
            }
            MouseEventKind::ScrollUp if !self.menu_items.is_empty() => {
                let len = self.menu_items.len() as isize;
                self.menu_sel = (self.menu_sel as isize - WHEEL_ROWS).rem_euclid(len) as usize;
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(target @ HitTarget::MenuRow(_)) = hit {
                    self.popup_click(target, now);
                }
            }
            _ => {}
        }
    }

    fn mouse_picker(&mut self, ev: MouseEvent, hit: Option<HitTarget>, now: Instant, artist: bool) {
        let (sel, len) = if artist {
            (self.artist_sel, self.artist_opts.len())
        } else {
            (self.pick_sel, self.picks.len())
        };
        match ev.kind {
            MouseEventKind::ScrollDown if len > 0 => {
                let next = (sel + WHEEL_ROWS as usize).min(len - 1);
                self.set_picker_sel(next, artist);
            }
            MouseEventKind::ScrollUp if len > 0 => {
                let next = sel.saturating_sub(WHEEL_ROWS as usize);
                self.set_picker_sel(next, artist);
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let wanted = if artist {
                    matches!(hit, Some(HitTarget::ArtistRow(_)))
                } else {
                    matches!(hit, Some(HitTarget::CollectionRow(_)))
                };
                if wanted {
                    self.popup_click(hit.expect("checked above"), now);
                }
            }
            _ => {}
        }
    }

    fn set_picker_sel(&mut self, value: usize, artist: bool) {
        if artist {
            self.artist_sel = value;
        } else {
            self.pick_sel = value;
        }
    }

    fn mouse_confirm(&mut self, ev: MouseEvent, hit: Option<HitTarget>) {
        if !matches!(ev.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        self.mode = Mode::Normal;
        let name = self.pending_delete.take();
        if hit == Some(HitTarget::ConfirmYes) {
            if let Some(name) = name {
                self.delete_playlist(&name);
            }
        }
    }

    /// Off-row right-click: the centred menu of otherwise-hidden commands,
    /// reusing the `G` menu renderer and `run_menu` dispatch.
    fn open_global_menu(&mut self) {
        let seek_s = self.seek_step;
        let vol_s = self.volume_step;
        let item = |label: String, action: MenuAction| menu_item(NO_KEY, &label, action);
        self.menu_items = vec![
            item("Pause / resume".into(), MenuAction::TogglePause),
            item("Next track".into(), MenuAction::NextTrack),
            item("Previous track".into(), MenuAction::PrevTrack),
            item(format!("Seek back {seek_s}s"), MenuAction::SeekBack),
            item(format!("Seek forward {seek_s}s"), MenuAction::SeekForward),
            item(format!("Volume up {vol_s}%"), MenuAction::VolumeUp),
            item(format!("Volume down {vol_s}%"), MenuAction::VolumeDown),
            item("Toggle shuffle".into(), MenuAction::ShuffleToggle),
            item("Cycle repeat".into(), MenuAction::RepeatCycle),
            item("Toggle lyrics panel".into(), MenuAction::LyricsPanelToggle),
            item("Fullscreen lyrics".into(), MenuAction::LyricsOpen),
            item("Cycle layout (1/2/3)".into(), MenuAction::LayoutCycle),
            item("Trip visualizer".into(), MenuAction::TripToggle),
            item("Search ( / )".into(), MenuAction::SearchOpen),
            item("Command palette ( : )".into(), MenuAction::CommandOpen),
            item("Help ( ? )".into(), MenuAction::HelpOpen),
            item("Quit".into(), MenuAction::QuitApp),
        ];
        self.menu_title = "Drift".into();
        self.menu_sel = 0;
        self.menu_sub = false;
        self.menu_track = None;
        self.mode = Mode::Menu;
    }

    fn is_double_click(&self, target: &HitTarget, now: Instant) -> bool {
        self.last_click.as_ref().is_some_and(|last| {
            &last.target == target
                && now
                    .checked_duration_since(last.at)
                    .is_some_and(|d| d <= DOUBLE_CLICK)
        })
    }

    fn mouse_command(&mut self, ev: MouseEvent, hit: Option<HitTarget>, now: Instant) {
        if !matches!(ev.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        match hit {
            Some(HitTarget::PaletteRow(i)) => {
                let target = HitTarget::PaletteRow(i);
                if i == usize::MAX {
                    // "Run as typed" info row shown while typing arguments.
                    if self.is_double_click(&target, now) {
                        self.last_click = None;
                        self.run_current_command();
                    } else {
                        self.last_click = Some(ClickIdentity { target, at: now });
                    }
                    return;
                }
                let matches = self.command_matches();
                let Some(name) = matches.get(i).copied() else {
                    return;
                };
                if self.is_double_click(&target, now) {
                    self.last_click = None;
                    let line = name.to_string();
                    self.mode = Mode::Normal;
                    self.cmd_buf.clear();
                    if self.history.last() != Some(&line) {
                        self.history.push(line.clone());
                    }
                    self.run_command(&line);
                } else {
                    if self.cmd_cycle.is_none() {
                        self.cmd_cycle = Some(self.cmd_buf.clone());
                    }
                    self.cmd_sel = i;
                    self.cmd_buf = name.to_string();
                    self.last_click = Some(ClickIdentity { target, at: now });
                }
            }
            Some(HitTarget::SearchKindChip(kind)) => {
                self.last_click = None;
                self.search_kind = kind;
                self.hist_pos = None;
            }
            Some(HitTarget::RecentRow(i)) => {
                let target = HitTarget::RecentRow(i);
                let recent: Vec<String> = self
                    .recent_searches(4)
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                let Some(query) = recent.get(i).cloned() else {
                    return;
                };
                if self.is_double_click(&target, now) {
                    self.last_click = None;
                    self.run_search_query(query);
                } else {
                    self.cmd_buf = query;
                    self.hist_pos = None;
                    self.last_click = Some(ClickIdentity { target, at: now });
                }
            }
            _ => {}
        }
    }

    /// Mirror the palette's Enter handling for a typed command line.
    fn run_current_command(&mut self) {
        let line = std::mem::take(&mut self.cmd_buf);
        self.mode = Mode::Normal;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        let full = trimmed.to_string();
        if self.history.last() != Some(&full) {
            self.history.push(full.clone());
        }
        self.run_command(&full);
    }

    /// Mirror the search palette's Enter handling for a query string.
    fn run_search_query(&mut self, query: String) {
        self.mode = Mode::Normal;
        self.cmd_buf.clear();
        let kind = self.search_kind;
        let full = match kind {
            SearchKind::Songs => format!("search {query}"),
            SearchKind::Albums => format!("album {query}"),
            SearchKind::Playlists => format!("playlist {query}"),
        };
        if self.history.last() != Some(&full) {
            self.history.push(full);
        }
        match kind {
            SearchKind::Songs => self.start_search(query),
            SearchKind::Albums => self.start_collection_search(query, Kind::Album),
            SearchKind::Playlists => self.start_collection_search(query, Kind::Playlist),
        }
    }
}
