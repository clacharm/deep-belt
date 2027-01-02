//! Partie en cours : le moteur, le quai, le vaisseau et son vol.

use std::{num::NonZeroU32, time::Duration};

use simwright::{
    engine::{AppointmentId, Command, Engine, Event, SimDuration, SimTime},
    replay::{Journal, Recorder},
    resources::{InventoryId, Line, ResourceId, Stores},
    units::Mass,
};

use crate::{
    cargo::{self, CargoError, Hold, Move},
    content::{Content, Ship},
    equipment::{Couch, Engine as Motor, Tank},
    flight::{Drive, FlightError, Goal, Plan, Route, Settings, burnt},
    scenario::{Prices, Scenario},
    system::{Body, BodyKind, State, System, Vector, cross, norm, propagate, scale},
};

/// Date d'un vaisseau amarré, qui ne brûle rien pour rester en place.
const NEVER: SimTime = SimTime(u64::MAX);

/// Secondes depuis la date zéro.
#[must_use]
pub fn seconds(date: SimTime) -> f64 {
    date.0 as f64 / 1e9
}

/// Ce qui est arrivé pendant une avance du temps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fact {
    /// Moteur coupé : début de la phase balistique.
    Cutoff,
    /// Début du freinage.
    Ignition,
    /// Arrivée, avec l'identifiant du lieu.
    Arrived(String),
    /// Réservoir presque vide : le vaisseau ne tient plus sa position et se met en orbite autour de ce lieu.
    Orbiting(String),
}

/// Où est le vaisseau.
#[derive(Debug)]
enum Place {
    At(String, Stay),
    Flying(Box<Flight>),
}

/// Comment le vaisseau reste près d'un lieu. Positions par rapport au centre du lieu.
#[derive(Debug, Clone, Copy)]
enum Stay {
    /// Immobile : le moteur compense la gravité, et brûle le prochain kilogramme à la date `next`.
    Hold { position: Vector, next: SimTime },
    /// Sur une orbite, moteur coupé.
    Orbit { since: SimTime, start: State },
}

/// Part balistique d'un changement de distance : un long élan, pour peu de propergol.
const LOCAL_COAST: f64 = 0.8;

