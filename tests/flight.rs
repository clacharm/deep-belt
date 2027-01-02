//! Vol piloté vers une cible mobile.
#![allow(clippy::unwrap_used)]

use std::{num::NonZeroU32, path::Path, time::Duration};

use deep_belt::{
    content::{Content, Sources},
    flight::{FlightError, Goal, Limit, Plan, Settings},
    game::{Fact, Game},
    system::{BodyKind, State, norm},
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

/// Le vol le plus court que permet le propergol.
fn fastest(game: &Game<'_>, target: &str) -> Plan {
    game.automatic(target, Goal::Time).unwrap().1
}

/// Le même contenu, avec des valeurs remplacées dans les fichiers d'équipement.
fn modified(changes: &[(&str, &str)]) -> Content {
    let mut sources = Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap();
    for (from, to) in changes {
        let files = [&mut sources.engines, &mut sources.tanks, &mut sources.couches];
        let mut changed = 0;
        for file in files.into_iter().flatten() {
            changed += file.text.matches(from).count();
            file.text = file.text.replace(from, to);
        }
        assert_eq!(changed, 1, "{from}");
    }
    Content::load(&sources).unwrap()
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
    let plan = fastest(&game, LOT);
    // Le vol le plus court utilise presque toute la poussée, plus forte au freinage car le vaisseau est plus léger.
    for (burn, mass) in plan.burns.iter().zip([40_000, 40_000 - plan.used_kg[0]]) {
        let share = norm(*burn) * mass as f64 / 5_000.0;
        assert!((0.999..=1.0001).contains(&share), "{share}");
    }
    assert_eq!(plan.limits, [Limit::Engine; 2]);
    let arrival = plan.arrival;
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
        let settings = Settings {
            coast: 0.4,
            ..Settings::default()
        };
        let plan = game.plan(LOT, &settings).unwrap();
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
        (facts, game.ship_state().unwrap().1, game.propellant_kg())
    };
    let direct = fly(1);
    assert_eq!(direct.0.len(), 3);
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
    let old = fastest(&game, LOT);
    // La station garde les 150 kg de fer de l'heure en cours.
    game.buy("space:iron_ore", Mass::from_kilograms(9_000).unwrap())
        .unwrap();
    assert_eq!(game.mass_kg(), 49_000);
    assert_eq!(game.depart(old.clone()), Err(FlightError::Stale));
    assert_eq!(game.location(), Some(SILLAGE));

    let heavy = fastest(&game, LOT);
    assert!(heavy.arrival > old.arrival);
    // Un plan calculé à une autre date est périmé aussi.
    game.advance_to(SimTime(1_000_000_000)).unwrap();
    assert_eq!(game.depart(heavy), Err(FlightError::Stale));
}

#[test]
fn the_pilot_can_turn_back_in_flight() {
    let content = content();
    let mut game = game(&content);
    let plan = fastest(&game, LOT);
    let old_arrival = plan.arrival;
    let middle = SimTime(plan.cutoff.0 / 2);
    game.depart(plan).unwrap();
    game.advance_to(middle).unwrap();
    assert_eq!(
        game.buy("space:ice", Mass::from_kilograms(1).unwrap()),
        Err(FlightError::NotDocked)
    );

    let (_, before) = game.ship_state().unwrap();
    let back = fastest(&game, SILLAGE);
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
        let plan = fastest(&game, target);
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
    assert_eq!(
        game.plan("space:nowhere", &Settings::default()),
        Err(FlightError::UnknownBody)
    );
    assert_eq!(
        game.plan(SILLAGE, &Settings::default()),
        Err(FlightError::SamePlace)
    );

    let weak = modified(&[("5_000", "1"), ("4_000", "9_000_000_000_000")]);
    let game = self::game(&weak);
    assert_eq!(
        game.plan(LOT, &Settings::default()),
        Err(FlightError::Unreachable)
    );
}

