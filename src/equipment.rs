//! Équipements remplaçables d'un vaisseau : moteur, réservoir, couchettes et robot minier.

use simwright::{content::Diagnostic, units::Mass};

use crate::{
    content::Source,
    reader::{Reader, key, kilograms, positive},
};

/// Accélération de la pesanteur terrestre normale, en m/s².
pub const STANDARD_GRAVITY: f64 = 9.806_65;

const POSITIVE: &str = "a positive whole number of kilograms";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engine {
    /// Identifiant stable, aussi clé du nom affiché.
    pub key: String,
    pub mass: Mass,
    /// Poussée maximale, en newtons.
    pub thrust_n: u64,
    /// Vitesse d'éjection, en m/s.
    pub exhaust_m_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tank {
    /// Identifiant stable, aussi clé du nom affiché.
    pub key: String,
    /// Masse du réservoir vide.
    pub mass: Mass,
    pub capacity: Mass,
}

/// Couchettes de l'équipage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Couch {
    /// Identifiant stable, aussi clé du nom affiché.
    pub key: String,
    pub mass: Mass,
    /// Accélération supportée longtemps, en millièmes de la pesanteur terrestre.
    pub sustained_milli_g: u64,
}

impl Couch {
    /// Accélération supportée longtemps, en m/s².
    #[must_use]
    pub fn limit(&self) -> f64 {
        self.sustained_milli_g as f64 * STANDARD_GRAVITY / 1000.0
    }
}

/// Modèle de robot minier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RobotModel {
    /// Identifiant stable, aussi clé du nom affiché.
    pub key: String,
    pub mass: Mass,
    /// Minerai rapporté à chaque trajet.
    pub load: Mass,
    /// Durée d'un aller-retour, extraction comprise.
    pub trip_minutes: u64,
    /// Trajets possibles avec une batterie pleine.
    pub battery_trips: u64,
    /// Durée d'une recharge complète.
    pub charge_minutes: u64,
    /// Trajets possibles entre deux entretiens.
    pub trips_before_failure: u64,
    pub service_minutes: u64,
    /// Durée de la réparation après une panne.
    pub repair_minutes: u64,
}

fn some_mass(value: &toml::de::DeValue<'_>) -> Option<Mass> {
    kilograms(value).filter(|mass| mass.milligrams() > 0)
}

pub(crate) fn read_engine(source: &Source, errors: &mut Vec<Diagnostic>) -> Option<(Engine, usize)> {
    let mut reader = Reader::new(source, errors);
    let table = reader.parse()?;
    let allowed = ["schema_version", "id", "mass_kg", "thrust_n", "exhaust_m_s"];
    let root = reader.root(&table, &allowed);
    let id = reader.read(&root, "id", "space:name", key);
    let mass = reader.read(&root, "mass_kg", POSITIVE, some_mass);
    let thrust = reader.read(&root, "thrust_n", "a positive whole number of newtons", positive);
    let speed = "a positive whole number of metres per second";
    let exhaust = reader.read(&root, "exhaust_m_s", speed, positive);
    let (key, line) = id?;
    let engine = Engine {
        key,
        mass: mass?.0,
        thrust_n: thrust?.0,
        exhaust_m_s: exhaust?.0,
    };
    Some((engine, line))
}

pub(crate) fn read_tank(source: &Source, errors: &mut Vec<Diagnostic>) -> Option<(Tank, usize)> {
    let mut reader = Reader::new(source, errors);
    let table = reader.parse()?;
    let root = reader.root(&table, &["schema_version", "id", "mass_kg", "propellant_kg"]);
    let id = reader.read(&root, "id", "space:name", key);
    let mass = reader.read(&root, "mass_kg", POSITIVE, some_mass);
    let capacity = reader.read(&root, "propellant_kg", POSITIVE, some_mass);
    let (key, line) = id?;
    let tank = Tank {
        key,
        mass: mass?.0,
        capacity: capacity?.0,
    };
    Some((tank, line))
}

pub(crate) fn read_couch(source: &Source, errors: &mut Vec<Diagnostic>) -> Option<(Couch, usize)> {
    let mut reader = Reader::new(source, errors);
    let table = reader.parse()?;
    let root = reader.root(&table, &["schema_version", "id", "mass_kg", "sustained_milli_g"]);
    let id = reader.read(&root, "id", "space:name", key);
    let mass = reader.read(&root, "mass_kg", POSITIVE, some_mass);
    let sustained = reader.read(&root, "sustained_milli_g", "a positive whole number", positive);
    let (key, line) = id?;
    let couch = Couch {
        key,
        mass: mass?.0,
        sustained_milli_g: sustained?.0,
    };
    Some((couch, line))
}

pub(crate) fn read_robot(source: &Source, errors: &mut Vec<Diagnostic>) -> Option<(RobotModel, usize)> {
    let mut reader = Reader::new(source, errors);
    let table = reader.parse()?;
    let allowed = [
        "schema_version",
        "id",
        "mass_kg",
        "load_kg",
        "trip_minutes",
        "battery_trips",
        "charge_minutes",
        "trips_before_failure",
        "service_minutes",
        "repair_minutes",
    ];
    let root = reader.root(&table, &allowed);
    let id = reader.read(&root, "id", "space:name", key);
    let mass = reader.read(&root, "mass_kg", POSITIVE, some_mass);
    let load = reader.read(&root, "load_kg", POSITIVE, some_mass);
    // Un million : près de deux ans en minutes, et aucun dépassement dans les calculs de durée.
    let mut count = |name| {
        reader.read(&root, name, "a whole number from 1 to 1000000", |value| {
            positive(value).filter(|number| *number <= 1_000_000)
        })
    };
    let trip = count("trip_minutes");
    let battery = count("battery_trips");
    let charge = count("charge_minutes");
    let failure = count("trips_before_failure");
    let service = count("service_minutes");
    let repair = count("repair_minutes");
    let (key, line) = id?;
    let robot = RobotModel {
        key,
        mass: mass?.0,
        load: load?.0,
        trip_minutes: trip?.0,
        battery_trips: battery?.0,
        charge_minutes: charge?.0,
        trips_before_failure: failure?.0,
        service_minutes: service?.0,
        repair_minutes: repair?.0,
    };
    Some((robot, line))
}
