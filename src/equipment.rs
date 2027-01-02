//! Équipements remplaçables d'un vaisseau : moteur, réservoir, couchettes et robot minier.

use std::num::NonZeroU64;

use simwright::{
    content::{Diagnostic, Problem},
    engine::SimDuration,
    units::{Energy, Mass, Power},
};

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
    /// Masse sans les pièces de rechange.
    pub mass: Mass,
    /// Minerai rapporté à chaque trajet.
    pub load: Mass,
    /// Durée d'un aller-retour, extraction comprise.
    pub trip: SimDuration,
    /// Puissance utilisée pendant un trajet.
    pub trip_power: Power,
    /// Énergie de la batterie pleine : au moins un trajet.
    pub battery: Energy,
    /// Puissance de la recharge à bord.
    pub charge_power: Power,
    /// Trajets possibles entre deux entretiens.
    pub trips_before_failure: NonZeroU64,
    pub service: Upkeep,
    /// Réparation après une panne.
    pub repair: Upkeep,
    /// Réserve de pièces de rechange, pleine au départ.
    pub parts: Mass,
}

/// Durée d'un entretien et pièces qu'il use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Upkeep {
    pub duration: SimDuration,
    pub parts: Mass,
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
    let before = errors.len();
    let mut reader = Reader::new(source, errors);
    let table = reader.parse()?;
    let allowed = [
        "schema_version",
        "id",
        "mass_kg",
        "load_kg",
        "trip_minutes",
        "trip_w",
        "battery_wh",
        "charge_w",
        "trips_before_failure",
        "service_minutes",
        "service_parts_kg",
        "repair_minutes",
        "repair_parts_kg",
        "parts_kg",
    ];
    let root = reader.root(&table, &allowed);
    let id = reader.read(&root, "id", "space:name", key);
    let mut mass = |name| reader.read(&root, name, POSITIVE, some_mass);
    let (own, load, parts) = (mass("mass_kg"), mass("load_kg"), mass("parts_kg"));
    let (service_parts, repair_parts) = (mass("service_parts_kg"), mass("repair_parts_kg"));
    // Un million : près de deux ans en minutes, et aucun dépassement dans les calculs d'énergie.
    let mut count = |name| {
        reader.read(&root, name, "a whole number from 1 to 1000000", |value| {
            positive(value).filter(|number| *number <= 1_000_000)
        })
    };
    let (trip, trip_w) = (count("trip_minutes"), count("trip_w"));
    let (battery, charge_w) = (count("battery_wh"), count("charge_w"));
    let failure = count("trips_before_failure");
    let (service, repair) = (count("service_minutes"), count("repair_minutes"));
    if let (Some((minutes, _)), Some((watts, _)), Some((stored, line))) = (trip, trip_w, battery)
        && stored * 60 < minutes * watts
    {
        reader.report(
            line,
            "battery_wh",
            Problem::Expected("enough energy for one trip"),
        );
    }
    for (name, used) in [
        ("service_parts_kg", service_parts),
        ("repair_parts_kg", repair_parts),
    ] {
        if let (Some((used, line)), Some((parts, _))) = (used, parts)
            && used > parts
        {
            reader.report(line, name, Problem::Expected("at most parts_kg"));
        }
    }
    if errors.len() > before {
        return None;
    }
    let minutes = |count: u64| SimDuration::from_secs(count * 60);
    let (key, line) = id?;
    let robot = RobotModel {
        key,
        mass: own?.0,
        load: load?.0,
        trip: minutes(trip?.0)?,
        trip_power: Power::from_watts(trip_w?.0)?,
        battery: Energy::from_joules(battery?.0 * 3_600),
        charge_power: Power::from_watts(charge_w?.0)?,
        trips_before_failure: NonZeroU64::new(failure?.0)?,
        service: Upkeep {
            duration: minutes(service?.0)?,
            parts: service_parts?.0,
        },
        repair: Upkeep {
            duration: minutes(repair?.0)?,
            parts: repair_parts?.0,
        },
        parts: parts?.0,
    };
    Some((robot, line))
}
