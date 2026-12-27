mod app;
mod config;
mod data;
mod integrations;
mod media;
mod sys;
mod ui;

use std::collections::VecDeque;
use std::io::{self, Write};
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::Result;
use clap::{CommandFactory, Parser};
use clap_complete::Shell;
use ratatui::crossterm::cursor::{MoveTo, RestorePosition, SavePosition};
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::style::Print;
use ratatui::crossterm::{execute, queue};
use ratatui::DefaultTerminal;

use app::{App, AppEvent};

#[derive(Parser)]
#[command(
    version,
    about = "A vim-style terminal player for YouTube Music (no login needed)",
    after_help = "Inside the player press ? for key bindings and :help for commands."
)]
struct Cli {
    #[arg(
        value_name = "QUERY",
        conflicts_with = "action",
        help = "Start the player and run this search first"
    )]
    query: Vec<String>,

    #[arg(
        long,
        group = "action",
        help = "Verify that mpv and yt-dlp are installed"
    )]
    check: bool,

    #[arg(
        long,
        group = "action",
        help = "Sign in to Last.fm so plays are scrobbled"
    )]
    lastfm_login: bool,

    #[arg(long, group = "action", help = "Sign out of Last.fm")]
    lastfm_logout: bool,

    #[arg(
        long,
        group = "action",
        value_name = "SHELL",
        help = "Print a shell completion script"
    )]
    completions: Option<Shell>,
}

fn tool_version(name: &str) -> Option<String> {
    let mut cmd = Command::new(name);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    let out = sys::no_window(&mut cmd).output().ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    })
}

fn missing_dependencies(verbose: bool) -> Vec<String> {
    let mut missing = Vec::new();
    for (tool, hint) in [
        (
            "mpv",
            "sudo apt install mpv | brew install mpv | sudo pacman -S mpv | winget install mpv.net / scoop install mpv",
        ),
        (
            "yt-dlp",
            "pipx install yt-dlp | brew install yt-dlp | sudo pacman -S yt-dlp | winget install yt-dlp.yt-dlp / scoop install yt-dlp",
        ),
    ] {
        match tool_version(tool) {
            Some(v) => {
                if verbose {
                    println!("ok       {tool}: {v}");
                }
            }
            None => {
                if verbose {
                    println!("MISSING  {tool}");
                }
                missing.push(format!("  {tool:<7} not found. Install: {hint}"));
            }
        }
    }
    missing
}

fn exit_code(result: Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    if let Some(shell) = cli.completions {
        clap_complete::generate(shell, &mut Cli::command(), "drift", &mut io::stdout());
        return ExitCode::SUCCESS;
    }
    if cli.check {
        let missing = missing_dependencies(true);
        return if missing.is_empty() {
            println!("All dependencies found.");
            ExitCode::SUCCESS
        } else {
            for m in &missing {
                eprintln!("{m}");
            }
            ExitCode::FAILURE
        };
    }
    if cli.lastfm_login {
        let (cfg, warning) = config::Config::load();
        if let Some(w) = warning {
            eprintln!("warning: {w}");
        }
        return exit_code(integrations::lastfm::login(&cfg.lastfm));
    }
    if cli.lastfm_logout {
        return exit_code(integrations::lastfm::logout());
    }

    if config::setup::needed() {
        let tools = [
            ("mpv", tool_version("mpv")),
            ("yt-dlp", tool_version("yt-dlp")),
        ];
        match config::setup::run(&tools) {
            Ok(config::setup::Outcome::Quit) => return ExitCode::SUCCESS,
            Ok(_) => {}
            Err(e) => eprintln!("warning: setup failed: {e:#}"),
        }
    }

    let missing = missing_dependencies(false);
    if !missing.is_empty() {
        eprintln!("drift needs these programs to search and play music:\n");
        for m in &missing {
            eprintln!("{m}");
        }
        eprintln!("\nSee the README for details.");
        return ExitCode::FAILURE;
    }

    let initial = (!cli.query.is_empty()).then(|| cli.query.join(" "));
    match run(initial) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(initial_query: Option<String>) -> Result<()> {
    let (tx, rx) = mpsc::channel::<AppEvent>();
    let mut app = App::new(tx);
    if let Some(q) = initial_query {
        app.run_command(&format!("search {q}"));
    }

    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(e) => {
            // try_init may have enabled raw mode before failing.
            ratatui::restore();
            return Err(e.into());
        }
    };
    if app.ui.mouse {
        // Best-effort: a terminal that refuses mouse capture must not stop
        // the player starting keyboard-only.
        let _ = execute!(io::stdout(), EnableMouseCapture);
    }
    if let Ok(picker) = ratatui_image::picker::Picker::from_query_stdio() {
        app.set_image_picker(picker);
    }
    let mouse_enabled = app.ui.mouse;
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().name() == Some("main") {
            // ratatui's hook restores raw mode/alternate screen but knows
            // nothing about mouse capture; release it here too.
            if mouse_enabled {
                let _ = execute!(io::stdout(), DisableMouseCapture);
            }
            hook(info);
        }
    }));
    let result = event_loop(&mut terminal, &mut app, &rx);
    if app.ui.mouse {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
    ratatui::restore();
    app.shutdown();
    result
}

