//! Contenus du jeu : matériaux, vaisseaux, systèmes et scénarios, lus dans des fichiers TOML.
//!
//! Le moteur lit les matériaux et les recettes. Il ne connaît ni les vaisseaux, ni les systèmes, ni les scénarios :
//! le jeu les lit lui-même, avec les mêmes diagnostics. Format des fichiers : `docs/architecture/contenus.md`.

use std::{collections::BTreeMap, fs, io, path::Path};

use simwright::{
    content::{Catalog, Diagnostic, Problem, Resource},
    resources::ResourceId,
    units::Mass,
};

use crate::{
    reader::{Reader, key, kilograms, positive},
    scenario::{self, Scenario},
    system::{self, System},
};

/// Place en soute. Le jeu la définit lui-même : elle ne se trouve pas dans les fichiers de contenu.
const CARGO_SPACE: &str = "space:cargo_space";
const BUILT_IN: (&str, &str) = (
    "<deep-belt>",
    "schema_version = 1\n[[resources]]\nid = \"space:cargo_space\"\nunit = \"kilogram\"\nquantum_mg = 1_000_000\n",
);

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
    pub ships: Vec<Source>,
    pub systems: Vec<Source>,
    pub scenarios: Vec<Source>,
}

impl Sources {
    /// Lit les `.toml` de `materials/`, `ships/`, `systems/` et `scenarios/` dans `root`.
    ///
    /// # Errors
    /// Rend le chemin et la cause si un dossier ou un fichier est illisible.
    pub fn read(root: &Path) -> Result<Self, (String, io::Error)> {
        Ok(Self {
            materials: read_directory(root, "materials")?,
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
    /// Masse sans cargaison.
    pub dry_mass: Mass,
    /// Poussée du moteur, en newtons.
    pub thrust_n: u64,
}

/// Contenus validés.
#[derive(Debug)]
pub struct Content {
    catalog: Catalog,
    cargo_space: ResourceId,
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
        let (catalog, mut errors) = match Catalog::load(std::iter::once(BUILT_IN).chain(materials)) {
            Ok(catalog) => (Some(catalog), Vec::new()),
            Err(errors) => (None, errors),
        };
        let ships = collect(&sources.ships, &mut errors, read_ship, |ship| &ship.key);
        let systems = collect(&sources.systems, &mut errors, system::read, |system| &system.key);
        // Les références d'un scénario se contrôlent seulement quand tout le reste est valide.
        let mut content = catalog
            .filter(|_| errors.is_empty())
            .and_then(|catalog| Some((catalog.resource_id(CARGO_SPACE)?, catalog)))
            .map(|(cargo_space, catalog)| Self {
                catalog,
                cargo_space,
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

    /// Matériaux dans l'ordre des identifiants, sans la place en soute.
    pub fn materials(&self) -> impl Iterator<Item = &Resource> {
        self.catalog
            .resources()
            .filter(|resource| resource.key != CARGO_SPACE)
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

    pub(crate) fn cargo_space(&self) -> ResourceId {
        self.cargo_space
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
fn read_ship(source: &Source, errors: &mut Vec<Diagnostic>) -> Option<(Ship, usize)> {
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
            "thrust_n",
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
    let thrust = reader.read(&root, "thrust_n", "a positive whole number of newtons", positive);
    if errors.len() > before {
        return None;
    }
    let ((key, line), (cargo_capacity, _), (dry_mass, _), (thrust_n, _)) =
        (id?, capacity?, dry_mass?, thrust?);
    let ship = Ship {
        key,
        cargo_capacity,
        dry_mass,
        thrust_n,
    };
    Some((ship, line))
}
