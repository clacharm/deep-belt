//! Système stellaire : étoile, stations et astéroïdes, et leur mouvement.

use simwright::{
    content::{Catalog, Diagnostic, Problem},
    units::Mass,
};

use crate::{
    content::Source,
    reader::{Reader, key, kilograms, positive, vector},
};

/// Position en mètres ou vitesse en m/s.
pub type Vector = [f64; 3];

pub(crate) fn add(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|axis| a[axis] + b[axis])
}

pub(crate) fn scale(a: Vector, factor: f64) -> Vector {
    a.map(|value| value * factor)
}

pub(crate) fn sub(a: Vector, b: Vector) -> Vector {
    add(a, scale(b, -1.0))
}

pub(crate) fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Longueur d'un vecteur.
#[must_use]
pub fn norm(a: Vector) -> f64 {
    dot(a, a).sqrt()
}

fn dot(a: Vector, b: Vector) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Position en mètres et vitesse en m/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    pub position: Vector,
    pub velocity: Vector,
}

impl State {
    pub(crate) fn minus(self, other: Self) -> Self {
        Self {
            position: sub(self.position, other.position),
            velocity: sub(self.velocity, other.velocity),
        }
    }

    pub(crate) fn plus(self, other: Self) -> Self {
        Self {
            position: add(self.position, other.position),
            velocity: add(self.velocity, other.velocity),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    Station,
    Asteroid,
}

/// Un lieu où le vaisseau peut aller.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// Identifiant stable, aussi clé du nom affiché.
    pub key: String,
    pub kind: BodyKind,
    pub radius_m: u64,
    /// Distance entre le centre du lieu et un vaisseau à l'arrêt.
    pub parking_m: u64,
    /// Paramètre gravitationnel du lieu, en m³/s², d'après sa taille et sa densité.
    pub mu: f64,
    /// Matériaux à extraire, avec la masse présente au départ.
    pub deposits: Vec<(String, Mass)>,
    /// État à la date zéro, par rapport à l'étoile.
    pub epoch: State,
}

/// Constante de gravitation, en m³/(kg·s²).
const GRAVITATION: f64 = 6.674_3e-11;

#[derive(Debug, Clone, PartialEq)]
pub struct System {
    pub key: String,
    /// Paramètre gravitationnel de l'étoile, en m³/s².
    pub star_mu: f64,
    /// Lieux, dans l'ordre du fichier.
    pub bodies: Vec<Body>,
}

impl Body {
    /// Gravité à la surface, en m/s².
    #[must_use]
    pub fn surface_gravity(&self) -> f64 {
        self.mu / (self.radius_m as f64).powi(2)
    }

    /// Masse, en kilogrammes.
    #[must_use]
    pub fn mass_kg(&self) -> f64 {
        self.mu / GRAVITATION
    }

    /// Part de chaque matériau dans ce que l'on peut extraire au départ, en centièmes.
    #[must_use]
    pub fn shares(&self) -> Vec<(&str, f64)> {
        let mass = |mass: &Mass| mass.milligrams() as f64;
        let total: f64 = self.deposits.iter().map(|(_, deposit)| mass(deposit)).sum();
        self.deposits
            .iter()
            .map(|(key, deposit)| (key.as_str(), mass(deposit) / total * 100.0))
            .collect()
    }
}

impl System {
    #[must_use]
    pub fn body(&self, key: &str) -> Option<&Body> {
        self.bodies.iter().find(|body| body.key == key)
    }

    /// Durée d'un tour de `body` autour de l'étoile, en secondes.
    #[must_use]
    pub fn period(&self, body: &Body) -> f64 {
        let axis = 1.0 / inverse_axis(body.epoch, self.star_mu);
        std::f64::consts::TAU * (axis.powi(3) / self.star_mu).sqrt()
    }

    /// Plus grande distance, en mètres, où `body` retient un vaisseau malgré l'étoile : un tiers du rayon de Hill.
    #[must_use]
    pub fn reach(&self, body: &Body) -> f64 {
        let axis = 1.0 / inverse_axis(body.epoch, self.star_mu);
        axis * (body.mu / (3.0 * self.star_mu)).cbrt() / 3.0
    }

