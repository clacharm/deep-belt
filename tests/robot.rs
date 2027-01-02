//! Robot minier : trajets, batterie, usure, entretien et soute pleine.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use deep_belt::{
    content::{Content, Sources},
    flight::{FlightError, Goal},
    game::{Fact, Game},
    robot::{RobotNews, Task},
};
use simwright::{engine::SimTime, replay::Journal};

const LOT: &str = "space:lot_7";
const IRON: &str = "space:iron_ore";
const MINUTE: u64 = 60_000_000_000;

/// Les contenus livrés, avec des valeurs remplacées dans le fichier du robot ou du système.
fn content(changes: &[(&str, &str)]) -> Content {
    let mut sources = Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap();
    for (from, to) in changes {
        let files = [&mut sources.robots[0], &mut sources.systems[0]];
        let mut changed = 0;
        for file in files {
            changed += file.text.matches(from).count();
            file.text = file.text.replace(from, to);
        }
        assert_eq!(changed, 1, "{from}");
    }
    Content::load(&sources).unwrap()
}

/// Partie menée jusqu'au Lot 7, soute vide.
fn at_lot(content: &Content) -> Game<'_> {
    let mut game = Game::new(content, content.scenario("space:first_trip").unwrap()).unwrap();
    let plan = game.automatic(LOT, Goal::Time).unwrap().1;
    let arrival = plan.arrival;
    game.depart(plan).unwrap();
    game.advance_to(arrival).unwrap();
    game
}

/// Avance et rend les nouvelles du robot, avec leur minute depuis `start`.
fn news(game: &mut Game<'_>, start: SimTime, minutes: u64) -> Vec<(u64, RobotNews)> {
    let facts = game.advance_to(SimTime(start.0 + minutes * MINUTE)).unwrap();
    facts
        .into_iter()
        .filter_map(|(date, fact)| match fact {
            Fact::Robot(news) => Some(((date.0 - start.0) / MINUTE, news)),
            _ => None,
        })
        .collect()
}

fn loaded(game: &Game<'_>) -> u64 {
    game.hold().loaded_kg(game.stores())
}

#[test]
fn ore_moves_from_the_deposit_to_the_hold() {
    let content = content(&[]);
    let mut game = at_lot(&content);
    let (start, mass, propellant) = (game.now(), game.mass_kg(), game.propellant_kg());
    assert_eq!(game.deposits(), [(IRON, 400_000), ("space:ice", 30_000)]);
    game.mine(IRON).unwrap();
    // Le minerai arrive à la fin du trajet, pas avant.
    assert!(news(&mut game, start, 29).is_empty());
    assert_eq!((loaded(&game), game.deposits()[0].1), (0, 400_000));
    // La place du chargement attendu est déjà prise.
    let hold = game.hold();
    assert_eq!(
        (hold.capacity_kg(game.stores()), hold.free_kg(game.stores())),
        (20_000, 19_500)
    );
    assert!(game.robot().trip(game.engine()).is_some());
    news(&mut game, start, 91);
    assert_eq!((loaded(&game), game.deposits()[0].1), (1_500, 398_500));
    assert_eq!((game.robot().charge(), game.robot().wear()), (5, 3));
    assert_eq!(game.mass_kg() + propellant - game.propellant_kg(), mass + 1_500);
}

