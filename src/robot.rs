//! Robots miniers.
//!
//! Un robot est une machine du moteur : ses trajets prennent le minerai dans un gisement et le posent en soute, sa
//! batterie les limite, et l'usure l'arrête. Le jeu décide quand il part, se recharge et s'entretient.

use simwright::{
    engine::{Command, Engine, Event, SimTime},
    industry::{Battery, BatteryId, Blocked, MachineId, Maintenance, Recipe, Status},
    replay::Recorder,
    resources::{InventoryId, Line, Refusal, ResourceId, Stores},
    units::{Energy, Mass, Power},
};

use crate::{
    cargo::{self, CargoError},
    content::Content,
    equipment::{RobotModel, Upkeep},
    flight::FlightError,
    system::System,
};

/// Ce qui vient d'arriver au robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RobotNews {
    /// Rentré à bord après un rappel.
    Back,
    /// La soute ne peut plus recevoir un chargement entier.
    HoldFull,
    /// Le gisement ne contient plus un chargement entier.
    Exhausted,
    /// En panne à bord, son chargement livré. Il faut le réparer.
    Broken,
    /// L'entretien demandé attend des pièces de rechange.
    NoParts,
    /// Entretien ou réparation terminé. Le robot reprend sa mission, s'il en avait une.
    Serviced,
}

impl RobotNews {
    /// Clé du texte affiché.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Back => "robot.back",
            Self::HoldFull => "robot.hold_full",
            Self::Exhausted => "robot.exhausted",
            Self::Broken => "robot.broken",
            Self::NoParts => "robot.no_parts",
            Self::Serviced => "robot.serviced",
        }
    }
}

/// Occupation du robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// À bord, sans rien à faire.
    Idle,
    /// Dehors, ou sur le point de partir.
    Mining,
    /// À bord, en charge jusqu'à cette date.
    Charging(SimTime),
    /// À bord, en entretien ou en réparation jusqu'à cette date.
    Servicing(SimTime),
    /// À bord, en panne.
    Broken,
}

/// Un matériau à extraire dans un lieu.
#[derive(Debug, Clone)]
pub struct Site {
    pub body: String,
    pub material: String,
    pub(crate) inventory: InventoryId,
    pub(crate) resource: ResourceId,
    /// Masse d'une unité de stock, en milligrammes.
    pub(crate) unit_mg: u64,
}

/// Ouvre les gisements du système, communs à tous les robots.
pub(crate) fn open_sites(
    engine: &mut Engine,
    content: &Content,
    system: &System,
) -> Result<Vec<Site>, FlightError> {
    let mut sites = Vec::new();
    for body in &system.bodies {
        for (material, mass) in &body.deposits {
            let resource = cargo::material_id(content, material)?;
            let stock = cargo::amount(content, resource, *mass)?;
            sites.push(Site {
                body: body.key.clone(),
                material: material.clone(),
                inventory: open(engine.stores_mut(), resource, stock)?,
                resource,
                unit_mg: mass.milligrams() / stock,
            });
        }
    }
    Ok(sites)
}

/// Robot du vaisseau, ou à vendre au quai.
#[derive(Debug)]
pub struct Robot<'a> {
    pub model: &'a RobotModel,
    /// Trajet vers chaque gisement : son stock et la recette du chargement.
    trips: Vec<(InventoryId, Recipe)>,
    machine: MachineId,
    battery: BatteryId,
    /// Énergie d'un trajet.
    trip_energy: Energy,
    hold: InventoryId,
    /// Réserve de pièces de rechange.
    pub(crate) parts: InventoryId,
    pub(crate) part: ResourceId,
    /// Gisement de la mission, où le robot retourne après une charge ou un entretien.
    site: Option<usize>,
    /// Fin de la charge en cours.
    charging: Option<SimTime>,
    /// Date où le moteur reçoit les derniers ordres.
    ordered: SimTime,
    /// Le joueur attend le retour du robot.
    recalled: bool,
    /// La panne en cours a été annoncée.
    told: bool,
    service_at: Option<SimTime>,
}

/// Plus grand nombre de trajets commandés d'un coup.
const MOST_TRIPS: u64 = 10_000;

