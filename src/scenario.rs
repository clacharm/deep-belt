//! Conditions de départ d'une partie, lues dans un fichier.

use std::collections::BTreeSet;

use simwright::{
    content::{Diagnostic, Problem},
    units::Mass,
};

use toml::de::DeValue;

use crate::{
    cargo,
    content::{Content, Source},
    reader::{Fields, Reader, integer, key, kilograms, positive},
    system::BodyKind,
    trade::Money,
};

const NONE: Mass = Mass::from_milligrams(0);
const POSITIVE: &str = "a positive whole number of kilograms";

/// Stock d'un matériau au quai, au départ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockStock {
    pub material: String,
    pub capacity: Mass,
    pub initial: Mass,
    /// Prix d'une tonne, à l'achat comme à la vente.
    pub credits_t: u64,
    /// Ce que la station consomme par heure, ou zéro.
    pub hourly_use: Mass,
}

/// Lot possible d'un arrivage au quai. Un poids double le rend deux fois plus fréquent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lot {
    pub material: String,
    pub least: Mass,
    pub most: Mass,
    pub weight: u32,
}

/// Robot qui peut arriver au marché, à un prix tiré entre deux bornes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RobotLot {
    pub model: String,
    pub least_credits: u64,
    pub most_credits: u64,
    pub weight: u32,
}

/// Arrivages au hasard : le délai entre deux, en heures, et ce qui peut arriver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrivals<T> {
    pub shortest_hours: u64,
    pub longest_hours: u64,
    pub lots: Vec<T>,
}

/// Prix qui servent à comparer les vols, en crédits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prices {
    /// Prix du quai, ou zéro s'il n'en vend pas.
    pub propellant_t: u64,
    pub hour: u64,
}

/// Scénario validé : ses références existent et sa cargaison tient en soute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    /// Identifiant stable, aussi clé du nom affiché.
    pub key: String,
    /// Identifiant du système où se déroule la partie.
    pub system: String,
    /// Lieu de départ, qui a le quai.
    pub station: String,
    /// Identifiant du vaisseau du joueur.
    pub ship: String,
    /// Propergol dans le réservoir au départ.
    pub propellant: Mass,
    pub prices: Prices,
    pub money: Money,
    /// Robots à vendre au quai, avec leur prix.
    pub robots: Vec<(String, u64)>,
    /// Graine des tirages : la même redonne les mêmes arrivages.
    pub seed: u64,
    pub deliveries: Option<Arrivals<Lot>>,
    pub robot_deliveries: Option<Arrivals<RobotLot>>,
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
    let root = reader.root(
        &table,
        &[
            "schema_version",
            "id",
            "system",
            "station",
            "ship",
            "propellant_kg",
            "money",
            "hour_credits",
            "cargo",
            "dock",
            "robots",
            "seed",
            "deliveries",
            "robot_deliveries",
        ],
    );
    let id = reader.read(&root, "id", "space:name", key);
    let system = reader.read(&root, "system", "the id of a system", |value| {
        key(value).filter(|key| content.is_none_or(|content| content.system(key).is_some()))
    });
    let bodies = content
        .zip(system.as_ref())
        .and_then(|(content, (system, _))| content.system(system));
    let station = reader.read(&root, "station", "the id of a station of the system", |value| {
        key(value).filter(|key| {
            bodies.is_none_or(|system| {
                system
                    .body(key)
                    .is_some_and(|body| body.kind == BodyKind::Station)
            })
        })
    });
    let ship = reader.read(&root, "ship", "the id of a ship", |value| {
        key(value).filter(|key| content.is_none_or(|content| content.ship(key).is_some()))
    });

    let whole = "a whole number of kilograms";
    let tank = content.zip(ship.as_ref()).and_then(|(content, (ship, _))| {
        let ship = content.ship(ship)?;
        content.tank(&ship.tank)
    });
    let propellant = mass(
        &mut reader,
        &root,
        "propellant_kg",
        whole,
        0,
        Some(cargo::PROPELLANT),
        content,
    );
    if let (Some(tank), Some((mass, line))) = (tank, propellant)
        && mass > tank.capacity
    {
        let problem = Problem::Expected("at most the capacity of the tank");
        reader.report(line, "propellant_kg", problem);
    }
    let credits = "a positive whole number of credits";
    let money = money(&mut reader, &root);
    let hour = reader.read(&root, "hour_credits", credits, positive);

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
    for item in reader.list(
        &root,
        "dock",
        &[
            "material",
            "capacity_kg",
            "initial_kg",
            "credits_t",
            "hourly_use_kg",
        ],
    ) {
        let material = material(&mut reader, &item, content, &mut seen);
        let name = material.as_deref();
        let capacity = mass(&mut reader, &item, "capacity_kg", POSITIVE, 1, name, content);
        let initial = mass(&mut reader, &item, "initial_kg", whole, 0, name, content);
        let price = reader.read(&item, "credits_t", credits, positive);
        let hourly_use = if item.get("hourly_use_kg").is_some() {
            mass(&mut reader, &item, "hourly_use_kg", whole, 0, name, content).map_or(NONE, |(mass, _)| mass)
        } else {
            NONE
        };
        if let (Some(material), Some((capacity, _)), Some((initial, line)), Some((credits_t, _))) =
            (material, capacity, initial, price)
        {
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
                credits_t,
                hourly_use,
            });
        }
    }

    let mut robots = Vec::new();
    for item in reader.list(&root, "robots", &["model", "credits"]) {
        let model = reader.read(&item, "model", "the id of a robot", |value| {
            key(value).filter(|key| content.is_none_or(|content| content.robot(key).is_some()))
        });
        let price = reader.read(&item, "credits", credits, positive);
        robots.extend(model.zip(price).map(|((model, _), (price, _))| (model, price)));
    }

    let seed = if root.get("seed").is_some() {
        reader
            .read(&root, "seed", "a whole number, zero or more", integer)
            .map_or(0, |(seed, _)| seed)
    } else {
        0
    };
    let fields = ["material", "least_kg", "most_kg", "weight"];
    let deliveries = arrivals(&mut reader, &root, "deliveries", &fields, |reader, item| {
        // Un arrivage va au quai : il lui faut une place pour ce matériau.
        let stocked = |value: &DeValue<'_>| {
            key(value).filter(|key| dock.iter().any(|stock: &DockStock| stock.material == *key))
        };
        let material = reader.read(item, "material", "a material stocked by the dock", stocked);
        let name = material.as_ref().map(|(name, _)| name.as_str());
        let least = mass(reader, item, "least_kg", POSITIVE, 1, name, content);
        let most = mass(reader, item, "most_kg", POSITIVE, 1, name, content);
        let weight = weight(reader, item);
        let ((least, _), (most, line)) = (least?, most?);
        if most < least {
            reader.report(line, &item.at("most_kg"), Problem::Expected("at least least_kg"));
        }
        Some(Lot {
            material: material?.0,
            least,
            most,
            weight: weight?,
        })
    });
    let fields = ["model", "least_credits", "most_credits", "weight"];
    let robot_deliveries = arrivals(&mut reader, &root, "robot_deliveries", &fields, |reader, item| {
        let model = reader.read(item, "model", "the id of a robot", |value| {
            key(value).filter(|key| content.is_none_or(|content| content.robot(key).is_some()))
        });
        let least = reader.read(item, "least_credits", credits, positive);
        let most = reader.read(item, "most_credits", credits, positive);
        let weight = weight(reader, item);
        let ((least_credits, _), (most_credits, line)) = (least?, most?);
        if most_credits < least_credits {
            let problem = Problem::Expected("at least least_credits");
            reader.report(line, &item.at("most_credits"), problem);
        }
        Some(RobotLot {
            model: model?.0,
            least_credits,
            most_credits,
            weight: weight?,
        })
    });

    if errors.len() > before {
        return None;
    }
    let (key, line) = id?;
    let ((system, _), (station, _), (ship, _)) = (system?, station?, ship?);
    let scenario = Scenario {
        key,
        system,
        station,
        ship,
        propellant: propellant?.0,
        prices: Prices {
            propellant_t: dock
                .iter()
                .find(|stock| stock.material == cargo::PROPELLANT)
                .map_or(0, |stock| stock.credits_t),
            hour: hour?.0,
        },
        money: money?,
        robots,
        seed,
        deliveries,
        robot_deliveries,
        cargo,
        dock,
    };
    Some((scenario, line))
}