#[derive(Debug)]
struct Flight {
    plan: Plan,
    cutoff: AppointmentId,
    ignition: AppointmentId,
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
    motor: &'a Motor,
    tank_model: &'a Tank,
    couch: &'a Couch,
    prices: Prices,
    propellant: ResourceId,
    tank: InventoryId,
    /// Propergol déjà brûlé, sorti du vaisseau.
    exhaust: InventoryId,
    /// Propergol brûlé avant un changement de cap : il quitte le réservoir à cette date.
    owed: (SimTime, u64),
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
        let missing = |key: &String| FlightError::UnknownEquipment(key.clone());
        let motor = content
            .engine(&ship.engine)
            .ok_or_else(|| missing(&ship.engine))?;
        let tank_model = content.tank(&ship.tank).ok_or_else(|| missing(&ship.tank))?;
        let couch = content.couch(&ship.couch).ok_or_else(|| missing(&ship.couch))?;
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
        // Le calcul de vol compte le propergol au kilogramme.
        let propellant = cargo::material_id(content, cargo::PROPELLANT)?;
        let kilogram = Mass::from_milligrams(1_000_000);
        if cargo::amount(content, propellant, kilogram)? != 1 {
            return Err(CargoError::Indivisible.into());
        }
        let mut reservoir = |capacity, initial| -> Result<InventoryId, CargoError> {
            let inventory = stores.add_inventory()?;
            stores.open(inventory, propellant, capacity, initial)?;
            Ok(inventory)
        };
        let tank = reservoir(
            cargo::amount(content, propellant, tank_model.capacity)?,
            cargo::amount(content, propellant, scenario.propellant)?,
        )?;
        let exhaust = reservoir(u64::MAX, 0)?;
        Ok(Self {
            content,
            system,
            ship,
            station: &scenario.station,
            engine: Recorder::new(engine),
            dock,
            hold,
            motor,
            tank_model,
            couch,
            prices: scenario.prices,
            propellant,
            tank,
            exhaust,
            owed: (SimTime(0), 0),
            place: Place::At(
                station.key.clone(),
                Stay::Hold {
                    position: scale([-1.0, 0.0, 0.0], station.parking_m as f64),
                    next: NEVER,
                },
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

    /// Propergol qui reste à cet instant, en kilogrammes, même pendant une poussée.
    #[must_use]
    pub fn propellant_kg(&self) -> u64 {
        let now = self.now();
        let stock = self
            .stores()
            .balance(self.tank, self.propellant)
            .map_or(0, |balance| balance.total);
        let owed = if now < self.owed.0 { self.owed.1 } else { 0 };
        stock.saturating_sub(owed + self.burning_kg())
    }

    /// Propergol que contient le réservoir plein, en kilogrammes.
    #[must_use]
    pub fn tank_kg(&self) -> u64 {
        self.tank_model.capacity.milligrams() / 1_000_000
    }

    /// Propergol brûlé par la poussée en cours, encore compté dans le stock du réservoir.
    fn burning_kg(&self) -> u64 {
        let now = self.now();
        self.flight().map_or(0, |plan| {
            let debited = if now < plan.cutoff { 0 } else { plan.used_kg[0] };
            plan.used_kg_at(now) - debited
        })
    }

    /// Masse du vaisseau, de son propergol et de sa cargaison, en kilogrammes.
    #[must_use]
    pub fn mass_kg(&self) -> u64 {
        let parts = [
            self.ship.dry_mass,
            self.motor.mass,
            self.tank_model.mass,
            self.couch.mass,
        ];
        let dry: u64 = parts.iter().map(|mass| mass.milligrams() / 1_000_000).sum();
        dry + self.propellant_kg() + self.hold.loaded_kg(self.stores())
    }

    /// Ce que peut le vaisseau à cet instant.
    #[must_use]
    pub fn drive_state(&self) -> Drive {
        Drive {
            mass_kg: self.mass_kg(),
            propellant_kg: self.propellant_kg(),
            thrust_n: self.motor.thrust_n,
            exhaust_m_s: self.motor.exhaust_m_s,
            crew_limit: self.couch.limit(),
        }
    }

    /// Prix qui servent à comparer les vols.
    #[must_use]
    pub fn prices(&self) -> Prices {
        self.prices
    }

    /// Lieu près duquel reste le vaisseau, immobile ou en orbite.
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
            Place::At(body, stay) => (body, stay_state(self.body(body)?, *stay, self.now())),
            Place::Flying(flight) => (&flight.plan.frame, flight.plan.relative(self.now())),
        };
        Ok((self.body(key)?, state))
    }

    fn body(&self, key: &str) -> Result<&'a Body, FlightError> {
        self.system.body(key).ok_or(FlightError::UnknownBody)
    }

    /// Durée d'un tour, en secondes, si le vaisseau est en orbite.
    #[must_use]
    pub fn orbit_period(&self) -> Option<f64> {
        let Place::At(key, Stay::Orbit { start, .. }) = &self.place else {
            return None;
        };
        let body = self.system.body(key)?;
        // L'orbite est circulaire : sa vitesse est constante.
        Some(std::f64::consts::TAU * norm(start.position).powi(3).sqrt() / body.mu.sqrt())
    }

    /// Lieu et état du vaisseau par rapport à lui. Refuse pendant un vol.
    fn stay(&self) -> Result<(&'a Body, State), FlightError> {
        if self.flight().is_some() {
            return Err(FlightError::InFlight);
        }
        self.ship_state()
    }

    /// Se met en orbite circulaire, à la distance actuelle. Sans effet si le vaisseau y est déjà.
    ///
    /// La poussée dure quelques secondes : elle est comptée comme immédiate.
    ///
    /// # Errors
    /// Refuse pendant un vol, trop loin du lieu, ou sans assez de propergol.
    pub fn orbit(&mut self) -> Result<(), FlightError> {
        let (body, state) = self.stay()?;
        if self.orbit_period().is_some() {
            return Ok(());
        }
        if norm(state.position) > self.system.reach(body) {
            return Err(FlightError::Distance);
        }
        let start = circular(body, state.position);
        self.push(norm(start.velocity))?;
        self.enter_orbit(body, start);
        Ok(())
    }

