//! Partie en cours : le moteur, le quai, le vaisseau et son vol.

use std::{num::NonZeroU32, time::Duration};

use simwright::{
    engine::{AppointmentId, Command, Engine, Event, Lot, Random, SimDuration, SimTime, Source, SourceId},
    industry::Recipe,
    replay::{Journal, Recorder},
    resources::{InventoryId, Line, Refusal, ResourceId, Stores},
    units::{Mass, Power},
};

use crate::{
    cargo::{self, CargoError, Hold, Move},
    content::{Content, Ship},
    equipment::{Couch, Engine as Motor, Tank},
    flight::{Drive, FlightError, Goal, Plan, Route, Settings, burnt},
    robot::{self, Robot, RobotNews, Site},
    scenario::{self, Arrivals, DockStock, Prices, RobotLot, Scenario},
    system::{Body, BodyKind, State, System, Vector, cross, norm, propagate, scale},
    trade::{self, Account, Payment, Sale},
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
    /// Nouvelle d'un robot du vaisseau, désigné par son rang.
    Robot(usize, RobotNews),
    /// Un arrivage au quai : matériau et masse livrée, en kilogrammes.
    Delivered(String, u64),
    /// Un nouveau robot à vendre, désigné par son modèle.
    RobotForSale(String),
    /// Échéance de la dette prélevée.
    Paid,
    /// Échéance impayée : la mission est perdue.
    Missed,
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

/// Robot à vendre au quai.
#[derive(Debug)]
pub struct Offer<'a> {
    pub robot: Robot<'a>,
    pub credits: u64,
}

