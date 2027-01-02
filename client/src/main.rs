//! Fenêtre 3D de Deep Belt.
//!
//! Elle lit l'état de la partie et lui transmet des ordres. Elle ne calcule aucune règle du jeu.
//! Le vaisseau est toujours à l'origine de la scène : les nombres à virgule restent précis de près.

// Bevy décrit dans le type de chaque paramètre les entités que lit un système.
#![allow(clippy::type_complexity)]

mod capture;
mod computer;
mod fleet;
mod models;
mod panes;
mod robots;
mod view;

use std::{num::NonZeroU32, path::PathBuf, process::ExitCode};

use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    input::{
        keyboard::Key,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    },
    math::DVec3,
    post_process::bloom::Bloom,
    prelude::*,
    ui::Pressed,
    ui_widgets::Button,
    window::WindowResolution,
};
use clap::Parser;
use deep_belt::{
    content::{Content, Sources},
    equipment::STANDARD_GRAVITY,
    flight::FlightError,
    game::{Fact, Game, Offer, seconds},
    robot::{Robot, Task},
    system::{BodyKind, norm},
    texts,
    trade::{Outcome, Payment},
};
use simwright::localization::{Translations, requested_language};

use computer::{Chart, Computer, ROWS, Route, Row, limit_key};
use models::{Flame, Workshop};
use panes::{Act, Cell, Line, NamePlate, plain};
use view::{SPEEDS, to_scene};

/// Window for Deep Belt.
#[derive(Parser)]
struct Arguments {
    /// Content folder.
    #[arg(long, value_name = "DIR", default_value = "content")]
    content: PathBuf,
    /// Id of the scenario.
    #[arg(long, value_name = "ID", default_value = "space:first_trip")]
    scenario: String,
    /// Language of the texts, such as en or fr.
    #[arg(long, value_name = "CODE")]
    lang: Option<String>,
    /// Fly the first trip alone, save pictures in this folder, then quit.
    #[arg(long, value_name = "DIR")]
    capture: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    /// Derrière le vaisseau, qui est légèrement devant.
    Chase,
    Cockpit,
    /// Derrière un robot, pour le voir travailler.
    Robot,
    /// Écran du calculateur de vol.
    Computer,
}

/// La partie et les choix d'affichage du joueur.
#[derive(Resource)]
struct Session {
    game: Game<'static>,
    texts: Translations,
    language: String,
    /// Destination choisie, dans l'ordre des lieux du système.
    target: usize,
    speed: usize,
    paused: bool,
    view: View,
    /// Message au centre, et secondes restantes.
    message: (String, f32),
    /// Angles de la caméra autour du vaisseau.
    orbit: Vec2,
    computer: Computer,
    /// Trajet chargé, qui attend l'ordre de départ.
    route: Option<Route>,
    /// Secondes pendant lesquelles la touche de départ est tenue. Négatif : attendre qu'elle soit relâchée.
    held: f32,
    /// Secondes avant le prochain calcul du trajet chargé.
    refresh: f32,
    /// Toutes les touches sont affichées.
    help: bool,
    /// Matériau choisi parmi ceux du lieu.
    ore: usize,
    /// Dernière issue annoncée.
    outcome: Outcome,
    /// Robot qui reçoit les ordres, ou tous.
    chosen: Option<usize>,
    /// Robot à vendre affiché. Ce nombre augmente sans limite, comme `ore`.
    offer: usize,
}

impl Session {
    fn say(&self, key: &str, arguments: &[(&str, &dyn std::fmt::Display)]) -> String {
        self.texts.text(&self.language, key, arguments)
    }

    fn announce(&mut self, text: String) {
        self.message = (text, 4.0);
    }

    fn shown_message(&self) -> String {
        if self.message.1 > 0.0 {
            self.message.0.clone()
        } else {
            String::new()
        }
    }

    fn target_key(&self) -> &str {
        &self.game.system().bodies[self.target].key
    }

    /// Lieu regardé : la destination en vol, sinon celui où est le vaisseau.
    fn focus(&self) -> &str {
        match self.game.flight() {
            Some(plan) => &plan.target,
            None => self.game.location().unwrap_or_default(),
        }
    }

    /// Choisit un autre lieu que celui où est le vaisseau.
    fn next_target(&mut self, forward: bool) {
        let count = self.game.system().bodies.len();
        for _ in 0..count {
            self.target = (self.target + if forward { 1 } else { count - 1 }) % count;
            if self.game.location() != Some(self.target_key()) {
                break;
            }
        }
    }

    /// Recalcule le vol préparé à partir de maintenant.
    fn solve(&mut self) {
        let target = self.target_key().to_owned();
        self.computer.solve(&self.game, &target);
    }

    fn open_computer(&mut self) {
        self.view = View::Computer;
        let target = self.target_key();
        // Une autre destination que celle du vol en cours : le joueur prépare déjà la suite.
        self.computer.editing = self.game.flight().is_none_or(|plan| plan.target != target);
        self.solve();
        self.computer.survey(&self.game);
    }

    /// Choisit le lieu suivant de la liste des destinations.
    fn next_stop(&mut self, forward: bool) {
        let stops = &self.computer.stops;
        let count = stops.len();
        if count == 0 {
            return;
        }
        let current = stops.iter().position(|stop| stop.place == self.target);
        let step = if forward { 1 } else { count - 1 };
        self.pick(stops[current.map_or(0, |index| (index + step) % count)].place);
    }

    /// Prépare un vol vers ce lieu.
    fn pick(&mut self, place: usize) {
        let body = self.game.system().bodies.get(place);
        if body.is_none_or(|body| self.game.location() == Some(body.key.as_str())) {
            return;
        }
        self.target = place;
        self.computer.editing = true;
        self.solve();
    }

    /// Change le réglage choisi du calculateur.
    fn change_setting(&mut self, forward: bool) {
        self.computer.editing = true;
        if ROWS[self.computer.row] == Row::Target {
            self.next_stop(forward);
        } else if self.computer.adjust(forward) {
            self.solve();
        }
    }

    /// Le temps s'arrête tant que le joueur prépare un vol.
    fn is_planning(&self) -> bool {
        self.view == View::Computer && self.computer.editing
    }

    /// Touches propres au calculateur.
    fn use_computer(&mut self, keys: &ButtonInput<Key>, scroll: f32) {
        if keys.just_pressed(Key::ArrowDown) {
            self.computer.row = (self.computer.row + 1) % ROWS.len();
        }
        if keys.just_pressed(Key::ArrowUp) {
            self.computer.row = (self.computer.row + ROWS.len() - 1) % ROWS.len();
        }
        for (key, forward) in [(Key::ArrowLeft, false), (Key::ArrowRight, true)] {
            if keys.just_pressed(key) {
                self.change_setting(forward);
            }
        }
        self.computer.zoom = (self.computer.zoom * (scroll * 0.1).exp()).clamp(0.5, 2.0e4);
    }

    /// Charge le vol préparé et revient au poste de pilotage. Le vaisseau ne part pas.
    fn load(&mut self) {
        self.solve();
        let plan = self.computer.plan.clone();
        match plan.and_then(|plan| plan.check().map(|()| plan)) {
            Ok(plan) => {
                let target = self.target_key().to_owned();
                let name = self.say(&target, &[]);
                self.route = Some(Route {
                    target,
                    choices: self.computer.choices,
                    plan,
                });
                self.view = View::Cockpit;
                let text = self.say("client.loaded", &[("place", &name)]);
                self.announce(text);
            }
            Err(error) => self.refuse(&error),
        }
    }

