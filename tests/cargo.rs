//! Soute partagée entre les matériaux.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use deep_belt::{
    cargo::{CargoError, Hold},
    content::{Content, Sources},
};
use simwright::{
    resources::{InventoryId, Refusal, Stores},
    units::Mass,
};

const IRON: &str = "space:iron_ore";
const ICE: &str = "space:ice";

fn tonnes(value: u64) -> Mass {
    Mass::from_kilograms(value * 1000).unwrap()
}

/// Un quai qui contient 15 t de fer et de glace, avec 6 t de place pour le fer, et une soute vide.
fn setup() -> (Content, Stores, InventoryId, Hold) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/content");
    let content = Content::load(&Sources::read(Path::new(root)).unwrap()).unwrap();
    let mut stores = Stores::default();
    let dock = stores.add_inventory().unwrap();
    for (key, capacity) in [(IRON, 21_000), (ICE, 15_000)] {
        let id = content.catalog().resource_id(key).unwrap();
        stores.open(dock, id, capacity, 15_000).unwrap();
    }
    let hold = Hold::new(&mut stores, &content, content.ship("space:ecope").unwrap(), &[]).unwrap();
    (content, stores, dock, hold)
}

fn load(
    stores: &mut Stores,
    content: &Content,
    hold: &Hold,
    from: InventoryId,
    key: &str,
    mass: Mass,
) -> Result<(), CargoError> {
    let (line, to) = hold.loading(content, from, key, mass)?;
    Ok(stores.transfer(line, to)?)
}

fn unload(
    stores: &mut Stores,
    content: &Content,
    hold: &Hold,
    to: InventoryId,
    key: &str,
    mass: Mass,
) -> Result<(), CargoError> {
    let (line, to) = hold.unloading(content, to, key, mass)?;
    Ok(stores.transfer(line, to)?)
}

fn total(content: &Content, stores: &Stores, inventory: InventoryId, key: &str) -> u64 {
    let id = content.catalog().resource_id(key).unwrap();
    stores.balance(inventory, id).unwrap().total
}

#[test]
fn materials_share_the_same_room() {
    let (content, mut stores, dock, hold) = setup();
    assert_eq!(hold.free_kg(&stores), 20_000);
    load(&mut stores, &content, &hold, dock, IRON, tonnes(15)).unwrap();

    // 15 t de fer et 6 t de glace dépassent 20 t : rien ne bouge.
    let refused = load(&mut stores, &content, &hold, dock, ICE, tonnes(6));
    assert_eq!(refused, Err(CargoError::Full { free_kg: 5_000 }));
    assert_eq!(total(&content, &stores, dock, ICE), 15_000);
    assert_eq!(total(&content, &stores, hold.inventory(), ICE), 0);

    load(&mut stores, &content, &hold, dock, ICE, tonnes(5)).unwrap();
    assert_eq!(hold.free_kg(&stores), 0);
    assert_eq!(stores.pending(), 0);
}

#[test]
fn unloading_gives_the_room_back() {
    let (content, mut stores, dock, hold) = setup();
    load(&mut stores, &content, &hold, dock, IRON, tonnes(15)).unwrap();
    unload(&mut stores, &content, &hold, dock, IRON, tonnes(9)).unwrap();
    assert_eq!(hold.free_kg(&stores), 14_000);
    assert_eq!(total(&content, &stores, dock, IRON), 9_000);
    assert_eq!(total(&content, &stores, hold.inventory(), IRON), 6_000);

    let missing = unload(&mut stores, &content, &hold, dock, IRON, tonnes(7));
    assert!(matches!(
        missing,
        Err(CargoError::Stores(Refusal::NotEnoughStock { .. }))
    ));
    assert_eq!(hold.free_kg(&stores), 14_000);
}

#[test]
fn full_dock_keeps_the_cargo_on_board() {
    let (content, mut stores, dock, hold) = setup();
    let id = content.catalog().resource_id(IRON).unwrap();
    let small = stores.add_inventory().unwrap();
    stores.open(small, id, 6_000, 0).unwrap();
    load(&mut stores, &content, &hold, dock, IRON, tonnes(15)).unwrap();

    let refused = unload(&mut stores, &content, &hold, small, IRON, tonnes(15));
    assert!(matches!(
        refused,
        Err(CargoError::Stores(Refusal::NotEnoughRoom { room: 6_000, .. }))
    ));
    unload(&mut stores, &content, &hold, small, IRON, tonnes(6)).unwrap();
    assert_eq!(total(&content, &stores, hold.inventory(), IRON), 9_000);
    assert_eq!(hold.free_kg(&stores), 11_000);
}

#[test]
fn wrong_requests_are_refused() {
    let (content, mut stores, dock, hold) = setup();
    let refused = load(&mut stores, &content, &hold, dock, "space:gold", tonnes(1));
    assert_eq!(refused, Err(CargoError::UnknownMaterial("space:gold".to_owned())));
    let grams = Mass::from_grams(1).unwrap();
    assert_eq!(
        load(&mut stores, &content, &hold, dock, IRON, grams),
        Err(CargoError::Indivisible)
    );
    assert_eq!(hold.free_kg(&stores), 20_000);
}

#[test]
fn cargo_at_the_start_must_fit() {
    let (content, mut stores, ..) = setup();
    let ship = content.ship("space:ecope").unwrap();
    let cargo = |mass| [(IRON.to_owned(), tonnes(12)), (ICE.to_owned(), tonnes(mass))];
    let full = Hold::new(&mut stores, &content, ship, &cargo(8)).unwrap();
    assert_eq!((full.loaded_kg(&stores), full.free_kg(&stores)), (20_000, 0));
    assert!(Hold::new(&mut stores, &content, ship, &cargo(9)).is_err());
}
