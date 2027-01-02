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
            Fact::Robot(0, news) => Some(((date.0 - start.0) / MINUTE, news)),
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
    game.mine(0, IRON).unwrap();
    // Le minerai arrive à la fin du trajet, pas avant.
    assert!(news(&mut game, start, 29).is_empty());
    assert_eq!((loaded(&game), game.deposits()[0].1), (0, 400_000));
    // La place du chargement attendu est déjà prise.
    let hold = game.hold();
    assert_eq!(
        (hold.capacity_kg(game.stores()), hold.free_kg(game.stores())),
        (20_000, 19_500)
    );
    assert!(game.robots()[0].trip(game.engine()).is_some());
    news(&mut game, start, 91);
    assert_eq!((loaded(&game), game.deposits()[0].1), (1_500, 398_500));
    assert_eq!(
        (
            game.robots()[0].charge(game.engine()),
            game.robots()[0].wear(game.engine())
        ),
        (4, 3)
    );
    assert_eq!(game.mass_kg() + propellant - game.propellant_kg(), mass + 1_500);
}

#[test]
fn an_empty_battery_makes_a_pause() {
    let content = content(&[]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(0, IRON).unwrap();
    // Huit trajets en quatre heures, puis deux heures de charge.
    news(&mut game, start, 241);
    assert_eq!(
        (loaded(&game), game.robots()[0].charge(game.engine())),
        (4_000, 0)
    );
    assert!(matches!(game.robots()[0].task(game.engine()), Task::Charging(_)));
    assert!(game.robots()[0].site().is_some());
    news(&mut game, start, 359);
    assert_eq!(loaded(&game), 4_000);
    news(&mut game, start, 391);
    assert_eq!(
        (loaded(&game), game.robots()[0].charge(game.engine())),
        (4_500, 6)
    );
}

#[test]
fn a_worn_robot_breaks_without_losing_ore() {
    let content = content(&[("trips_before_failure = 30", "trips_before_failure = 5")]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(0, IRON).unwrap();
    assert_eq!(news(&mut game, start, 200), [(150, RobotNews::Broken)]);
    assert_eq!(loaded(&game), 2_500);
    assert_eq!(game.mine(0, IRON), Err(FlightError::RobotBroken));
    // La réparation dure huit heures et use 80 kg de pièces.
    let mass = game.mass_kg() + 10_000 - game.propellant_kg();
    game.service_robot(0, game.now()).unwrap();
    assert_eq!(news(&mut game, start, 700), [(680, RobotNews::Serviced)]);
    assert_eq!(game.robots()[0].parts_kg(game.stores()), 120);
    // Il a repris sa mission sans nouvel ordre : un demi-trajet plus tard, rien de plus en soute.
    assert_eq!((game.robots()[0].wear(game.engine()), loaded(&game)), (0, 2_500));
    assert_eq!(game.mass_kg() + 10_000 - game.propellant_kg(), mass - 80);
    news(&mut game, start, 711);
    assert_eq!(loaded(&game), 3_000);
}

#[test]
fn a_planned_service_avoids_the_failure() {
    let content = content(&[("trips_before_failure = 30", "trips_before_failure = 5")]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(0, IRON).unwrap();
    // Demandé au milieu du quatrième trajet : le robot le finit, puis l'entretien dure deux heures.
    game.service_robot(0, SimTime(start.0 + 100 * MINUTE)).unwrap();
    assert_eq!(news(&mut game, start, 250), [(240, RobotNews::Serviced)]);
    assert_eq!(game.robots()[0].service_date(), None);
    // Il reprend ensuite son travail sans nouvel ordre.
    news(&mut game, start, 271);
    assert_eq!((loaded(&game), game.robots()[0].wear(game.engine())), (2_500, 1));
}

#[test]
fn a_full_hold_or_an_empty_deposit_stops_the_robot() {
    let content = content(&[
        ("battery_wh = 8_000", "battery_wh = 100_000"),
        ("trips_before_failure = 30", "trips_before_failure = 100"),
        ("mass_kg = 400_000", "mass_kg = 1_200"),
    ]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(0, IRON).unwrap();
    assert_eq!(news(&mut game, start, 200), [(60, RobotNews::Exhausted)]);
    assert_eq!((loaded(&game), game.deposits()[0].1), (1_000, 200));
    // Le reste de la soute se remplit de glace : 38 trajets.
    let start = game.now();
    game.mine(0, "space:ice").unwrap();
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
    game.mine(0, IRON).unwrap();
    assert_eq!(game.mine(0, IRON), Err(FlightError::RobotOut));
    news(&mut game, start, 10);
    let home = game
        .automatic("space:sillage", Goal::Cost(game.prices()))
        .unwrap()
        .1;
    assert_eq!(game.depart(home), Err(FlightError::RobotOut));
    game.recall(0).unwrap();
    assert_eq!(news(&mut game, start, 40), [(30, RobotNews::Back)]);
    assert_eq!(loaded(&game), 500);
    let home = game
        .automatic("space:sillage", Goal::Cost(game.prices()))
        .unwrap()
        .1;
    let arrival = home.arrival;
    game.depart(home).unwrap();
    assert_eq!(game.mine(0, IRON), Err(FlightError::NoDeposit));
    game.advance_to(arrival).unwrap();
    // Rechargé en route, et resté à bord.
    assert_eq!(
        (
            game.robots()[0].task(game.engine()),
            game.robots()[0].charge(game.engine())
        ),
        (Task::Idle, 8)
    );
    assert_eq!(loaded(&game), 500);
    game.sell(IRON, simwright::units::Mass::from_kilograms(500).unwrap())
        .unwrap();
}

/// Le rythme d'affichage ne change rien, et le journal redonne les mêmes stocks.
#[test]
fn mining_is_reproducible() {
    let content = content(&[]);
    let play = |steps: u64| {
        let mut game = at_lot(&content);
        let start = game.now().0;
        game.mine(0, IRON).unwrap();
        game.service_robot(0, SimTime(start + 400 * MINUTE)).unwrap();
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

#[test]
fn spare_parts_run_out_and_come_back_at_the_dock() {
    let content = content(&[
        ("trips_before_failure = 30", "trips_before_failure = 2"),
        ("parts_kg = 200", "parts_kg = 100"),
    ]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(0, IRON).unwrap();
    assert_eq!(news(&mut game, start, 100), [(60, RobotNews::Broken)]);
    game.service_robot(0, game.now()).unwrap();
    // Réparé à 580 minutes, le robot repart et tombe de nouveau en panne.
    assert_eq!(
        news(&mut game, start, 700),
        [(580, RobotNews::Serviced), (640, RobotNews::Broken)]
    );
    assert_eq!(game.robots()[0].task(game.engine()), Task::Broken);
    assert_eq!(
        game.service_robot(0, game.now()),
        Err(FlightError::NoParts { needed_kg: 80 })
    );
    // Un robot en panne est à bord : le vaisseau peut rentrer.
    let home = game
        .automatic("space:sillage", Goal::Cost(game.prices()))
        .unwrap()
        .1;
    let arrival = home.arrival;
    game.depart(home).unwrap();
    assert_eq!(game.restock_parts(), Err(FlightError::NotDocked));
    game.advance_to(arrival).unwrap();
    assert_eq!(game.restock_parts().unwrap(), 80);
    assert_eq!(game.restock_parts().unwrap(), 0);
    game.service_robot(0, game.now()).unwrap();
}

/// Une panne survenue entre la demande et l'entretien coûte plus de pièces : le robot les attend.
#[test]
fn a_late_service_becomes_a_repair() {
    let content = content(&[
        ("trips_before_failure = 30", "trips_before_failure = 2"),
        ("parts_kg = 200", "parts_kg = 90"),
    ]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(0, IRON).unwrap();
    game.service_robot(0, SimTime(start.0 + 10 * MINUTE)).unwrap();
    assert_eq!(news(&mut game, start, 151), [(150, RobotNews::Serviced)]);
    assert_eq!(game.robots()[0].parts_kg(game.stores()), 70);
    // Demande pendant le dernier trajet avant la limite : 80 kg nécessaires, 70 à bord.
    game.service_robot(0, SimTime(start.0 + 200 * MINUTE)).unwrap();
    let found = news(&mut game, start, 400);
    assert!(found.contains(&(210, RobotNews::NoParts)), "{found:?}");
    assert_eq!(loaded(&game), 1_500);
}

/// Le même robot passe d'un minerai à l'autre avec son usure et sa batterie.
#[test]
fn a_robot_keeps_its_wear_from_one_ore_to_another() {
    let content = content(&[]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(0, IRON).unwrap();
    news(&mut game, start, 10);
    game.recall(0).unwrap();
    news(&mut game, start, 60);
    game.mine(0, "space:ice").unwrap();
    news(&mut game, start, 120);
    assert_eq!(game.robots()[0].wear(game.engine()), 2);
    let left: Vec<u64> = game.deposits().into_iter().map(|(_, left)| left).collect();
    assert_eq!(left, [399_500, 29_500]);
}

/// Le robot voit que le gisement est vide avant de se charger pour rien.
#[test]
fn the_end_of_the_mission_is_known_before_a_charge() {
    let content = content(&[("mass_kg = 400_000", "mass_kg = 4_000")]);
    let mut game = at_lot(&content);
    let start = game.now();
    game.mine(0, IRON).unwrap();
    assert_eq!(news(&mut game, start, 250), [(240, RobotNews::Exhausted)]);
    assert!(matches!(game.robots()[0].task(game.engine()), Task::Charging(_)));
    assert_eq!(game.mine(0, IRON), Err(FlightError::NoDeposit));
}
