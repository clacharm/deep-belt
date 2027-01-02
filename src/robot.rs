//! Robot minier : ce que fait le robot du vaisseau, trajet après trajet.
//!
//! Le moteur mène les trajets : chaque gisement a sa machine, qui prend le minerai et le pose en soute. Le jeu
//! décide du nombre de trajets, d'après la batterie et l'usure.

use simwright::{
    engine::{Engine, SimDuration, SimTime},
    industry::{Blocked, MachineId, Recipe, Status},
    resources::{InventoryId, Refusal, ResourceId},
    units::Power,
};

use crate::{
    cargo::{self, CargoError},
    content::Content,
    equipment::RobotModel,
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
    /// Entretien ou réparation terminé.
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
            Self::Serviced => "robot.serviced",
        }
    }
}

/// Occupation du robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// À bord, sans rien à faire.
    Idle,
    /// Trajets vers le gisement de ce rang.
    Mining(usize),
    /// À bord, en charge jusqu'à cette date, puis retour au gisement s'il y en a un.
    Charging(SimTime, Option<usize>),
    /// À bord, en entretien ou en réparation jusqu'à cette date.
    Servicing(SimTime, Option<usize>),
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
    machine: MachineId,
}

/// Robot du vaisseau.
#[derive(Debug)]
pub struct Robot<'a> {
    pub model: &'a RobotModel,
    pub(crate) sites: Vec<Site>,
    pub(crate) task: Task,
    /// Trajets que permet encore la batterie.
    pub(crate) charge: u64,
    /// Trajets faits depuis le dernier entretien.
    pub(crate) wear: u64,
    /// Date où le moteur reçoit le dernier ordre donné à la machine.
    ordered: SimTime,
    recalled: bool,
    /// La machine a reçu l'ordre de s'arrêter après le trajet en cours.
    stopping: bool,
    service_at: Option<SimTime>,
}

/// Ordre à donner à une machine : le nombre de trajets à faire encore.
pub(crate) type Order = (MachineId, u64);

fn after(now: SimTime, minutes: u64) -> SimTime {
    SimTime(now.0.saturating_add(minutes.saturating_mul(60_000_000_000)))
}

impl<'a> Robot<'a> {
    /// Ouvre les gisements du système et prépare leurs machines, à l'arrêt.
    pub(crate) fn new(
        engine: &mut Engine,
        content: &Content,
        system: &System,
        model: &'a RobotModel,
        hold: InventoryId,
    ) -> Result<Self, FlightError> {
        let duration = model
            .trip_minutes
            .checked_mul(60)
            .and_then(SimDuration::from_secs);
        let duration = duration.ok_or(FlightError::Unreachable)?;
        let mut sites = Vec::new();
        for body in &system.bodies {
            for (material, mass) in &body.deposits {
                let resource = cargo::material_id(content, material)?;
                let stock = cargo::amount(content, resource, *mass)?;
                let load = cargo::amount(content, resource, model.load)?;
                let stores = engine.stores_mut();
                let inventory = stores.add_inventory().map_err(CargoError::from)?;
                stores
                    .open(inventory, resource, stock, stock)
                    .map_err(CargoError::from)?;
                let recipe = Recipe {
                    inputs: vec![(resource, load)],
                    outputs: vec![(resource, load)],
                    duration,
                    // La batterie se compte en trajets, pas en énergie.
                    power: Power::from_watts(0).ok_or(FlightError::Unreachable)?,
                };
                let machine = engine.add_machine(recipe, inventory, hold);
                engine.set_cycles(machine, Some(0))?;
                sites.push(Site {
                    body: body.key.clone(),
                    material: material.clone(),
                    inventory,
                    resource,
                    unit_mg: mass.milligrams() / stock,
                    machine,
                });
            }
        }
        Ok(Self {
            model,
            sites,
            task: Task::Idle,
            charge: model.battery_trips,
            wear: 0,
            ordered: SimTime(0),
            recalled: false,
            stopping: false,
            service_at: None,
        })
    }

    #[must_use]
    pub fn task(&self) -> Task {
        self.task
    }

    /// Gisement où le robot travaille, ou retournera après sa charge ou son entretien.
    #[must_use]
    pub fn site(&self) -> Option<&Site> {
        let (Task::Mining(index) | Task::Charging(_, Some(index)) | Task::Servicing(_, Some(index))) =
            self.task
        else {
            return None;
        };
        self.sites.get(index)
    }

    /// Trajets que permet encore la batterie.
    #[must_use]
    pub fn charge(&self) -> u64 {
        self.charge
    }

    /// Trajets faits depuis le dernier entretien.
    #[must_use]
    pub fn wear(&self) -> u64 {
        self.wear
    }

    #[must_use]
    pub fn is_broken(&self) -> bool {
        self.wear >= self.model.trips_before_failure
    }

    /// Début et fin du trajet en cours.
    #[must_use]
    pub fn trip(&self, engine: &Engine) -> Option<(SimTime, SimTime)> {
        let Task::Mining(index) = self.task else {
            return None;
        };
        match engine.machine(self.sites.get(index)?.machine)? {
            Status::Running { since, until } => Some((since, until)),
            _ => None,
        }
    }