    /// Tient la position : s'arrête par rapport au lieu et compense sa gravité. Sans effet si c'est déjà le cas.
    ///
    /// # Errors
    /// Refuse pendant un vol, ou sans assez de propergol.
    pub fn hold_position(&mut self) -> Result<(), FlightError> {
        let (body, state) = self.stay()?;
        if self.orbit_period().is_none() {
            return Ok(());
        }
        self.push(norm(state.velocity))?;
        self.settle(body, state.position);
        Ok(())
    }

    /// Calcule un vol vers une autre distance du même lieu, dans la même direction.
    ///
    /// # Errors
    /// Refuse pendant un vol, ou une distance trop proche ou trop lointaine.
    pub fn plan_distance(&self, distance_m: f64) -> Result<Plan, FlightError> {
        let (body, start) = self.stay()?;
        if !(body.parking_m as f64..=self.system.reach(body)).contains(&distance_m)
            || (norm(start.position) - distance_m).abs() < 1.0
        {
            return Err(FlightError::Distance);
        }
        let settings = Settings {
            coast: LOCAL_COAST,
            ..Settings::default()
        };
        let drive = self.drive_state();
        Route::new(self.system, body, body, start, self.now(), drive, distance_m)?.plan(&settings)
    }

    /// Brûle tout de suite le propergol d'un petit changement de vitesse, en m/s.
    fn push(&mut self, change: f64) -> Result<(), FlightError> {
        let exhaust = self.motor.exhaust_m_s as f64;
        let needed_kg = burnt(self.mass_kg() as f64, exhaust, change).ceil() as u64;
        let free_kg = self.propellant_kg();
        if needed_kg > free_kg {
            return Err(FlightError::Propellant { needed_kg, free_kg });
        }
        self.carry((Line::new(self.tank, self.propellant, needed_kg), self.exhaust))
    }

    fn enter_orbit(&mut self, body: &Body, start: State) {
        let since = self.now();
        self.place = Place::At(body.key.clone(), Stay::Orbit { since, start });
    }

    /// Immobilise le vaisseau près d'un lieu et prévoit le prochain kilogramme brûlé.
    fn settle(&mut self, body: &Body, position: Vector) {
        let distance = norm(position);
        let moored = body.kind == BodyKind::Station && distance < body.parking_m as f64 + 1.0;
        let next = if moored {
            NEVER
        } else {
            let force = self.mass_kg() as f64 * body.mu / (distance * distance);
            let wait = self.motor.exhaust_m_s as f64 / force * 1e9;
            SimTime(self.now().0.saturating_add(wait as u64))
        };
        self.place = Place::At(body.key.clone(), Stay::Hold { position, next });
    }

