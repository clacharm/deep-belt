//! Écran du calculateur de vol : réglages, plan calculé et dessin du trajet.
//!
//! Le calcul du vol appartient à la simulation. Ici, on choisit les réglages et on place des points à l'écran.

use bevy::{
    math::{DVec3, Vec3},
    prelude::Color,
};
use deep_belt::{
    flight::{FlightError, Goal, Limit, MAX_COAST, Plan, Settings},
    game::{Game, seconds},
};
use simwright::engine::SimTime;

use crate::view::to_scene;

/// Objectif du vol, choisi par le joueur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    Manual,
    Time,
    Propellant,
    Cost,
    Comfort,
}

const AIMS: [(Aim, &str); 5] = [
    (Aim::Time, "computer.time"),
    (Aim::Propellant, "computer.thrifty"),
    (Aim::Cost, "computer.cheap"),
    (Aim::Comfort, "computer.gentle"),
    (Aim::Manual, "computer.manual"),
];

/// Ligne réglable de l'écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Target,
    Aim,
    Longest,
    Acceleration,
    Braking,
    Coast,
    Shown,
}

pub const ROWS: [Row; 7] = [
    Row::Target,
    Row::Aim,
    Row::Longest,
    Row::Acceleration,
    Row::Braking,
    Row::Coast,
    Row::Shown,
];

/// Ce que montre le dessin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    /// Trajet vu depuis le lieu de départ, qui semble immobile.
    Transfer,
    /// Trajet entre les deux orbites, vu depuis l'étoile.
    Orbits,
    /// Toutes les orbites autour de l'étoile.
    System,
}

impl Framing {
    pub fn next(self) -> Self {
        match self {
            Self::Transfer => Self::Orbits,
            Self::Orbits => Self::System,
            Self::System => Self::Transfer,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Transfer => "computer.transfer",
            Self::Orbits => "computer.orbits",
            Self::System => "computer.system",
        }
    }
}

#[derive(Debug)]
pub struct Computer {
    pub row: usize,
    pub aim: Aim,
    /// Plus long vol accepté, en heures.
    pub longest_h: u32,
    /// Accélérations du départ et du freinage, en centièmes de ce que permet le vaisseau au départ.
    pub strength: [u32; 2],
    /// Part balistique, en centièmes.
    pub coast: u32,
    /// Date montrée, en centièmes du vol.
    pub shown: u32,
    pub framing: Framing,
    pub zoom: f32,
    /// Le joueur prépare un autre vol que celui en cours.
    pub editing: bool,
    pub plan: Result<Plan, FlightError>,
    /// Vol le plus rapide, pour comparer.
    pub quickest: Option<Plan>,
}

impl Computer {
    pub fn new() -> Self {
        Self {
            row: 0,
            aim: Aim::Time,
            longest_h: 24,
            strength: [100, 100],
            coast: 0,
            shown: 0,
            framing: Framing::Transfer,
            zoom: 1.0,
            editing: false,
            plan: Err(FlightError::UnknownBody),
            quickest: None,
        }
    }

