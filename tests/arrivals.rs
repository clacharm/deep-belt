//! Arrivages au hasard, robots mis en vente et consommation du quai.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use deep_belt::{
    content::{Content, Sources},
    flight::Goal,
    game::{Fact, Game},
    robot::Task,
};
use simwright::{engine::SimTime, replay::Journal, units::Mass};

const IRON: &str = "space:iron_ore";
const HOUR: u64 = 3_600_000_000_000;

fn sources(changes: &[(&str, &str)]) -> Sources {
    let mut sources = Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap();
    let text = &mut sources.scenarios[0].text;
    for (from, to) in changes {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        *text = text.replace(from, to);
    }
    sources
}

fn content(changes: &[(&str, &str)]) -> Content {
    Content::load(&sources(changes)).unwrap()
}

fn game(content: &Content) -> Game<'_> {
    Game::new(content, content.scenario("space:first_trip").unwrap()).unwrap()
}

/// Joue à quai pendant `hours`, en `steps` avances.
fn wait<'a>(content: &'a Content, hours: u64, steps: u64) -> (Vec<(SimTime, Fact)>, Game<'a>) {
    let mut game = game(content);
    let mut facts = Vec::new();
    for step in 1..=steps {
        facts.extend(game.advance_to(SimTime(hours * HOUR / steps * step)).unwrap());
    }
    (facts, game)
}

#[test]
fn deliveries_come_at_random_but_within_the_rules() {
    let content = content(&[]);
    let (facts, _) = wait(&content, 2_000, 1);
    let deliveries: Vec<_> = facts
        .iter()
        .filter_map(|(date, fact)| match fact {
            Fact::Delivered(material, mass) => Some((date.0 / HOUR, material.as_str(), *mass)),
            _ => None,
        })
        .collect();
    // Un arrivage toutes les 20 à 60 heures, sauf ceux qui trouvent le quai plein.
    assert!((15..=100).contains(&deliveries.len()), "{deliveries:?}");
    assert!(deliveries[0].0 >= 20);
    for (_, material, mass) in &deliveries {
        let most = if *material == "space:spare_parts" {
            500
        } else {
            15_000
        };
        assert!((1..=most).contains(mass), "{material} {mass}");
    }
    let kinds: std::collections::BTreeSet<_> = deliveries.iter().map(|(_, material, _)| material).collect();
    assert!(kinds.len() >= 3, "{kinds:?}");
}

#[test]
fn the_same_seed_gives_the_same_game_at_any_pace() {
    let same = content(&[]);
    let (direct, often) = (wait(&same, 600, 1), wait(&same, 600, 997));
    assert_eq!(direct.0, often.0);
    let prices = |game: &Game<'_>| -> Vec<u64> { game.offers().iter().map(|offer| offer.credits).collect() };
    assert_eq!(prices(&direct.1), prices(&often.1));
    let other = content(&[("seed = 2_027", "seed = 2_028")]);
    assert_ne!(direct.0, wait(&other, 600, 1).0);
    // Le rejeu recrée aussi les robots arrivés en cours de partie.
    let text = direct.1.journal().save(same.catalog()).unwrap();
    let journal = Journal::load(&text, same.catalog()).unwrap();
    assert!(journal.replay(|_, _| {}).unwrap().same_world(direct.1.engine()));
}

/// Un arrivage pendant un vol prend sa place entre les phases du vol.
#[test]
fn news_come_in_the_order_of_their_dates() {
    let content = content(&[
        ("shortest_hours = 20", "shortest_hours = 1"),
        ("longest_hours = 60", "longest_hours = 1"),
    ]);
    let mut game = game(&content);
    let (_, plan) = game.automatic("space:lot_7", Goal::Time).unwrap();
    let arrival = plan.arrival;
    game.depart(plan).unwrap();
    let facts = game.advance_to(arrival).unwrap();
    assert!(facts.iter().any(|(_, fact)| matches!(fact, Fact::Delivered(..))));
    assert!(facts.iter().any(|(_, fact)| *fact == Fact::Ignition));
    assert!(facts.is_sorted_by_key(|(date, _)| *date), "{facts:?}");
}

#[test]
fn a_robot_that_arrives_can_be_bought() {
    let content = content(&[("\ncredits = 3_000", "\ncredits = 9_000")]);
    let (facts, mut game) = wait(&content, 130, 1);
    assert!(
        facts
            .iter()
            .any(|(_, fact)| matches!(fact, Fact::RobotForSale(_)))
    );
    assert_eq!(game.offers().len(), 4);
    let price = game.offers()[3].credits;
    assert!((700..=3_000).contains(&price));
    assert_eq!(game.buy_robot(3).unwrap(), price);
    assert_eq!(game.robots()[1].task(game.engine()), Task::Idle);
    game.service_robot(1, game.now()).unwrap();
    // Le marché ne se remplit pas sans fin.
    game.advance_to(SimTime(3_000 * HOUR)).unwrap();
    assert_eq!(game.offers().len(), 5);
    assert_eq!(game.robots()[1].task(game.engine()), Task::Idle);
}

/// Un quai plein de fer finit par en racheter.
#[test]
fn the_station_uses_its_stocks() {
    let content = content(&[
        (
            "cargo = []",
            "cargo = [{ material = \"space:iron_ore\", mass_kg = 20_000 }]",
        ),
        (
            "capacity_kg = 40_000\ninitial_kg = 10_000",
            "capacity_kg = 20_000\ninitial_kg = 20_000",
        ),
    ]);
    let mut game = game(&content);
    game.advance_to(SimTime(15 * HOUR + HOUR / 2)).unwrap();
    // Quinze heures finies, à 150 kg chacune : le fer quitte le quai à la fin de l'heure.
    // Aucun arrivage avant vingt heures.
    let sale = game.sell(IRON, Mass::from_kilograms(20_000).unwrap()).unwrap();
    assert_eq!(sale.mass_kg, 2_250);
}

#[test]
fn errors_in_arrivals_give_their_place() {
    for (from, to, expected) in [
        (
            "shortest_hours = 20",
            "shortest_hours = 61",
            "deliveries.longest_hours",
        ),
        ("least_kg = 100,", "least_kg = 501,", "deliveries.lots[2].most_kg"),
        (
            "{ material = \"space:ice\", least",
            "{ material = \"space:carbon\", least",
            "deliveries.lots[0].material",
        ),
        (
            "most_credits = 1_100",
            "most_credits = 699",
            "robot_deliveries.lots[0].most_credits",
        ),
        (
            "most_credits = 3_000, weight = 1",
            "most_credits = 3_000, weight = 0",
            "robot_deliveries.lots[1].weight",
        ),
        (
            "hourly_use_kg = 150",
            "hourly_use_kg = -1",
            "dock[0].hourly_use_kg",
        ),
        ("seed = 2_027", "seed = -1", "seed"),
    ] {
        let found = Content::load(&sources(&[(from, to)])).unwrap_err();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, expected);
    }
}
