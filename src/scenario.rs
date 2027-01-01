//! Conditions de départ d'une partie, lues dans un fichier, et création de la partie.

use std::collections::BTreeSet;

use simwright::{
    content::{Diagnostic, Problem},
    engine::{Engine, SimDuration},
    resources::InventoryId,
    units::Mass,
};

use crate::{
    cargo::{self, CargoError, Hold},
    content::{Content, Source},
    reader::{Fields, Reader, key, kilograms},
};

const POSITIVE: &str = "a positive whole number of kilograms";

/// Stock d'un matériau au quai, au départ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockStock {
    pub material: String,
    pub capacity: Mass,
    pub initial: Mass,
}

/// Scénario validé : ses références existent et sa cargaison tient en soute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    /// Identifiant stable, aussi clé du nom affiché.
    pub key: String,
    /// Identifiant du vaisseau du joueur.
    pub ship: String,
    /// Cargaison de départ.
    pub cargo: Vec<(String, Mass)>,
    /// Stocks du quai.
    pub dock: Vec<DockStock>,
}

/// Rend le scénario et la ligne de son identifiant.
///
/// Sans `content`, les références ne sont pas contrôlées : leurs propres fichiers sont déjà en erreur.
pub(crate) fn read(
    source: &Source,
    content: Option<&Content>,
    errors: &mut Vec<Diagnostic>,
) -> Option<(Scenario, usize)> {
    let before = errors.len();
    let mut reader = Reader::new(source, errors);
    let table = reader.parse()?;
    let root = reader.root(&table, &["schema_version", "id", "ship", "cargo", "dock"]);
    let id = reader.read(&root, "id", "space:name", key);
    let ship = reader.read(&root, "ship", "the id of a ship", |value| {
        key(value).filter(|key| content.is_none_or(|content| content.ship(key).is_some()))
    });

    let mut cargo = Vec::new();
    let mut seen = BTreeSet::new();
    let mut loaded = Some(Mass::from_milligrams(0));
    let mut last_line = root.line;
    for item in reader.list(&root, "cargo", &["material", "mass_kg"]) {
        let material = material(&mut reader, &item, content, &mut seen);
        let mass = mass(
            &mut reader,
            &item,
            "mass_kg",
            POSITIVE,
            1,
            material.as_deref(),
            content,
        );
        last_line = item.line;
        if let (Some(material), Some((mass, _))) = (material, mass) {
            loaded = loaded.and_then(|loaded| loaded.checked_add(mass));
            cargo.push((material, mass));
        }
    }
    let capacity = content
        .zip(ship.as_ref())
        .and_then(|(content, (ship, _))| content.ship(ship))
        .map(|ship| ship.cargo_capacity);
    if capacity.is_some_and(|capacity| loaded.is_none_or(|loaded| loaded > capacity)) {
        let problem = Problem::Expected("a total mass within the cargo capacity of the ship");
        reader.report(last_line, "cargo", problem);
    }

    let mut dock = Vec::new();
    let mut seen = BTreeSet::new();
    for item in reader.list(&root, "dock", &["material", "capacity_kg", "initial_kg"]) {
        let material = material(&mut reader, &item, content, &mut seen);
        let name = material.as_deref();
        let capacity = mass(&mut reader, &item, "capacity_kg", POSITIVE, 1, name, content);
        let whole = "a whole number of kilograms";
        let initial = mass(&mut reader, &item, "initial_kg", whole, 0, name, content);
        if let (Some(material), Some((capacity, _)), Some((initial, line))) = (material, capacity, initial) {
            if initial > capacity {
                reader.report(
                    line,
                    &item.at("initial_kg"),
                    Problem::Expected("at most capacity_kg"),
                );
            }
            dock.push(DockStock {
                material,
                capacity,
                initial,
            });
        }
    }

    if errors.len() > before {
        return None;
    }
    let (key, line) = id?;
    let (ship, _) = ship?;
    Some((
        Scenario {
            key,
            ship,
            cargo,
            dock,
        },
        line,
    ))
}

/// Lit un matériau connu, cité une seule fois dans la liste.
fn material(
    reader: &mut Reader<'_>,
    item: &Fields<'_, '_>,
    content: Option<&Content>,
    seen: &mut BTreeSet<String>,
) -> Option<String> {
    let (material, line) = reader.read(item, "material", "space:name", key)?;
    if content.is_some_and(|content| cargo::material_id(content, &material).is_err()) {
        reader.report(line, &item.at("material"), Problem::UnknownResource(material));
        return None;
    }
    if !seen.insert(material.clone()) {
        let problem = Problem::Expected("each material once");
        reader.report(line, &item.at("material"), problem);
        return None;
    }
    Some(material)
}

/// Lit une masse d'au moins `minimum` kilogrammes, entière dans l'unité de stock du matériau.
fn mass(
    reader: &mut Reader<'_>,
    item: &Fields<'_, '_>,
    name: &str,
    expected: &'static str,
    minimum: u64,
    material: Option<&str>,
    content: Option<&Content>,
) -> Option<(Mass, usize)> {
    let (mass, line) = reader.read(item, name, expected, |value| {
        kilograms(value).filter(|mass| Mass::from_kilograms(minimum).is_some_and(|minimum| *mass >= minimum))
    })?;
    if let (Some(material), Some(content)) = (material, content) {
        let whole = cargo::material_id(content, material).and_then(|id| cargo::amount(content, id, mass));
        if whole.is_err() {
            let problem = Problem::Expected("a multiple of the stock unit of the material");
            reader.report(line, &item.at(name), problem);
            return None;
        }
    }
    Some((mass, line))
}

/// Partie en cours.
#[derive(Debug)]
pub struct Game {
    pub engine: Engine,
    /// Stocks du quai.
    pub dock: InventoryId,
    /// Soute du vaisseau du joueur.
    pub hold: Hold,
}

impl Game {
    /// Crée une partie à la date zéro. Le même scénario donne toujours le même état.
    ///
    /// # Errors
    /// Refuse un scénario qui ne vient pas de `content`.
    pub fn new(content: &Content, scenario: &Scenario) -> Result<Self, CargoError> {
        let ship = content
            .ship(&scenario.ship)
            .ok_or_else(|| CargoError::UnknownShip(scenario.ship.clone()))?;
        let mut engine = Engine::new(SimDuration::from_secs(60).ok_or(CargoError::Indivisible)?);
        let stores = engine.stores_mut();
        let dock = stores.add_inventory()?;
        for stock in &scenario.dock {
            let id = cargo::material_id(content, &stock.material)?;
            let capacity = cargo::amount(content, id, stock.capacity)?;
            stores.open(dock, id, capacity, cargo::amount(content, id, stock.initial)?)?;
        }
        let hold = Hold::new(stores, content, ship, &scenario.cargo)?;
        Ok(Self { engine, dock, hold })
    }
}