    /// Recalcule de temps en temps le trajet chargé : les lieux bougent, et la masse change.
    fn refresh_route(&mut self, elapsed: f32) {
        self.refresh -= elapsed;
        if self.refresh > 0.0 {
            return;
        }
        self.refresh = 1.0;
        if let Some(route) = &mut self.route {
            let now = (self.game.now(), self.game.mass_kg());
            if (route.plan.departure, route.plan.drive.mass_kg) != now
                && let Ok(plan) = route.choices.plan(&self.game, &route.target)
            {
                route.plan = plan;
            }
        }
    }

    /// Temps pendant lequel tenir la touche de départ. Changer de cap en vol demande plus d'insistance.
    fn needed_hold(&self) -> f32 {
        if self.game.flight().is_some() { 4.0 } else { 1.5 }
    }

    /// Protège le départ : la touche doit être tenue, et la relâcher annule.
    fn hold_departure(&mut self, pressed: bool, elapsed: f32) {
        if !pressed {
            if self.held > 0.0 {
                self.message.1 = 0.0;
            }
            self.held = 0.0;
            return;
        }
        if self.held < 0.0 {
            return;
        }
        if self.route.is_none() {
            self.held = -1.0;
            let text = self.say("client.no_route", &[]);
            return self.announce(text);
        }
        self.held += elapsed;
        let left = self.needed_hold() - self.held;
        if left > 0.0 {
            let key = if self.game.flight().is_some() {
                "client.hold_change"
            } else {
                "client.hold_departure"
            };
            let text = self.say(key, &[("left", &format!("{left:.1}"))]);
            self.announce(text);
        } else {
            self.held = -1.0;
            self.depart();
        }
    }

    /// Suit le trajet chargé, recalculé pour cet instant.
    fn depart(&mut self) {
        let Some(mut route) = self.route.take() else {
            let text = self.say("client.no_route", &[]);
            return self.announce(text);
        };
        let plan = route.choices.plan(&self.game, &route.target);
        match plan.and_then(|plan| self.game.depart(plan)) {
            Ok(()) => {
                self.computer.editing = false;
                let bodies = &self.game.system().bodies;
                let index = bodies.iter().position(|body| body.key == route.target);
                self.target = index.unwrap_or(self.target);
                let name = self.say(&route.target, &[]);
                let text = self.say("client.departed", &[("place", &name)]);
                self.announce(text);
            }
            Err(error) => {
                // Le trajet reste chargé : il suffit souvent de rappeler un robot.
                self.route = Some(route);
                self.refuse(&error);
            }
        }
    }

    /// Passe de l'arrêt à l'orbite, ou l'inverse.
    fn toggle_orbit(&mut self) {
        let orbiting = self.game.orbit_period().is_some();
        let (result, key) = if orbiting {
            (self.game.hold_position(), "client.holding")
        } else {
            (self.game.orbit(), "client.in_orbit")
        };
        match result {
            Ok(()) => {
                let text = self.say(key, &[]);
                self.announce(text);
            }
            Err(error) => self.refuse(&error),
        }
    }

    /// Double la distance au lieu, ou la divise par deux.
    fn change_distance(&mut self, away: bool) {
        let result = self.game.ship_state().and_then(|(body, state)| {
            let wanted = norm(state.position) * if away { 2.0 } else { 0.5 };
            let wanted = wanted.clamp(body.parking_m as f64, self.game.system().reach(body));
            let plan = self.game.plan_distance(wanted)?;
            self.game.depart(plan)?;
            Ok(wanted)
        });
        match result {
            Ok(wanted) => {
                let text = self.say("client.moving", &[("distance", &view::distance(wanted))]);
                self.announce(text);
            }
            Err(error) => self.refuse(&error),
        }
    }

    /// Matériau que le robot irait extraire ici, et masse restante en kilogrammes.
    fn ore(&self) -> Option<(String, u64)> {
        let deposits = self.game.deposits();
        let index = self.ore.checked_rem(deposits.len())?;
        deposits.get(index).map(|(key, left)| ((*key).to_owned(), *left))
    }

    /// Robots qui reçoivent les ordres du joueur.
    fn chosen(&self) -> std::ops::Range<usize> {
        self.chosen
            .map_or(0..self.game.robots().len(), |robot| robot..robot + 1)
    }

    fn choose(&mut self, robot: Option<usize>) {
        if robot.is_some_and(|robot| robot >= self.game.robots().len()) {
            return self.refuse(&FlightError::UnknownRobot);
        }
        self.chosen = robot;
        let text = match robot {
            Some(robot) => self.say("client.chosen", &[("robot", &(robot + 1))]),
            None => self.say("client.chosen_all", &[]),
        };
        self.announce(text);
    }