/// Ce que le moteur a signalé pendant une avance.
#[derive(Default)]
struct Seen {
    due: Vec<(SimTime, AppointmentId)>,
    /// Ce qui concerne les machines : les robots, et la consommation du quai.
    robots: Vec<Event>,
    /// Arrivages au quai : date, ressource et quantité livrée.
    arrivals: Vec<(SimTime, ResourceId, u64)>,
    refusal: Option<Refusal>,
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
    /// Stocks et prix du quai.
    market: &'a [DockStock],
    account: Account,
    propellant: ResourceId,
    tank: InventoryId,
    /// Propergol déjà brûlé, sorti du vaisseau.
    exhaust: InventoryId,
    /// Propergol brûlé avant un changement de cap : il quitte le réservoir à cette date.
    owed: (SimTime, u64),
    place: Place,
    /// Gisements du système.
    sites: Vec<Site>,
    robots: Vec<Robot<'a>>,
    /// Robots à vendre.
    offers: Vec<Offer<'a>>,
    /// Arrivages de marchandises au quai.
    source: Option<SourceId>,
    /// Arrivages de robots : règles, tirages et prochaine date.
    robot_source: Option<(&'a Arrivals<RobotLot>, Random, SimTime)>,
    /// Faits que l'appelant n'a pas encore reçus.
    facts: Vec<(SimTime, Fact)>,
}

/// Robots que le marché peut garder en vente.
const MOST_OFFERS: usize = 5;

fn hours(count: u64) -> Result<SimDuration, FlightError> {
    SimDuration::from_secs(count * 3_600).ok_or(FlightError::Unreachable)
}

/// Date du prochain arrivage après `now`, tirée à la seconde.
fn later<T>(random: &mut Random, arrivals: &Arrivals<T>, now: SimTime) -> SimTime {
    let wait = random.between(arrivals.shortest_hours * 3_600, arrivals.longest_hours * 3_600);
    SimTime(now.0.saturating_add(wait * 1_000_000_000))
}

fn add_source(
    engine: &mut Engine,
    content: &Content,
    scenario: &Scenario,
    arrivals: &Arrivals<scenario::Lot>,
    dock: InventoryId,
) -> Result<SourceId, FlightError> {
    let mut lots = Vec::new();
    for lot in &arrivals.lots {
        let resource = cargo::material_id(content, &lot.material)?;
        lots.push(Lot {
            resource,
            least: cargo::amount(content, resource, lot.least)?,
            most: cargo::amount(content, resource, lot.most)?,
            weight: lot.weight,
        });
    }
    Ok(engine.add_source(Source {
        random: Random::named(scenario.seed, "dock"),
        shortest: hours(arrivals.shortest_hours)?,
        longest: hours(arrivals.longest_hours)?,
        to: dock,
        lots,
    })?)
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
        let model = content.robot(&ship.robot).ok_or_else(|| missing(&ship.robot))?;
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
        let sites = robot::open_sites(&mut engine, content, system)?;
        for stock in &scenario.dock {
            let id = cargo::material_id(content, &stock.material)?;
            let used = cargo::amount(content, id, stock.hourly_use)?;
            if used > 0 {
                let recipe = Recipe {
                    inputs: vec![(id, used)],
                    outputs: Vec::new(),
                    duration: hours(1)?,
                    power: Power::default(),
                };
                engine.add_machine(recipe, dock, dock);
            }
        }
        let source = scenario
            .deliveries
            .as_ref()
            .map(|arrivals| add_source(&mut engine, content, scenario, arrivals, dock))
            .transpose()?;
        let robot_source = scenario.robot_deliveries.as_ref().map(|arrivals| {
            let mut random = Random::named(scenario.seed, "robots");
            let next = later(&mut random, arrivals, SimTime(0));
            (arrivals, random, next)
        });
        let mut engine = Recorder::new(engine);
        let mut build = |model| Robot::new(&mut engine, content, &sites, model, hold.inventory());
        let robots = vec![build(model)?];
        let mut offers = Vec::new();
        for (key, credits) in &scenario.robots {
            let model = content.robot(key).ok_or_else(|| missing(key))?;
            offers.push(Offer {
                robot: build(model)?,
                credits: *credits,
            });
        }
        Ok(Self {
            content,
            system,
            ship,
            station: &scenario.station,
            engine,
            dock,
            hold,
            motor,
            tank_model,
            couch,
            prices: scenario.prices,
            market: &scenario.dock,
            account: Account::new(scenario.money),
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
            sites,
            robots,
            offers,
            source,
            robot_source,
            facts: Vec::new(),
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
        let robots: u64 = self
            .robots
            .iter()
            .map(|robot| robot.model.mass.milligrams() / 1_000_000 + robot.parts_kg(self.stores()))
            .sum();
        dry + robots + self.propellant_kg() + self.hold.loaded_kg(self.stores())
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

    /// Argent du joueur.
    #[must_use]
    pub fn account(&self) -> &Account {
        &self.account
    }

    /// Le vaisseau est-il amarré au quai, où l'on achète et vend ?
    #[must_use]
    pub fn is_docked(&self) -> bool {
        self.at_dock().is_ok()
    }

    /// Prix d'une tonne au quai. Refuse un matériau dont il ne fait pas commerce.
    fn price(&self, material: &str) -> Result<u64, FlightError> {
        let stock = self.market.iter().find(|stock| stock.material == material);
        stock.map(|stock| stock.credits_t).ok_or(FlightError::NoBuyer)
    }

    /// Achète un matériau au quai et le charge en soute. Rend le prix payé.
    ///
    /// # Errors
    /// Refuse hors du quai, sans assez d'argent, ou si la soute ou le quai refusent.
    pub fn buy(&mut self, material: &str, mass: Mass) -> Result<u64, FlightError> {
        self.at_dock()?;
        let order = self.hold.loading(self.content, self.dock, material, mass)?;
        let needed = trade::cost(mass, self.price(material)?);
        self.pay_and_carry(needed, order)?;
        Ok(needed)
    }

    /// Paie puis transporte. Le transport avance l'horloge : payer après laisserait l'échéance passer devant.
    fn pay_and_carry(&mut self, needed: u64, order: Move) -> Result<(), FlightError> {
        if !self.account.spend(needed) {
            return Err(FlightError::NoMoney { needed });
        }
        self.carry(order).inspect_err(|_| self.account.refund(needed))
    }

    /// Vend au quai jusqu'à `mass` d'un matériau. Le quai prend ce que sa place permet, le reste demeure en soute.
    ///
    /// # Errors
    /// Refuse hors du quai, ou si rien ne peut être vendu.
    pub fn sell(&mut self, material: &str, mass: Mass) -> Result<Sale, FlightError> {
        self.at_dock()?;
        let credits_t = self.price(material)?;
        let resource = cargo::material_id(self.content, material)?;
        let offered = cargo::amount(self.content, resource, mass)?;
        let unit = self.hold.units().iter().find(|(id, _)| *id == resource);
        let unit = unit.ok_or(FlightError::NothingToSell)?.1;
        let hold = self.hold.inventory();
        let stock = |inventory| self.stores().balance(inventory, resource);
        let aboard = stock(hold).map_or(0, |balance| balance.free()).min(offered);
        if aboard == 0 {
            return Err(FlightError::NothingToSell);
        }
        let sold = stock(self.dock).map_or(0, |balance| balance.room()).min(aboard);
        if sold == 0 {
            return Err(FlightError::NoBuyer);
        }
        self.carry((Line::new(hold, resource, sold), self.dock))?;
        let mass = Mass::from_milligrams(sold * unit);
        let credits = trade::worth(mass, credits_t);
        self.account.earn(credits);
        Ok(Sale {
            material: material.to_owned(),
            mass_kg: mass.milligrams() / 1_000_000,
            credits,
        })
    }

    /// Vend toute la cargaison que le quai peut prendre.
    ///
    /// # Errors
    /// Comme [`Game::sell`].
    pub fn sell_all(&mut self) -> Result<Vec<Sale>, FlightError> {
        self.at_dock()?;
        // Une cargaison dont le quai ne fait pas commerce n'a pas d'acheteur.
        let refusal = if self.hold.loaded_kg(self.stores()) > 0 {
            FlightError::NoBuyer
        } else {
            FlightError::NothingToSell
        };
        let mut sales = Vec::new();
        for stock in self.market {
            match self.sell(&stock.material, self.aboard(&stock.material)?) {
                Ok(sale) => sales.push(sale),
                Err(FlightError::NothingToSell | FlightError::NoBuyer) => {}
                Err(error) => return Err(error),
            }
        }
        if sales.is_empty() { Err(refusal) } else { Ok(sales) }
    }

    /// Masse d'un matériau en soute.
    fn aboard(&self, material: &str) -> Result<Mass, FlightError> {
        let resource = cargo::material_id(self.content, material)?;
        let unit = self.hold.units().iter().find(|(id, _)| *id == resource);
        let stock = self.stores().balance(self.hold.inventory(), resource);
        let total = unit.zip(stock).map_or(0, |((_, unit), stock)| stock.total * unit);
        Ok(Mass::from_milligrams(total))
    }

    /// Paie la révision du moteur.
    ///
    /// # Errors
    /// Refuse hors du quai, ou sans assez d'argent.
    pub fn overhaul(&mut self) -> Result<(), FlightError> {
        self.at_dock()?;
        let needed = self.account.terms().overhaul;
        let done = self.account.overhaul();
        done.then_some(()).ok_or(FlightError::NoMoney { needed })
    }

    /// Paie l'échéance avant sa date.
    ///
    /// # Errors
    /// Refuse hors du quai, sans assez d'argent, ou après sa date.
    pub fn pay(&mut self) -> Result<(), FlightError> {
        self.at_dock()?;
        if self.account.payment() == Payment::Missed {
            return Err(FlightError::Overdue);
        }
        let needed = self.account.terms().payment;
        let done = self.account.pay();
        done.then_some(()).ok_or(FlightError::NoMoney { needed })
    }

    /// Achète du propergol pour remplir le réservoir, autant que le quai et l'argent le permettent. Rend la masse
    /// ajoutée, en kilogrammes.
    ///
    /// # Errors
    /// Refuse hors du quai.
    pub fn refuel(&mut self) -> Result<u64, FlightError> {
        self.supply(cargo::PROPELLANT, self.propellant, self.tank)
    }

    /// Achète des pièces de rechange pour compléter la réserve de chaque robot. Rend la masse ajoutée, en kilogrammes.
    ///
    /// # Errors
    /// Refuse hors du quai.
    pub fn restock_parts(&mut self) -> Result<u64, FlightError> {
        self.at_dock()?;
        let reserves: Vec<_> = self
            .robots
            .iter()
            .map(|robot| (robot.part, robot.parts))
            .collect();
        let mut added = 0;
        for (part, reserve) in reserves {
            added += self.supply(cargo::SPARE_PARTS, part, reserve)?;
        }
        Ok(added)
    }

    /// Robots à vendre au quai.
    #[must_use]
    pub fn offers(&self) -> &[Offer<'a>] {
        &self.offers
    }

    /// Places de la baie des robots.
    #[must_use]
    pub fn robot_bays(&self) -> usize {
        self.ship.robot_bays
    }

    /// Achète un robot du quai, livré chargé avec ses pièces de rechange. Rend le prix payé.
    ///
    /// # Errors
    /// Refuse hors du quai, sans assez d'argent ou sans place dans la baie.
    pub fn buy_robot(&mut self, offer: usize) -> Result<u64, FlightError> {
        self.at_dock()?;
        let needed = self.offers.get(offer).ok_or(FlightError::UnknownRobot)?.credits;
        if self.robots.len() >= self.ship.robot_bays {
            return Err(FlightError::NoBay);
        }
        if !self.account.spend(needed) {
            return Err(FlightError::NoMoney { needed });
        }
        self.robots.push(self.offers.remove(offer).robot);
        Ok(needed)
    }

    /// Achète de quoi remplir un stock du vaisseau. Rend la masse ajoutée, en kilogrammes.
    fn supply(&mut self, material: &str, resource: ResourceId, to: InventoryId) -> Result<u64, FlightError> {
        self.at_dock()?;
        // Un quai qui n'en vend pas n'ajoute rien.
        let Ok(credits_t) = self.price(material) else {
            return Ok(0);
        };
        let unit = self.hold.units().iter().find(|(id, _)| *id == resource);
        let unit = unit.map_or(0, |(_, unit)| *unit);
        let stock = |inventory| self.stores().balance(inventory, resource);
        let amount = stock(self.dock)
            .map_or(0, |balance| balance.free())
            .min(stock(to).map_or(0, |balance| balance.room()))
            .min(self.account.affordable(Mass::from_milligrams(unit), credits_t));
        if amount == 0 {
            return Ok(0);
        }
        let mass = Mass::from_milligrams(amount * unit);
        let order = (Line::new(self.dock, resource, amount), to);
        self.pay_and_carry(trade::cost(mass, credits_t), order)?;
        Ok(mass.milligrams() / 1_000_000)
    }

    /// Exécute un transport à la première date possible, une nanoseconde plus tard : il entre ainsi dans le journal.
    fn carry(&mut self, (line, to): Move) -> Result<(), FlightError> {
        let date = self.soon();
        self.engine.submit(date, Command::Transfer(line, to))?;
        self.reach(date)
    }

    /// Première date où le moteur accepte une commande.
    fn soon(&self) -> SimTime {
        SimTime(self.now().0.saturating_add(1))
    }

    /// Avance le moteur et note les rendez-vous et les trajets finis. Garde le premier refus d'un transport.
    fn run(&mut self, date: SimTime, seen: &mut Seen) -> Result<(), FlightError> {
        self.engine.run_until(date, |date, event| match event {
            Event::Due(id) => seen.due.push((date, id)),
            Event::Blocked(..) | Event::MaintenanceFinished(_) => seen.robots.push(event),
            Event::Arrived {
                resource, delivered, ..
            } => seen.arrivals.push((date, resource, delivered)),
            Event::Refused(_, cause) => {
                seen.refusal.get_or_insert(cause);
            }
            _ => {}
        })?;
        Ok(())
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
        if self.robots.iter().any(|robot| robot.is_out(self.engine())) {
            return Err(FlightError::RobotOut);
        }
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
        // Les robots à bord ne retourneront pas au gisement que le vaisseau quitte.
        for robot in 0..self.robots.len() {
            self.recall(robot)?;
        }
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
        self.reach(date)?;
        Ok(std::mem::take(&mut self.facts))
    }

    /// Avance d'une date importante à la suivante : le résultat ne dépend pas du rythme des appels.
    fn reach(&mut self, date: SimTime) -> Result<(), FlightError> {
        while let Some(next) = self.next_date().filter(|next| *next < date) {
            self.step(next)?;
        }
        self.step(date)
    }

    /// Prochaine date où le jeu doit agir, après la date actuelle.
    fn next_date(&self) -> Option<SimTime> {
        let now = self.now();
        let ship = match &self.place {
            Place::Flying(flight) => [flight.plan.cutoff, flight.plan.arrival]
                .into_iter()
                .find(|date| *date > now),
            Place::At(_, Stay::Hold { next, .. }) => Some((*next).max(self.soon())),
            Place::At(_, Stay::Orbit { .. }) => None,
        };
        let robots = self
            .robots
            .iter()
            .filter_map(|robot| robot.next_date(self.engine()));
        let due = self.account.due().filter(|date| *date > now);
        let market = self.robot_source.as_ref().map(|(.., next)| *next);
        [ship, due, market].into_iter().flatten().chain(robots).min()
    }

    /// Avance jusqu'à `date`, sans date importante entre les deux, puis applique ce qui s'y passe.
    fn step(&mut self, date: SimTime) -> Result<(), FlightError> {
        let mut seen = Seen::default();
        let known = self.facts.len();
        // Une poussée finie, ou un kilogramme brûlé sur place, quitte le réservoir à sa date exacte.
        let holding = match &self.place {
            Place::At(key, Stay::Hold { position, next }) if (*next).max(self.soon()) <= date => {
                Some((self.body(key)?, *position, self.propellant_kg()))
            }
            _ => None,
        };
        let burnt = match &self.place {
            Place::Flying(flight) if date > self.now() => {
                let plan = &flight.plan;
                let ends = [(plan.cutoff, plan.used_kg[0]), (plan.arrival, plan.used_kg[1])];
                ends.into_iter()
                    .filter(|(end, _)| *end == date)
                    .map(|(_, used)| used)
                    .sum()
            }
            _ => holding.map_or(0, |(.., left)| left.min(1)),
        };
        if burnt > 0 {
            self.run(SimTime(date.0 - 1), &mut seen)?;
            self.burn(date, burnt)?;
        }
        self.run(date, &mut seen)?;
        for (date, resource, amount) in std::mem::take(&mut seen.arrivals) {
            let units = self.hold.units().iter().find(|(id, _)| *id == resource);
            let mass_kg = units.map_or(0, |(_, unit)| unit * amount / 1_000_000);
            let stocked =
                |stock: &&DockStock| cargo::material_id(self.content, &stock.material) == Ok(resource);
            if let Some(stock) = self.market.iter().find(stocked).filter(|_| mass_kg > 0) {
                self.facts
                    .push((date, Fact::Delivered(stock.material.clone(), mass_kg)));
            }
        }
        self.follow(std::mem::take(&mut seen.due))?;
        if let Some((body, position, left)) = holding {
            // Le dernier kilogramme sert à se mettre en orbite, pour ne pas tomber.
            if left <= 1 {
                self.enter_orbit(body, circular(body, position));
                self.facts.push((date, Fact::Orbiting(body.key.clone())));
            } else {
                self.settle(body, position);
            }
        }
        if self.account.due().is_some_and(|due| due <= date) {
            let fact = match self.account.collect() {
                Payment::Paid => Fact::Paid,
                _ => Fact::Missed,
            };
            self.facts.push((date, fact));
        }
        self.receive_robot(date)?;
        for index in 0..self.robots.len() {
            let mut news = Vec::new();
            let orders = self.robots[index].update(self.engine.engine(), &seen.robots, &mut news);
            self.facts
                .extend(news.into_iter().map(|news| (date, Fact::Robot(index, news))));
            self.order(orders)?;
        }
        // Arrivages et phases du vol sont lus séparément : les remettre dans l'ordre.
        self.facts[known..].sort_by_key(|(date, _)| *date);
        seen.refusal
            .map_or(Ok(()), |cause| Err(CargoError::from(cause).into()))
    }

    /// Met en vente le robot qui arrive à cette date, s'il y en a un et si le marché a de la place.
    fn receive_robot(&mut self, date: SimTime) -> Result<(), FlightError> {
        let Some((arrivals, random, next)) = self.robot_source.as_mut().filter(|(.., next)| *next <= date)
        else {
            return Ok(());
        };
        let total = arrivals.lots.iter().map(|lot| u64::from(lot.weight)).sum();
        let mut drawn = random.between(1, total);
        let found = arrivals.lots.iter().find(|lot| {
            let weight = u64::from(lot.weight);
            let here = drawn <= weight;
            drawn = drawn.saturating_sub(weight);
            here
        });
        // Le prix est tiré même sans place : les arrivages suivants ne changent pas.
        let found = found.map(|lot| (lot, random.between(lot.least_credits, lot.most_credits)));
        *next = later(random, arrivals, date);
        let Some((lot, credits)) = found.filter(|_| self.offers.len() < MOST_OFFERS) else {
            return Ok(());
        };
        let missing = || FlightError::UnknownEquipment(lot.model.clone());
        let model = self.content.robot(&lot.model).ok_or_else(missing)?;
        let hold = self.hold.inventory();
        let robot = Robot::new(&mut self.engine, self.content, &self.sites, model, hold)?;
        self.offers.push(Offer { robot, credits });
        self.facts.push((date, Fact::RobotForSale(lot.model.clone())));
        Ok(())
    }

    /// Date du prochain arrivage de marchandises au quai.
    #[must_use]
    pub fn next_delivery(&self) -> Option<SimTime> {
        self.engine.engine().source(self.source?)?.next
    }

    /// Transmet au moteur les ordres d'un robot.
    fn order(&mut self, orders: Vec<Command>) -> Result<(), FlightError> {
        for command in orders {
            self.engine.submit(self.soon(), command)?;
        }
        Ok(())
    }

    /// Robots du vaisseau. Leur rang sert à leur donner des ordres.
    #[must_use]
    pub fn robots(&self) -> &[Robot<'a>] {
        &self.robots
    }

    /// Gisement où un robot travaille, ou retournera.
    #[must_use]
    pub fn site_of(&self, robot: &Robot<'_>) -> Option<&Site> {
        self.sites.get(robot.site()?)
    }

    /// Ce qu'un robot peut encore extraire au lieu actuel : matériau et masse en kilogrammes.
    #[must_use]
    pub fn deposits(&self) -> Vec<(&str, u64)> {
        let here = self.location();
        let sites = self.sites.iter().filter(|site| here == Some(site.body.as_str()));
        sites
            .map(|site| {
                let stock = self.stores().balance(site.inventory, site.resource);
                let total = stock.map_or(0, |stock| stock.total);
                (site.material.as_str(), total * site.unit_mg / 1_000_000)
            })
            .collect()
    }

    /// Envoie un robot extraire un matériau, jusqu'à ce que la soute soit pleine. En charge ou en entretien, il
    /// partira ensuite.
    ///
    /// # Errors
    /// Refuse un matériau absent de ce lieu, un robot inconnu, déjà dehors ou en panne.
    pub fn mine(&mut self, robot: usize, material: &str) -> Result<(), FlightError> {
        let here = self.location();
        let found = |site: &Site| here == Some(site.body.as_str()) && site.material == material;
        let site = self.sites.iter().position(found);
        let robot = self.robots.get_mut(robot).ok_or(FlightError::UnknownRobot)?;
        let site = site.ok_or(FlightError::NoDeposit)?;
        let orders = robot.send(site, self.engine.engine())?;
        self.order(orders)
    }

    /// Rappelle un robot : il finit son trajet, puis reste à bord.
    ///
    /// # Errors
    /// Refuse un robot inconnu, ou rend le refus du moteur.
    pub fn recall(&mut self, robot: usize) -> Result<(), FlightError> {
        let robot = self.robots.get_mut(robot).ok_or(FlightError::UnknownRobot)?;
        let orders = robot.recall(self.engine.engine());
        self.order(orders)
    }

    /// Programme l'entretien d'un robot, ou sa réparation s'il est en panne. Une date passée vaut tout de suite.
    /// Il finit d'abord son trajet, et reprend sa mission ensuite.
    ///
    /// # Errors
    /// Refuse un robot inconnu, ou s'il manque des pièces de rechange.
    pub fn service_robot(&mut self, robot: usize, date: SimTime) -> Result<(), FlightError> {
        let date = date.max(self.soon());
        let robot = self.robots.get_mut(robot).ok_or(FlightError::UnknownRobot)?;
        robot.plan_service(date, self.engine.engine())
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
    fn follow(&mut self, due: Vec<(SimTime, AppointmentId)>) -> Result<(), FlightError> {
        for (date, id) in due {
            let Place::Flying(flight) = &self.place else {
                continue;
            };
            if id == flight.cutoff {
                // Sans phase balistique, le freinage suit aussitôt.
                if flight.plan.cutoff < flight.plan.ignition {
                    self.facts.push((date, Fact::Cutoff));
                }
            } else if id == flight.ignition {
                self.facts.push((date, Fact::Ignition));
            } else if id == flight.arrival {
                let (target, parking) = (flight.plan.target.clone(), flight.plan.parking);
                self.settle(self.body(&target)?, parking);
                self.facts.push((date, Fact::Arrived(target)));
            }
        }
        Ok(())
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
