//! Plan de vol vers un lieu en mouvement.
//!
//! Un vol a trois phases : accélération, trajet balistique moteur coupé, freinage. Il finit à la position et à la
//! vitesse de sa destination. L'accélération est constante pendant chaque poussée : le moteur réduit ses gaz à
//! mesure que le vaisseau s'allège.
//!
//! Le calcul se fait par rapport au lieu de départ, qui tombe vers l'étoile presque comme le vaisseau. L'écart de
//! gravité entre les deux est négligé.

use simwright::{engine, engine::SimTime};

use crate::{
    cargo::CargoError,
    game::seconds,
    scenario::Prices,
    system::{Body, State, System, Vector, add, norm, scale, sub},
};

/// Refus d'un plan, d'un départ ou d'un chargement. Rien n'a changé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FlightError {
    #[error("lieu inconnu")]
    UnknownBody,
    #[error("équipement inconnu : {0}")]
    UnknownEquipment(String),
    #[error("le vaisseau est déjà sur place")]
    SamePlace,
    #[error("lieu hors de portée")]
    Unreachable,
    /// Même le vol le plus rapide dépasse la durée demandée.
    #[error("durée trop courte")]
    TooLate,
    #[error("propergol insuffisant : {needed_kg} kg pour {free_kg} kg")]
    Propellant { needed_kg: u64, free_kg: u64 },
    /// La date, la masse ou la position ont changé depuis le calcul.
    #[error("plan périmé")]
    Stale,
    #[error("le vaisseau n'est pas à quai")]
    NotDocked,
    /// Un vol est en cours.
    #[error("le vaisseau est en vol")]
    InFlight,
    /// Trop près du sol, ou trop loin pour que le lieu retienne le vaisseau.
    #[error("distance impossible autour de ce lieu")]
    Distance,
    /// Le robot est au travail : le rappeler d'abord.
    #[error("le robot est dehors")]
    RobotOut,
    /// Le robot demande une réparation.
    #[error("le robot est en panne")]
    RobotBroken,
    /// Masse de pièces nécessaire, en kilogrammes.
    #[error("pièces de rechange insuffisantes : {needed_kg} kg nécessaires")]
    NoParts { needed_kg: u64 },
    #[error("robot inconnu")]
    UnknownRobot,
    /// Toutes les places de la baie des robots sont prises.
    #[error("baie des robots pleine")]
    NoBay,
    /// Somme nécessaire, en crédits.
    #[error("argent insuffisant : {needed} crédits nécessaires")]
    NoMoney { needed: u64 },
    /// L'échéance n'a pas été payée à sa date.
    #[error("échéance dépassée")]
    Overdue,
    /// Le quai ne prend pas ce matériau, ou n'a plus de place.
    #[error("pas d'acheteur")]
    NoBuyer,
    #[error("rien à vendre")]
    NothingToSell,
    #[error("rien de tel à extraire ici")]
    NoDeposit,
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
            Self::UnknownEquipment(_) => "flight_error.unknown_equipment",
            Self::SamePlace => "flight_error.same_place",
            Self::Unreachable => "flight_error.unreachable",
            Self::TooLate => "flight_error.too_late",
            Self::Propellant { .. } => "flight_error.propellant",
            Self::Stale => "flight_error.stale",
            Self::NotDocked => "flight_error.not_docked",
            Self::InFlight => "flight_error.in_flight",
            Self::Distance => "flight_error.distance",
            Self::RobotOut => "flight_error.robot_out",
            Self::RobotBroken => "flight_error.robot_broken",
            Self::NoParts { .. } => "flight_error.no_parts",
            Self::UnknownRobot => "flight_error.unknown_robot",
            Self::NoBay => "flight_error.no_bay",
            Self::NoMoney { .. } => "flight_error.no_money",
            Self::Overdue => "flight_error.overdue",
            Self::NoBuyer => "flight_error.no_buyer",
            Self::NothingToSell => "flight_error.nothing_to_sell",
            Self::NoDeposit => "flight_error.no_deposit",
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

