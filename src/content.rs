//! Contenus du jeu : matériaux, équipements, vaisseaux, systèmes et scénarios, lus dans des fichiers TOML.
//!
//! Le moteur lit les matériaux et les recettes. Il ne connaît ni les vaisseaux, ni les systèmes, ni les scénarios :
//! le jeu les lit lui-même, avec les mêmes diagnostics. Format des fichiers : `docs/architecture/contenus.md`.

use std::{collections::BTreeMap, fs, io, path::Path};

use simwright::{
    content::{Catalog, Diagnostic, Problem, Resource},
    units::Mass,
};

use crate::{
    equipment::{self, Couch, Engine, RobotModel, Tank},
    reader::{Reader, key, kilograms, positive},
    scenario::{self, Scenario},
    system::{self, System},
};

/// Un fichier de contenu : son nom, pour les diagnostics, et son texte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub text: String,
}

/// Les fichiers d'un dossier de contenus, triés par nom.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sources {
    pub materials: Vec<Source>,
    pub engines: Vec<Source>,
    pub tanks: Vec<Source>,
    pub couches: Vec<Source>,
    pub robots: Vec<Source>,
    pub ships: Vec<Source>,
    pub systems: Vec<Source>,
    pub scenarios: Vec<Source>,
}

impl Sources {
    /// Lit les `.toml` de chaque sous-dossier de `root` : un sous-dossier par sorte de définition.
    ///
    /// # Errors
    /// Rend le chemin et la cause si un dossier ou un fichier est illisible.
    pub fn read(root: &Path) -> Result<Self, (String, io::Error)> {
        Ok(Self {
            materials: read_directory(root, "materials")?,
            engines: read_directory(root, "engines")?,
            tanks: read_directory(root, "tanks")?,
            couches: read_directory(root, "couches")?,
            robots: read_directory(root, "robots")?,
            ships: read_directory(root, "ships")?,
            systems: read_directory(root, "systems")?,
            scenarios: read_directory(root, "scenarios")?,
        })
    }
}

fn read_directory(root: &Path, kind: &str) -> Result<Vec<Source>, (String, io::Error)> {
    let directory = root.join(kind);
    let at = |path: &Path| {
        let name = path.display().to_string();
        move |error| (name, error)
    };
    let mut paths = fs::read_dir(&directory)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<io::Result<Vec<_>>>()
        })
        .map_err(at(&directory))?;
    paths.retain(|path| path.extension().is_some_and(|extension| extension == "toml"));
    paths.sort();
    paths
        .iter()
        .map(|path| {
            Ok(Source {
                name: path.strip_prefix(root).unwrap_or(path).display().to_string(),
                text: fs::read_to_string(path).map_err(at(path))?,
            })
        })
        .collect()
}

/// Définition d'un vaisseau, commune à tous ses exemplaires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ship {
    /// Identifiant stable, aussi clé du nom affiché.
    pub key: String,
    /// Masse totale de la cargaison, tous matériaux confondus.
    pub cargo_capacity: Mass,
    /// Masse sans équipement, ni propergol, ni cargaison.
    pub dry_mass: Mass,
    /// Identifiants des équipements d'origine.
    pub engine: String,
    pub tank: String,
    pub couch: String,
    pub robot: String,
    /// Robots que le vaisseau peut porter.
    pub robot_bays: usize,
}

/// Contenus validés.
#[derive(Debug)]
pub struct Content {
    catalog: Catalog,
    engines: BTreeMap<String, Engine>,
    tanks: BTreeMap<String, Tank>,
    couches: BTreeMap<String, Couch>,
    robots: BTreeMap<String, RobotModel>,
    ships: BTreeMap<String, Ship>,
    systems: BTreeMap<String, System>,
    scenarios: BTreeMap<String, Scenario>,
}

impl Content {
    /// Valide tous les fichiers ensemble.
    ///
    /// # Errors
    /// Rend toutes les erreurs trouvées, les matériaux d'abord.
    pub fn load(sources: &Sources) -> Result<Self, Vec<Diagnostic>> {
        let materials = sources
            .materials
            .iter()
            .map(|source| (source.name.as_str(), source.text.as_str()));
        let (catalog, mut errors) = match Catalog::load(materials) {
            Ok(catalog) => (Some(catalog), Vec::new()),
            Err(errors) => (None, errors),
        };
        let engines = collect(&sources.engines, &mut errors, equipment::read_engine, |engine| {
            &engine.key
        });
        let tanks = collect(&sources.tanks, &mut errors, equipment::read_tank, |tank| {
            &tank.key
        });
        let couches = collect(&sources.couches, &mut errors, equipment::read_couch, |couch| {
            &couch.key
        });
        let robots = collect(&sources.robots, &mut errors, equipment::read_robot, |robot| {
            &robot.key
        });
        // Un équipement en erreur ne rend pas faux le vaisseau qui le cite.
        let valid = errors.is_empty();
        let known = |kind: &str, key: &str| {
            !valid
                || match kind {
                    "engine" => engines.contains_key(key),
                    "tank" => tanks.contains_key(key),
                    "couch" => couches.contains_key(key),
                    _ => robots.contains_key(key),
                }
        };
        let ships = collect(
            &sources.ships,
            &mut errors,
            |source, errors| read_ship(source, &known, errors),
            |ship| &ship.key,
        );
        let systems = collect(
            &sources.systems,
            &mut errors,
            |source, errors| system::read(source, catalog.as_ref(), errors),
            |system| &system.key,
        );
        // Les références d'un scénario se contrôlent seulement quand tout le reste est valide.
        let mut content = catalog.filter(|_| errors.is_empty()).map(|catalog| Self {
            catalog,
            engines,
            tanks,
            couches,
            robots,
            ships,
            systems,
            scenarios: BTreeMap::new(),
        });
        let scenarios = collect(
            &sources.scenarios,
            &mut errors,
            |source, errors| scenario::read(source, content.as_ref(), errors),
            |scenario| &scenario.key,
        );
        if let Some(content) = &mut content {
            content.scenarios = scenarios;
        }
        content.filter(|_| errors.is_empty()).ok_or(errors)
    }