    pub fn aim_key(&self) -> &'static str {
        AIMS.iter()
            .find(|(aim, _)| *aim == self.aim)
            .map_or("computer.manual", |(_, key)| key)
    }

    /// Change la valeur de la ligne choisie, sauf la destination. Rend vrai si le plan doit être recalculé.
    pub fn adjust(&mut self, forward: bool) -> bool {
        let step = |value: u32, by: u32, low: u32, high: u32| {
            if forward {
                (value + by).min(high)
            } else {
                value.saturating_sub(by).max(low)
            }
        };
        match ROWS[self.row] {
            Row::Target => return false,
            Row::Shown => {
                self.shown = step(self.shown, 5, 0, 100);
                return false;
            }
            Row::Aim => {
                let count = AIMS.len();
                let index = AIMS.iter().position(|(aim, _)| *aim == self.aim).unwrap_or(0);
                self.aim = AIMS[(index + if forward { 1 } else { count - 1 }) % count].0;
            }
            Row::Longest => self.longest_h = step(self.longest_h, 2, 2, 2_000),
            Row::Acceleration => self.strength[0] = step(self.strength[0], 5, 5, 100),
            Row::Braking => self.strength[1] = step(self.strength[1], 5, 5, 100),
            Row::Coast => self.coast = step(self.coast, 5, 0, (MAX_COAST * 100.0) as u32),
        }
        // Toucher un réglage trouvé par le calculateur passe en manuel, à partir de ce réglage.
        if matches!(ROWS[self.row], Row::Acceleration | Row::Braking | Row::Coast) {
            self.aim = Aim::Manual;
        }
        true
    }

    /// Recalcule le vol depuis l'état actuel de la partie.
    pub fn solve(&mut self, game: &Game<'_>, target: &str) {
        let drive = game.drive_state();
        let full = drive.crew_limit.min(drive.thrust_n as f64 / drive.mass_kg as f64);
        let longest = f64::from(self.longest_h) * 3_600.0;
        let goal = match self.aim {
            Aim::Manual => {
                let limit = |percent: u32| {
                    if percent >= 100 {
                        f64::INFINITY
                    } else {
                        full * f64::from(percent) / 100.0
                    }
                };
                let settings = Settings {
                    acceleration: limit(self.strength[0]),
                    braking: limit(self.strength[1]),
                    coast: f64::from(self.coast) / 100.0,
                };
                self.plan = game.plan(target, &settings);
                None
            }
            Aim::Time => Some(Goal::Time),
            Aim::Propellant => Some(Goal::Propellant { longest }),
            Aim::Cost => Some(Goal::Cost(game.prices())),
            Aim::Comfort => Some(Goal::Comfort { longest }),
        };
        if let Some(goal) = goal {
            self.plan = game.automatic(target, goal).map(|(settings, plan)| {
                let percent = |limit: f64| (limit / full * 100.0).clamp(1.0, 100.0).round() as u32;
                self.strength = [percent(settings.acceleration), percent(settings.braking)];
                self.coast = (settings.coast * 100.0).round() as u32;
                plan
            });
        }
        self.quickest = game.automatic(target, Goal::Time).ok().map(|(_, plan)| plan);
    }

    /// Plan affiché : le vol en cours, tant que le joueur n'en prépare pas un autre.
    pub fn displayed<'a>(&'a self, game: &'a Game<'_>) -> Option<&'a Plan> {
        game.flight()
            .filter(|_| !self.editing)
            .or(self.plan.as_ref().ok())
    }

    /// Date montrée sur le dessin. Pendant un vol, c'est maintenant.
    pub fn date(&self, game: &Game<'_>) -> SimTime {
        match self.displayed(game) {
            Some(plan) if self.editing || game.flight().is_none() => {
                let length = plan.arrival.0 - plan.departure.0;
                SimTime(plan.departure.0 + length / 100 * u64::from(self.shown.min(100)))
            }
            _ => game.now(),
        }
    }
}

/// Ce qui borne une poussée, en clé de texte.
pub fn limit_key(limit: Limit) -> &'static str {
    match limit {
        Limit::Engine => "computer.limit_engine",
        Limit::Crew => "computer.limit_crew",
        Limit::Pilot => "computer.limit_pilot",
    }
}

/// Entre deux orbites, l'écart est petit devant le chemin parcouru : il est agrandi d'autant.
const STRETCH: f64 = 5.0;

/// Demi-largeur du dessin, en unités de la scène.
pub const REACH: f32 = 100.0;

const THRUST: Color = Color::srgb(1.0, 0.6, 0.2);
const COAST: Color = Color::srgb(0.75, 0.8, 0.85);
const ORBIT: Color = Color::srgb(0.1, 0.35, 0.3);
const TARGET: Color = Color::srgb(0.25, 0.75, 0.6);

/// Dessin du trajet, centré sur l'origine de la scène.
pub struct Chart {
    pub lines: Vec<Vec<(Vec3, Color)>>,
    /// Lieux à la date montrée, dans l'ordre du système.
    pub places: Vec<Vec3>,
    /// Lieux à dessiner et à nommer.
    pub shown: Vec<bool>,
    pub ship: Vec3,
    /// Distance réelle entre le vaisseau et chaque lieu à la date montrée, en mètres.
    pub distances: Vec<f64>,
    /// Point de rencontre, à la date d'arrivée.
    pub meeting: Option<Vec3>,
}