    /// Prochaine date, après `now`, où le robot change d'état.
    pub(crate) fn next_date(&self, engine: &Engine) -> Option<SimTime> {
        let now = engine.now();
        let change = match self.task {
            Task::Idle => None,
            Task::Mining(_) if self.ordered > now => Some(self.ordered),
            Task::Mining(_) => self.trip(engine).map(|(_, until)| until),
            Task::Charging(until, _) | Task::Servicing(until, _) => Some(until),
        };
        [change, self.service_at]
            .into_iter()
            .flatten()
            .filter(|date| *date > now)
            .min()
    }

    /// Envoie le robot, ou le fait partir après sa charge.
    pub(crate) fn send(&mut self, site: usize, now: SimTime) -> Result<Option<Order>, FlightError> {
        if self.is_broken() && !matches!(self.task, Task::Servicing(..)) {
            return Err(FlightError::RobotBroken);
        }
        match &mut self.task {
            Task::Mining(_) => Err(FlightError::RobotOut),
            Task::Charging(_, next) | Task::Servicing(_, next) => {
                *next = Some(site);
                Ok(None)
            }
            Task::Idle => Ok(Some(self.leave(site, now))),
        }
    }

    fn leave(&mut self, site: usize, now: SimTime) -> Order {
        self.task = Task::Mining(site);
        self.recalled = false;
        self.stopping = false;
        self.ordered = SimTime(now.0.saturating_add(1));
        let trips = self.charge.min(self.model.trips_before_failure - self.wear);
        (self.sites[site].machine, trips)
    }

    /// Fait rentrer le robot à la fin de son trajet.
    pub(crate) fn recall(&mut self, now: SimTime) -> Option<Order> {
        match &mut self.task {
            Task::Mining(_) => {
                self.recalled = true;
                self.stop(now)
            }
            Task::Charging(_, next) | Task::Servicing(_, next) => {
                *next = None;
                None
            }
            Task::Idle => None,
        }
    }

    /// Le trajet en cours se termine toujours.
    fn stop(&mut self, now: SimTime) -> Option<Order> {
        let Task::Mining(index) = self.task else {
            return None;
        };
        self.stopping = true;
        self.ordered = SimTime(now.0.saturating_add(1));
        Some((self.sites[index].machine, 0))
    }

    /// Programme un entretien. Le robot finit d'abord son trajet ou sa charge.
    pub(crate) fn plan_service(&mut self, date: SimTime) {
        self.service_at = Some(date);
    }

    /// Date de l'entretien programmé.
    #[must_use]
    pub fn service_date(&self) -> Option<SimTime> {
        self.service_at
    }

    /// Met le robot à jour quand le moteur vient d'atteindre une date. `trips` : trajets finis à cette date.
    pub(crate) fn update(&mut self, engine: &Engine, trips: u64, news: &mut Vec<RobotNews>) -> Option<Order> {
        let now = engine.now();
        self.charge = self.charge.saturating_sub(trips);
        self.wear += trips;
        let service_due = self.service_at.is_some_and(|date| date <= now);
        match self.task {
            Task::Mining(index) => {
                // L'ordre de départ ou d'arrêt n'est pas encore arrivé à la machine.
                if self.ordered > now {
                    return None;
                }
                match engine.machine(self.sites[index].machine) {
                    Some(Status::Blocked(cause)) => {
                        news.push(match cause {
                            Blocked::Stores(Refusal::NotEnoughStock { .. }) => RobotNews::Exhausted,
                            _ => RobotNews::HoldFull,
                        });
                        let order = self.stop(now);
                        self.come_aboard(None, now, news);
                        order
                    }
                    Some(Status::Running { .. }) if service_due && !self.stopping => self.stop(now),
                    Some(Status::Running { .. }) => None,
                    _ => {
                        let next = (!self.recalled).then_some(index);
                        if self.recalled {
                            news.push(RobotNews::Back);
                        }
                        self.come_aboard(next, now, news)
                    }
                }
            }
            Task::Charging(until, next) if until <= now => {
                self.charge = self.model.battery_trips;
                self.come_aboard(next, now, news)
            }
            Task::Servicing(until, next) if until <= now => {
                self.wear = 0;
                news.push(RobotNews::Serviced);
                self.come_aboard(next, now, news)
            }
            Task::Idle if service_due => self.come_aboard(None, now, news),
            _ => None,
        }
    }

    /// Choisit la suite à bord : entretien, charge, puis retour au gisement `next`.
    fn come_aboard(&mut self, next: Option<usize>, now: SimTime, news: &mut Vec<RobotNews>) -> Option<Order> {
        self.recalled = false;
        let missing = self.model.battery_trips - self.charge;
        if self.service_at.is_some_and(|date| date <= now) {
            self.service_at = None;
            let minutes = if self.is_broken() {
                self.model.repair_minutes
            } else {
                self.model.service_minutes
            };
            self.task = Task::Servicing(after(now, minutes), next);
            return None;
        }
        if self.is_broken() {
            if matches!(self.task, Task::Mining(_)) {
                news.push(RobotNews::Broken);
            }
            self.task = Task::Idle;
            return None;
        }
        // En mission, le robot vide sa batterie avant de la recharger.
        if missing > 0 && (next.is_none() || self.charge == 0) {
            let minutes = (self.model.charge_minutes * missing).div_ceil(self.model.battery_trips);
            self.task = Task::Charging(after(now, minutes), next);
            return None;
        }
        match next {
            Some(site) => Some(self.leave(site, now)),
            None => {
                self.task = Task::Idle;
                None
            }
        }
    }
}