/// Ce que peut le vaisseau au départ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drive {
    /// Masse totale, propergol et cargaison compris.
    pub mass_kg: u64,
    pub propellant_kg: u64,
    pub thrust_n: u64,
    pub exhaust_m_s: u64,
    /// Accélération que supporte l'équipage, en m/s².
    pub crew_limit: f64,
}

/// Réglages du pilote. Le moteur et l'équipage gardent leurs propres limites.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Accélérations maximales au départ et au freinage, en m/s².
    pub acceleration: f64,
    pub braking: f64,
    /// Part de la durée du vol passée moteur coupé, de 0 à [`MAX_COAST`].
    pub coast: f64,
}

impl Default for Settings {
    /// Toute la poussée permise, sans phase balistique.
    fn default() -> Self {
        Self {
            acceleration: f64::INFINITY,
            braking: f64::INFINITY,
            coast: 0.0,
        }
    }
}

/// Plus grande part balistique étudiée.
pub const MAX_COAST: f64 = 0.95;

/// Ce que cherche le mode automatique.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Goal {
    /// Le vol le plus court que permet le propergol.
    Time,
    /// Le moins de propergol, en arrivant avant `longest` secondes.
    Propellant { longest: f64 },
    /// La plus petite dépense, propergol et heures de vol.
    Cost(Prices),
    /// La plus faible accélération, en arrivant avant `longest` secondes.
    Comfort { longest: f64 },
}

/// Ce qui borne une poussée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Engine,
    Crew,
    /// Le réglage du pilote.
    Pilot,
}

/// Un vol calculé. Il reste valable tant que le vaisseau n'a changé ni de masse, ni de mouvement.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Lieu qui sert de repère au calcul.
    pub frame: String,
    pub target: String,
    pub departure: SimTime,
    /// Fin de la première poussée.
    pub cutoff: SimTime,
    /// Début du freinage. Sans phase balistique, c'est la même date.
    pub ignition: SimTime,
    pub arrival: SimTime,
    pub drive: Drive,
    /// Place d'arrêt par rapport au centre de la destination.
    pub parking: Vector,
    /// État au départ, par rapport au repère.
    pub start: State,
    /// Accélérations du départ et du freinage, en m/s².
    pub burns: [Vector; 2],
    /// Propergol brûlé par chaque poussée, arrondi au kilogramme supérieur.
    pub used_kg: [u64; 2],
    /// Ce qui borne chaque poussée.
    pub limits: [Limit; 2],
}

/// Plus long vol étudié.
const LONGEST: f64 = 400.0 * 86_400.0;
/// Marge du calcul sur les limites d'accélération, pour que l'arrondi des dates ne les dépasse pas.
const MARGIN: f64 = 0.999_999;

/// Départ et destination d'un vol.
pub(crate) struct Route<'a> {
    system: &'a System,
    frame: &'a Body,
    target: &'a Body,
    start: State,
    departure: SimTime,
    drive: Drive,
    parking: Vector,
}

/// Les deux poussées d'un vol de durée connue.
struct Burns {
    accelerations: [Vector; 2],
    used_kg: [u64; 2],
    limits: [(f64, Limit); 2],
}

impl Burns {
    /// Plus grande part d'une limite qui est utilisée, et écart entre les deux poussées.
    fn load(&self) -> (f64, f64) {
        let [first, second] = std::array::from_fn(|index| {
            let share: f64 = norm(self.accelerations[index]) / self.limits[index].0;
            share
        });
        (first.max(second), first - second)
    }
}

/// Propergol brûlé pour un changement de vitesse, d'après l'équation de Tsiolkovski.
pub(crate) fn burnt(mass: f64, exhaust: f64, change: f64) -> f64 {
    mass * -(-change / exhaust).exp_m1()
}

