//! Vol piloté vers une cible mobile.
#![allow(clippy::unwrap_used)]

use std::{num::NonZeroU32, path::Path, time::Duration};

use deep_belt::{
    content::{Content, Sources},
    flight::FlightError,
    game::{Fact, Game},
    system::{State, norm},
};
use simwright::{
    engine::{Event, SimTime},
    replay::Journal,
    units::Mass,
};

const LOT: &str = "space:lot_7";
const SILLAGE: &str = "space:sillage";

fn content() -> Content {
    Content::load(&Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap())
        .unwrap()
}

fn game(content: &Content) -> Game<'_> {
    Game::new(content, content.scenario("space:first_trip").unwrap()).unwrap()
}

/// Écart de position et de vitesse entre le vaisseau et un lieu, par rapport à l'étoile.
fn gap(game: &Game<'_>, body: &str) -> (f64, f64) {
    let (frame, ship) = game.ship_state().unwrap();
    let (frame, body) = (
        game.body_state(frame),
        game.body_state(game.system().body(body).unwrap()),
    );
    let difference = |read: fn(State) -> [f64; 3]| {
        let (frame, ship, body) = (read(frame), read(ship), read(body));
        norm(std::array::from_fn(|axis| frame[axis] + ship[axis] - body[axis]))
    };
    (
        difference(|state| state.position),
        difference(|state| state.velocity),
    )
}

#[test]
fn ship_meets_a_moving_target() {
    let content = content();
    let mut game = game(&content);
    let body = game.system().body(LOT).unwrap();
    let before = game.body_state(body).position;
    let plan = game.plan(LOT).unwrap();
    let limit = 5_000.0 / 30_000.0;
    assert!(plan.burns.iter().all(|burn| norm(*burn) <= limit));
    // Le vol le plus court utilise presque toute la poussée.
    assert!(plan.burns.iter().any(|burn| norm(*burn) > 0.999 * limit));
    let (turn, arrival) = (plan.turnaround(), plan.arrival);
    game.depart(plan).unwrap();

    // Juste avant l'arrivée, le vaisseau est déjà presque à l'arrêt devant la cible.
    game.advance_to(SimTime(arrival.0 - 1)).unwrap();
    let (distance, speed) = gap(&game, LOT);
    assert!((distance - 1_800.0).abs() < 1.0, "{distance}");
    assert!(speed < 0.01, "{speed}");
    assert_eq!(game.location(), None);

    let facts = game.advance_to(arrival).unwrap();
    assert_eq!(facts, [(arrival, Fact::Arrived(LOT.to_owned()))]);
    assert_eq!(game.location(), Some(LOT));
    assert!(turn < arrival);
    // La position de départ de la cible est vide à l'arrivée.
    let after = game.body_state(body).position;
    let moved = norm(std::array::from_fn(|axis| after[axis] - before[axis]));
    assert!(moved > 100_000_000.0, "{moved}");
}

#[test]
fn display_rate_does_not_change_the_flight() {
    let content = content();
    let fly = |frames: u32| {
        let mut game = game(&content);
        let plan = game.plan(LOT).unwrap();
        let arrival = plan.arrival;
        game.depart(plan).unwrap();
        let mut facts = Vec::new();
        for frame in 1..=u64::from(frames) {
            facts.extend(
                game.advance_to(SimTime(arrival.0 / u64::from(frames) * frame))
                    .unwrap(),
            );
        }
        facts.extend(game.advance_to(SimTime(arrival.0 + 1)).unwrap());
        (facts, game.ship_state().unwrap().1)
    };
    let direct = fly(1);
    assert_eq!(direct.0.len(), 2);
    assert_eq!(direct, fly(997));
}

#[test]
fn real_time_follows_the_chosen_speed() {
    let content = content();
    let mut game = game(&content);
    game.drive(Duration::from_secs(2), NonZeroU32::new(1_000).unwrap())
        .unwrap();
    assert_eq!(game.now(), SimTime(2_000_000_000_000));
}

#[test]
fn a_change_of_mass_cancels_the_plan() {
    let content = content();
    let mut game = game(&content);
    let old = game.plan(LOT).unwrap();
    game.load("space:iron_ore", Mass::from_kilograms(10_000).unwrap())
        .unwrap();
    assert_eq!(game.mass_kg(), 40_000);
    assert_eq!(game.depart(old.clone()), Err(FlightError::Stale));
    assert_eq!(game.location(), Some(SILLAGE));

    let heavy = game.plan(LOT).unwrap();
    assert!(heavy.arrival > old.arrival);
    // Un plan calculé à une autre date est périmé aussi.
    game.advance_to(SimTime(1_000_000_000)).unwrap();
    assert_eq!(game.depart(heavy), Err(FlightError::Stale));
}

