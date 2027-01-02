//! Vente, achats, dette et fin de la mission.
#![allow(clippy::unwrap_used)]

use std::{path::Path, process::Command};

use deep_belt::{
    content::{Content, Sources},
    flight::FlightError,
    game::{Fact, Game},
    trade::{Outcome, Payment},
};
use simwright::{engine::SimTime, units::Mass};

const IRON: &str = "space:iron_ore";
const HOUR: u64 = 3_600_000_000_000;

fn content(changes: &[(&str, &str)]) -> Content {
    let mut sources = Sources::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))).unwrap();
    let text = &mut sources.scenarios[0].text;
    // Sans arrivage ni consommation : seuls les échanges du joueur changent le quai.
    text.truncate(text.find("# Arrivages au quai").unwrap());
    let kept = text.lines().filter(|line| !line.starts_with("hourly_use_kg"));
    *text = kept.map(|line| format!("{line}\n")).collect();
    for (from, to) in changes {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        *text = text.replace(from, to);
    }
    Content::load(&sources).unwrap()
}

/// Partie commencée à quai avec du fer en soute.
fn loaded(kilograms: u64, changes: &[(&str, &str)]) -> Content {
    let cargo = format!("cargo = [{{ material = \"space:iron_ore\", mass_kg = {kilograms} }}]");
    content(&[&[("cargo = []", cargo.as_str())], changes].concat())
}

fn game(content: &Content) -> Game<'_> {
    Game::new(content, content.scenario("space:first_trip").unwrap()).unwrap()
}

fn mass(kilograms: u64) -> Mass {
    Mass::from_kilograms(kilograms).unwrap()
}

/// Recette de docs/specs/mission.md, sans l'achat de l'orbite ni les frais de propulsion : 3 500 au lieu de 3 000.
#[test]
fn fifteen_tonnes_pay_the_overhaul_and_the_instalment() {
    let content = loaded(15_000, &[]);
    let mut game = game(&content);
    let sale = game.sell_all().unwrap().remove(0);
    assert_eq!((sale.mass_kg, sale.credits), (15_000, 1_800));
    assert_eq!(game.hold().loaded_kg(game.stores()), 0);
    game.overhaul().unwrap();
    assert_eq!(game.account().outcome(), Outcome::Running);
    game.pay().unwrap();
    assert_eq!((game.account().credits(), game.account().debt()), (3_500, 11_500));
    assert_eq!(game.account().outcome(), Outcome::Won);
    // Payer deux fois ne coûte rien de plus.
    game.overhaul().unwrap();
    game.pay().unwrap();
    assert_eq!(game.account().credits(), 3_500);
    assert_eq!(game.advance_to(SimTime(100 * HOUR)).unwrap(), []);
    // Dépenser ensuite n'annule pas la réussite.
    game.buy(IRON, mass(1_000)).unwrap();
    assert_eq!(
        (game.account().credits(), game.account().outcome()),
        (3_380, Outcome::Won)
    );
}

#[test]
fn a_full_dock_buys_only_what_fits() {
    let content = loaded(
        15_000,
        &[(
            "capacity_kg = 40_000\ninitial_kg = 10_000",
            "capacity_kg = 16_000\ninitial_kg = 10_000",
        )],
    );
    let mut game = game(&content);
    let sale = game.sell(IRON, mass(15_000)).unwrap();
    assert_eq!((sale.mass_kg, sale.credits), (6_000, 720));
    assert_eq!(game.hold().loaded_kg(game.stores()), 9_000);
    assert_eq!(game.sell_all(), Err(FlightError::NoBuyer));
    assert_eq!(game.account().credits(), 3_720);
}

#[test]
fn purchases_are_paid_and_never_exceed_the_account() {
    let content = content(&[
        ("credits = 3_000", "credits = 1_000"),
        ("propellant_kg = 10_000", "propellant_kg = 0"),
    ]);
    let mut game = game(&content);
    assert_eq!(
        game.buy(IRON, mass(9_000)),
        Err(FlightError::NoMoney { needed: 1_080 })
    );
    assert_eq!(game.buy(IRON, mass(6_000)).unwrap(), 720);
    assert_eq!(game.account().credits(), 280);
    // 280 crédits à 50 la tonne.
    assert_eq!(game.refuel().unwrap(), 5_600);
    assert_eq!((game.propellant_kg(), game.account().credits()), (5_600, 0));
    assert_eq!(game.refuel().unwrap(), 0);
    assert_eq!(game.overhaul(), Err(FlightError::NoMoney { needed: 800 }));
    assert!(!game.account().is_overhauled());
    // Le refus d'un transport ne coûte rien.
    assert_eq!(game.sell(IRON, mass(6_000)).unwrap().credits, 720);
    assert!(game.buy("space:titanium_ore", mass(1)).is_err());
    assert_eq!(game.account().credits(), 720);
}

