//! Pilote automatique près d'un lieu : tenir la position, tourner autour, changer de distance.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use deep_belt::{
    content::{Content, Sources},
    flight::{FlightError, Goal},
    game::{Fact, Game, seconds},
    system::{Vector, norm},
};
use simwright::{engine::SimTime, units::Mass};

const LOT: &str = "space:lot_7";
const DAY: u64 = 86_400_000_000_000;

fn content(propellant: &str) -> Content {
    let mut sources = Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap();
    let scenario = &mut sources.scenarios[0].text;
    assert!(scenario.contains("propellant_kg = 10_000"));
    *scenario = scenario.replace("propellant_kg = 10_000", propellant);
    Content::load(&sources).unwrap()
}

fn full() -> Content {
    content("propellant_kg = 10_000")
}

/// Partie commencée à quai, puis menée jusqu'au Lot 7.
fn at_lot(content: &Content) -> Game<'_> {
    let mut game = Game::new(content, content.scenario("space:first_trip").unwrap()).unwrap();
    let longest = 48.0 * 3600.0;
    let plan = game.automatic(LOT, Goal::Propellant { longest }).unwrap().1;
    let arrival = plan.arrival;
    game.depart(plan).unwrap();
    game.advance_to(arrival).unwrap();
    game
}

fn position(game: &Game<'_>) -> Vector {
    game.ship_state().unwrap().1.position
}

fn later(game: &Game<'_>, time: u64) -> SimTime {
    SimTime(game.now().0 + time)
}

#[test]
fn an_orbit_closes_and_costs_nothing() {
    let content = full();
    let mut game = at_lot(&content);
    let before = game.propellant_kg();
    game.orbit().unwrap();
    assert_eq!(before - game.propellant_kg(), 1);
    let (start, state) = (position(&game), game.ship_state().unwrap().1);
    // Valeurs du Lot 7 : 0,29 m/s et 11 heures par tour à 1 800 m.
    assert!((norm(state.velocity) - 0.29).abs() < 0.01);
    let period = game.orbit_period().unwrap();
    assert!((10.0..12.0).contains(&(period / 3600.0)), "{period}");

    let half = later(&game, (period * 0.5e9) as u64);
    let end = later(&game, (period * 1e9) as u64);
    game.advance_to(half).unwrap();
    let opposite: Vector = std::array::from_fn(|axis| start[axis] + position(&game)[axis]);
    assert!(norm(opposite) < 0.01);
    game.advance_to(end).unwrap();
    let gap: Vector = std::array::from_fn(|axis| start[axis] - position(&game)[axis]);
    assert!(norm(gap) < 0.01);
    assert_eq!(before - game.propellant_kg(), 1);
    // Un second ordre ne coûte rien.
    game.orbit().unwrap();
    assert_eq!(before - game.propellant_kg(), 1);
}

#[test]
fn holding_burns_propellant_against_gravity() {
    let content = full();
    let used = |steps: u64| {
        let mut game = at_lot(&content);
        let (before, place, start) = (game.propellant_kg(), position(&game), game.now().0);
        let mass = game.mass_kg() as f64;
        for step in 1..=steps {
            game.advance_to(SimTime(start + 10 * DAY / steps * step)).unwrap();
        }
        assert_eq!(position(&game), place);
        (before - game.propellant_kg(), mass)
    };
    let (kilograms, mass) = used(1);
    // Poids du vaisseau à 1 800 m, divisé par la vitesse d'éjection.
    let gravity =
        6.674_3e-11 * 2_500.0 * 4.0 / 3.0 * std::f64::consts::PI * 600_f64.powi(3) / 1_800_f64.powi(2);
    let expected = mass * gravity / 30_000.0 * 864_000.0;
    assert!(
        (kilograms as f64 - expected).abs() <= 1.0,
        "{kilograms} / {expected}"
    );
    // Le rythme d'affichage ne change rien.
    assert_eq!(used(997).0, kilograms);
}

#[test]
fn a_moored_ship_burns_nothing() {
    let content = full();
    let mut game = Game::new(&content, content.scenario("space:first_trip").unwrap()).unwrap();
    game.advance_to(SimTime(30 * DAY)).unwrap();
    assert_eq!(game.propellant_kg(), 10_000);
    // En orbite autour de la station, le vaisseau n'est plus à quai.
    game.orbit().unwrap();
    assert_eq!(game.refuel(), Err(FlightError::NotDocked));
    game.hold_position().unwrap();
    assert!(game.refuel().unwrap() > 0);
}