#[test]
fn the_pilot_can_turn_back_in_flight() {
    let content = content();
    let mut game = game(&content);
    let plan = game.plan(LOT).unwrap();
    let old_arrival = plan.arrival;
    let middle = SimTime(plan.turnaround().0 / 2);
    game.depart(plan).unwrap();
    game.advance_to(middle).unwrap();
    assert_eq!(
        game.load("space:ice", Mass::from_kilograms(1).unwrap()),
        Err(FlightError::NotDocked)
    );

    let (_, before) = game.ship_state().unwrap();
    let back = game.plan(SILLAGE).unwrap();
    let arrival = back.arrival;
    game.depart(back).unwrap();
    assert_eq!(game.ship_state().unwrap().1, before);
    let facts = game.advance_to(old_arrival.max(arrival)).unwrap();
    // L'ancienne arrivée est annulée.
    let arrived: Vec<_> = facts
        .iter()
        .filter(|(_, fact)| matches!(fact, Fact::Arrived(_)))
        .collect();
    assert_eq!(arrived, [&(arrival, Fact::Arrived(SILLAGE.to_owned()))]);
    let (distance, speed) = gap(&game, SILLAGE);
    assert!((distance - 900.0).abs() < 1e-3 && speed < 1e-6);
}

#[test]
fn a_round_trip_fits_before_the_deadline() {
    let content = content();
    let mut game = game(&content);
    for target in [LOT, SILLAGE] {
        let plan = game.plan(target).unwrap();
        let arrival = plan.arrival;
        game.depart(plan).unwrap();
        game.advance_to(arrival).unwrap();
        assert_eq!(game.location(), Some(target));
    }
    assert!(game.now() < SimTime(48 * 3_600 * 1_000_000_000));
}

#[test]
fn impossible_requests_are_refused() {
    let content = content();
    let game = game(&content);
    assert_eq!(game.plan("space:nowhere"), Err(FlightError::UnknownBody));
    assert_eq!(game.plan(SILLAGE), Err(FlightError::SamePlace));

    let mut sources = Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap();
    let ship = &mut sources.ships[0].text;
    *ship = ship.replace("30_000", "9_000_000_000_000").replace("5_000", "1");
    let weak = Content::load(&sources).unwrap();
    let game = self::game(&weak);
    assert_eq!(game.plan(LOT), Err(FlightError::Unreachable));
}

#[test]
fn system_errors_give_their_place() {
    for (from, to, expected) in [
        ("\"station\"", "\"moon\"", "bodies[0].kind"),
        ("[0, 18_124, 0]", "[0, 18_124]", "bodies[0].velocity_m_s"),
        ("[0, 18_124, 0]", "[0, 30_000, 0]", "bodies[0].velocity_m_s"),
        ("parking_m = 900", "parking_m = 250", "bodies[0].parking_m"),
        ("space:lot_7", "space:sillage", "bodies[1].id"),
    ] {
        let mut sources = Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap();
        let system = &mut sources.systems[0].text;
        assert!(system.contains(from));
        *system = system.replace(from, to);
        let errors = Content::load(&sources).unwrap_err();
        let first = errors[0].to_string();
        assert!(
            first.contains("belt.toml:") && first.contains(expected),
            "{expected} / {first}"
        );
    }
}

/// Un chargement, un refus et un changement de cap se rejouent depuis le texte du journal.
#[test]
fn a_recorded_game_replays_the_same_way() {
    let content = content();
    let mut game = game(&content);
    let mass = |kilograms| Mass::from_kilograms(kilograms).unwrap();
    game.load("space:iron_ore", mass(5_000)).unwrap();
    assert!(game.load("space:iron_ore", mass(1_000_000)).is_err());
    let plan = game.plan(LOT).unwrap();
    let middle = SimTime(plan.turnaround().0 / 2);
    game.depart(plan).unwrap();
    game.advance_to(middle).unwrap();
    let back = game.plan(SILLAGE).unwrap();
    let arrival = back.arrival;
    game.depart(back).unwrap();
    game.advance_to(arrival).unwrap();

    let text = game.journal().save(content.catalog()).unwrap();
    let journal = Journal::load(&text, content.catalog()).unwrap();
    let mut due = Vec::new();
    let replayed = journal
        .replay(|date, event| {
            if matches!(event, Event::Due(_)) {
                due.push(date);
            }
        })
        .unwrap();
    assert!(replayed.same_world(game.engine()));
    assert_eq!(game.hold().loaded_kg(replayed.stores()), 5_000);
    assert_eq!((due.len(), due.last()), (2, Some(&arrival)));
}