    /// Brûle, à leur date, les kilogrammes qui tiennent le vaisseau immobile jusqu'à `date`.
    fn keep_still(
        &mut self,
        date: SimTime,
        due: &mut Vec<(SimTime, AppointmentId)>,
    ) -> Result<Option<(SimTime, Fact)>, FlightError> {
        while let Place::At(key, Stay::Hold { position, next }) = &self.place {
            let (body, position) = (self.body(key)?, *position);
            let next = (*next).max(self.soon());
            if next > date {
                break;
            }
            self.run(SimTime(next.0 - 1), due)?;
            let left = self.propellant_kg();
            if left > 0 {
                self.burn(next, 1)?;
            }
            self.run(next, due)?;
            // Le dernier kilogramme sert à se mettre en orbite, pour ne pas tomber.
            if left <= 1 {
                self.enter_orbit(body, circular(body, position));
                return Ok(Some((next, Fact::Orbiting(body.key.clone()))));
            }
            self.settle(body, position);
        }
        Ok(None)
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

    /// Remplit le réservoir avec le propergol du quai, autant que possible. Rend la masse ajoutée, en kilogrammes.
    ///
    /// # Errors
    /// Refuse hors du quai.
    pub fn refuel(&mut self) -> Result<u64, FlightError> {
        self.at_dock()?;
        let stock = |inventory| self.stores().balance(inventory, self.propellant);
        let free = stock(self.dock).map_or(0, |balance| balance.free());
        let amount = free.min(self.tank_kg().saturating_sub(self.propellant_kg()));
        if amount > 0 {
            self.carry((Line::new(self.dock, self.propellant, amount), self.tank))?;
        }
        Ok(amount)
    }

    /// Exécute un transport à la première date possible, une nanoseconde plus tard : il entre ainsi dans le journal.
    fn carry(&mut self, (line, to): Move) -> Result<(), FlightError> {
        let date = self.soon();
        self.engine.submit(date, Command::Transfer(line, to))?;
        self.run(date, &mut Vec::new())
    }

    /// Première date où le moteur accepte une commande.
    fn soon(&self) -> SimTime {
        SimTime(self.now().0.saturating_add(1))
    }

    /// Avance le moteur et note les rendez-vous échus. Rend le premier refus d'un transport.
    fn run(&mut self, date: SimTime, due: &mut Vec<(SimTime, AppointmentId)>) -> Result<(), FlightError> {
        let mut refusal = None;
        self.engine.run_until(date, |date, event| match event {
            Event::Due(id) => due.push((date, id)),
            Event::Refused(_, cause) => {
                refusal.get_or_insert(cause);
            }
            _ => {}
        })?;
        refusal.map_or(Ok(()), |cause| Err(CargoError::from(cause).into()))
    }

    fn at_dock(&self) -> Result<(), FlightError> {
        // Loin du quai ou en orbite autour de la station, le vaisseau n'est plus amarré.
        if matches!(&self.place, Place::At(key, Stay::Hold { next: NEVER, .. }) if key == self.station) {
            Ok(())
        } else {
            Err(FlightError::NotDocked)
        }
    }

    /// Calcule un vol depuis l'état actuel, même pendant un autre vol.
    ///
    /// Le plan est rendu même si le propergol manque : voir [`Plan::check`].
    ///
    /// # Errors
    /// Refuse un lieu inconnu, hors de portée, ou celui où est déjà le vaisseau.
    pub fn plan(&self, target: &str, settings: &Settings) -> Result<Plan, FlightError> {
        self.route(target)?.plan(settings)
    }

    /// Cherche le meilleur vol pour un objectif. Rend aussi les réglages trouvés.
    ///
    /// # Errors
    /// Comme [`Game::plan`], et refuse une durée trop courte.
    pub fn automatic(&self, target: &str, goal: Goal) -> Result<(Settings, Plan), FlightError> {
        self.route(target)?.automatic(goal)
    }

    fn route(&self, target: &str) -> Result<Route<'a>, FlightError> {
        let target = self.system.body(target).ok_or(FlightError::UnknownBody)?;
        if self.location() == Some(target.key.as_str()) {
            return Err(FlightError::SamePlace);
        }
        let (frame, start) = self.ship_state()?;
        let (drive, stop_m) = (self.drive_state(), target.parking_m as f64);
        Route::new(self.system, frame, target, start, self.now(), drive, stop_m)
    }

    /// Suit un plan. Le vol en cours, s'il y en a un, est abandonné.
    ///
    /// # Errors
    /// Refuse un plan calculé à une autre date, pour une autre masse ou un autre mouvement, ou sans assez de propergol.
    pub fn depart(&mut self, plan: Plan) -> Result<(), FlightError> {
        let (frame, start) = self.ship_state()?;
        let current = (self.now(), self.drive_state(), frame.key.as_str(), start);
        if (plan.departure, plan.drive, plan.frame.as_str(), plan.start) != current {
            return Err(FlightError::Stale);
        }
        plan.check()?;
        let mut booked = Vec::new();
        for date in [plan.cutoff, plan.ignition, plan.arrival] {
            match self.engine.schedule(date) {
                Ok(id) => booked.push(id),
                Err(error) => {
                    for id in booked {
                        self.engine.cancel(id);
                    }
                    return Err(error.into());
                }
            }
        }
        let [cutoff, ignition, arrival] = booked[..] else {
            return Err(FlightError::Unreachable);
        };
        let burning = self.burning_kg();
        if burning > 0 {
            let date = self.soon();
            self.burn(date, burning)?;
            self.owed = (date, burning);
        }
        let flight = Place::Flying(Box::new(Flight {
            plan,
            cutoff,
            ignition,
            arrival,
        }));
        if let Place::Flying(old) = std::mem::replace(&mut self.place, flight) {
            for id in [old.cutoff, old.ignition, old.arrival] {
                self.engine.cancel(id);
            }
        }
        Ok(())
    }