fn weight(reader: &mut Reader<'_>, item: &Fields<'_, '_>) -> Option<u32> {
    let weight = reader.read(item, "weight", "a whole number from 1 to 1000", |value| {
        positive(value).filter(|weight| *weight <= 1_000)
    });
    u32::try_from(weight?.0).ok()
}

/// Lit une table d'arrivages. Sans elle, rien n'arrive.
fn arrivals<'t, 'i, T>(
    reader: &mut Reader<'_>,
    root: &Fields<'t, 'i>,
    name: &str,
    fields: &[&str],
    mut lot: impl FnMut(&mut Reader<'_>, &Fields<'t, 'i>) -> Option<T>,
) -> Option<Arrivals<T>> {
    root.get(name)?;
    let table = reader.table(root, name, &["shortest_hours", "longest_hours", "lots"])?;
    let mut hours = |name| {
        reader.read(&table, name, "a whole number from 1 to 1000000", |value| {
            positive(value).filter(|hours| *hours <= 1_000_000)
        })
    };
    let (shortest, longest) = (hours("shortest_hours"), hours("longest_hours"));
    let items = reader.list(&table, "lots", fields);
    if items.is_empty() && table.get("lots").is_some() {
        reader.report(
            table.line,
            &table.at("lots"),
            Problem::Expected("at least one lot"),
        );
    }
    let lots = items.iter().filter_map(|item| lot(reader, item)).collect();
    let ((shortest_hours, _), (longest_hours, line)) = (shortest?, longest?);
    if longest_hours < shortest_hours {
        let problem = Problem::Expected("at least shortest_hours");
        reader.report(line, &table.at("longest_hours"), problem);
    }
    Some(Arrivals {
        shortest_hours,
        longest_hours,
        lots,
    })
}

fn money(reader: &mut Reader<'_>, root: &Fields<'_, '_>) -> Option<Money> {
    let allowed = ["credits", "debt", "payment", "payment_hour", "overhaul", "goal"];
    let table = reader.table(root, "money", &allowed)?;
    let whole = "a whole number of credits";
    let some = "a positive whole number of credits";
    let credits = reader.read(&table, "credits", whole, integer);
    let debt = reader.read(&table, "debt", whole, integer);
    let payment = reader.read(&table, "payment", whole, integer);
    // Un million d'heures : plus d'un siècle.
    let hour = reader.read(
        &table,
        "payment_hour",
        "a whole number from 1 to 1000000",
        |value| positive(value).filter(|hour| *hour <= 1_000_000),
    );
    let overhaul = reader.read(&table, "overhaul", some, positive);
    let goal = reader.read(&table, "goal", some, positive);
    let (debt, (payment, line)) = (debt?.0, payment?);
    if payment > debt {
        reader.report(line, &table.at("payment"), Problem::Expected("at most debt"));
        return None;
    }
    Some(Money {
        credits: credits?.0,
        debt,
        payment,
        payment_hour: hour?.0,
        overhaul: overhaul?.0,
        goal: goal?.0,
    })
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