fn upkeep(content: &Content, part: ResourceId, upkeep: Upkeep) -> Result<Recipe, CargoError> {
    Ok(Recipe {
        inputs: vec![(part, cargo::amount(content, part, upkeep.parts)?)],
        outputs: Vec::new(),
        duration: upkeep.duration,
        // Le robot est à bord : l'entretien ne prend rien à sa batterie.
        power: Power::default(),
    })
}

impl<'a> Robot<'a> {
    /// Prépare un robot chargé, neuf et à l'arrêt.
    pub(crate) fn new(
        engine: &mut Recorder,
        content: &Content,
        sites: &[Site],
        model: &'a RobotModel,
        hold: InventoryId,
    ) -> Result<Self, FlightError> {
        let mut trips = Vec::new();
        for site in sites {
            let load = cargo::amount(content, site.resource, model.load)?;
            let recipe = Recipe {
                inputs: vec![(site.resource, load)],
                outputs: vec![(site.resource, load)],
                duration: model.trip,
                power: model.trip_power,
            };
            trips.push((site.inventory, recipe));
        }
        let part = cargo::material_id(content, cargo::SPARE_PARTS)?;
        let parts = engine.add_inventory().map_err(CargoError::from)?;
        let amount = cargo::amount(content, part, model.parts)?;
        engine
            .open(parts, part, amount, amount)
            .map_err(CargoError::from)?;
        let service = upkeep(content, part, model.service)?;
        // Le premier ordre du joueur donnera au robot son gisement.
        let machine = engine.add_machine(service.clone(), parts, hold);
        engine.set_cycles(machine, Some(0))?;
        engine.set_maintenance(
            machine,
            Some(Maintenance {
                limit: model.trips_before_failure,
                wear: 0,
                recipe: service,
                repair: Some(upkeep(content, part, model.repair)?),
                from: parts,
                to: parts,
            }),
        )?;
        let battery = engine.add_battery(Battery {
            capacity: model.battery,
            charge: model.battery,
            recharge: Power::default(),
        });
        engine.set_battery(machine, Some(battery))?;
        Ok(Self {
            model,
            trips,
            machine,
            battery,
            trip_energy: model.trip_power.during(model.trip),
            hold,
            parts,
            part,
            site: None,
            charging: None,
            ordered: SimTime(0),
            recalled: false,
            told: false,
            service_at: None,
        })
    }

    /// Occupation à cet instant.
    #[must_use]
    pub fn task(&self, engine: &Engine) -> Task {
        match engine.machine(self.machine) {
            Some(Status::Running { .. }) => Task::Mining,
            Some(Status::Maintenance { until, .. }) => Task::Servicing(until),
            _ if self.is_broken(engine) => Task::Broken,
            _ => match self.charging {
                Some(until) => Task::Charging(until),
                None if self.site.is_some() => Task::Mining,
                None => Task::Idle,
            },
        }
    }

    /// Rang du gisement où le robot travaille, ou retournera après sa charge ou son entretien.
    #[must_use]
    pub fn site(&self) -> Option<usize> {
        self.site
    }

    /// Le robot est-il dehors, ou sur le point de partir ?
    #[must_use]
    pub fn is_out(&self, engine: &Engine) -> bool {
        self.task(engine) == Task::Mining
    }

    fn trips_with(&self, mut energy: Energy) -> u64 {
        let mut trips = 0;
        while trips < MOST_TRIPS
            && let Some(left) = energy.checked_sub(self.trip_energy)
        {
            energy = left;
            trips += 1;
        }
        trips
    }

    /// Trajets que permet encore la batterie, sans compter celui en cours.
    #[must_use]
    pub fn charge(&self, engine: &Engine) -> u64 {
        engine
            .battery(self.battery)
            .map_or(0, |battery| self.trips_with(battery.free()))
    }

    /// Trajets que permet la batterie pleine.
    #[must_use]
    pub fn full_charge(&self) -> u64 {
        self.trips_with(self.model.battery)
    }

    /// Trajets faits depuis le dernier entretien.
    #[must_use]
    pub fn wear(&self, engine: &Engine) -> u64 {
        engine.wear(self.machine).map_or(0, |wear| wear.cycles)
    }

