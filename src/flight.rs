//! Plan de vol vers un lieu en mouvement.
//!
//! Le vaisseau pousse sans arrêt : une première accélération constante, un retournement à mi-durée, puis une
//! seconde accélération constante. Il finit à la position et à la vitesse de sa destination.
//!
//! Le calcul se fait par rapport au lieu de départ, qui tombe vers l'étoile presque comme le vaisseau. L'écart de
//! gravité entre les deux est négligé. La masse est constante : le propergol n'est pas encore compté.

use simwright::{engine, engine::SimTime};

use crate::{
    cargo::CargoError,
    game::seconds,
    system::{Body, State, System, Vector, add, norm, scale, sub},
};

/// Refus d'un plan, d'un départ ou d'un chargement. Rien n'a changé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FlightError {
    #[error("lieu inconnu")]
    UnknownBody,
    #[error("le vaisseau est déjà sur place")]
    SamePlace,
    #[error("lieu hors de portée")]
    Unreachable,
    /// La date, la masse ou la position ont changé depuis le calcul.
    #[error("plan périmé")]
    Stale,
    #[error("le vaisseau n'est pas à quai")]
    NotDocked,
    #[error("refus du moteur : {0:?}")]
    Engine(engine::Error),
    #[error(transparent)]
    Cargo(#[from] CargoError),
}

impl FlightError {
    /// Clé du texte affiché.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::UnknownBody => "flight_error.unknown_body",
            Self::SamePlace => "flight_error.same_place",
            Self::Unreachable => "flight_error.unreachable",
            Self::Stale => "flight_error.stale",
            Self::NotDocked => "flight_error.not_docked",
            Self::Engine(_) => "flight_error.engine",
            Self::Cargo(_) => "flight_error.cargo",
        }
    }
}

impl From<engine::Error> for FlightError {
    fn from(error: engine::Error) -> Self {
        Self::Engine(error)
    }
}

/// Un vol calculé. Il reste valable tant que le vaisseau n'a changé ni de masse, ni de mouvement.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Lieu qui sert de repère au calcul.
    pub frame: String,
    pub target: String,
    pub departure: SimTime,
    pub arrival: SimTime,
    /// Masse totale du vaisseau, en kilogrammes.
    pub mass_kg: u64,
    /// Place d'arrêt par rapport au centre de la destination.
    pub parking: Vector,
    /// État au départ, par rapport au repère.
    pub start: State,
    /// Accélérations avant et après le retournement, en m/s².
    pub burns: [Vector; 2],
}

/// Plus long vol étudié.
const LONGEST: f64 = 400.0 * 86_400.0;

/// Cherche le vol le plus court que permet l'accélération `limit`.
pub(crate) fn plan(
    system: &System,
    frame: &Body,
    target: &Body,
    start: State,
    departure: SimTime,
    (mass_kg, thrust_n): (u64, u64),
) -> Result<Plan, FlightError> {
    let limit = thrust_n as f64 / mass_kg as f64;
    let from = seconds(departure);
    let relative = |time: f64| {
        system
            .state(target, from + time)
            .minus(system.state(frame, from + time))
    };
    // S'arrêter du côté d'où l'on vient, pour ne pas traverser la destination.
    let away = sub(start.position, relative(0.0).position);
    let distance = norm(away);
    if distance <= 0.0 {
        return Err(FlightError::SamePlace);
    }
    let parking = scale(away, target.parking_m as f64 / distance);

    let burns = |time: f64| {
        let goal = relative(time);
        let half = time / 2.0;
        let drift = add(start.position, scale(start.velocity, time));
        let gap = sub(add(goal.position, parking), drift);
        // Les deux accélérations sont `mean - swing` et `mean + swing`.
        let mean = scale(sub(goal.velocity, start.velocity), 1.0 / time);
        let swing = sub(scale(mean, 2.0), scale(gap, 1.0 / (half * half)));
        [sub(mean, swing), add(mean, swing)]
    };
    let possible = |time: f64| burns(time).iter().all(|burn| norm(*burn) <= limit);

    // Avance par pas de 2 %, puis resserre à la seconde.
    let (mut short, mut long) = (1.0, 2.0);
    while !possible(long) {
        short = long;
        long *= 1.02;
        if long > LONGEST {
            return Err(FlightError::Unreachable);
        }
    }
    while long - short > 0.5 {
        let middle = f64::midpoint(short, long);
        if possible(middle) {
            long = middle;
        } else {
            short = middle;
        }
    }
    let mut time = long.ceil();
    while !possible(time) {
        time += 1.0;
        if time > LONGEST {
            return Err(FlightError::Unreachable);
        }
    }
    let arrival = departure
        .0
        .checked_add(time as u64 * 1_000_000_000)
        .ok_or(FlightError::Unreachable)?;
    Ok(Plan {
        frame: frame.key.clone(),
        target: target.key.clone(),
        departure,
        arrival: SimTime(arrival),
        mass_kg,
        parking,
        start,
        burns: burns(time),
    })
}

impl Plan {
    /// Date du retournement, à mi-durée.
    #[must_use]
    pub fn turnaround(&self) -> SimTime {
        SimTime(u64::midpoint(self.departure.0, self.arrival.0))
    }

    /// État à une date du vol, par rapport au repère.
    #[must_use]
    pub fn relative(&self, date: SimTime) -> State {
        let date = date.clamp(self.departure, self.arrival);
        let turn = self.turnaround();
        let first = seconds(SimTime(date.min(turn).0 - self.departure.0));
        let middle = burn(self.start, self.burns[0], first);
        if date <= turn {
            return middle;
        }
        burn(middle, self.burns[1], seconds(SimTime(date.0 - turn.0)))
    }

    /// Accélération à une date du vol, en m/s².
    #[must_use]
    pub fn acceleration(&self, date: SimTime) -> Vector {
        self.burns[usize::from(date >= self.turnaround())]
    }

    /// Distance entre le départ et l'arrivée, dans le repère.
    #[must_use]
    pub fn distance_m(&self) -> f64 {
        norm(sub(self.relative(self.arrival).position, self.start.position))
    }

    /// Vitesse au retournement, dans le repère.
    #[must_use]
    pub fn turnaround_speed(&self) -> f64 {
        norm(self.relative(self.turnaround()).velocity)
    }
}

/// Mouvement à accélération constante.
fn burn(start: State, acceleration: Vector, time: f64) -> State {
    let change = State {
        position: add(
            scale(start.velocity, time),
            scale(acceleration, time * time / 2.0),
        ),
        velocity: scale(acceleration, time),
    };
    start.plus(change)
}