    /// Donne un ordre aux robots choisis. Le premier refus n'est montré que si aucun robot n'accepte.
    fn command(
        &mut self,
        text: String,
        mut order: impl FnMut(&mut Game<'static>, usize) -> Result<(), FlightError>,
    ) {
        let results: Vec<_> = self.chosen().map(|robot| order(&mut self.game, robot)).collect();
        if results.iter().any(Result::is_ok) {
            self.announce(text);
        } else if let Some(Err(error)) = results.first() {
            self.refuse(error);
        }
    }

    /// Envoie les robots choisis au travail, ou les rappelle s'il y en a un en mission.
    fn toggle_robots(&mut self) {
        let robots = &self.game.robots()[self.chosen()];
        if robots.iter().any(|robot| robot.site().is_some()) {
            let text = self.say("client.recalled", &[]);
            self.command(text, |game, robot| game.recall(robot));
        } else {
            let ore = self.ore().map(|(key, _)| key).unwrap_or_default();
            let name = self.say(&ore, &[]);
            let text = self.say("client.sent", &[("material", &name)]);
            self.command(text, |game, robot| game.mine(robot, &ore));
        }
    }

    /// Entretient les robots choisis. Pour tous, répare d'abord ceux en panne, s'il y en a.
    fn service_robots(&mut self) {
        let text = self.say("client.service", &[]);
        let robots = self.game.robots();
        let broken: Vec<bool> = robots
            .iter()
            .map(|robot| robot.is_broken(self.game.engine()))
            .collect();
        let urgent = self.chosen.is_none() && broken.contains(&true);
        self.command(text, |game, robot| {
            if urgent && !broken[robot] {
                return Err(FlightError::UnknownRobot);
            }
            let now = game.now();
            game.service_robot(robot, now)
        });
    }

    /// Robot à vendre affiché, et son rang.
    fn offer(&self) -> Option<(usize, &Offer<'static>)> {
        let offers = self.game.offers();
        let index = self.offer.checked_rem(offers.len())?;
        Some((index, &offers[index]))
    }

    /// Achète le robot à vendre affiché.
    fn buy_robot(&mut self) {
        let Some((index, offer)) = self.offer() else {
            let text = self.say("client.no_offer", &[]);
            return self.announce(text);
        };
        let name = self.say(&offer.robot.model.key, &[]);
        match self.game.buy_robot(index) {
            Ok(credits) => {
                let text = self.say("client.hired", &[("robot", &name), ("credits", &credits)]);
                self.announce(text);
            }
            Err(error) => self.refuse(&error),
        }
    }

    /// Occupation d'un robot, en toutes lettres.
    fn task_text(&self, robot: &Robot<'_>) -> String {
        let game = &self.game;
        let left = |until| view::clock(seconds(until) - seconds(game.now()));
        match robot.task(game.engine()) {
            Task::Broken => self.say("client.robot_broken", &[]),
            Task::Idle => self.say("client.robot_idle", &[]),
            Task::Mining => match game.site_of(robot) {
                Some(site) => {
                    let name = self.say(&site.material, &[]);
                    self.say("client.robot_mining", &[("material", &name)])
                }
                // Rappelé, le robot finit son trajet sans autre mission.
                None => self.say("client.robot_returning", &[]),
            },
            Task::Charging(until) => self.say("client.robot_charging", &[("time", &left(until))]),
            Task::Servicing(until) => self.say("client.robot_servicing", &[("time", &left(until))]),
        }
    }

    /// Lignes du tableau de bord sur la soute, les robots et ceux à vendre.
    fn robot_lines(&self) -> Vec<String> {
        let game = &self.game;
        let loaded = game.hold().loaded_kg(game.stores());
        let full = game.hold().capacity_kg(game.stores());
        let mut lines = vec![self.say("client.hold", &[("loaded", &loaded), ("full", &full)])];
        for (index, robot) in game.robots().iter().enumerate() {
            let line = self.say(
                "client.robot",
                &[
                    ("robot", &(index + 1)),
                    ("task", &self.task_text(robot)),
                    ("charge", &robot.charge(game.engine())),
                    ("battery", &robot.full_charge()),
                    ("wear", &robot.wear(game.engine())),
                    ("limit", &robot.model.trips_before_failure),
                    ("parts", &robot.parts_kg(game.stores())),
                ],
            );
            let mark = if self.chosen == Some(index) { "> " } else { "" };
            lines.push(format!("{mark}{line}"));
        }
        if game.is_docked()
            && let Some((_, offer)) = self.offer()
        {
            let name = self.say(&offer.robot.model.key, &[]);
            let arguments: [(&str, &dyn std::fmt::Display); 5] = [
                ("robot", &name),
                ("credits", &offer.credits),
                ("load", &(offer.robot.model.load.milligrams() / 1_000_000)),
                ("count", &game.robots().len()),
                ("bays", &game.robot_bays()),
            ];
            lines.push(self.say("client.offer", &arguments));
        }
        if let Some((ore, left)) = self.ore() {
            let name = self.say(&ore, &[]);
            lines.push(self.say("client.ore", &[("material", &name), ("left", &left)]));
        }
        lines
    }

    /// Direction de l'étoile. Elle est à l'origine du système, à l'opposé de la position du vaisseau.
    fn sun(&self) -> Vec3 {
        self.game.ship_state().map_or(Vec3::X, |(frame, _)| {
            -to_scene(self.game.body_state(frame).position)
                .as_vec3()
                .normalize_or_zero()
        })
    }

    /// Vend la cargaison que le quai peut prendre.
    fn sell(&mut self) {
        match self.game.sell_all() {
            Ok(sales) => {
                let mass: u64 = sales.iter().map(|sale| sale.mass_kg).sum();
                let credits: u64 = sales.iter().map(|sale| sale.credits).sum();
                let text = self.say("client.sold", &[("mass", &mass), ("credits", &credits)]);
                self.announce(text);
                self.tell_outcome();
            }
            Err(error) => self.refuse(&error),
        }
    }

    /// Paie l'échéance de la dette, qui peut faire perdre la mission, puis la révision du moteur.
    fn settle(&mut self) {
        let account = self.game.account();
        let (result, key) = if account.payment() == Payment::Due {
            (self.game.pay(), "client.paid")
        } else if !account.is_overhauled() {
            (self.game.overhaul(), "client.overhauled")
        } else {
            (Ok(()), "client.nothing_due")
        };
        match result {
            Ok(()) => {
                let text = self.say(key, &[]);
                self.announce(text);
                self.tell_outcome();
            }
            Err(error) => self.refuse(&error),
        }
    }

    /// Annonce la fin de la mission. La partie continue ensuite.
    fn tell_outcome(&mut self) {
        let outcome = self.game.account().outcome();
        if outcome != self.outcome {
            self.outcome = outcome;
            let goal = self.game.account().terms().goal;
            let text = self.say(outcome.key(), &[("goal", &goal)]);
            self.announce(text);
        }
    }

    /// Lignes du tableau de bord sur l'argent et la mission.
    fn money_lines(&self) -> Vec<String> {
        let account = self.game.account();
        let (credits, goal) = (account.credits(), account.terms().goal);
        let mut lines = vec![self.say("client.money", &[("credits", &credits), ("goal", &goal)])];
        if !account.is_overhauled() {
            let amount = account.terms().overhaul;
            lines.push(self.say("client.overhaul_due", &[("credits", &amount)]));
        }
        if let Some(due) = account.due() {
            let left = view::clock(seconds(due) - seconds(self.game.now()));
            let amount = account.terms().payment;
            lines.push(self.say("client.payment_due", &[("credits", &amount), ("time", &left)]));
        }
        if account.outcome() != Outcome::Running {
            lines.push(self.say(account.outcome().key(), &[("goal", &goal)]));
        }
        lines
    }

    fn refuel(&mut self) {
        let added = self
            .game
            .refuel()
            .and_then(|added| Ok((added, self.game.restock_parts()?)));
        match added {
            Ok((added, parts)) => {
                let text = self.say("client.refuelled", &[("added", &added), ("parts", &parts)]);
                self.announce(text);
                if self.view == View::Computer {
                    self.solve();
                    self.computer.survey(&self.game);
                }
            }
            Err(error) => self.refuse(&error),
        }
    }

    fn refuse(&mut self, error: &FlightError) {
        let text = self.say(error.key(), &[]);
        self.announce(text);
    }

    /// Vitesse du temps appliquée maintenant.
    fn current_speed(&self) -> u32 {
        if self.held > 0.0 {
            // Le départ a lieu quand le joueur le demande, pas des heures plus tard.
            return 1;
        }
        let mut chosen = SPEEDS[self.speed];
        if self.view == View::Robot {
            // Un trajet d'une demi-heure se regarde alors en une demi-minute.
            chosen = chosen.min(60);
        }
        let now = seconds(self.game.now());
        if let Some(period) = self.game.orbit_period() {
            return chosen.min(view::orbit_speed(period));
        }
        self.game.flight().map_or(chosen, |plan| {
            view::allowed_speed(chosen, now - seconds(plan.departure), seconds(plan.arrival) - now)
        })
    }

    /// Position et vitesse de chaque lieu par rapport au vaisseau, dans la scène.
    fn places(&self) -> Result<Vec<(DVec3, DVec3)>, FlightError> {
        let (frame, ship) = self.game.ship_state()?;
        let frame = self.game.body_state(frame);
        let system = self.game.system();
        Ok(system
            .bodies
            .iter()
            .map(|body| {
                let body = self.game.body_state(body);
                let position = to_scene(body.position) - to_scene(frame.position) - to_scene(ship.position);
                let velocity = to_scene(body.velocity) - to_scene(frame.velocity) - to_scene(ship.velocity);
                (position, velocity)
            })
            .collect())
    }
}

/// Un lieu du système, par son rang.
#[derive(Component)]
struct Place(usize);

/// Nom et distance d'un lieu, sur l'écran.
#[derive(Component)]
struct Label(usize);

#[derive(Component)]
struct Ship;

#[derive(Component)]
struct CockpitFrame;

#[derive(Component)]
struct Sky;

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct Message;

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    let session = match session(&arguments) {
        Ok(session) => session,
        Err(text) => {
            eprintln!("{text}");
            return ExitCode::FAILURE;
        }
    };
    let mut app = App::new();
    if let Some(folder) = arguments.capture {
        capture::install(&mut app, folder);
    } else {
        let window = Window {
            title: "Deep Belt".to_owned(),
            resolution: WindowResolution::new(1280, 720),
            ..default()
        };
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(window),
            ..default()
        }));
    }
    app.insert_resource(ClearColor(Color::BLACK))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.6, 0.7, 1.0),
            brightness: 45.0,
            ..default()
        })
        .insert_resource(session)
        .init_resource::<robots::Ground>()
        .add_systems(Startup, build)
        .add_systems(
            Update,
            (
                panes::press,
                orders,
                advance,
                arrange,
                robots::deliver,
                robots::place,
                aim,
                robots::follow,
                draw_chart,
                robots::lights,
                read_out,
                panes::fill,
                panes::hover,
            )
                .chain(),
        );
    match app.run() {
        AppExit::Success => ExitCode::SUCCESS,
        AppExit::Error(_) => ExitCode::FAILURE,
    }
}