    #[must_use]
    pub fn is_broken(&self, engine: &Engine) -> bool {
        self.wear(engine) >= self.model.trips_before_failure.get()
    }

    /// Pièces de rechange à bord, en kilogrammes.
    #[must_use]
    pub fn parts_kg(&self, stores: &Stores) -> u64 {
        // Une unité de pièces pèse la masse de la réserve divisée par sa capacité.
        stores.balance(self.parts, self.part).map_or(0, |stock| {
            kilograms(self.model.parts) * stock.total / stock.capacity.max(1)
        })
    }

    /// Début et fin du trajet en cours.
    #[must_use]
    pub fn trip(&self, engine: &Engine) -> Option<(SimTime, SimTime)> {
        match engine.machine(self.machine)? {
            Status::Running { since, until } => Some((since, until)),
            _ => None,
        }
    }

    /// Date de l'entretien programmé.
    #[must_use]
    pub fn service_date(&self) -> Option<SimTime> {
        self.service_at
    }

    /// Prochaine date, après la date actuelle, où le robot change d'état.
    pub(crate) fn next_date(&self, engine: &Engine) -> Option<SimTime> {
        let now = engine.now();
        let change = match engine.machine(self.machine) {
            Some(Status::Running { until, .. } | Status::Maintenance { until, .. }) => Some(until),
            _ => None,
        };
        [change, self.charging, self.service_at, Some(self.ordered)]
            .into_iter()
            .flatten()
            .filter(|date| *date > now)
            .min()
    }

    /// Envoie le robot à un gisement. En charge ou en entretien, il partira ensuite.
    pub(crate) fn send(&mut self, site: usize, engine: &Engine) -> Result<Vec<Command>, FlightError> {
        match self.task(engine) {
            Task::Mining => return Err(FlightError::RobotOut),
            Task::Broken => return Err(FlightError::RobotBroken),
            Task::Idle | Task::Charging(_) | Task::Servicing(_) => {}
        }
        self.possible(site, engine.stores())
            .map_err(|cause| match cause {
                Refusal::NotEnoughStock { .. } => FlightError::NoDeposit,
                cause => CargoError::from(cause).into(),
            })?;
        self.site = Some(site);
        self.recalled = false;
        let (inventory, recipe) = &self.trips[site];
        let mut orders = vec![Command::SetRecipe {
            machine: self.machine,
            recipe: recipe.clone(),
            from: *inventory,
            to: self.hold,
        }];
        orders.extend(self.next_orders(engine, &mut Vec::new()));
        self.ordered = after(engine.now());
        Ok(orders)
    }

    /// Un trajet de plus est-il possible : assez de minerai, et assez de place en soute ?
    fn possible(&self, site: usize, stores: &Stores) -> Result<(), Refusal> {
        let (inventory, recipe) = &self.trips[site];
        let lines = |inventory, parts: &[(ResourceId, u64)]| -> Vec<Line> {
            let line = |(resource, amount): &(ResourceId, u64)| Line::new(inventory, *resource, *amount);
            parts.iter().map(line).collect()
        };
        stores.check(
            &lines(*inventory, &recipe.inputs),
            &lines(self.hold, &recipe.outputs),
        )
    }

    /// Fait rentrer le robot à la fin de son trajet. À bord, il y reste.
    pub(crate) fn recall(&mut self, engine: &Engine) -> Vec<Command> {
        if self.site.take().is_none() {
            return Vec::new();
        }
        self.recalled = self.trip(engine).is_some() || self.ordered > engine.now();
        self.cycles(0, engine)
    }

    fn cycles(&mut self, trips: u64, engine: &Engine) -> Vec<Command> {
        self.ordered = after(engine.now());
        vec![Command::SetCycles {
            machine: self.machine,
            cycles: Some(trips),
        }]
    }

    /// Programme un entretien, ou la réparation d'un robot en panne.
    pub(crate) fn plan_service(&mut self, date: SimTime, engine: &Engine) -> Result<(), FlightError> {
        let upkeep = if self.is_broken(engine) {
            self.model.repair
        } else {
            self.model.service
        };
        let needed_kg = kilograms(upkeep.parts);
        if self.parts_kg(engine.stores()) < needed_kg {
            return Err(FlightError::NoParts { needed_kg });
        }
        self.service_at = Some(date);
        Ok(())
    }

