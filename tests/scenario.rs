//! Scénario livré, erreurs signalées et départ d'une partie.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use deep_belt::{
    content::{Content, Source, Sources},
    game::Game,
};
use simwright::{engine::SimTime, units::Mass};

const SCENARIO: &str = r#"schema_version = 1
id = "space:test"
ship = "space:ecope"
system = "space:belt"
station = "space:sillage"
propellant_kg = 9000
money = { credits = 3000, debt = 12000, payment = 500, payment_hour = 96, overhaul = 800, goal = 3500 }
hour_credits = 8
robots = []
cargo = [{ material = "space:ice", mass_kg = 500 }, { material = "space:iron_ore", mass_kg = 1500 }]
[[dock]]
material = "space:iron_ore"
capacity_kg = 6000
initial_kg = 1000
credits_t = 120
"#;

fn shipped() -> Sources {
    Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap()
}

fn with_scenarios(texts: &[&str]) -> Sources {
    let mut sources = shipped();
    sources.scenarios = texts
        .iter()
        .enumerate()
        .map(|(index, text)| Source {
            name: format!("{index}.toml"),
            text: (*text).to_owned(),
        })
        .collect();
    sources
}

fn errors(sources: &Sources) -> Vec<String> {
    let errors = Content::load(sources).unwrap_err();
    errors.iter().map(ToString::to_string).collect()
}

#[test]
fn shipped_scenario_starts_with_an_empty_hold() {
    let content = Content::load(&shipped()).unwrap();
    let game = Game::new(&content, content.scenario("space:first_trip").unwrap()).unwrap();
    assert_eq!(game.now(), SimTime(0));
    assert_eq!(game.hold().free_kg(game.stores()), 20_000);
}

#[test]
fn game_starts_with_the_stocks_of_the_file() {
    let content = Content::load(&with_scenarios(&[SCENARIO])).unwrap();
    let mut game = Game::new(&content, content.scenario("space:test").unwrap()).unwrap();
    let iron = content.catalog().resource_id("space:iron_ore").unwrap();
    let dock = game.stores().balance(game.dock(), iron).unwrap();
    assert_eq!((dock.total, dock.capacity), (1_000, 6_000));
    let aboard = game.stores().balance(game.hold().inventory(), iron).unwrap();
    assert_eq!(aboard.total, 1_500);
    assert_eq!(game.hold().free_kg(game.stores()), 18_000);

    // La cargaison de départ se décharge comme une autre et rend sa place.
    let mass = Mass::from_kilograms(1_500).unwrap();
    assert_eq!(game.sell("space:iron_ore", mass).unwrap().credits, 180);
    assert_eq!(game.hold().free_kg(game.stores()), 19_500);
}

#[test]
fn cargo_may_fill_the_hold_but_not_exceed_it() {
    Content::load(&with_scenarios(&[&SCENARIO.replace("1500", "19500")])).unwrap();
    let found = errors(&with_scenarios(&[&SCENARIO.replace("1500", "20500")]));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("0.toml:10: cargo"), "{found:?}");
}

#[test]
fn scenario_errors_give_their_place() {
    for (from, to, expected) in [
        ("space:ecope", "space:ghost", "0.toml:3: ship"),
        ("space:belt", "space:void", "0.toml:4: system"),
        // Un astéroïde n'a pas de quai.
        ("space:sillage", "space:lot_7", "0.toml:5: station"),
        ("= 9000", "= 10001", "0.toml:6: propellant_kg"),
        ("hour_credits = 8", "hour_credits = 0", "0.toml:8: hour_credits"),
        ("payment = 500", "payment = 12001", "0.toml:7: money.payment"),
        ("goal = 3500", "goal = 0", "0.toml:7: money.goal"),
        (
            "credits_t = 120",
            "credits_t = -1",
            "0.toml:15: dock[0].credits_t",
        ),
        ("space:ice", "space:gold", "0.toml:10: cargo[0].material"),
        ("space:ice", "space:iron_ore", "0.toml:10: cargo[1].material"),
        ("= 500", "= 0", "0.toml:10: cargo[0].mass_kg"),
        (
            "capacity_kg = 6000",
            "capacity_kg = 0",
            "0.toml:13: dock[0].capacity_kg",
        ),
        (
            "initial_kg = 1000",
            "initial_kg = 6001",
            "0.toml:14: dock[0].initial_kg",
        ),
        (
            "initial_kg = 1000",
            "initial_t = 1",
            "0.toml:14: dock[0].initial_t",
        ),
        ("initial_kg = 1000", "", "0.toml:11: dock[0].initial_kg"),
        (
            "robots = []",
            "robots = [{ model = \"space:ghost\", credits = 9 }]",
            "0.toml:9: robots[0].model",
        ),
        (
            "robots = []",
            "robots = [{ model = \"space:worn_robot\", credits = 0 }]",
            "0.toml:9: robots[0].credits",
        ),
        ("[[dock]]", "[dock]", "0.toml:11: dock"),
        ("cargo = [", "cargo = [3, ", "0.toml:10: cargo[0]"),
    ] {
        let found = errors(&with_scenarios(&[&SCENARIO.replace(from, to)]));
        assert!(found[0].starts_with(expected), "{expected} / {found:?}");
    }
}

#[test]
fn a_mass_must_fit_the_stock_unit() {
    let mut sources = with_scenarios(&[&SCENARIO.replace("initial_kg = 1000", "initial_kg = 1001")]);
    for file in &mut sources.materials {
        // Le minerai de fer seulement.
        let iron = file.text.find("space:iron_ore").unwrap();
        let (before, after) = file.text.split_at(iron);
        file.text = format!("{before}{}", after.replacen("1_000_000", "2_000_000", 1));
    }
    let found = errors(&sources);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("0.toml:14: dock[0].initial_kg"), "{found:?}");
}

#[test]
fn duplicates_are_refused_and_broken_ships_do_not_cascade() {
    let found = errors(&with_scenarios(&[SCENARIO, SCENARIO]));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("1.toml:2: id"), "{found:?}");

    let mut sources = with_scenarios(&[SCENARIO]);
    sources.ships[0].text = String::new();
    assert!(errors(&sources).iter().all(|error| error.contains("ecope.toml")));
}