/// Lit les contenus et commence la partie. Rend un texte affichable en cas d'échec.
fn session(arguments: &Arguments) -> Result<Session, String> {
    let texts = texts::load().map_err(|error| format!("locales: {error}"))?;
    let request = requested_language(std::env::args(), |name| std::env::var(name).ok());
    let language = arguments.lang.clone().unwrap_or(request);
    let language = texts.choose(&language).to_owned();
    let sources = Sources::read(&arguments.content).map_err(|(path, cause)| {
        texts.text(
            &language,
            "content.unreadable",
            &[("path", &path), ("cause", &cause)],
        )
    })?;
    let content = Content::load(&sources).map_err(|errors| {
        let mut lines = vec![texts.text(&language, "content.invalid", &[])];
        lines.extend(
            errors
                .iter()
                .map(|error| texts::diagnostic(&texts, &language, error)),
        );
        lines.join("\n")
    })?;
    // Les contenus vivent aussi longtemps que la fenêtre : une seule partie par lancement.
    let content: &'static Content = Box::leak(Box::new(content));
    let scenario = content
        .scenario(&arguments.scenario)
        .ok_or_else(|| texts.text(&language, "fly.unknown", &[("name", &arguments.scenario)]))?;
    let game = Game::new(content, scenario).map_err(|error| texts.text(&language, error.key(), &[]))?;
    let mut session = Session {
        game,
        texts,
        language,
        target: 0,
        speed: SPEEDS.len() - 1,
        paused: false,
        view: View::Chase,
        message: (String::new(), 0.0),
        orbit: Vec2::ZERO,
        computer: Computer::new(),
        route: None,
        held: 0.0,
        refresh: 0.0,
        help: false,
        ore: 0,
        outcome: Outcome::Running,
        chosen: None,
        offer: 0,
    };
    if session.game.location() == Some(session.target_key()) {
        session.next_target(true);
    }
    Ok(session)
}

/// Crée la scène une fois.
fn build(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    session: Res<Session>,
    mut ground: ResMut<robots::Ground>,
) {
    let mut workshop = Workshop {
        meshes: &mut meshes,
        materials: &mut materials,
    };
    commands
        .spawn((Ship, Transform::default(), Visibility::default()))
        .with_children(|parent| workshop.ship(parent));
    for (index, body) in session.game.system().bodies.iter().enumerate() {
        let scale = Transform::from_scale(Vec3::splat(body.radius_m as f32));
        let mut place = commands.spawn((Place(index), scale, Visibility::default()));
        match body.kind {
            BodyKind::Station => place.with_children(|parent| workshop.station(parent)),
            BodyKind::Asteroid => {
                let mesh = models::asteroid_mesh(index as u64 + 3);
                ground.0.insert(index, robots::facets(&mesh));
                place.with_children(|parent| workshop.asteroid(parent, mesh))
            }
        };
        commands.spawn((
            Label(index),
            (NamePlate, Button, Act::Stop(index)),
            text(15.0, Color::srgb(0.6, 0.85, 1.0)),
            absolute(),
        ));
    }

    let sun = session.sun();
    commands.spawn((
        DirectionalLight {
            illuminance: 11_000.0,
            shadow_maps_enabled: true,
            color: Color::srgb(1.0, 0.96, 0.9),
            ..default()
        },
        Transform::default().looking_to(-sun, Vec3::Y),
    ));
    commands
        .spawn((Sky, Transform::default(), Visibility::default()))
        .with_children(|parent| {
            parent.spawn(workshop.stars());
            parent.spawn(workshop.sun(sun));
        });

    commands
        .spawn((
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: 1.05,
                near: 0.1,
                far: 1.0e9,
                ..default()
            }),
            Tonemapping::TonyMcMapface,
            Bloom::NATURAL,
            Transform::default(),
        ))
        .with_children(|parent| {
            parent
                .spawn((CockpitFrame, Transform::default(), Visibility::Hidden))
                .with_children(|parent| workshop.cockpit(parent));
        });

    commands.spawn((
        Panel,
        text(17.0, Color::srgb(0.75, 0.92, 1.0)),
        Node {
            position_type: PositionType::Absolute,
            top: px(12),
            left: px(12),
            padding: UiRect::all(px(12)),
            ..default()
        },
        BackgroundColor(PANE),
    ));
    panes::build(&mut commands);
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: percent(5),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        })
        // Le message passe devant des boutons : il ne doit pas prendre leurs clics.
        .insert(Pickable::IGNORE)
        .with_child((Message, Pickable::IGNORE, text(28.0, Color::srgb(1.0, 0.9, 0.7))));
}

/// Fond des textes, pour les lire devant une roche claire.
const PANE: Color = Color::srgba(0.01, 0.04, 0.08, 0.72);