    /// Demande que `amount` kilogrammes quittent le réservoir à cette date.
    fn burn(&mut self, date: SimTime, amount: u64) -> Result<(), FlightError> {
        let line = Line::new(self.tank, self.propellant, amount);
        self.engine.submit(date, Command::Transfer(line, self.exhaust))?;
        Ok(())
    }

    /// Avance jusqu'à une date, comprise.
    ///
    /// # Errors
    /// Rend le refus du moteur, par exemple pour une date passée.
    pub fn advance_to(&mut self, date: SimTime) -> Result<Vec<(SimTime, Fact)>, FlightError> {
        let mut due = Vec::new();
        // Chaque poussée finie quitte le réservoir à sa date exacte, quel que soit le rythme des appels.
        let ends = self.flight().map_or([(date, 0); 2], |plan| {
            [(plan.cutoff, plan.used_kg[0]), (plan.arrival, plan.used_kg[1])]
        });
        for (end, used) in ends {
            if used > 0 && end > self.now() && end <= date {
                self.run(SimTime(end.0 - 1), &mut due)?;
                self.burn(end, used)?;
            }
        }
        // Le vaisseau tient sa position dès l'arrivée, même au milieu de cette avance.
        let arrival = self.flight().map(|plan| plan.arrival);
        if let Some(arrival) = arrival.filter(|arrival| *arrival <= date) {
            self.run(arrival, &mut due)?;
        } else if arrival.is_some() {
            self.run(date, &mut due)?;
        }
        let mut facts = self.follow(std::mem::take(&mut due))?;
        facts.extend(self.keep_still(date, &mut due)?);
        self.run(date, &mut due)?;
        Ok(facts)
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
        let elapsed = u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX);
        let ahead = elapsed.saturating_mul(u64::from(speed.get()));
        self.advance_to(SimTime(self.now().0.saturating_add(ahead)))
    }

    /// Applique les rendez-vous échus au vol en cours.
    fn follow(&mut self, due: Vec<(SimTime, AppointmentId)>) -> Result<Vec<(SimTime, Fact)>, FlightError> {
        let mut facts = Vec::new();
        for (date, id) in due {
            let Place::Flying(flight) = &self.place else {
                continue;
            };
            if id == flight.cutoff {
                // Sans phase balistique, le freinage suit aussitôt.
                if flight.plan.cutoff < flight.plan.ignition {
                    facts.push((date, Fact::Cutoff));
                }
            } else if id == flight.ignition {
                facts.push((date, Fact::Ignition));
            } else if id == flight.arrival {
                let (target, parking) = (flight.plan.target.clone(), flight.plan.parking);
                self.settle(self.body(&target)?, parking);
                facts.push((date, Fact::Arrived(target)));
            }
        }
        Ok(facts)
    }
}

/// Orbite circulaire qui passe par `position`, dans le plan le plus proche de celui du système.
fn circular(body: &Body, position: Vector) -> State {
    let mut along = cross([0.0, 0.0, 1.0], position);
    // Au-dessus d'un pôle, toutes les directions se valent.
    if norm(along) < 1e-6 * norm(position) {
        along = cross([1.0, 0.0, 0.0], position);
    }
    let speed = (body.mu / norm(position)).sqrt();
    State {
        position,
        velocity: scale(along, speed / norm(along)),
    }
}

/// État d'un vaisseau qui reste près de `body`.
fn stay_state(body: &Body, stay: Stay, now: SimTime) -> State {
    match stay {
        Stay::Hold { position, .. } => State {
            position,
            velocity: [0.0; 3],
        },
        Stay::Orbit { since, start } => {
            propagate(start, body.mu, seconds(SimTime(now.0.saturating_sub(since.0))))
        }
    }
}