#[test]
fn an_empty_battery_makes_a_pause() {
    let content = content(&[]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(IRON).unwrap();
    // Huit trajets en quatre heures, puis deux heures de charge.
    news(&mut game, start, 241);
    assert_eq!((loaded(&game), game.robot().charge()), (4_000, 0));
    assert!(matches!(game.robot().task(), Task::Charging(_, Some(_))));
    news(&mut game, start, 359);
    assert_eq!(loaded(&game), 4_000);
    news(&mut game, start, 391);
    assert_eq!((loaded(&game), game.robot().charge()), (4_500, 7));
}

#[test]
fn a_worn_robot_breaks_without_losing_ore() {
    let content = content(&[("trips_before_failure = 30", "trips_before_failure = 5")]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(IRON).unwrap();
    assert_eq!(news(&mut game, start, 200), [(150, RobotNews::Broken)]);
    assert_eq!(loaded(&game), 2_500);
    assert_eq!(game.mine(IRON), Err(FlightError::RobotBroken));
    // La réparation dure huit heures.
    game.service_robot(game.now());
    assert_eq!(news(&mut game, start, 700), [(680, RobotNews::Serviced)]);
    assert_eq!(game.robot().wear(), 0);
    game.mine(IRON).unwrap();
}

#[test]
fn a_planned_service_avoids_the_failure() {
    let content = content(&[("trips_before_failure = 30", "trips_before_failure = 5")]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(IRON).unwrap();
    // Demandé au milieu du quatrième trajet : le robot le finit, puis l'entretien dure deux heures.
    game.service_robot(SimTime(start.0 + 100 * MINUTE));
    assert_eq!(news(&mut game, start, 250), [(240, RobotNews::Serviced)]);
    assert_eq!(game.robot().service_date(), None);
    // Il reprend ensuite son travail sans nouvel ordre.
    news(&mut game, start, 271);
    assert_eq!((loaded(&game), game.robot().wear()), (2_500, 1));
}

#[test]
fn a_full_hold_or_an_empty_deposit_stops_the_robot() {
    let content = content(&[
        ("battery_trips = 8", "battery_trips = 100"),
        ("trips_before_failure = 30", "trips_before_failure = 100"),
        ("mass_kg = 400_000", "mass_kg = 1_200"),
    ]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(IRON).unwrap();
    assert_eq!(news(&mut game, start, 200), [(60, RobotNews::Exhausted)]);
    assert_eq!((loaded(&game), game.deposits()[0].1), (1_000, 200));
    // Le reste de la soute se remplit de glace : 38 trajets.
    let start = game.now();
    game.mine("space:ice").unwrap();
    let found = news(&mut game, start, 3_000);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, RobotNews::HoldFull);
    assert_eq!((loaded(&game), game.hold().free_kg(game.stores())), (20_000, 0));
}

#[test]
fn the_ship_waits_for_its_robot() {
    let content = content(&[]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(IRON).unwrap();
    assert_eq!(game.mine(IRON), Err(FlightError::RobotOut));
    news(&mut game, start, 10);
    let home = game
        .automatic("space:sillage", Goal::Cost(game.prices()))
        .unwrap()
        .1;
    assert_eq!(game.depart(home), Err(FlightError::RobotOut));
    game.recall().unwrap();
    assert_eq!(news(&mut game, start, 40), [(30, RobotNews::Back)]);
    assert_eq!(loaded(&game), 500);
    let home = game
        .automatic("space:sillage", Goal::Cost(game.prices()))
        .unwrap()
        .1;
    let arrival = home.arrival;
    game.depart(home).unwrap();
    assert_eq!(game.mine(IRON), Err(FlightError::NoDeposit));
    game.advance_to(arrival).unwrap();
    // Rechargé en route, et resté à bord.
    assert_eq!((game.robot().task(), game.robot().charge()), (Task::Idle, 8));
    assert_eq!(loaded(&game), 500);
    game.unload(IRON, simwright::units::Mass::from_kilograms(500).unwrap())
        .unwrap();
}

/// Le rythme d'affichage ne change rien, et le journal redonne les mêmes stocks.
#[test]
fn mining_is_reproducible() {
    let content = content(&[]);
    let play = |steps: u64| {
        let mut game = at_lot(&content);
        let start = game.now().0;
        game.mine(IRON).unwrap();
        game.service_robot(SimTime(start + 400 * MINUTE));
        let mut facts = Vec::new();
        for step in 1..=steps {
            facts.extend(
                game.advance_to(SimTime(start + 3_000 * MINUTE / steps * step))
                    .unwrap(),
            );
        }
        (facts, loaded(&game), game.propellant_kg(), game)
    };
    let (direct, often) = (play(1), play(1_000));
    assert_eq!((&direct.0, direct.1, direct.2), (&often.0, often.1, often.2));
    assert!(direct.1 > 10_000);
    let text = direct.3.journal().save(content.catalog()).unwrap();
    let journal = Journal::load(&text, content.catalog()).unwrap();
    let replayed = journal.replay(|_, _| {}).unwrap();
    assert!(replayed.same_world(direct.3.engine()));
}