    /// Catalogue du moteur : ressources et recettes.
    #[must_use]
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Matériaux dans l'ordre des identifiants.
    pub fn materials(&self) -> impl Iterator<Item = &Resource> {
        self.catalog.resources()
    }

    /// Vaisseaux dans l'ordre des identifiants.
    pub fn ships(&self) -> impl Iterator<Item = &Ship> {
        self.ships.values()
    }

    #[must_use]
    pub fn ship(&self, key: &str) -> Option<&Ship> {
        self.ships.get(key)
    }

    #[must_use]
    pub fn engine(&self, key: &str) -> Option<&Engine> {
        self.engines.get(key)
    }

    #[must_use]
    pub fn tank(&self, key: &str) -> Option<&Tank> {
        self.tanks.get(key)
    }

    #[must_use]
    pub fn couch(&self, key: &str) -> Option<&Couch> {
        self.couches.get(key)
    }

    #[must_use]
    pub fn robot(&self, key: &str) -> Option<&RobotModel> {
        self.robots.get(key)
    }

    /// Noms des équipements, dans l'ordre des sortes puis des identifiants.
    pub fn equipment(&self) -> impl Iterator<Item = &String> {
        self.engines
            .keys()
            .chain(self.tanks.keys())
            .chain(self.couches.keys())
            .chain(self.robots.keys())
    }

    #[must_use]
    pub fn system(&self, key: &str) -> Option<&System> {
        self.systems.get(key)
    }

    /// Systèmes dans l'ordre des identifiants.
    pub fn systems(&self) -> impl Iterator<Item = &System> {
        self.systems.values()
    }

    /// Scénarios dans l'ordre des identifiants.
    pub fn scenarios(&self) -> impl Iterator<Item = &Scenario> {
        self.scenarios.values()
    }

    #[must_use]
    pub fn scenario(&self, key: &str) -> Option<&Scenario> {
        self.scenarios.get(key)
    }
}

/// Range les définitions d'une même sorte. Refuse deux fois le même identifiant.
fn collect<T>(
    sources: &[Source],
    errors: &mut Vec<Diagnostic>,
    read: impl Fn(&Source, &mut Vec<Diagnostic>) -> Option<(T, usize)>,
    key: impl Fn(&T) -> &String,
) -> BTreeMap<String, T> {
    let mut found = BTreeMap::<String, (T, &str, usize)>::new();
    for source in sources {
        let Some((item, line)) = read(source, errors) else {
            continue;
        };
        if let Some((_, file, first)) = found.get(key(&item)) {
            let problem = Problem::Duplicate {
                file: (*file).to_owned(),
                line: *first,
            };
            Reader::new(source, errors).report(line, "id", problem);
            continue;
        }
        found.insert(key(&item).clone(), (item, &source.name, line));
    }
    found.into_iter().map(|(key, (item, ..))| (key, item)).collect()
}

/// Rend le vaisseau et la ligne de son identifiant.
fn read_ship(
    source: &Source,
    known: &impl Fn(&str, &str) -> bool,
    errors: &mut Vec<Diagnostic>,
) -> Option<(Ship, usize)> {
    let before = errors.len();
    let mut reader = Reader::new(source, errors);
    let table = reader.parse()?;
    let root = reader.root(
        &table,
        &[
            "schema_version",
            "id",
            "cargo_capacity_kg",
            "dry_mass_kg",
            "engine",
            "tank",
            "couch",
            "robot",
            "robot_bays",
        ],
    );
    let id = reader.read(&root, "id", "space:name", key);
    let expected = "a positive whole number of kilograms";
    let mut mass = |name| {
        reader.read(&root, name, expected, |value| {
            kilograms(value).filter(|mass| mass.milligrams() > 0)
        })
    };
    let (capacity, dry_mass) = (mass("cargo_capacity_kg"), mass("dry_mass_kg"));
    let mut part = |name, expected| {
        reader.read(&root, name, expected, |value| {
            key(value).filter(|key| known(name, key))
        })
    };
    let engine = part("engine", "the id of an engine");
    let tank = part("tank", "the id of a tank");
    let couch = part("couch", "the id of a couch");
    let robot = part("robot", "the id of a robot");
    let bays = reader.read(&root, "robot_bays", "a whole number from 1 to 9", |value| {
        // Une touche par robot dans la fenêtre.
        positive(value).filter(|bays| *bays <= 9)
    });
    if errors.len() > before {
        return None;
    }
    let (key, line) = id?;
    let ship = Ship {
        key,
        cargo_capacity: capacity?.0,
        dry_mass: dry_mass?.0,
        engine: engine?.0,
        tank: tank?.0,
        couch: couch?.0,
        robot: robot?.0,
        robot_bays: usize::try_from(bays?.0).ok()?,
    };
    Some((ship, line))
}