fn show_sixel(image: Option<app::SixelImage>, shown: Option<u64>) -> Result<Option<u64>> {
    let Some(image) = image else {
        return Ok(None);
    };
    let fingerprint = image.fingerprint();
    if shown == Some(fingerprint) {
        return Ok(shown);
    }
    let mut out = io::stdout().lock();
    queue!(
        out,
        SavePosition,
        MoveTo(image.x, image.y),
        Print(&image.data),
        RestorePosition
    )?;
    out.flush()?;
    Ok(Some(fingerprint))
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    rx: &mpsc::Receiver<AppEvent>,
) -> Result<()> {
    let mut screen = (app.screen_key(), terminal.size()?);
    let mut shown_sixel = None;
    let mut pending_mouse: VecDeque<MouseEvent> = VecDeque::new();
    while !app.should_quit {
        let current = (app.screen_key(), terminal.size()?);
        if current != screen {
            terminal.clear()?;
            screen = current;
            shown_sixel = None;
        }
        terminal.draw(|f| ui::draw(f, app))?;
        shown_sixel = show_sixel(app.sixel.take(), shown_sixel)?;

        // Mouse events stashed by an earlier coalescing batch, resolved
        // against this fresh draw. Stop as soon as one changes the screen
        // (mode/view/layout): the rest wait for the next redraw so they can
        // never hit-test against stale rects.
        let batch_key = app.screen_key();
        while let Some(m) = pending_mouse.pop_front() {
            if app.screen_key() != batch_key {
                pending_mouse.push_front(m);
                break;
            }
            if m.kind != MouseEventKind::Moved {
                app.on_mouse(m);
            }
        }

        if event::poll(app.poll_timeout())? {
            match event::read()? {
                Event::Key(key) => app.on_key(key),
                Event::Mouse(m) => {
                    if app.screen_key() != screen.0 {
                        pending_mouse.push_back(m);
                    } else if m.kind != MouseEventKind::Moved {
                        app.on_mouse(m);
                        // Coalesce already-queued events before the next
                        // redraw: drop pointer motion (any-motion tracking
                        // would otherwise force a redraw per move), keep
                        // meaningful events in order.
                        while event::poll(Duration::ZERO)? {
                            match event::read()? {
                                Event::Mouse(nm) => {
                                    if nm.kind == MouseEventKind::Moved {
                                        continue;
                                    }
                                    if app.screen_key() != screen.0 {
                                        pending_mouse.push_back(nm);
                                        break;
                                    }
                                    app.on_mouse(nm);
                                }
                                Event::Key(key) => app.on_key(key),
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        integrations::mpris::pump();
        while let Ok(ev) = rx.try_recv() {
            app.on_event(ev);
        }
        app.on_tick();
    }
    Ok(())
}