    /// État de `body` après `seconds`, par rapport à l'étoile.
    #[must_use]
    pub fn state(&self, body: &Body, seconds: f64) -> State {
        propagate(body.epoch, self.star_mu, seconds)
    }
}

/// Inverse du demi-grand axe. Strictement positif sur une orbite fermée.
fn inverse_axis(state: State, mu: f64) -> f64 {
    2.0 / norm(state.position) - dot(state.velocity, state.velocity) / mu
}

/// Mouvement de Kepler autour d'un centre, sur une orbite fermée.
pub(crate) fn propagate(start: State, mu: f64, seconds: f64) -> State {
    let axis = 1.0 / inverse_axis(start, mu);
    let radius = norm(start.position);
    let rate = (mu / axis.powi(3)).sqrt();
    let radial = dot(start.position, start.velocity) / (mu * axis).sqrt();
    let near = 1.0 - radius / axis;
    // Équation de Kepler sur l'écart d'anomalie excentrique, par la méthode de Newton.
    let mean = rate * seconds;
    let mut angle = mean;
    for _ in 0..50 {
        let (sin, cos) = angle.sin_cos();
        let error = angle - near * sin + radial * (1.0 - cos) - mean;
        let step = error / (1.0 - near * cos + radial * sin);
        angle -= step;
        if step.abs() <= 1e-16 * (1.0 + angle.abs()) {
            break;
        }
    }
    let (sin, cos) = angle.sin_cos();
    let now = axis * (1.0 - near * cos + radial * sin);
    let f = 1.0 - axis / radius * (1.0 - cos);
    let g = seconds - (angle - sin) / rate;
    let f_rate = -(mu * axis).sqrt() / (now * radius) * sin;
    let g_rate = 1.0 - axis / now * (1.0 - cos);
    State {
        position: add(scale(start.position, f), scale(start.velocity, g)),
        velocity: add(scale(start.position, f_rate), scale(start.velocity, g_rate)),
    }
}

/// Rend le système et la ligne de son identifiant.
///
/// Sans `catalog`, les matériaux ne sont pas contrôlés : leurs propres fichiers sont déjà en erreur.
pub(crate) fn read(
    source: &Source,
    catalog: Option<&Catalog>,
    errors: &mut Vec<Diagnostic>,
) -> Option<(System, usize)> {
    let before = errors.len();
    let mut reader = Reader::new(source, errors);
    let table = reader.parse()?;
    let root = reader.root(&table, &["schema_version", "id", "star_mu_km3_s2", "bodies"]);
    let id = reader.read(&root, "id", "space:name", key);
    let mu = reader.read(&root, "star_mu_km3_s2", "a positive whole number", positive);
    let star_mu = mu.map(|(mu, _)| mu as f64 * 1e9);

    let mut bodies: Vec<Body> = Vec::new();
    let allowed = [
        "id",
        "kind",
        "position_km",
        "velocity_m_s",
        "radius_m",
        "parking_m",
        "density_kg_m3",
        "deposits",
    ];
    for item in reader.list(&root, "bodies", &allowed) {
        let key = reader.read(&item, "id", "space:name", key);
        let kind = reader.read(&item, "kind", "station or asteroid", |value| {
            match value.as_str()? {
                "station" => Some(BodyKind::Station),
                "asteroid" => Some(BodyKind::Asteroid),
                _ => None,
            }
        });
        let three = "three whole numbers";
        let position = reader.read(&item, "position_km", three, vector);
        let velocity = reader.read(&item, "velocity_m_s", three, vector);
        let metres = "a positive whole number of metres";
        let radius = reader.read(&item, "radius_m", metres, positive);
        let parking = reader.read(&item, "parking_m", metres, positive);
        let dense = "a positive whole number of kilograms per cubic metre";
        let density = reader.read(&item, "density_kg_m3", dense, positive);
        let mut deposits: Vec<(String, Mass)> = Vec::new();
        for deposit in reader.list(&item, "deposits", &["material", "mass_kg"]) {
            let material = reader.read(&deposit, "material", "space:name", self::key);
            let some = "a positive whole number of kilograms";
            let mass = reader.read(&deposit, "mass_kg", some, |value| {
                kilograms(value).filter(|mass| mass.milligrams() > 0)
            });
            let (Some((material, line)), Some((mass, weight))) = (material, mass) else {
                continue;
            };
            if let Some(catalog) = catalog {
                let Some(resource) = catalog.resource_id(&material).and_then(|id| catalog.resource(id))
                else {
                    reader.report(line, &deposit.at("material"), Problem::UnknownResource(material));
                    continue;
                };
                if resource.amount_of(mass).is_none() {
                    let problem = Problem::Expected("a multiple of the stock unit of the material");
                    reader.report(weight, &deposit.at("mass_kg"), problem);
                }
            }
            if deposits.iter().any(|(known, _)| *known == material) {
                let problem = Problem::Expected("each material once");
                reader.report(line, &deposit.at("material"), problem);
            }
            deposits.push((material, mass));
        }
        let (Some((key, line)), Some((kind, _)), Some((position, _)), Some((velocity, moving))) =
            (key, kind, position, velocity)
        else {
            continue;
        };
        let (Some((radius_m, _)), Some((parking_m, stop)), Some((density, _))) = (radius, parking, density)
        else {
            continue;
        };
        if bodies.iter().any(|body| body.key == key) {
            reader.report(line, &item.at("id"), Problem::Expected("each body once"));
        }
        if parking_m <= radius_m {
            reader.report(
                stop,
                &item.at("parking_m"),
                Problem::Expected("more than radius_m"),
            );
        }
        let epoch = State {
            position: position.map(|value| value as f64 * 1000.0),
            velocity: velocity.map(|value| value as f64),
        };
        if star_mu.is_some_and(|mu| !is_closed(epoch, mu)) {
            let problem = Problem::Expected("a speed that gives a closed orbit");
            reader.report(moving, &item.at("velocity_m_s"), problem);
        }
        bodies.push(Body {
            key,
            kind,
            radius_m,
            parking_m,
            deposits,
            mu: GRAVITATION * density as f64 * std::f64::consts::PI * 4.0 / 3.0 * (radius_m as f64).powi(3),
            epoch,
        });
    }
    if errors.len() > before {
        return None;
    }
    let (key, line) = id?;
    Some((
        System {
            key,
            star_mu: star_mu?,
            bodies,
        },
        line,
    ))
}

/// Refuse aussi une chute droite vers l'étoile.
fn is_closed(state: State, mu: f64) -> bool {
    let (radius, speed) = (norm(state.position), norm(state.velocity));
    let along = dot(state.position, state.velocity).abs();
    radius > 0.0 && inverse_axis(state, mu) > 0.0 && along < 0.999 * radius * speed
}

#[cfg(test)]
mod tests {
    use super::*;

