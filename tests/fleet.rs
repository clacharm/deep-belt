//! Plusieurs robots : achat, travail en même temps et ordres séparés.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use deep_belt::{
    content::{Content, Sources},
    flight::{FlightError, Goal},
    game::{Fact, Game},
    robot::{RobotNews, Task},
};
use simwright::{engine::SimTime, replay::Journal};

const IRON: &str = "space:iron_ore";
const HOUR: u64 = 3_600_000_000_000;

fn content(changes: &[(&str, &str)]) -> Content {
    let mut sources = Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap();
    for (from, to) in changes {
        let files = [
            &mut sources.ships[0],
            &mut sources.scenarios[0],
            &mut sources.robots[0],
        ];
        let mut changed = 0;
        for file in files {
            changed += file.text.matches(from).count();
            file.text = file.text.replace(from, to);
        }
        assert_eq!(changed, 1, "{from}");
    }
    Content::load(&sources).unwrap()
}

fn docked(content: &Content) -> Game<'_> {
    Game::new(content, content.scenario("space:first_trip").unwrap()).unwrap()
}

/// Achète des robots d'occasion, puis vole jusqu'au Lot 7.
fn at_lot(content: &Content, bought: usize) -> Game<'_> {
    let mut game = docked(content);
    for _ in 0..bought {
        game.buy_robot(0).unwrap();
    }
    let plan = game.automatic("space:lot_7", Goal::Time).unwrap().1;
    let arrival = plan.arrival;
    game.depart(plan).unwrap();
    game.advance_to(arrival).unwrap();
    game
}

fn loaded(game: &Game<'_>) -> u64 {
    game.hold().loaded_kg(game.stores())
}

/// Heures pour remplir la soute, robots en panne réparés aussitôt.
fn filling_hours(bought: usize) -> u64 {
    let content = content(&[]);
    let mut game = at_lot(&content, bought);
    let start = game.now().0;
    for robot in 0..=bought {
        game.mine(robot, IRON).unwrap();
    }
    for hour in 1..200 {
        for (_, fact) in game.advance_to(SimTime(start + hour * HOUR)).unwrap() {
            if let Fact::Robot(robot, RobotNews::Broken) = fact {
                game.service_robot(robot, game.now()).unwrap();
            }
        }
        // La soute ne déborde jamais, même avec plusieurs robots en route.
        assert!(loaded(&game) <= 20_000);
        if loaded(&game) == 20_000 {
            return hour;
        }
    }
    panic!("la soute reste incomplète");
}

#[test]
fn more_robots_fill_the_hold_faster() {
    let (one, two, three) = (filling_hours(0), filling_hours(1), filling_hours(2));
    // Deux robots finissent avant la panne : plus de deux fois plus vite.
    assert!(two * 2 < one, "{one} {two}");
    assert!(three < two, "{two} {three}");
}

#[test]
fn a_robot_is_paid_and_takes_a_bay() {
    let content = content(&[
        ("robot_bays = 3", "robot_bays = 2"),
        ("\ncredits = 3_000", "\ncredits = 3_600"),
    ]);
    let mut game = docked(&content);
    let mass = game.mass_kg();
    assert_eq!(game.buy_robot(7), Err(FlightError::UnknownRobot));
    assert_eq!(game.buy_robot(2).unwrap(), 2_600);
    assert_eq!(
        (game.account().credits(), game.robots().len(), game.offers().len()),
        (1_000, 2, 2)
    );
    // Le robot arrive avec ses pièces de rechange.
    assert_eq!(game.mass_kg(), mass + 2_600 + 400);
    assert_eq!(game.robots()[1].task(game.engine()), Task::Idle);
    assert_eq!(game.buy_robot(0), Err(FlightError::NoBay));
    assert_eq!(game.account().credits(), 1_000);
    game.orbit().unwrap();
    assert_eq!(game.buy_robot(0), Err(FlightError::NotDocked));
}

#[test]
fn a_robot_too_expensive_stays_at_the_dock() {
    let content = content(&[("\ncredits = 3_000", "\ncredits = 899")]);
    let mut game = docked(&content);
    assert_eq!(game.buy_robot(0), Err(FlightError::NoMoney { needed: 900 }));
    assert_eq!(
        (game.account().credits(), game.robots().len(), game.offers().len()),
        (899, 1, 3)
    );
    assert_eq!(game.mine(1, IRON), Err(FlightError::UnknownRobot));
}

/// Chaque robot garde ses ordres, son usure et ses nouvelles.
#[test]
fn robots_obey_separately() {
    let content = content(&[]);
    let mut game = at_lot(&content, 1);
    let start = game.now().0;
    game.mine(0, IRON).unwrap();
    game.mine(1, "space:ice").unwrap();
    game.service_robot(1, SimTime(start + HOUR + HOUR / 4)).unwrap();
    // Rappelé pendant son premier trajet.
    game.advance_to(SimTime(start + HOUR / 10)).unwrap();
    game.recall(0).unwrap();
    let facts = game.advance_to(SimTime(start + 4 * HOUR)).unwrap();
    let news: Vec<_> = facts
        .iter()
        .filter_map(|(_, fact)| match fact {
            Fact::Robot(robot, news) => Some((*robot, *news)),
            _ => None,
        })
        .collect();
    assert_eq!(news, [(0, RobotNews::Back), (1, RobotNews::Serviced)]);
    let wear: Vec<_> = game
        .robots()
        .iter()
        .map(|robot| robot.wear(game.engine()))
        .collect();
    assert_eq!(wear[0], 1);
    assert_eq!(game.site_of(&game.robots()[1]).unwrap().material, "space:ice");
    // Le vaisseau attend celui qui est dehors.
    let home = game
        .automatic("space:sillage", Goal::Cost(game.prices()))
        .unwrap()
        .1;
    assert_eq!(game.depart(home), Err(FlightError::RobotOut));
}

/// Le rythme des appels ne change rien, et le journal redonne les mêmes stocks.
#[test]
fn a_fleet_is_reproducible() {
    let content = content(&[]);
    let play = |steps: u64| {
        let mut game = at_lot(&content, 2);
        let start = game.now().0;
        for robot in 0..3 {
            game.mine(robot, IRON).unwrap();
        }
        game.service_robot(2, SimTime(start + 3 * HOUR)).unwrap();
        let mut facts = Vec::new();
        for step in 1..=steps {
            facts.extend(
                game.advance_to(SimTime(start + 50 * HOUR / steps * step))
                    .unwrap(),
            );
        }
        (facts, loaded(&game), game)
    };
    let (direct, often) = (play(1), play(1_000));
    assert_eq!((&direct.0, direct.1), (&often.0, often.1));
    assert_eq!(direct.1, 20_000);
    let text = direct.2.journal().save(content.catalog()).unwrap();
    let journal = Journal::load(&text, content.catalog()).unwrap();
    let replayed = journal.replay(|_, _| {}).unwrap();
    assert!(replayed.same_world(direct.2.engine()));
}

#[test]
fn every_robot_gets_its_spare_parts_back() {
    let content = content(&[]);
    let mut game = docked(&content);
    game.buy_robot(0).unwrap();
    for robot in 0..2 {
        game.service_robot(robot, game.now()).unwrap();
    }
    game.advance_to(SimTime(3 * HOUR)).unwrap();
    assert_eq!(game.restock_parts().unwrap(), 40);
    // 40 kg à 2 000 crédits la tonne.
    assert_eq!(game.account().credits(), 3_000 - 900 - 80);
}
