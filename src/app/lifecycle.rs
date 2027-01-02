use std::time::Instant;

use anyhow::Result;

use super::{App, Level, Mode, PlayState, Status};
use crate::config::{Config, TripEffect};
use crate::data::model::Track;
use crate::data::session::Session;
use crate::integrations::hooks::{Context, Event};

impl App {
    pub(super) fn hook_context(&self, track: Option<&Track>) -> Context {
        Context::default()
            .track(track)
            .var("position", (self.position.max(0.0) as u64).to_string())
            .var("volume", self.volume.to_string())
    }

    pub(super) fn fire_hook(&self, event: Event) {
        self.hooks.fire(event, self.hook_context(self.now_track()));
    }

    pub(super) fn sync_hooks(&mut self) {
        let previous = std::mem::replace(&mut self.hooked_state, self.play_state);
        let event = match (previous, self.play_state) {
            (PlayState::Playing, PlayState::Paused) => Event::Pause,
            (PlayState::Paused, PlayState::Playing) => Event::Resume,
            (PlayState::Playing | PlayState::Paused | PlayState::Loading, PlayState::Stopped) => {
                Event::Stop
            }
            _ => return,
        };
        self.fire_hook(event);
    }

    pub fn shutdown(&mut self) {
        self.hooks
            .fire_and_wait(Event::Quit, self.hook_context(self.now_track()));
        if let Err(e) = self.save_session(true) {
            eprintln!("drift: could not save session: {e:#}");
        }
        self.xfade = None;
        self.player = None;
        self.mpris = None;
        self.discord = None;
        /* dropping it gives the worker a moment to send what is still queued */
        self.scrobbler = None;
        self.cava = None;
    }

    pub fn cava_levels(&self) -> Option<Vec<f32>> {
        let levels = self.cava.as_ref()?.levels();
        (!levels.is_empty()).then_some(levels)
    }

    fn sync_cava(&mut self) {
        if self.cava.as_ref().is_some_and(|c| !c.alive()) {
            self.cava = None;
            self.error("cava stopped; using the built-in visualizer");
        }
    }

    pub fn asciiwm_frame(&self) -> Option<std::sync::Arc<crate::media::asciiwm::AsciiFrame>> {
        self.asciiwm.as_ref().map(|a| a.frame())
    }

    pub fn sync_asciiwm(&mut self) {
        if self.asciiwm.as_ref().is_some_and(|a| !a.alive()) {
            self.asciiwm = None;
            self.error("asciiwm renderer stopped; using built-in effects");
        }
    }

    pub fn ensure_asciiwm(&mut self, cols: usize, rows: usize) {
        self.sync_asciiwm();
        let (cols, rows) = crate::media::asciiwm::scene_grid(cols, rows);
        if self.asciiwm.is_some() {
            if let Some(a) = self.asciiwm.as_ref() {
                a.resize(cols, rows);
            }
            return;
        }
        let cfg = Config::load().0;
        if !(cfg.asciiwm.enabled || self.trip.effect == TripEffect::Scene) {
            return;
        }
        let requested = if cfg.asciiwm.scene.trim().is_empty() {
            "dragon".to_string()
        } else {
            cfg.asciiwm.scene.trim().to_string()
        };
        let scene = if crate::media::asciiwm::ASCIIWM_SCENES.contains(&requested.as_str()) {
            requested
        } else {
            "dragon".to_string()
        };
        let levels = std::sync::Arc::clone(&self.asciiwm_levels);
        match crate::media::asciiwm::AsciiWm::spawn(
            &scene,
            cols.max(4),
            rows.max(2),
            levels,
            &cfg.asciiwm.command,
            cfg.asciiwm.auto_cycle,
        ) {
            Ok(a) => {
                self.asciiwm = Some(a);
            }
            Err(e) => {
                self.error(&e);
            }
        }
    }

    pub fn advance_asciiwm_scene(&mut self) -> bool {
        self.sync_asciiwm();
        let cfg = Config::load().0;
        // Scene list comes from the vendored renderer (generated at build time).
        let scenes: Vec<&str> = crate::media::asciiwm::ASCIIWM_SCENES.to_vec();
        if scenes.is_empty() {
            return false;
        }
        let current = self
            .asciiwm
            .as_ref()
            .map(|a| a.scene.clone())
            .unwrap_or_default();
        let idx = scenes.iter().position(|s| *s == current).unwrap_or(0);
        let start = if current.is_empty() {
            0
        } else {
            (idx + 1) % scenes.len()
        };

        let cols = self.asciiwm.as_ref().map(|a| a.frame().cols).unwrap_or(80);
        let rows = self.asciiwm.as_ref().map(|a| a.frame().rows).unwrap_or(24);
        self.asciiwm = None;
        let levels = std::sync::Arc::clone(&self.asciiwm_levels);
        for i in 0..scenes.len() {
            let next = scenes[(start + i) % scenes.len()];
            match crate::media::asciiwm::AsciiWm::spawn(
                next,
                cols.max(4),
                rows.max(2),
                levels.clone(),
                &cfg.asciiwm.command,
                cfg.asciiwm.auto_cycle,
            ) {
                Ok(a) => {
                    self.asciiwm = Some(a);
                    return true;
                }
                Err(_) => continue,
            }
        }
        self.error("no asciiwm scene could be started");
        false
    }

    pub(super) fn save_session(&mut self, force: bool) -> Result<()> {
        if !self.owns_session {
            return Ok(());
        }
        let session = Session {
            queue: self.queue.clone(),
            current: self.current,
            position: if self.on_radio { 0.0 } else { self.position },
        };
        let text = session.render()?;
        if !force && text == self.saved {
            return Ok(());
        }
        Session::write(&text)?;
        self.saved = text;
        Ok(())
    }

    pub fn info(&mut self, msg: impl Into<String>) {
        self.set_status(msg.into(), Level::Info);
    }

    pub fn error(&mut self, msg: impl Into<String>) {
        self.set_status(msg.into(), Level::Error);
    }

    pub(super) fn set_status(&mut self, text: String, level: Level) {
        self.status = Some(Status {
            text,
            level,
            at: Instant::now(),
        });
    }

    pub fn visible_status(&self) -> Option<&Status> {
        self.status
            .as_ref()
            .filter(|s| s.at.elapsed().as_secs() < if s.level == Level::Error { 12 } else { 6 })
    }

    pub fn on_tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        self.load_more();
        self.sync_lyrics();
        self.sync_cover();
        self.sync_mpris();
        self.sync_discord();
        self.sync_scrobbler();
        self.sync_hooks();
        self.sync_cava();
        self.check_sleep();
        /* open the picker once nothing else is being typed, so keys aren't hijacked */
        if self.mode == Mode::Normal && !self.picks.is_empty() {
            self.mode = Mode::CollectionPick;
        }
        if self.tick.is_multiple_of(50) {
            match self.save_session(false) {
                Ok(()) => self.save_failed = false,
                Err(e) if !self.save_failed => {
                    self.save_failed = true;
                    self.error(format!("Could not save session: {e:#}"));
                }
                Err(_) => {}
            }
        }
    }
}
