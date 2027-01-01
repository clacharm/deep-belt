//! Partie en cours : le moteur, le quai, le vaisseau et son vol.

use std::{num::NonZeroU32, time::Duration};

use simwright::{
    engine::{AppointmentId, Command, Engine, Event, SimDuration, SimTime},
    replay::{Journal, Recorder},
    resources::{InventoryId, Stores},
    units::Mass,
};

use crate::{
    cargo::{self, CargoError, Hold, Move},
    content::{Content, Ship},
    flight::{self, FlightError, Plan},
    scenario::Scenario,
    system::{Body, State, System, Vector, scale},
};

/// Secondes depuis la date zéro.
#[must_use]
pub fn seconds(date: SimTime) -> f64 {
    date.0 as f64 / 1e9
}

/// Ce qui est arrivé pendant une avance du temps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fact {
    Turnaround,
    /// Arrivée, avec l'identifiant du lieu.
    Arrived(String),
}

/// Où est le vaisseau.
#[derive(Debug)]
enum Place {
    /// À l'arrêt près d'un lieu, à cette distance de son centre.
    At(String, Vector),
    Flying(Box<Flight>),
}

#[derive(Debug)]
struct Flight {
    plan: Plan,
    turnaround: AppointmentId,
    arrival: AppointmentId,
}

/// Partie en cours. Le même scénario et les mêmes ordres donnent le même état.
#[derive(Debug)]
pub struct Game<'a> {
    content: &'a Content,
    system: &'a System,
    ship: &'a Ship,
    station: &'a str,
    engine: Recorder,
    dock: InventoryId,
    hold: Hold,
    place: Place,
}

impl<'a> Game<'a> {
    /// Crée une partie à la date zéro.
    ///
    /// # Errors
    /// Refuse un scénario qui ne vient pas de `content`.
    pub fn new(content: &'a Content, scenario: &'a Scenario) -> Result<Self, FlightError> {
        let ship = content
            .ship(&scenario.ship)
            .ok_or_else(|| CargoError::UnknownShip(scenario.ship.clone()))?;
        let system = content.system(&scenario.system).ok_or(FlightError::UnknownBody)?;
        let station = system.body(&scenario.station).ok_or(FlightError::UnknownBody)?;
        let minute = SimDuration::from_secs(60).ok_or(FlightError::Unreachable)?;
        let mut engine = Engine::new(minute);
        let stores = engine.stores_mut();
        let dock = stores.add_inventory().map_err(CargoError::from)?;
        for stock in &scenario.dock {
            let id = cargo::material_id(content, &stock.material)?;
            let capacity = cargo::amount(content, id, stock.capacity)?;
            let initial = cargo::amount(content, id, stock.initial)?;
            stores
                .open(dock, id, capacity, initial)
                .map_err(CargoError::from)?;
        }
        let hold = Hold::new(stores, content, ship, &scenario.cargo)?;
        Ok(Self {
            content,
            system,
            ship,
            station: &scenario.station,
            engine: Recorder::new(engine),
            dock,
            hold,
            place: Place::At(
                station.key.clone(),
                scale([-1.0, 0.0, 0.0], station.parking_m as f64),
            ),
        })
    }

    #[must_use]
    pub fn now(&self) -> SimTime {
        self.engine.engine().now()
    }

    #[must_use]
    pub fn stores(&self) -> &Stores {
        self.engine.engine().stores()
    }

    /// Moteur de la partie, en lecture.
    #[must_use]
    pub fn engine(&self) -> &Engine {
        self.engine.engine()
    }

    /// Demandes faites au moteur depuis le début. Leur rejeu redonne les mêmes stocks et les mêmes rendez-vous.
    ///
    /// Le plan de vol n'y est pas : le moteur ne connaît que les dates du retournement et de l'arrivée.
    #[must_use]
    pub fn journal(&self) -> &Journal {
        self.engine.journal()
    }

    /// Stock du quai.
    #[must_use]
    pub fn dock(&self) -> InventoryId {
        self.dock
    }

    #[must_use]
    pub fn hold(&self) -> &Hold {
        &self.hold
    }