impl<'a> Route<'a> {
    /// Le vol finit à `stop_m` mètres du centre de la destination.
    pub(crate) fn new(
        system: &'a System,
        frame: &'a Body,
        target: &'a Body,
        start: State,
        departure: SimTime,
        drive: Drive,
        stop_m: f64,
    ) -> Result<Self, FlightError> {
        let mut route = Self {
            system,
            frame,
            target,
            start,
            departure,
            drive,
            parking: [0.0; 3],
        };
        // S'arrêter du côté d'où l'on vient, pour ne pas traverser la destination.
        let away = sub(start.position, route.goal(0.0).position);
        let distance = norm(away);
        if distance <= 0.0 {
            return Err(FlightError::SamePlace);
        }
        route.parking = scale(away, stop_m / distance);
        Ok(route)
    }

    /// État de la destination après `time` secondes de vol, par rapport au repère.
    fn goal(&self, time: f64) -> State {
        let date = seconds(self.departure) + time;
        let goal = self
            .system
            .state(self.target, date)
            .minus(self.system.state(self.frame, date));
        State {
            position: add(goal.position, self.parking),
            ..goal
        }
    }

    /// Poussées qui atteignent `goal`, pour des durées d'accélération, de balistique et de freinage données.
    fn burns(&self, goal: State, settings: &Settings, [first, coast, second]: [f64; 3]) -> Burns {
        let time = first + coast + second;
        let change = sub(goal.velocity, self.start.velocity);
        let gap = sub(
            sub(goal.position, self.start.position),
            scale(self.start.velocity, time),
        );
        // Changement de vitesse de chaque poussée : leur somme est `change`, et leur effet comble `gap`.
        let departing = scale(
            sub(gap, scale(change, second / 2.0)),
            1.0 / (time - (first + second) / 2.0),
        );
        let braking = sub(change, departing);

        let (thrust, exhaust) = (self.drive.thrust_n as f64, self.drive.exhaust_m_s as f64);
        let limit = |mass: f64, pilot: f64| {
            let engine = (thrust / mass, Limit::Engine);
            [(self.drive.crew_limit, Limit::Crew), (pilot, Limit::Pilot)]
                .into_iter()
                .fold(engine, |low, next| if next.0 < low.0 { next } else { low })
        };
        let full = self.drive.mass_kg as f64;
        let used = burnt(full, exhaust, norm(departing));
        let light = full - used;
        Burns {
            accelerations: [scale(departing, 1.0 / first), scale(braking, 1.0 / second)],
            used_kg: [
                used.ceil() as u64,
                burnt(light, exhaust, norm(braking)).ceil() as u64,
            ],
            limits: [limit(full, settings.acceleration), limit(light, settings.braking)],
        }
    }