    /// Met le robot à jour quand le moteur vient d'atteindre une date, d'après ce que le moteur a signalé.
    pub(crate) fn update(
        &mut self,
        engine: &Engine,
        events: &[Event],
        news: &mut Vec<RobotNews>,
    ) -> Vec<Command> {
        let now = engine.now();
        let mut orders = Vec::new();
        for event in events {
            match event {
                Event::MaintenanceFinished(machine) if *machine == self.machine => {
                    news.push(RobotNews::Serviced)
                }
                Event::Blocked(machine, _) if *machine != self.machine => {}
                Event::Blocked(_, Blocked::Stores(Refusal::NotEnoughStock { needed, .. }))
                    if needed.inventory == self.parts =>
                {
                    news.push(RobotNews::NoParts);
                }
                Event::Blocked(_, Blocked::Stores(cause)) if self.site.is_some() => {
                    news.push(finished(cause));
                    self.site = None;
                    orders.extend(self.cycles(0, engine));
                }
                _ => {}
            }
        }
        if self.service_at.is_some_and(|date| date <= now) {
            self.service_at = None;
            self.ordered = after(now);
            orders.push(Command::Maintain(self.machine));
        }
        let broken = self.is_broken(engine);
        if broken && !self.told {
            news.push(RobotNews::Broken);
        }
        self.told = broken;
        if self.ordered <= now {
            orders.extend(self.next_orders(engine, news));
        }
        orders
    }

    /// Choisit la suite quand le robot a fini ses trajets : partir, se charger ou rester à bord.
    fn next_orders(&mut self, engine: &Engine, news: &mut Vec<RobotNews>) -> Vec<Command> {
        let now = engine.now();
        if engine.machine(self.machine) != Some(Status::Done) {
            return Vec::new();
        }
        if self.recalled {
            self.recalled = false;
            news.push(RobotNews::Back);
        }
        // Savoir que la mission est finie avant une longue charge, et non après.
        if let Some(Err(cause)) = self.site.map(|site| self.possible(site, engine.stores())) {
            news.push(finished(&cause));
            self.site = None;
        }
        let plug = |power| Command::SetRecharge(self.battery, power);
        let mut orders = Vec::new();
        match self.charging {
            Some(until) if until > now => return orders,
            Some(_) => {
                self.charging = None;
                orders.push(plug(Power::default()));
            }
            None => {}
        }
        let Some(battery) = engine.battery(self.battery) else {
            return orders;
        };
        // En mission, le robot vide sa batterie avant de la recharger.
        let trips = self.trips_with(battery.free());
        if self.site.is_some() && trips > 0 {
            orders.extend(self.cycles(trips, engine));
            return orders;
        }
        let missing = battery.capacity.checked_sub(battery.charge);
        let missing = missing.filter(|missing| *missing > Energy::default());
        if let Some(wait) = missing.and_then(|missing| self.model.charge_power.time_for(missing)) {
            // La charge commence quand le moteur reçoit l'ordre.
            let start = after(now);
            self.ordered = start;
            self.charging = start.checked_add(wait);
            orders.push(plug(self.model.charge_power));
        }
        orders
    }
}

/// Pourquoi le robot a fini sa mission.
fn finished(cause: &Refusal) -> RobotNews {
    match cause {
        Refusal::NotEnoughStock { .. } => RobotNews::Exhausted,
        _ => RobotNews::HoldFull,
    }
}

/// Première date où le moteur accepte une commande.
fn after(now: SimTime) -> SimTime {
    SimTime(now.0.saturating_add(1))
}

fn kilograms(mass: Mass) -> u64 {
    mass.milligrams() / 1_000_000
}

/// Crée un stock plein d'une seule ressource.
fn open(stores: &mut Stores, resource: ResourceId, amount: u64) -> Result<InventoryId, CargoError> {
    let inventory = stores.add_inventory()?;
    stores.open(inventory, resource, amount, amount)?;
    Ok(inventory)
}