#[test]
fn an_almost_empty_tank_ends_in_orbit() {
    let full = full();
    let used = 10_000 - at_lot(&full).propellant_kg();
    // Le vaisseau part plus léger et brûle moins : il reste quelques dizaines de kilogrammes au plus.
    let mut found = None;
    for start in (used / 2..used).step_by(10) {
        let content = content(&format!("propellant_kg = {start}"));
        let mut game = Game::new(&content, content.scenario("space:first_trip").unwrap()).unwrap();
        let longest = 48.0 * 3600.0;
        let plan = game.automatic(LOT, Goal::Propellant { longest }).unwrap().1;
        if plan.check().is_err() {
            continue;
        }
        let arrival = plan.arrival;
        game.depart(plan).unwrap();
        game.advance_to(arrival).unwrap();
        let left = game.propellant_kg();
        assert!(left < 30, "{left}");
        let mut facts = game.advance_to(later(&game, 60 * DAY)).unwrap();
        // L'échéance et les arrivages tombent pendant l'attente.
        facts.retain(|(_, fact)| matches!(fact, Fact::Orbiting(_)));
        assert!(matches!(&facts[..], [(_, Fact::Orbiting(place))] if place == LOT));
        assert_eq!(game.propellant_kg(), 0);
        assert!(game.orbit_period().is_some());
        found = Some(left);
        break;
    }
    assert!(found.is_some());
}

#[test]
fn the_ship_changes_its_distance() {
    let content = full();
    let mut game = at_lot(&content);
    game.orbit().unwrap();
    game.advance_to(later(&game, DAY / 10)).unwrap();
    for distance in [3_600.0, 1_800.0] {
        let plan = game.plan_distance(distance).unwrap();
        assert!(plan.duration() < 3_600.0 && plan.total_kg() < 20);
        let arrival = plan.arrival;
        game.depart(plan).unwrap();
        assert_eq!(game.orbit(), Err(FlightError::InFlight));
        game.advance_to(arrival).unwrap();
        assert_eq!(game.location(), Some(LOT));
        assert!((norm(position(&game)) - distance).abs() < 0.01);
    }
    for distance in [1_800.0, 700.0, 1e9, f64::NAN] {
        assert_eq!(game.plan_distance(distance), Err(FlightError::Distance));
    }
}

/// Un vol peut partir d'une orbite, et la cargaison reste à bord.
#[test]
fn the_ship_leaves_from_an_orbit() {
    let content = full();
    let mut game = Game::new(&content, content.scenario("space:first_trip").unwrap()).unwrap();
    game.buy("space:iron_ore", Mass::from_kilograms(1_000).unwrap())
        .unwrap();
    game.orbit().unwrap();
    let plan = game.automatic(LOT, Goal::Time).unwrap().1;
    let arrival = plan.arrival;
    game.depart(plan).unwrap();
    game.advance_to(arrival).unwrap();
    assert_eq!(game.location(), Some(LOT));
    assert!((norm(position(&game)) - 1_800.0).abs() < 0.01);
    assert!(seconds(game.now()) > 3_600.0);
}

/// Lot 7 : 1,2 km de diamètre, 2 500 kg/m³.
#[test]
fn a_place_gives_its_mass_gravity_and_deposits() {
    let content = full();
    let game = Game::new(&content, content.scenario("space:first_trip").unwrap()).unwrap();
    let lot = game.system().body("space:lot_7").unwrap();
    assert!((lot.mass_kg() / 2.262e12 - 1.0).abs() < 1e-3);
    assert!((lot.surface_gravity() / 4.19e-4 - 1.0).abs() < 1e-2);
    let shares = lot.shares();
    assert_eq!((shares[0].0, shares[1].0), ("space:iron_ore", "space:ice"));
    assert!((shares[0].1 - 400.0 / 4.3).abs() < 1e-9);
    assert!((shares[0].1 + shares[1].1 - 100.0).abs() < 1e-9);
    assert!(game.system().body("space:sillage").unwrap().shares().is_empty());
}