    /// Répartit les poussées d'un vol de `time` secondes pour que les deux sollicitent autant leur limite.
    fn share(&self, time: f64, settings: &Settings) -> ([f64; 3], f64) {
        let goal = self.goal(time);
        let coast = time * settings.coast;
        let thrusting = time - coast;
        let (mut low, mut high) = (0.001, 0.999);
        for _ in 0..40 {
            let middle = f64::midpoint(low, high);
            let times = [thrusting * middle, coast, thrusting * (1.0 - middle)];
            if self.burns(goal, settings, times).load().1 > 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        let times = [thrusting * high, coast, thrusting * (1.0 - high)];
        (times, self.burns(goal, settings, times).load().0)
    }

    /// Cherche le vol le plus court avec ces réglages. Le propergol peut manquer : le plan le dit.
    pub(crate) fn plan(&self, settings: &Settings) -> Result<Plan, FlightError> {
        let valid = settings.acceleration > 0.0 && settings.braking > 0.0;
        if !valid || !(0.0..=MAX_COAST).contains(&settings.coast) {
            return Err(FlightError::Unreachable);
        }
        let possible = |time: f64| self.share(time, settings).1 <= MARGIN;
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
        self.finish(time, settings)
    }

    /// Fixe les dates à la nanoseconde et recalcule les poussées pour ces dates.
    fn finish(&self, time: f64, settings: &Settings) -> Result<Plan, FlightError> {
        let [first, coast, second] = self.share(time, settings).0;
        let nanos = |time: f64| (time * 1e9).round() as u64;
        let total = time as u64 * 1_000_000_000;
        let cutoff = nanos(first);
        let ignition = if coast > 0.0 {
            total - nanos(second)
        } else {
            cutoff
        };
        let length = |nanos: u64| seconds(SimTime(nanos));
        let times = [
            length(cutoff),
            length(ignition - cutoff),
            length(total - ignition),
        ];
        let burns = self.burns(self.goal(length(total)), settings, times);
        let date = |nanos: u64| {
            let date = self.departure.0.checked_add(nanos);
            date.map(SimTime).ok_or(FlightError::Unreachable)
        };
        Ok(Plan {
            frame: self.frame.key.clone(),
            target: self.target.key.clone(),
            departure: self.departure,
            cutoff: date(cutoff)?,
            ignition: date(ignition)?,
            arrival: date(total)?,
            drive: self.drive,
            parking: self.parking,
            start: self.start,
            burns: burns.accelerations,
            used_kg: burns.used_kg,
            limits: burns.limits.map(|(_, limit)| limit),
        })
    }

    /// Cherche le meilleur vol pour un objectif.
    ///
    /// À durée égale, pousser fort puis couper le moteur est toujours plus économe que pousser longtemps : il suffit
    /// de chercher la part balistique.
    pub(crate) fn automatic(&self, goal: Goal) -> Result<(Settings, Plan), FlightError> {
        let coasting = |coast| -> Result<(Settings, Plan), FlightError> {
            let settings = Settings {
                coast,
                ..Settings::default()
            };
            Ok((settings, self.plan(&settings)?))
        };
        let fastest = coasting(0.0)?;
        let within = |plan: &Plan, longest: f64| plan.duration() <= longest;
        match goal {
            Goal::Time | Goal::Cost(_) => {
                let mut best: Option<(Settings, Plan)> = None;
                let mut last = fastest;
                for percent in 0..=(MAX_COAST * 100.0) as u32 {
                    // Une part balistique trop longue dépasse le plus long vol étudié.
                    let Ok(found) = coasting(f64::from(percent) / 100.0) else {
                        break;
                    };
                    if found.1.check().is_err() {
                        last = found;
                        continue;
                    }
                    let Goal::Cost(prices) = goal else {
                        return Ok(found);
                    };
                    let price = found.1.cost(prices);
                    if best.as_ref().is_none_or(|(_, plan)| price < plan.cost(prices)) {
                        best = Some(found);
                    }
                }
                // Faute de mieux, rendre le vol le plus économe : il montre ce qui manque.
                Ok(best.unwrap_or(last))
            }
            Goal::Propellant { longest } => {
                if !within(&fastest.1, longest) {
                    return Err(FlightError::TooLate);
                }
                let (mut best, mut low, mut high) = (fastest, 0.0, MAX_COAST);
                for _ in 0..12 {
                    let middle = f64::midpoint(low, high);
                    match coasting(middle) {
                        Ok(found) if within(&found.1, longest) => {
                            low = middle;
                            best = found;
                        }
                        _ => high = middle,
                    }
                }
                Ok(best)
            }
            Goal::Comfort { longest } => {
                if !within(&fastest.1, longest) {
                    return Err(FlightError::TooLate);
                }
                let strongest = fastest.1.peak();
                let (mut best, mut low, mut high) = (fastest, strongest * 1e-4, strongest);
                for _ in 0..20 {
                    let middle = (low * high).sqrt();
                    let settings = Settings {
                        acceleration: middle,
                        braking: middle,
                        coast: 0.0,
                    };
                    match self.plan(&settings) {
                        Ok(plan) if within(&plan, longest) => {
                            high = middle;
                            best = (settings, plan);
                        }
                        _ => low = middle,
                    }
                }
                Ok(best)
            }
        }
    }
}

impl Plan {
    /// Vérifie que le réservoir suffit.
    ///
    /// # Errors
    /// Rend le propergol nécessaire et celui du réservoir.
    pub fn check(&self) -> Result<(), FlightError> {
        let (needed_kg, free_kg) = (self.total_kg(), self.drive.propellant_kg);
        if needed_kg > free_kg {
            return Err(FlightError::Propellant { needed_kg, free_kg });
        }
        Ok(())
    }

