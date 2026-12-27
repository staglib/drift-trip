use super::*;
use crate::app::command::{parse, Command, TripArg, COMMAND_NAMES};
use crate::config::TripEffect;
use std::time::Duration;

#[test]
fn v_opens_trip_and_keys_drive_it() {
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(tx);
    app.mode = Mode::Normal;

    press(&mut app, KeyCode::Char('V'));
    assert_eq!(app.mode, Mode::Trip);
    assert_eq!(app.trip.effect, app.trip.effect.cycle(0));

    let e0 = app.trip.effect;
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.trip.effect, e0.cycle(1));
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.trip.effect, e0.cycle(2));

    press(&mut app, KeyCode::Char('1'));
    assert_eq!(app.trip.effect, TripEffect::Tunnel);
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.trip.effect, TripEffect::Vortex);
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(app.trip.effect, TripEffect::Plasma);
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(app.trip.effect, TripEffect::Fractal);
    press(&mut app, KeyCode::Char('6'));
    assert_eq!(app.trip.effect, TripEffect::Mandelbrot);
    press(&mut app, KeyCode::Char('7'));
    assert_eq!(app.trip.effect, TripEffect::Julia);

    let pal0 = app.trip.palette;
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.trip.palette, pal0.cycle(1));

    let before = app.trip.speed;
    press(&mut app, KeyCode::Char('.'));
    assert!(app.trip.speed > before, "{} !> {before}", app.trip.speed);
    press(&mut app, KeyCode::Char(','));
    assert!((app.trip.speed - before).abs() < 1e-9);

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.mode, Mode::Normal);
}

#[test]
fn palette_cycle_clears_trails() {
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(tx);
    app.mode = Mode::Normal;
    press(&mut app, KeyCode::Char('V'));
    assert_eq!(app.mode, Mode::Trip);
    app.trip.prepare(2, 2);
    assert_eq!(app.trip.blended(0, [255, 255, 255]), [255, 255, 255]);
    press(&mut app, KeyCode::Char('p'));
    // After the cycle the retained frame is gone: a dark pixel stays dark
    // instead of showing the previous palette's white ghost.
    app.trip.prepare(2, 2);
    assert_eq!(app.trip.blended(0, [10, 10, 10]), [10, 10, 10]);
}

#[test]
fn trip_command_forms() {
    assert_eq!(parse("trip"), Ok(Some(Command::Trip(TripArg::Toggle))));
    assert_eq!(
        parse(":trip vortex"),
        Ok(Some(Command::Trip(TripArg::Effect(TripEffect::Vortex))))
    );
    assert_eq!(
        parse("trip mandala"),
        Ok(Some(Command::Trip(TripArg::Effect(TripEffect::Kaleido))))
    );
    assert_eq!(
        parse("trip plasma"),
        Ok(Some(Command::Trip(TripArg::Effect(TripEffect::Plasma))))
    );
    assert_eq!(
        parse("trip fractal"),
        Ok(Some(Command::Trip(TripArg::Effect(TripEffect::Fractal))))
    );
    assert_eq!(
        parse("trip julia"),
        Ok(Some(Command::Trip(TripArg::Effect(TripEffect::Julia))))
    );
    assert_eq!(
        parse("trip mandelbrot"),
        Ok(Some(Command::Trip(TripArg::Effect(TripEffect::Mandelbrot))))
    );
    assert_eq!(parse("trip off"), Ok(Some(Command::Trip(TripArg::Off))));
    assert!(parse("trip bogus").is_err());
    assert!(COMMAND_NAMES.contains(&"trip"));
}

#[test]
fn trip_command_opens_and_closes() {
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(tx);
    app.mode = Mode::Normal;

    app.run_command("trip kaleido");
    assert_eq!(app.mode, Mode::Trip);
    assert_eq!(app.trip.effect, TripEffect::Kaleido);

    app.run_command("trip off");
    assert_eq!(app.mode, Mode::Normal);

    app.run_command("trip");
    assert_eq!(app.mode, Mode::Trip);
    app.run_command("trip");
    assert_eq!(app.mode, Mode::Normal);

    app.run_command("trip bogus");
    assert_eq!(app.mode, Mode::Normal);
    assert!(app.status.is_some(), "bad effect should report an error");
}

#[test]
fn poll_is_fast_only_while_tripping() {
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(tx);
    app.mode = Mode::Normal;
    assert_eq!(app.poll_timeout(), Duration::from_millis(100));
    press(&mut app, KeyCode::Char('V'));
    assert_eq!(app.mode, Mode::Trip);
    assert_eq!(app.poll_timeout(), Duration::from_millis(33));
}