impl Chart {
    pub fn new(game: &Game<'_>, computer: &Computer) -> Self {
        let system = game.system();
        let plan = computer.displayed(game);
        let date = computer.date(game);
        let framing = computer.framing;
        let frame = plan.and_then(|plan| system.body(&plan.frame));
        // Le dessin du transfert suit le lieu de départ. Les deux autres sont fixes par rapport à l'étoile.
        let origin = |date: SimTime| match (framing, frame) {
            (Framing::Transfer, Some(frame)) => to_scene(system.state(frame, seconds(date)).position),
            _ => DVec3::ZERO,
        };
        let body = |index: usize, date: SimTime| {
            to_scene(system.state(&system.bodies[index], seconds(date)).position) - origin(date)
        };
        let ship = |date: SimTime| match (plan, frame) {
            (Some(plan), Some(frame)) => {
                to_scene(system.state(frame, seconds(date)).position) + to_scene(plan.relative(date).position)
                    - origin(date)
            }
            _ => game.ship_state().map_or(DVec3::ZERO, |(frame, state)| {
                to_scene(game.body_state(frame).position) + to_scene(state.position) - origin(date)
            }),
        };

        // Le cadre suit le trajet préparé : un lieu lointain ne doit pas rendre un petit trajet illisible.
        let framed: Vec<bool> = system
            .bodies
            .iter()
            .map(|body| plan.is_none_or(|plan| body.key == plan.target || body.key == plan.frame))
            .collect();

        let mut lines: Vec<Vec<(DVec3, Color)>> = Vec::new();
        let mut others: Vec<Vec<(DVec3, Color)>> = Vec::new();
        let mut meeting = None;
        if framing == Framing::System {
            for body in &system.bodies {
                let period = system.period(body);
                let point = |step: u32| {
                    let time = period * f64::from(step) / 240.0;
                    (to_scene(system.state(body, time).position), ORBIT)
                };
                lines.push((0..=240).map(point).collect());
            }
        }
        if let Some(plan) = plan {
            let length = plan.arrival.0 - plan.departure.0;
            let dates: Vec<SimTime> = (0..=120)
                .map(|step| SimTime(plan.departure.0 + length / 120 * step))
                .collect();
            for (index, place) in system.bodies.iter().enumerate() {
                let colour = if place.key == plan.target { TARGET } else { ORBIT };
                let group = if framed[index] { &mut lines } else { &mut others };
                group.push(dates.iter().map(|date| (body(index, *date), colour)).collect());
                if place.key == plan.target {
                    meeting = Some(body(index, plan.arrival));
                }
            }
            let colour = |date: SimTime| if plan.is_thrusting(date) { THRUST } else { COAST };
            lines.push(dates.iter().map(|date| (ship(*date), colour(*date))).collect());
        }
        let places: Vec<DVec3> = (0..system.bodies.len()).map(|index| body(index, date)).collect();
        let ship = ship(date);

        let distances = places.iter().map(|place| place.distance(ship)).collect();
        let along = plan
            .filter(|_| framing == Framing::Orbits)
            .map(|plan| along(plan, game));
        let warp = |point: DVec3| {
            along.map_or(point, |along| {
                let straight = along * point.dot(along);
                straight + (point - straight) * STRETCH
            })
        };
        for (point, _) in lines.iter_mut().chain(&mut others).flatten() {
            *point = warp(*point);
        }
        let places: Vec<DVec3> = places.into_iter().map(warp).collect();
        let (ship, meeting) = (warp(ship), meeting.map(warp));

        // Cadrer tout le trajet, ou l'étoile au centre.
        let all = || {
            lines.iter().flatten().map(|(point, _)| *point).chain(
                places
                    .iter()
                    .zip(&framed)
                    .filter(|(_, framed)| **framed)
                    .map(|(point, _)| *point),
            )
        };
        let (low, high) = all().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(low, high), point| {
            (low.min(point), high.max(point))
        });
        let centre = if framing == Framing::System && computer.zoom <= 1.0 {
            DVec3::ZERO
        } else if framing == Framing::System {
            // En zoomant, suivre le vaisseau.
            ship
        } else {
            (low + high) / 2.0
        };
        let half = all().map(|point| (point - centre).length()).fold(1.0, f64::max);
        let scale = f64::from(REACH) * f64::from(computer.zoom) / half;
        let place = |point: DVec3| ((point - centre) * scale).as_vec3();
        let draw = |line: &Vec<(DVec3, Color)>| -> Vec<(Vec3, Color)> {
            line.iter()
                .map(|(point, colour)| (place(*point), *colour))
                .collect()
        };
        let inside = |point: Vec3| point.length() <= REACH * 1.01;
        let places: Vec<Vec3> = places.iter().map(|point| place(*point)).collect();
        // Près de l'étoile, tous les lieux se confondent : ne nommer que ceux du trajet.
        let shown = places
            .iter()
            .zip(&framed)
            .map(|(point, framed)| *framed || (framing != Framing::System && inside(*point)))
            .collect();
        let others = others
            .iter()
            .map(draw)
            .filter(|line| line.iter().all(|(point, _)| inside(*point)));
        Self {
            lines: lines.iter().map(draw).chain(others).collect(),
            places,
            shown,
            ship: place(ship),
            distances,
            meeting: meeting.map(place),
        }
    }
}