    /// Propergol de tout le vol, en kilogrammes.
    #[must_use]
    pub fn total_kg(&self) -> u64 {
        self.used_kg.iter().sum()
    }

    /// Durée du vol, en secondes.
    #[must_use]
    pub fn duration(&self) -> f64 {
        seconds(SimTime(self.arrival.0 - self.departure.0))
    }

    /// Dépense en crédits : propergol et heures de vol.
    #[must_use]
    pub fn cost(&self, prices: Prices) -> f64 {
        self.total_kg() as f64 / 1000.0 * prices.propellant_t as f64
            + self.duration() / 3600.0 * prices.hour as f64
    }

    /// Plus forte accélération du vol, en m/s².
    #[must_use]
    pub fn peak(&self) -> f64 {
        norm(self.burns[0]).max(norm(self.burns[1]))
    }

    /// Propergol brûlé depuis le départ, à une date du vol.
    #[must_use]
    pub fn used_kg_at(&self, date: SimTime) -> u64 {
        let exhaust = self.drive.exhaust_m_s as f64;
        let part = |index: usize, mass: u64, from: SimTime| {
            let time = seconds(SimTime(date.0.saturating_sub(from.0)));
            let used = burnt(mass as f64, exhaust, norm(self.burns[index]) * time);
            (used.ceil() as u64).min(self.used_kg[index])
        };
        let [first, second] = self.used_kg;
        if date < self.cutoff {
            part(0, self.drive.mass_kg, self.departure)
        } else if date < self.ignition {
            first
        } else if date < self.arrival {
            first + part(1, self.drive.mass_kg.saturating_sub(first), self.ignition)
        } else {
            first + second
        }
    }

    /// État à une date du vol, par rapport au repère.
    #[must_use]
    pub fn relative(&self, date: SimTime) -> State {
        let date = date.clamp(self.departure, self.arrival);
        let phases = [
            (self.departure, self.cutoff, self.burns[0]),
            (self.cutoff, self.ignition, [0.0; 3]),
            (self.ignition, self.arrival, self.burns[1]),
        ];
        phases.into_iter().filter(|(from, ..)| date > *from).fold(
            self.start,
            |state, (from, to, acceleration)| {
                burn(state, acceleration, seconds(SimTime(date.min(to).0 - from.0)))
            },
        )
    }

    /// Le moteur pousse-t-il à cette date ?
    #[must_use]
    pub fn is_thrusting(&self, date: SimTime) -> bool {
        date < self.cutoff || date >= self.ignition
    }

    /// Direction du nez. Le vaisseau se retourne au milieu de la phase balistique.
    #[must_use]
    pub fn heading(&self, date: SimTime) -> Vector {
        let turn = u64::midpoint(self.cutoff.0, self.ignition.0);
        self.burns[usize::from(date.0 >= turn)]
    }

    /// Distance entre le départ et l'arrivée, dans le repère.
    #[must_use]
    pub fn distance_m(&self) -> f64 {
        norm(sub(self.relative(self.arrival).position, self.start.position))
    }

    /// Vitesse à la fin de la première poussée, dans le repère.
    #[must_use]
    pub fn top_speed(&self) -> f64 {
        norm(self.relative(self.cutoff).velocity)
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