    #[must_use]
    pub fn system(&self) -> &'a System {
        self.system
    }

    /// Masse du vaisseau et de sa cargaison, en kilogrammes.
    #[must_use]
    pub fn mass_kg(&self) -> u64 {
        self.ship.dry_mass.milligrams() / 1_000_000 + self.hold.loaded_kg(self.stores())
    }

    /// Lieu où le vaisseau est à l'arrêt.
    #[must_use]
    pub fn location(&self) -> Option<&str> {
        match &self.place {
            Place::At(body, _) => Some(body),
            Place::Flying(_) => None,
        }
    }

    /// Vol en cours.
    #[must_use]
    pub fn flight(&self) -> Option<&Plan> {
        match &self.place {
            Place::At(..) => None,
            Place::Flying(flight) => Some(&flight.plan),
        }
    }

    /// État d'un lieu à la date actuelle, par rapport à l'étoile.
    #[must_use]
    pub fn body_state(&self, body: &Body) -> State {
        self.system.state(body, seconds(self.now()))
    }

    /// Repère du vaisseau, et son état par rapport à ce repère.
    ///
    /// # Errors
    /// Ne rend une erreur que si le lieu a disparu du système.
    pub fn ship_state(&self) -> Result<(&'a Body, State), FlightError> {
        let (key, state) = match &self.place {
            Place::At(body, parking) => (
                body,
                State {
                    position: *parking,
                    velocity: [0.0; 3],
                },
            ),
            Place::Flying(flight) => (&flight.plan.frame, flight.plan.relative(self.now())),
        };
        let frame = self.system.body(key).ok_or(FlightError::UnknownBody)?;
        Ok((frame, state))
    }

    /// Charge un matériau du quai.
    ///
    /// # Errors
    /// Refuse hors du quai, ou si la soute ou le quai refusent.
    pub fn load(&mut self, material: &str, mass: Mass) -> Result<(), FlightError> {
        self.at_dock()?;
        self.carry(self.hold.loading(self.content, self.dock, material, mass)?)
    }

    /// Décharge un matériau au quai.
    ///
    /// # Errors
    /// Refuse hors du quai, ou si la soute ou le quai refusent.
    pub fn unload(&mut self, material: &str, mass: Mass) -> Result<(), FlightError> {
        self.at_dock()?;
        self.carry(self.hold.unloading(self.content, self.dock, material, mass)?)
    }

    /// Exécute un transport à la première date possible, une nanoseconde plus tard : il entre ainsi dans le journal.
    fn carry(&mut self, (line, to): Move) -> Result<(), FlightError> {
        let date = SimTime(self.now().0.saturating_add(1));
        let order = self.engine.submit(date, Command::Transfer(line, to))?;
        let mut refusal = None;
        self.engine.run_until(date, |_, event| {
            if let Event::Refused(id, cause) = event
                && id == order
            {
                refusal = Some(cause);
            }
        })?;
        refusal.map_or(Ok(()), |cause| Err(CargoError::from(cause).into()))
    }

    fn at_dock(&self) -> Result<(), FlightError> {
        if self.location() == Some(self.station) {
            Ok(())
        } else {
            Err(FlightError::NotDocked)
        }
    }

    /// Calcule un vol depuis l'état actuel, même pendant un autre vol.
    ///
    /// # Errors
    /// Refuse un lieu inconnu, hors de portée, ou celui où est déjà le vaisseau.
    pub fn plan(&self, target: &str) -> Result<Plan, FlightError> {
        let target = self.system.body(target).ok_or(FlightError::UnknownBody)?;
        if self.location() == Some(target.key.as_str()) {
            return Err(FlightError::SamePlace);
        }
        let (frame, start) = self.ship_state()?;
        let engine = (self.mass_kg(), self.ship.thrust_n);
        flight::plan(self.system, frame, target, start, self.now(), engine)
    }

    /// Suit un plan. Le vol en cours, s'il y en a un, est abandonné.
    ///
    /// # Errors
    /// Refuse un plan calculé à une autre date, pour une autre masse ou un autre mouvement.
    pub fn depart(&mut self, plan: Plan) -> Result<(), FlightError> {
        let (frame, start) = self.ship_state()?;
        let current = (self.now(), self.mass_kg(), frame.key.as_str(), start);
        if (plan.departure, plan.mass_kg, plan.frame.as_str(), plan.start) != current {
            return Err(FlightError::Stale);
        }
        let turnaround = self.engine.schedule(plan.turnaround())?;
        let arrival = match self.engine.schedule(plan.arrival) {
            Ok(arrival) => arrival,
            Err(error) => {
                self.engine.cancel(turnaround);
                return Err(error.into());
            }
        };
        let flight = Place::Flying(Box::new(Flight {
            plan,
            turnaround,
            arrival,
        }));
        if let Place::Flying(old) = std::mem::replace(&mut self.place, flight) {
            self.engine.cancel(old.turnaround);
            self.engine.cancel(old.arrival);
        }
        Ok(())
    }

    /// Avance jusqu'à une date, comprise.
    ///
    /// # Errors
    /// Rend le refus du moteur, par exemple pour une date passée.
    pub fn advance_to(&mut self, date: SimTime) -> Result<Vec<(SimTime, Fact)>, FlightError> {
        let mut due = Vec::new();
        self.engine.run_until(date, |date, event| {
            if let Event::Due(id) = event {
                due.push((date, id));
            }
        })?;
        Ok(self.follow(due))
    }

    /// Avance du temps réel écoulé, multiplié par la vitesse choisie.
    ///
    /// # Errors
    /// Rend le refus du moteur.
    pub fn drive(
        &mut self,
        elapsed: Duration,
        speed: NonZeroU32,
    ) -> Result<Vec<(SimTime, Fact)>, FlightError> {
        self.engine.set_speed(speed, NonZeroU32::MIN);
        let mut due = Vec::new();
        self.engine.drive(elapsed, |date, event| {
            if let Event::Due(id) = event {
                due.push((date, id));
            }
        })?;
        Ok(self.follow(due))
    }

    /// Applique les rendez-vous échus au vol en cours.
    fn follow(&mut self, due: Vec<(SimTime, AppointmentId)>) -> Vec<(SimTime, Fact)> {
        let mut facts = Vec::new();
        for (date, id) in due {
            let Place::Flying(flight) = &self.place else {
                continue;
            };
            if id == flight.turnaround {
                facts.push((date, Fact::Turnaround));
            } else if id == flight.arrival {
                let (target, parking) = (flight.plan.target.clone(), flight.plan.parking);
                facts.push((date, Fact::Arrived(target.clone())));
                self.place = Place::At(target, parking);
            }
        }
        facts
    }
}