/// Direction suivie par le lieu de départ autour de l'étoile pendant le vol.
fn along(plan: &Plan, game: &Game<'_>) -> DVec3 {
    let system = game.system();
    let Some(frame) = system.body(&plan.frame) else {
        return DVec3::X;
    };
    let at = |date: SimTime| to_scene(system.state(frame, seconds(date)).position);
    (at(plan.arrival) - at(plan.departure)).normalize_or(DVec3::X)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::path::Path;

    use deep_belt::content::{Content, Sources};

    use super::*;

    const LOT: &str = "space:lot_7";

    fn content() -> Content {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../content");
        Content::load(&Sources::read(Path::new(root)).unwrap()).unwrap()
    }

    fn game(content: &Content) -> Game<'_> {
        Game::new(content, content.scenario("space:first_trip").unwrap()).unwrap()
    }

    #[test]
    fn touching_a_found_setting_keeps_it_and_goes_manual() {
        let content = content();
        let game = game(&content);
        let mut computer = Computer::new();
        computer.aim = Aim::Propellant;
        computer.solve(&game, LOT);
        let found = computer.coast;
        assert!(found > 50 && computer.strength == [100, 100]);
        computer.row = ROWS.iter().position(|row| *row == Row::Coast).unwrap();
        assert!(computer.adjust(false));
        assert_eq!((computer.aim, computer.coast), (Aim::Manual, found - 5));
        let before = computer.plan.clone().unwrap();
        computer.solve(&game, LOT);
        let after = computer.plan.unwrap();
        assert!(after.arrival < before.arrival && after.total_kg() > before.total_kg());
    }

    /// Le dessin finit là où est la cible à l'arrivée, à la distance d'arrêt près.
    #[test]
    fn the_path_ends_at_the_moved_target() {
        let content = content();
        let game = game(&content);
        let mut computer = Computer::new();
        computer.solve(&game, LOT);
        for framing in [Framing::Transfer, Framing::Orbits, Framing::System] {
            computer.framing = framing;
            computer.shown = 0;
            let start = Chart::new(&game, &computer);
            computer.shown = 100;
            let end = Chart::new(&game, &computer);
            let meeting = end.meeting.unwrap();
            assert!(end.ship.distance(meeting) < 0.1, "{framing:?}");
            assert!(end.places[1].distance(meeting) < 0.1);
            assert!((end.distances[1] - 1_800.0).abs() < 1.0 && start.distances[0] < 901.0);
            let inside = |point: &Vec3| point.length() <= REACH * 1.01;
            assert!(end.lines.iter().flatten().all(|(point, _)| inside(point)));
            if framing == Framing::Transfer {
                // La cible bouge pendant le vol, le lieu de départ semble immobile.
                assert!(start.places[1].distance(meeting) > 10.0);
                assert!(start.places[0].distance(end.places[0]) < 1e-3);
            }
        }
    }

    /// Un petit trajet remplit le dessin, même si d'autres lieux sont dix fois plus loin.
    #[test]
    fn the_map_follows_the_trip_and_not_the_far_places() {
        let content = content();
        let game = game(&content);
        let index = |key: &str| {
            let bodies = &game.system().bodies;
            bodies.iter().position(|body| body.key == key).unwrap()
        };
        let (near, far) = (index("space:lot_12"), index("space:anvil"));
        let mut computer = Computer::new();
        computer.framing = Framing::Transfer;
        computer.solve(&game, "space:lot_12");
        let chart = Chart::new(&game, &computer);
        assert!(chart.places[0].distance(chart.meeting.unwrap()) > REACH / 2.0);
        assert!(chart.shown[0] && chart.shown[near] && !chart.shown[far]);
        computer.solve(&game, "space:anvil");
        let chart = Chart::new(&game, &computer);
        assert!(chart.shown[near] && chart.shown[far]);
    }
}