#[test]
fn system_errors_give_their_place() {
    for (from, to, expected) in [
        ("\"station\"", "\"moon\"", "bodies[0].kind"),
        ("[0, 18_124, 0]", "[0, 18_124]", "bodies[0].velocity_m_s"),
        ("[0, 18_124, 0]", "[0, 30_000, 0]", "bodies[0].velocity_m_s"),
        ("parking_m = 900", "parking_m = 250", "bodies[0].parking_m"),
        ("space:lot_7", "space:sillage", "bodies[1].id"),
        ("space:ice", "space:nowhere", "bodies[1].deposits[1].material"),
        ("space:ice", "space:iron_ore", "bodies[1].deposits[1].material"),
        ("400_000 }", "0 }", "bodies[1].deposits[0].mass_kg"),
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
    game.buy("space:iron_ore", mass(5_000)).unwrap();
    assert!(game.buy("space:iron_ore", mass(20_000)).is_err());
    let plan = fastest(&game, LOT);
    let middle = SimTime(plan.cutoff.0 / 2);
    game.depart(plan).unwrap();
    game.advance_to(middle).unwrap();
    let back = fastest(&game, SILLAGE);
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
    // Coupure, freinage et arrivée du second vol : ceux du premier sont annulés.
    assert_eq!((due.len(), due.last()), (3, Some(&arrival)));
}

/// Tsiolkovski : la masse finale redonne le changement de vitesse, et le réservoir se vide d'autant.
#[test]
fn burnt_propellant_leaves_the_tank() {
    let content = content();
    let mut game = game(&content);
    let settings = Settings {
        coast: 0.5,
        ..Settings::default()
    };
    let plan = game.plan(LOT, &settings).unwrap();
    let time = |from: SimTime, to: SimTime| (to.0 - from.0) as f64 / 1e9;
    let change = norm(plan.burns[0]) * time(plan.departure, plan.cutoff)
        + norm(plan.burns[1]) * time(plan.ignition, plan.arrival);
    let expected = 40_000.0 * (1.0 - (-change / 30_000.0).exp());
    let total = plan.total_kg();
    assert!((total as f64 - expected).abs() <= 2.0, "{total} {expected}");

    let (first, half) = (plan.used_kg[0], SimTime(plan.cutoff.0 / 2));
    let (cutoff, ignition, arrival) = (plan.cutoff, plan.ignition, plan.arrival);
    game.depart(plan).unwrap();
    game.advance_to(half).unwrap();
    let burnt = 10_000 - game.propellant_kg();
    assert!(burnt.abs_diff(first / 2) < first / 50, "{burnt} {first}");
    for date in [cutoff, SimTime(cutoff.0 + 1), ignition] {
        game.advance_to(date).unwrap();
        assert_eq!(game.propellant_kg(), 10_000 - first);
    }
    game.advance_to(arrival).unwrap();
    assert_eq!(game.propellant_kg(), 10_000 - total);
    assert_eq!(game.mass_kg(), 40_000 - total);
}

#[test]
fn a_longer_coast_saves_propellant_and_takes_time() {
    let content = content();
    let game = game(&content);
    let plans: Vec<Plan> = [0.0, 0.3, 0.6, 0.9]
        .into_iter()
        .map(|coast| {
            let settings = Settings {
                coast,
                ..Settings::default()
            };
            game.plan(LOT, &settings).unwrap()
        })
        .collect();
    for pair in plans.windows(2) {
        assert!(pair[1].arrival > pair[0].arrival);
        assert!(pair[1].total_kg() < pair[0].total_kg());
    }
    // La part balistique demandée est bien celle du vol.
    let share = (plans[2].ignition.0 - plans[2].cutoff.0) as f64 / plans[2].arrival.0 as f64;
    assert!((share - 0.6).abs() < 1e-3, "{share}");
}

/// Aucun réglage manuel d'une grille ne fait mieux que le mode automatique.
#[test]
fn automatic_mode_beats_manual_settings() {
    let content = content();
    let game = game(&content);
    let longest = 30.0 * 3_600.0;
    let prices = game.prices();
    let automatic = |goal| game.automatic(LOT, goal).unwrap().1;
    let quick = automatic(Goal::Time);
    let thrifty = automatic(Goal::Propellant { longest });
    let cheap = automatic(Goal::Cost(prices));
    let gentle = automatic(Goal::Comfort { longest });
    assert!(thrifty.duration() <= longest && gentle.duration() <= longest);
    assert!(quick.total_kg() > cheap.total_kg() && cheap.duration() < 200.0 * 3_600.0);
    for strength in [0.02, 0.05, 0.1, f64::INFINITY] {
        for coast in [0.0, 0.2, 0.4, 0.6, 0.8] {
            let settings = Settings {
                acceleration: strength,
                braking: strength,
                coast,
            };
            let plan = game.plan(LOT, &settings).unwrap();
            if plan.check().is_err() {
                continue;
            }
            assert!(plan.arrival >= quick.arrival);
            // Le coût est cherché au centième de part balistique.
            assert!(plan.cost(prices) >= cheap.cost(prices) * 0.999);
            if plan.duration() <= longest {
                assert!(plan.total_kg() + 2 >= thrifty.total_kg());
                assert!(plan.peak() >= gentle.peak() * 0.999);
            }
        }
    }
    let hurried = game.automatic(LOT, Goal::Propellant { longest: 3_600.0 });
    assert_eq!(hurried.unwrap_err(), FlightError::TooLate);
}

#[test]
fn a_small_tank_forces_a_slower_flight() {
    let content = modified(&[("propellant_kg = 10_000", "propellant_kg = 10_001")]);
    let mut game = game(&content);
    let quick = fastest(&game, LOT);
    game.depart(quick).unwrap();
    while game.location().is_none() {
        game.advance_to(SimTime(game.now().0 + 3_600_000_000_000))
            .unwrap();
    }
    // Le retour à pleine poussée demande plus que le reste : il faut une phase balistique.
    let full = game.plan(SILLAGE, &Settings::default()).unwrap();
    assert!(matches!(full.check(), Err(FlightError::Propellant { .. })));
    assert!(matches!(game.depart(full), Err(FlightError::Propellant { .. })));
    let back = fastest(&game, SILLAGE);
    assert!(back.ignition > back.cutoff && back.total_kg() <= game.propellant_kg());
    let arrival = back.arrival;
    game.depart(back).unwrap();
    assert_eq!(game.refuel(), Err(FlightError::NotDocked));
    game.advance_to(arrival).unwrap();
    let before = game.propellant_kg();
    assert_eq!(game.refuel().unwrap(), 10_001 - before);
    assert_eq!(game.propellant_kg(), 10_001);
    assert_eq!(game.refuel().unwrap(), 0);
}

/// Avec un moteur puissant, l'équipage limite le vol, et de meilleures couchettes le raccourcissent.
#[test]
fn better_couches_help_only_a_strong_engine() {
    let duration = |thrust: &str, sustained: &str| {
        let content = modified(&[
            ("thrust_n = 5_000", thrust),
            ("exhaust_m_s = 30_000", "exhaust_m_s = 3_000_000"),
            ("sustained_milli_g = 1_000", sustained),
        ]);
        let plan = fastest(&game(&content), LOT);
        (plan.duration(), plan.limits)
    };
    let (weak, strong) = ("thrust_n = 5_000", "thrust_n = 5_000_000");
    let (seats, couches) = ("sustained_milli_g = 1_000", "sustained_milli_g = 4_000");
    assert_eq!(duration(weak, seats), duration(weak, couches));
    let (slow, limits) = duration(strong, seats);
    assert_eq!(limits, [Limit::Crew; 2]);
    // Quatre fois l'accélération : deux fois moins de temps.
    let ratio = slow / duration(strong, couches).0;
    assert!((1.9..2.1).contains(&ratio), "{ratio}");
}

#[test]
fn turning_back_during_a_burn_pays_for_it() {
    let content = content();
    let mut game = game(&content);
    let plan = fastest(&game, LOT);
    game.advance_to(game.now()).unwrap();
    let middle = SimTime(plan.cutoff.0 / 2);
    game.depart(plan).unwrap();
    game.advance_to(middle).unwrap();
    let left = game.propellant_kg();
    assert!(left < 10_000);
    let back = fastest(&game, SILLAGE);
    let (used, arrival) = (back.total_kg(), back.arrival);
    game.depart(back).unwrap();
    assert_eq!(game.propellant_kg(), left);
    game.advance_to(SimTime(middle.0 + 1)).unwrap();
    assert!(left - game.propellant_kg() <= 1);
    game.advance_to(arrival).unwrap();
    assert_eq!(game.propellant_kg(), left - used);
}

#[test]
fn every_asteroid_can_be_reached_and_left() {
    let content = content();
    let asteroids: Vec<String> = game(&content)
        .system()
        .bodies
        .iter()
        .filter(|body| body.kind == BodyKind::Asteroid)
        .map(|body| body.key.clone())
        .collect();
    assert_eq!(asteroids.first().map(String::as_str), Some(LOT));
    for asteroid in &asteroids {
        let mut game = game(&content);
        for target in [asteroid.as_str(), SILLAGE] {
            let goal = Goal::Cost(game.prices());
            let plan = game.automatic(target, goal).unwrap().1;
            assert_eq!(plan.check(), Ok(()), "{asteroid} → {target}");
            let arrival = plan.arrival;
            game.depart(plan).unwrap();
            game.advance_to(arrival).unwrap();
            assert_eq!(game.location(), Some(target));
        }
    }
}