fn text(size: f32, color: Color) -> impl Bundle {
    (
        Text::default(),
        TextFont {
            // La police incluse dans Bevy n'a pas les accents.
            font: FontSource::families("Helvetica Neue, Segoe UI, Noto Sans, DejaVu Sans, sans-serif"),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

fn absolute() -> Node {
    Node {
        position_type: PositionType::Absolute,
        ..default()
    }
}

/// Transmet les touches du joueur à la partie.
fn orders(
    mut session: ResMut<Session>,
    keys: Res<ButtonInput<Key>>,
    (buttons, motion, scroll): (
        Res<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseMotion>,
        Res<AccumulatedMouseScroll>,
    ),
    clicks: Query<(), With<Pressed>>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
) {
    let letter = |lower: &str, upper: &str| {
        keys.just_pressed(Key::Character(lower.into())) || keys.just_pressed(Key::Character(upper.into()))
    };
    let planning = session.view == View::Computer;
    if letter("h", "H") {
        session.help = !session.help;
    }
    if keys.just_pressed(Key::Escape) {
        // Revenir d'un cran ; quitter seulement depuis la vue principale.
        if session.help {
            session.help = false;
        } else if matches!(session.view, View::Computer | View::Robot) {
            session.view = View::Cockpit;
        } else {
            exit.write(AppExit::Success);
        }
    }
    if planning {
        if keys.just_pressed(Key::Tab) {
            session.next_stop(!keys.pressed(Key::Shift));
        }
        if keys.just_pressed(Key::Enter) {
            session.load();
            // La même pression ne doit pas aussi faire partir le vaisseau.
            session.held = -1.0;
        }
        if letter("f", "F") {
            session.computer.centre = session.computer.centre.next();
        }
        if letter("d", "D") {
            session.computer.by_time = !session.computer.by_time;
            session.computer.sort();
        }
        if keys.just_pressed(Key::Backspace) {
            session.route = None;
            session.computer.editing = session.game.flight().is_none();
        }
    } else {
        session.hold_departure(keys.pressed(Key::Enter), time.delta_secs());
    }
    if keys.just_pressed(Key::Space) {
        if session.is_planning() {
            session.computer.toggle_play();
        } else {
            session.paused = !session.paused;
        }
    }
    if session.view == View::Computer {
        session.use_computer(&keys, scroll.delta.y);
    } else if keys.just_pressed(Key::ArrowUp) {
        session.speed = (session.speed + 1).min(SPEEDS.len() - 1);
    } else if keys.just_pressed(Key::ArrowDown) {
        session.speed = session.speed.saturating_sub(1);
    } else if keys.just_pressed(Key::ArrowRight) {
        session.change_distance(true);
    } else if keys.just_pressed(Key::ArrowLeft) {
        session.change_distance(false);
    }
    if session.view != View::Computer {
        if letter("m", "M") {
            session.toggle_robots();
        }
        if letter("t", "T") {
            session.sell();
        }
        if letter("p", "P") {
            session.settle();
        }
        if letter("g", "G") {
            session.ore += 1;
        }
        if letter("e", "E") {
            session.service_robots();
        }
        if letter("b", "B") {
            session.buy_robot();
        }
        if letter("n", "N") {
            session.offer += 1;
        }
        for digit in 0..=9 {
            if keys.just_pressed(Key::Character(digit.to_string().into())) {
                session.choose(usize::checked_sub(digit, 1));
            }
        }
    }
    if letter("r", "R") {
        session.refuel();
    }
    if !planning && letter("f", "F") {
        session.view = if session.view == View::Robot {
            View::Chase
        } else {
            View::Robot
        };
        session.orbit = Vec2::ZERO;
    }
    if !planning && letter("v", "V") {
        session.view = if session.view == View::Chase {
            View::Cockpit
        } else {
            View::Chase
        };
        session.orbit = Vec2::ZERO;
    }
    if letter("c", "C") {
        if session.view == View::Computer {
            session.view = View::Cockpit;
        } else {
            session.open_computer();
        }
    }
    if letter("o", "O") {
        if session.view == View::Computer {
            session.computer.framing = session.computer.framing.next();
            session.computer.zoom = 1.0;
        } else {
            session.toggle_orbit();
        }
    }
    // Tenir un bouton de l'écran ne fait pas tourner la vue.
    if buttons.pressed(MouseButton::Left) && clicks.is_empty() {
        session.orbit -= motion.delta * 0.005;
        session.orbit.y = session.orbit.y.clamp(-1.3, 1.3);
    }
}

/// Fait avancer la partie du temps réel écoulé.
fn advance(mut session: ResMut<Session>, time: Res<Time>) {
    session.message.1 -= time.delta_secs();
    session.refresh_route(time.delta_secs());
    if session.is_planning() {
        session.computer.play(time.delta_secs());
    }
    if session.paused || session.is_planning() {
        return;
    }
    let speed = NonZeroU32::new(session.current_speed()).unwrap_or(NonZeroU32::MIN);
    match session.game.drive(time.delta(), speed) {
        Ok(facts) => {
            for (_, fact) in facts {
                let text = match fact {
                    Fact::Cutoff => session.say("client.cutoff", &[]),
                    Fact::Ignition => session.say("client.ignition", &[]),
                    Fact::Arrived(place) => {
                        let name = session.say(&place, &[]);
                        if session.target_key() == place {
                            session.next_target(true);
                        }
                        if session.route.as_ref().is_some_and(|route| route.target == place) {
                            session.route = None;
                        }
                        if session.view == View::Computer {
                            session.open_computer();
                        }
                        session.say("client.arrived", &[("place", &name)])
                    }
                    Fact::Robot(robot, news) => {
                        let news = session.say(news.key(), &[]);
                        session.say("client.robot_news", &[("robot", &(robot + 1)), ("news", &news)])
                    }
                    Fact::Paid => session.say("client.paid", &[]),
                    Fact::Missed => session.say("client.missed", &[]),
                    Fact::Delivered(material, mass) => {
                        let name = session.say(&material, &[]);
                        session.say("client.delivered", &[("mass", &mass), ("material", &name)])
                    }
                    Fact::RobotForSale(model) => {
                        let name = session.say(&model, &[]);
                        session.say("client.robot_for_sale", &[("robot", &name)])
                    }
                    Fact::Orbiting(_) => session.say("client.forced_orbit", &[]),
                };
                session.announce(text);
                session.tell_outcome();
            }
        }
        Err(error) => {
            session.refuse(&error);
            session.paused = true;
        }
    }
}

/// Place le vaisseau et les lieux dans la scène.
fn arrange(
    session: Res<Session>,
    time: Res<Time>,
    mut ship: Single<(&mut Transform, &mut Visibility), (With<Ship>, Without<Place>, Without<Flame>)>,
    mut places: Query<(&Place, &mut Transform, &mut Visibility), (Without<Ship>, Without<Flame>)>,
    mut flames: Query<(&mut Transform, &mut Visibility), (With<Flame>, Without<Ship>, Without<Place>)>,
) {
    let Ok(positions) = session.places() else {
        return;
    };
    let map = session.view == View::Computer;
    let mut ahead = Vec3::NEG_Z;
    for (place, mut transform, mut visibility) in &mut places {
        let position = positions[place.0].0;
        let body = &session.game.system().bodies[place.0];
        if body.key == session.focus() {
            ahead = position.as_vec3().normalize_or(ahead);
        }
        // De plus loin, le lieu est plus petit qu'un point : son nom suffit.
        visibility.set_if_neq(shown(!map && position.length() < 1.0e7));
        transform.translation = position.as_vec3();
        let turn = match body.kind {
            BodyKind::Station => 0.05,
            // Il tourne en plusieurs heures, et les robots s'y posent.
            BodyKind::Asteroid => 0.0,
        };
        let lean = Quat::from_rotation_z(0.35);
        transform.rotation = lean * Quat::from_rotation_y(time.elapsed_secs() * turn);
    }

    // Le moteur pousse vers l'avant : au freinage, le vaisseau vole à reculons.
    let nose = session.game.flight().map_or(ahead, |plan| {
        to_scene(plan.heading(session.game.now()))
            .as_vec3()
            .normalize_or(ahead)
    });
    let (transform, visibility) = &mut *ship;
    let goal = Transform::default().looking_to(nose, Vec3::Y).rotation;
    let blend = 1.0 - (-1.6 * time.delta_secs()).exp();
    transform.rotation = transform.rotation.slerp(goal, blend);
    visibility.set_if_neq(shown(matches!(session.view, View::Chase | View::Robot)));

    let now = session.game.now();
    let thrusting = session.game.flight().is_some_and(|plan| plan.is_thrusting(now));
    for (index, (mut transform, mut visibility)) in flames.iter_mut().enumerate() {
        let beat = (time.elapsed_secs() * 31.0 + index as f32 * 2.0).sin();
        transform.scale = Vec3::new(1.0, 1.0, 13.0 + 1.5 * beat);
        visibility.set_if_neq(if thrusting {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn shown(visible: bool) -> Visibility {
    if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    }
}

/// Dirige la caméra selon la vue choisie.
fn aim(
    session: Res<Session>,
    time: Res<Time>,
    mut camera: Single<&mut Transform, (With<Camera3d>, Without<Sky>)>,
    sky: Single<(&mut Transform, &mut Visibility), (With<Sky>, Without<Camera3d>, Without<CockpitFrame>)>,
    mut cockpit: Single<&mut Visibility, With<CockpitFrame>>,
    mut ahead: Local<Option<Vec3>>,
) {
    let (mut sky, mut stars) = sky.into_inner();
    cockpit.set_if_neq(shown(session.view == View::Cockpit));
    stars.set_if_neq(shown(session.view != View::Computer));
    if session.view == View::Computer {
        // Le dessin se place entre les réglages et la liste des lieux.
        let centre = Vec3::new(-computer::REACH * 0.05, 0.0, 0.0);
        let height = computer::REACH * 2.1;
        **camera = Transform::from_translation(centre + Vec3::new(0.0, height, height * 0.25))
            .looking_at(centre, Vec3::Y);
    } else {
        let Ok(positions) = session.places() else {
            return;
        };
        let focus = session
            .game
            .system()
            .bodies
            .iter()
            .position(|body| body.key == session.focus());
        let goal = focus.map_or(Vec3::NEG_Z, |index| {
            positions[index].0.as_vec3().normalize_or(Vec3::NEG_Z)
        });
        // Un départ change de destination : la caméra tourne sans saut.
        let blend = 1.0 - (-2.0 * time.delta_secs()).exp();
        let current = ahead.unwrap_or(goal);
        let direction = Transform::default()
            .looking_to(current, Vec3::Y)
            .rotation
            .slerp(Transform::default().looking_to(goal, Vec3::Y).rotation, blend);
        *ahead = Some(direction * Vec3::NEG_Z);
        let look = direction * Quat::from_euler(EulerRot::YXZ, session.orbit.x, session.orbit.y, 0.0);
        camera.rotation = look;
        camera.translation = if session.view == View::Chase {
            look * Vec3::new(12.0, 24.0, 82.0)
        } else {
            look * Vec3::new(0.0, 0.0, -2.0)
        };
    }
    sky.translation = camera.translation;
}

/// Dessine le trajet et la grille du calculateur.
fn draw_chart(session: Res<Session>, mut gizmos: Gizmos) {
    if session.view != View::Computer {
        return;
    }
    // Des cercles réguliers autour du centre, comme sur un écran radar.
    let faint = Color::srgb(0.02, 0.07, 0.11);
    let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for step in 1..=4_u8 {
        let radius = computer::REACH * f32::from(step) / 4.0;
        gizmos
            .circle(Isometry3d::from_rotation(flat), radius, faint)
            .resolution(96);
    }
    for axis in [Vec3::X, Vec3::Z] {
        gizmos.line(axis * -computer::REACH, axis * computer::REACH, faint);
    }
    let chart = Chart::new(&session.game, &session.computer);
    for line in chart.lines {
        gizmos.linestrip_gradient(line);
    }
    for (index, place) in chart
        .places
        .iter()
        .enumerate()
        .filter(|(index, _)| chart.shown[*index])
    {
        let colour = Color::srgb(0.4, 0.95, 0.8);
        let circle = |radius| (Isometry3d::new(*place, flat), radius);
        match session.game.system().bodies[index].kind {
            // Une station se reconnaît à son carré.
            BodyKind::Station => {
                gizmos.rect(Isometry3d::new(*place, flat), Vec2::splat(4.0), colour);
            }
            BodyKind::Asteroid => {
                let (at, radius) = circle(1.6);
                gizmos.circle(at, radius, colour);
            }
        }
        if index == session.target {
            let (at, radius) = circle(4.0);
            gizmos.circle(at, radius, Color::srgb(1.0, 0.85, 0.4));
        }
    }
    if let Some(star) = chart.star {
        gizmos.sphere(star, 2.5, Color::srgb(1.0, 0.9, 0.5));
    }
    if let Some(meeting) = chart.meeting {
        let red = Color::srgb(1.0, 0.35, 0.3);
        gizmos.line(meeting - Vec3::X * 4.0, meeting + Vec3::X * 4.0, red);
        gizmos.line(meeting - Vec3::Z * 4.0, meeting + Vec3::Z * 4.0, red);
    }
    gizmos.sphere(chart.ship, 1.0, Color::srgb(1.0, 0.8, 0.35));
}

/// Textes : tableau de bord, noms des lieux, aide et message.
fn read_out(
    session: Res<Session>,
    camera: Single<(&Camera, &Transform)>,
    mut labels: Query<(&Label, &mut Text, &mut Node, &mut Visibility)>,
    panel: Single<(&mut Text, &mut Visibility), (With<Panel>, Without<Label>)>,
    mut message: Single<&mut Text, (With<Message>, Without<Label>, Without<Panel>)>,
) {
    let Ok(places) = session.places() else {
        return;
    };
    let game = &session.game;
    let bodies = &game.system().bodies;
    let (camera, transform) = *camera;
    let eye = GlobalTransform::from(*transform);
    let map = (session.view == View::Computer).then(|| Chart::new(&session.game, &session.computer));
    let mut taken: Vec<Vec2> = Vec::new();
    for (label, mut text, mut node, mut visibility) in &mut labels {
        let position = places[label.0].0;
        let point = match &map {
            Some(map) => map.places[label.0],
            // Une direction suffit, et reste précise à toute distance.
            // Le nom se place au-dessus du lieu, pas devant.
            None => {
                let above = position + DVec3::Y * (bodies[label.0].radius_m as f64 * 1.05);
                above.as_vec3().normalize_or_zero() * (above.length() as f32).min(1.0e6)
            }
        };
        let far = map
            .as_ref()
            .map_or(position.length(), |map| map.distances[label.0]);
        let hidden = match &map {
            Some(map) => !map.shown[label.0],
            // Un lieu plus proche le cache.
            None => places.iter().zip(bodies).any(|((near, _), body)| {
                near.length() < position.length() && view::is_behind(position, *near, body.radius_m as f64)
            }),
        };
        let screen = camera.world_to_viewport(&eye, point).ok().filter(|_| !hidden);
        visibility.set_if_neq(shown(screen.is_some()));
        if let Some(mut screen) = screen {
            // Deux lieux confondus à cette échelle : écrire le second nom sous le premier.
            let close = |other: &Vec2, screen: Vec2| {
                let gap = (*other - screen).abs();
                gap.x < 110.0 && gap.y < 34.0
            };
            while taken.iter().any(|other| close(other, screen)) {
                screen.y += 36.0;
            }
            taken.push(screen);
            let name = session.say(&bodies[label.0].key, &[]);
            let value = format!("+ {name}\n   {}", view::distance(far));
            text.set_if_neq(Text(value));
            node.left = px(screen.x - 5.0);
            node.top = px(screen.y - 10.0);
        }
    }

    let (mut panel, mut panel_shown) = panel.into_inner();
    panel_shown.set_if_neq(shown(map.is_none()));
    if map.is_some() {
        message.set_if_neq(Text(session.shown_message()));
        return;
    }
    let now = seconds(game.now());
    let mut lines = vec![match game.flight() {
        Some(plan) => {
            let name = session.say(&plan.target, &[]);
            session.say("client.flying", &[("place", &name)])
        }
        None => {
            let name = session.say(game.location().unwrap_or_default(), &[]);
            let key = if game.orbit_period().is_some() {
                "client.orbiting"
            } else {
                "client.stopped"
            };
            session.say(key, &[("place", &name)])
        }
    }];
    if let Some(plan) = game.flight() {
        let left = view::clock(seconds(plan.arrival) - now);
        lines.push(session.say("client.left", &[("time", &left)]));
    }
    if let Some(period) = game.orbit_period() {
        let time = view::clock(period);
        lines.push(session.say("client.period", &[("time", &time)]));
    }
    if let Some(index) = bodies.iter().position(|body| body.key == session.focus()) {
        let (position, velocity) = places[index];
        let far = view::distance(position.length());
        // Une orbite autour d'un petit astéroïde se parcourt à quelques décimètres par seconde.
        let speed = velocity.length();
        let digits = if speed < 10.0 { 2 } else { 0 };
        let speed = format!("{speed:.digits$}");
        lines.push(session.say("client.distance", &[("distance", &far)]));
        lines.push(session.say("client.speed", &[("speed", &speed)]));
    }
    let (left, full) = (game.propellant_kg(), game.tank_kg());
    lines.push(session.say("client.propellant", &[("left", &left), ("full", &full)]));
    lines.extend(session.robot_lines());
    lines.extend(session.money_lines());
    if let Some(next) = game.next_delivery().filter(|_| game.is_docked()) {
        let left = view::clock(seconds(next) - now);
        lines.push(session.say("client.next_delivery", &[("time", &left)]));
    }
    let rate = if session.paused {
        session.say("client.paused", &[])
    } else {
        format!("×{}", session.current_speed())
    };
    let date = view::clock(now);
    lines.push(session.say("client.clock", &[("time", &date), ("rate", &rate)]));
    if let Some(route) = &session.route {
        let name = session.say(&route.target, &[]);
        let length = view::clock(route.plan.duration());
        let used = route.plan.total_kg();
        let arguments: [(&str, &dyn std::fmt::Display); 3] =
            [("place", &name), ("time", &length), ("used", &used)];
        lines.push(session.say("client.route", &arguments));
    } else if game.flight().is_none() {
        lines.push(session.say("client.no_route", &[]));
    }
    panel.set_if_neq(Text(lines.join("\n")));
    message.set_if_neq(Text(session.shown_message()));
}

/// Touches utiles maintenant, en boutons. Les autres sont dans l'aide complète.
fn short_help(session: &Session) -> Line {
    let letter = |letter: &str| Key::Character(letter.into());
    let mut actions = if session.view == View::Computer {
        vec![
            (Key::Tab, "computer.do_place"),
            (Key::Space, "computer.do_simulate"),
            (Key::Enter, "computer.do_load"),
            (letter("o"), "computer.do_view"),
            (letter("f"), "computer.do_centre"),
            (letter("d"), "computer.do_sort"),
            (letter("c"), "computer.do_close"),
        ]
    } else {
        let mut actions = Vec::new();
        if session.route.is_some() {
            actions.push((Key::Enter, "client.do_leave"));
        }
        actions.push((letter("c"), "client.do_plan"));
        if session.game.flight().is_some() {
            actions.extend([
                (Key::ArrowDown, "client.do_slower"),
                (Key::ArrowUp, "client.do_faster"),
            ]);
        } else if session.game.is_docked() {
            actions.extend([
                (letter("r"), "client.do_refuel"),
                (letter("t"), "client.do_sell"),
                (letter("p"), "client.do_pay"),
                (letter("b"), "client.do_buy"),
                (letter("n"), "client.do_next"),
            ]);
        } else {
            actions.extend([
                (letter("m"), "client.do_robots"),
                (letter("g"), "client.do_ore"),
                (letter("e"), "client.do_service"),
                (letter("o"), "client.do_orbit"),
                (letter("f"), "client.do_follow"),
            ]);
        }
        actions.extend([(Key::Space, "client.do_pause"), (letter("v"), "client.do_view")]);
        actions
    };
    actions.push((letter("h"), "client.do_help"));
    actions
        .into_iter()
        .map(|(key, name)| {
            let lit = key == Key::Enter;
            Cell::button(session.say(name, &[]), Act::Key(key), lit)
        })
        .collect()
}

/// Lieux où aller, classés, avec le vol le plus rapide. Le lieu choisi montre sa fiche.
fn destinations(session: &Session) -> Vec<Line> {
    let computer = &session.computer;
    let order = if computer.by_time {
        "computer.by_time"
    } else {
        "computer.by_distance"
    };
    let mut lines = plain([session.say("computer.stops", &[]), session.say(order, &[])]);
    for stop in &computer.stops {
        let name = session.say(&session.game.system().bodies[stop.place].key, &[]);
        let lit = stop.place == session.target;
        lines.push(vec![Cell::button(name, Act::Stop(stop.place), lit)]);
        let far = view::distance(stop.distance);
        lines.extend(plain([match stop.quickest {
            Some((time, used)) => {
                let hours = format!("{:.0}", (time / 3_600.0).max(1.0));
                let arguments: [(&str, &dyn std::fmt::Display); 3] =
                    [("distance", &far), ("hours", &hours), ("used", &used)];
                session.say("computer.stop", &arguments)
            }
            None => session.say("computer.too_far", &[("distance", &far)]),
        }]));
        if lit {
            lines.extend(plain(place_sheet(session, stop.place)));
        }
    }
    lines
}

/// Ce que l'on sait d'un lieu : taille, masse, gravité et matériaux.
fn place_sheet(session: &Session, place: usize) -> Vec<String> {
    let body = &session.game.system().bodies[place];
    let size = view::distance(body.radius_m as f64 * 2.0);
    let megatonnes = body.mass_kg() / 1e9;
    let digits = if megatonnes < 10.0 { 1 } else { 0 };
    let mass = format!("{megatonnes:.digits$}");
    let gravity = format!("{:.2}", body.surface_gravity() * 1000.0);
    let mut lines = vec![
        session.say("computer.size", &[("size", &size)]),
        session.say("computer.mass", &[("mass", &mass)]),
        session.say("computer.gravity", &[("gravity", &gravity)]),
    ];
    if !body.deposits.is_empty() {
        lines.push(session.say("computer.deposits", &[]));
    }
    for (key, share) in body.shares() {
        let name = session.say(key, &[]);
        let share = format!("{share:.0}");
        lines.push(session.say("computer.share", &[("share", &share), ("material", &name)]));
    }
    lines
}

/// Texte du calculateur : réglages, puis résultat.
fn planning(session: &Session) -> Vec<Line> {
    let (game, computer) = (&session.game, &session.computer);
    let gravity = |acceleration: f64| format!("{:.4}", acceleration / STANDARD_GRAVITY);
    let clock = |nanos: u64| view::clock(nanos as f64 / 1e9);
    let plan = computer.displayed(game);
    let mut shown = plain([
        session.say("computer.title", &[]),
        session.say(computer.framing.key(), &[]),
        session.say(computer.centre.key(), &[]),
        " ".to_owned(),
    ]);
    let mut lines = Vec::new();
    if computer.editing {
        for (index, row) in ROWS.iter().enumerate() {
            let percent = |value: u32| format!("{value} %");
            let (key, value) = match row {
                Row::Target => ("computer.target", session.say(session.target_key(), &[])),
                Row::Aim => ("computer.aim", session.say(computer.aim_key(), &[])),
                Row::Longest => ("computer.longest", format!("{} h", computer.choices.longest_h)),
                Row::Acceleration => ("computer.acceleration", percent(computer.choices.strength[0])),
                Row::Braking => ("computer.braking", percent(computer.choices.strength[1])),
                Row::Coast => ("computer.coast", percent(computer.choices.coast)),
                Row::Shown => {
                    let from = plan.map_or(0, |plan| plan.departure.0);
                    ("computer.shown", clock(computer.date(game).0 - from))
                }
            };
            let name = session.say(key, &[]);
            let lit = index == computer.row;
            shown.push(vec![
                Cell::button(name, Act::Row(index), lit),
                // Avant la valeur, dont la longueur change : les boutons ne bougent pas sous la souris.
                Cell::button("-".to_owned(), Act::Change(index, false), false),
                Cell::button("+".to_owned(), Act::Change(index, true), false),
                Cell {
                    text: value,
                    act: None,
                    lit,
                },
            ]);
        }
    } else if let Some(plan) = plan {
        let name = session.say(&plan.target, &[]);
        lines.push(session.say("client.flying", &[("place", &name)]));
        let left = clock(plan.arrival.0 - game.now().0);
        lines.push(session.say("client.left", &[("time", &left)]));
    }
    lines.push(" ".to_owned());
    let Some(plan) = plan else {
        if let Err(error) = &computer.plan {
            lines.push(session.say(error.key(), &[]));
        }
        shown.extend(plain(lines));
        return shown;
    };
    if computer.editing {
        // Ce que lirait le pilote au moment montré.
        let date = computer.date(game);
        let speed = format!("{:.2}", norm(plan.relative(date).velocity) / 1000.0);
        let left = plan.drive.propellant_kg.saturating_sub(plan.used_kg_at(date));
        lines.push(session.say("computer.reading", &[("speed", &speed), ("left", &left)]));
        lines.push(" ".to_owned());
    }
    let phases = [
        ("computer.phase_burn", plan.cutoff.0 - plan.departure.0),
        ("computer.phase_coast", plan.ignition.0 - plan.cutoff.0),
        ("computer.phase_brake", plan.arrival.0 - plan.ignition.0),
        ("computer.total", plan.arrival.0 - plan.departure.0),
    ];
    for (key, length) in phases {
        lines.push(session.say(key, &[("time", &clock(length))]));
    }
    lines.push(" ".to_owned());
    let speed = format!("{:.2}", plan.top_speed() / 1000.0);
    lines.push(session.say("computer.speed", &[("speed", &speed)]));
    for (key, index) in [("computer.peak_burn", 0), ("computer.peak_brake", 1)] {
        let peak = gravity(deep_belt::system::norm(plan.burns[index]));
        let limit = session.say(limit_key(plan.limits[index]), &[]);
        lines.push(session.say(key, &[("peak", &peak), ("limit", &limit)]));
    }
    let (used, full) = (plan.total_kg(), plan.drive.propellant_kg);
    lines.push(session.say("computer.used", &[("used", &used)]));
    lines.push(match plan.check() {
        Ok(()) => session.say("computer.left", &[("left", &(full - used))]),
        Err(_) => session.say("computer.missing", &[("missing", &(used - full))]),
    });
    let cost = format!("{:.0}", plan.cost(game.prices()));
    lines.push(session.say("computer.cost", &[("cost", &cost)]));
    if let Some(quickest) = computer.quickest.as_ref().filter(|_| computer.editing) {
        lines.push(" ".to_owned());
        let time = clock(quickest.arrival.0 - quickest.departure.0);
        let used = quickest.total_kg();
        lines.push(session.say("computer.quickest", &[("time", &time), ("used", &used)]));
    }
    if computer.editing && game.flight().is_some() {
        lines.push(" ".to_owned());
        lines.push(session.say("computer.in_flight", &[]));
    }
    shown.extend(plain(lines));
    shown
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    pub(crate) fn french() -> Session {
        session(&Arguments {
            content: concat!(env!("CARGO_MANIFEST_DIR"), "/../content").into(),
            scenario: "space:first_trip".to_owned(),
            lang: Some("fr".to_owned()),
            capture: None,
        })
        .unwrap()
    }

    /// Simuler et charger ne font pas partir : il faut tenir la touche.
    #[test]
    fn the_departure_is_protected() {
        let mut session = french();
        session.hold_departure(true, 10.0);
        assert!(session.game.flight().is_none(), "aucun trajet chargé");
        session.hold_departure(false, 0.1);

        session.open_computer();
        session.computer.toggle_play();
        session.computer.play(5.0);
        session.load();
        assert!(session.route.is_some() && session.game.flight().is_none());
        assert!(session.current_speed() > 1);
        session.hold_departure(true, 1.0);
        assert_eq!(session.current_speed(), 1, "le temps ralentit pendant l'appui");
        session.hold_departure(false, 0.1);
        session.hold_departure(true, 1.0);
        assert!(session.game.flight().is_none(), "touche relâchée");
        session.hold_departure(true, 1.0);
        assert!(session.game.flight().is_some() && session.route.is_none());
    }

    /// En vol, changer de cap reste possible, mais demande plus longtemps.
    #[test]
    fn the_course_can_change_in_flight() {
        let mut session = french();
        session.load();
        session.hold_departure(true, 2.0);
        let first = session.game.flight().unwrap().target.clone();
        session
            .game
            .advance_to(simwright::engine::SimTime(600_000_000_000))
            .unwrap();
        session.hold_departure(false, 0.1);

        session.target = session
            .game
            .system()
            .bodies
            .iter()
            .position(|body| body.key == "space:sillage")
            .unwrap();
        session.load();
        // Le temps passe entre le chargement et le départ : le trajet est recalculé.
        session
            .game
            .advance_to(simwright::engine::SimTime(700_000_000_000))
            .unwrap();
        session.hold_departure(true, 2.0);
        assert_eq!(session.game.flight().unwrap().target, first);
        session.hold_departure(true, 2.5);
        assert_eq!(session.game.flight().unwrap().target, "space:sillage");
    }
}