    const MU: f64 = 1.327_124_400_18e20;

    #[test]
    fn circular_orbit_comes_back() {
        let radius: f64 = 4.04e11;
        let start = State {
            position: [radius, 0.0, 0.0],
            velocity: [0.0, (MU / radius).sqrt(), 0.0],
        };
        let period = std::f64::consts::TAU * (radius.powi(3) / MU).sqrt();
        let quarter = propagate(start, MU, period / 4.0);
        assert!(norm(sub(quarter.position, [0.0, radius, 0.0])) < 1.0);
        assert!(norm(sub(propagate(start, MU, period).position, start.position)) < 1.0);
    }

    /// L'énergie et le moment cinétique restent constants, et deux étapes valent une seule.
    #[test]
    fn eccentric_orbit_is_consistent() {
        let start = State {
            position: [4.04e11, 1.0e10, 2.0e9],
            velocity: [-3_000.0, 15_000.0, 400.0],
        };
        let half = propagate(start, MU, 2.0e7);
        let whole = propagate(start, MU, 4.0e7);
        assert!(norm(sub(propagate(half, MU, 2.0e7).position, whole.position)) < 1.0);
        let relative = inverse_axis(whole, MU) / inverse_axis(start, MU) - 1.0;
        assert!(relative.abs() < 1e-10);
    }
}
