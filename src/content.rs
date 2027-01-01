//! Contenus du jeu : matériaux et vaisseaux, lus dans des fichiers TOML.
//!
//! Le moteur lit les matériaux et les recettes. Il ne connaît pas les vaisseaux : leur lecture est ici,
//! avec les mêmes diagnostics. Format des fichiers : `docs/architecture/contenus.md`.

use std::{collections::BTreeMap, fs, io, path::Path};

use simwright::{
    content::{Catalog, Diagnostic, Problem, Resource, SCHEMA_VERSION},
    resources::ResourceId,
    units::Mass,
};
use toml::de::{DeTable, DeValue};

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
}

impl Sources {
    /// Lit les `.toml` de `materials/` et de `ships/` dans `root`.
    ///
    /// # Errors
    /// Rend le chemin et la cause si un dossier ou un fichier est illisible.
    pub fn read(root: &Path) -> Result<Self, (String, io::Error)> {
        Ok(Self {
            materials: read_directory(root, "materials")?,
            ships: read_directory(root, "ships")?,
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
}

/// Contenus validés.
#[derive(Debug)]
pub struct Content {
    catalog: Catalog,
    cargo_space: ResourceId,
    ships: BTreeMap<String, Ship>,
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
        let ships = load_ships(&sources.ships, &mut errors);
        match catalog.and_then(|catalog| Some((catalog.resource_id(CARGO_SPACE)?, catalog))) {
            Some((cargo_space, catalog)) if errors.is_empty() => Ok(Self {
                catalog,
                cargo_space,
                ships,
            }),
            _ => Err(errors),
        }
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

    pub(crate) fn cargo_space(&self) -> ResourceId {
        self.cargo_space
    }
}

fn load_ships(sources: &[Source], errors: &mut Vec<Diagnostic>) -> BTreeMap<String, Ship> {
    let mut ships = BTreeMap::new();
    let mut places = BTreeMap::<String, (&str, usize)>::new();
    for source in sources {
        let Some((ship, line)) = read_ship(source, errors) else {
            continue;
        };
        if let Some((file, first)) = places.get(&ship.key) {
            let problem = Problem::Duplicate {
                file: (*file).to_owned(),
                line: *first,
            };
            errors.push(diagnostic(source, line, "id", problem));
            continue;
        }
        places.insert(ship.key.clone(), (&source.name, line));
        ships.insert(ship.key.clone(), ship);
    }
    ships
}

/// Rend le vaisseau et la ligne de son identifiant.
fn read_ship(source: &Source, errors: &mut Vec<Diagnostic>) -> Option<(Ship, usize)> {
    let line_at = |offset: usize| {
        1 + source
            .text
            .bytes()
            .take(offset)
            .filter(|byte| *byte == b'\n')
            .count()
    };
    let table = match DeTable::parse(&source.text) {
        Ok(table) => table.into_inner(),
        Err(error) => {
            let line = line_at(error.span().map_or(0, |span| span.start));
            let problem = Problem::Syntax(error.message().to_owned());
            errors.push(diagnostic(source, line, "", problem));
            return None;
        }
    };

    let (mut version, mut key, mut capacity) = (None, None, None);
    let before = errors.len();
    for (name, value) in &table {
        let name = name.get_ref().as_ref();
        let line = line_at(value.span().start);
        let value = value.get_ref();
        let problem = match name {
            "schema_version" => {
                version = Some(());
                (integer(value) != Some(SCHEMA_VERSION)).then_some(Problem::Expected("1"))
            }
            "id" => {
                let text = value.as_str().filter(|text| is_key(text));
                key = Some((text.unwrap_or_default().to_owned(), line));
                text.is_none().then_some(Problem::Expected("space:name"))
            }
            "cargo_capacity_kg" => {
                let mass = integer(value)
                    .filter(|kilograms| *kilograms > 0)
                    .and_then(Mass::from_kilograms);
                capacity = Some(mass.unwrap_or(Mass::from_milligrams(0)));
                mass.is_none()
                    .then_some(Problem::Expected("a positive whole number of kilograms"))
            }
            _ => Some(Problem::Unknown),
        };
        errors.extend(problem.map(|problem| diagnostic(source, line, name, problem)));
    }
    for (name, missing) in [
        ("schema_version", version.is_none()),
        ("id", key.is_none()),
        ("cargo_capacity_kg", capacity.is_none()),
    ] {
        if missing {
            errors.push(diagnostic(source, 1, name, Problem::Missing));
        }
    }
    if errors.len() > before {
        return None;
    }
    let (key, line) = key?;
    Some((
        Ship {
            key,
            cargo_capacity: capacity?,
        },
        line,
    ))
}

fn diagnostic(source: &Source, line: usize, path: &str, problem: Problem) -> Diagnostic {
    Diagnostic {
        file: source.name.clone(),
        line,
        path: path.to_owned(),
        problem,
    }
}

fn integer(value: &DeValue<'_>) -> Option<u64> {
    let integer = value.as_integer()?;
    u64::from_str_radix(integer.as_str(), integer.radix()).ok()
}

/// Forme `espace:nom`, en minuscules ASCII, chiffres et soulignements.
fn is_key(text: &str) -> bool {
    let segment = |part: &str| {
        part.starts_with(|first: char| first.is_ascii_lowercase())
            && part
                .bytes()
                .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_'))
    };
    text.split_once(':')
        .is_some_and(|(space, name)| segment(space) && segment(name))
}