#[test]
fn the_instalment_is_collected_at_its_date() {
    let content = content(&[]);
    for steps in [1, 777] {
        let mut game = game(&content);
        let mut facts = Vec::new();
        for step in 1..=steps {
            facts.extend(game.advance_to(SimTime(100 * HOUR / steps * step)).unwrap());
        }
        assert_eq!(facts, [(SimTime(96 * HOUR), Fact::Paid)]);
        assert_eq!((game.account().credits(), game.account().debt()), (2_500, 11_500));
        assert_eq!(game.account().outcome(), Outcome::Running);
    }
}

#[test]
fn a_missed_instalment_loses_the_mission() {
    let content = content(&[("credits = 3_000", "credits = 499")]);
    let mut game = game(&content);
    let facts = game.advance_to(SimTime(96 * HOUR)).unwrap();
    assert_eq!(facts, [(SimTime(96 * HOUR), Fact::Missed)]);
    assert_eq!(game.account().payment(), Payment::Missed);
    assert_eq!((game.account().credits(), game.account().debt()), (499, 12_000));
    assert_eq!(game.account().outcome(), Outcome::Lost);
    assert_eq!(game.pay(), Err(FlightError::Overdue));
}

#[test]
fn nothing_is_traded_far_from_the_dock() {
    let content = loaded(1_000, &[]);
    let mut game = game(&content);
    game.orbit().unwrap();
    assert!(!game.is_docked());
    assert_eq!(game.sell_all(), Err(FlightError::NotDocked));
    assert_eq!(game.buy(IRON, mass(1)), Err(FlightError::NotDocked));
    assert_eq!(game.overhaul(), Err(FlightError::NotDocked));
    assert_eq!(game.pay(), Err(FlightError::NotDocked));
}

/// La première mission, du quai au quai, avec les contenus livrés.
#[test]
fn the_first_mission_can_be_won_from_the_terminal() {
    let output = Command::new(env!("CARGO_BIN_EXE_deep-belt"))
        .args([
            "fly",
            "space:lot_7",
            "--goal",
            "cost",
            "--mine",
            IRON,
            "--home",
            "--lang",
            "fr",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{text}");
    assert!(
        text.contains("Vendu : 20000 kg de Minerai de fer pour 2400 crédits"),
        "{text}"
    );
    assert!(text.contains("Mission réussie"), "{text}");
}

/// Un achat juste avant l'échéance est payé avant elle : rien n'est livré gratuitement.
#[test]
fn a_purchase_at_the_last_moment_is_paid() {
    let content = content(&[("credits = 3_000", "credits = 1_000")]);
    let mut game = game(&content);
    game.advance_to(SimTime(96 * HOUR - 1)).unwrap();
    assert_eq!(game.buy(IRON, mass(6_000)).unwrap(), 720);
    assert_eq!(game.account().credits(), 280);
    assert_eq!(game.account().payment(), Payment::Missed);
}

#[test]
fn a_cargo_the_dock_does_not_trade_has_no_buyer() {
    let content = content(&[(
        "cargo = []",
        "cargo = [{ material = \"space:nickel_ore\", mass_kg = 500 }]",
    )]);
    let mut game = game(&content);
    assert_eq!(game.sell_all(), Err(FlightError::NoBuyer));
    assert_eq!(game.hold().loaded_kg(game.stores()), 500);
}

/// Rentrer à vide n'empêche ni de payer ni de voir le bilan.
#[test]
fn an_empty_return_still_pays_what_is_due() {
    let output = Command::new(env!("CARGO_BIN_EXE_deep-belt"))
        .args(["fly", "space:lot_7", "--goal", "cost", "--home", "--lang", "fr"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{text}");
    assert!(text.contains("rien à vendre"), "{text}");
    assert!(
        text.contains("Compte : 1700 crédits | Dette : 11500 crédits"),
        "{text}"
    );
    assert!(text.contains("Mission en cours"), "{text}");
}
