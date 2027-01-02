//! Fenêtre 3D de Deep Belt.
//!
//! Elle lit l'état de la partie et lui transmet des ordres. Elle ne calcule aucune règle du jeu.
//! Le vaisseau est toujours à l'origine de la scène : les nombres à virgule restent précis de près.

// Bevy décrit dans le type de chaque paramètre les entités que lit un système.
#![allow(clippy::type_complexity)]

mod capture;
mod models;
mod view;

use std::{num::NonZeroU32, path::PathBuf, process::ExitCode};

use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    input::{keyboard::Key, mouse::AccumulatedMouseMotion},
    math::DVec3,
    post_process::bloom::Bloom,
    prelude::*,
    window::WindowResolution,
};
use clap::Parser;
use deep_belt::{
    content::{Content, Sources},
    flight::{FlightError, Goal, Plan},
    game::{Fact, Game, seconds},
    system::BodyKind,
    texts,
};
use simwright::{
    engine::SimTime,
    localization::{Translations, requested_language},
};

use models::{Flame, Workshop};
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
    Map,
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
    /// Vol que donnerait un départ immédiat, recalculé deux fois par seconde.
    proposal: Option<Plan>,
    proposal_age: f32,
}

impl Session {
    fn say(&self, key: &str, arguments: &[(&str, &dyn std::fmt::Display)]) -> String {
        self.texts.text(&self.language, key, arguments)
    }

    fn announce(&mut self, text: String) {
        self.message = (text, 4.0);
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
    fn next_target(&mut self) {
        let count = self.game.system().bodies.len();
        for _ in 0..count {
            self.target = (self.target + 1) % count;
            if self.game.location() != Some(self.target_key()) {
                break;
            }
        }
    }

    fn depart(&mut self) {
        let found = self.game.automatic(self.target_key(), Goal::Time);
        match found.and_then(|(_, plan)| self.game.depart(plan)) {
            Ok(()) => {
                let name = self.say(self.target_key(), &[]);
                let text = self.say("client.departed", &[("place", &name)]);
                self.announce(text);
            }
            Err(error) => self.refuse(&error),
        }
    }

    fn refuel(&mut self) {
        match self.game.refuel() {
            Ok(added) => {
                let text = self.say("client.refuelled", &[("added", &added)]);
                self.announce(text);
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
        let chosen = SPEEDS[self.speed];
        let now = seconds(self.game.now());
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
struct Help;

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
        .add_systems(Startup, build)
        .add_systems(
            Update,
            (orders, advance, propose, arrange, aim, draw_map, read_out).chain(),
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
        proposal: None,
        proposal_age: f32::INFINITY,
    };
    if session.game.location() == Some(session.target_key()) {
        session.next_target();
    }
    Ok(session)
}

/// Crée la scène une fois.
fn build(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    session: Res<Session>,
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
        commands
            .spawn((Place(index), scale, Visibility::default()))
            .with_children(|parent| match body.kind {
                BodyKind::Station => workshop.station(parent),
                BodyKind::Asteroid => workshop.asteroid(parent, index as u64 + 3),
            });
        commands.spawn((Label(index), text(15.0, Color::srgb(0.6, 0.85, 1.0)), absolute()));
    }

    // L'étoile est à l'origine du système : sa direction est l'opposé de la position du vaisseau.
    let sun = session.game.ship_state().map_or(Vec3::X, |(frame, _)| {
        -to_scene(session.game.body_state(frame).position)
            .as_vec3()
            .normalize_or_zero()
    });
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
            top: px(16),
            left: px(20),
            ..default()
        },
    ));
    commands.spawn((
        Help,
        text(14.0, Color::srgb(0.55, 0.62, 0.7)),
        Node {
            position_type: PositionType::Absolute,
            bottom: px(14),
            left: px(20),
            ..default()
        },
    ));
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: percent(5),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_child((Message, text(28.0, Color::srgb(1.0, 0.9, 0.7))));
}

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
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut exit: MessageWriter<AppExit>,
) {
    let letter = |lower: &str, upper: &str| {
        keys.just_pressed(Key::Character(lower.into())) || keys.just_pressed(Key::Character(upper.into()))
    };
    if keys.just_pressed(Key::Escape) {
        exit.write(AppExit::Success);
    }
    if keys.just_pressed(Key::Tab) {
        session.next_target();
    }
    if keys.just_pressed(Key::Enter) {
        session.depart();
    }
    if keys.just_pressed(Key::Space) {
        session.paused = !session.paused;
    }
    if keys.just_pressed(Key::ArrowUp) {
        session.speed = (session.speed + 1).min(SPEEDS.len() - 1);
    }
    if keys.just_pressed(Key::ArrowDown) {
        session.speed = session.speed.saturating_sub(1);
    }
    if letter("r", "R") {
        session.refuel();
    }
    if letter("v", "V") {
        session.view = if session.view == View::Chase {
            View::Cockpit
        } else {
            View::Chase
        };
        session.orbit = Vec2::ZERO;
    }
    if letter("m", "M") {
        session.view = if session.view == View::Map {
            View::Chase
        } else {
            View::Map
        };
    }
    if buttons.pressed(MouseButton::Left) {
        session.orbit -= motion.delta * 0.005;
        session.orbit.y = session.orbit.y.clamp(-1.3, 1.3);
    }
}

/// Prépare le vol montré sur la carte tant que le vaisseau est à l'arrêt.
fn propose(mut session: ResMut<Session>, time: Res<Time>) {
    session.proposal_age += time.delta_secs();
    if session.view != View::Map || session.game.flight().is_some() {
        session.proposal = None;
        session.proposal_age = f32::INFINITY;
    } else if session.proposal_age > 0.5 {
        let found = session.game.automatic(session.target_key(), Goal::Time);
        session.proposal = found.ok().map(|(_, plan)| plan);
        session.proposal_age = 0.0;
    }
}

/// Fait avancer la partie du temps réel écoulé.
fn advance(mut session: ResMut<Session>, time: Res<Time>) {
    session.message.1 -= time.delta_secs();
    if session.paused {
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
                        session.next_target();
                        session.say("client.arrived", &[("place", &name)])
                    }
                };
                session.announce(text);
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
    let map = session.view == View::Map;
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
            BodyKind::Asteroid => 0.012,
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
    visibility.set_if_neq(shown(session.view == View::Chase));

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
    mut sky: Single<&mut Transform, (With<Sky>, Without<Camera3d>)>,
    mut cockpit: Single<&mut Visibility, With<CockpitFrame>>,
    mut ahead: Local<Option<Vec3>>,
) {
    cockpit.set_if_neq(shown(session.view == View::Cockpit));
    if session.view == View::Map {
        let map = Map::new(&session);
        let height = map.reach * 1.5;
        **camera = Transform::from_translation(map.centre + Vec3::new(0.0, height, height * 0.45))
            .looking_at(map.centre, Vec3::Y);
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

/// Carte autour du lieu de départ : une unité vaut 1 000 km.
struct Map {
    plan: Option<Plan>,
    centre: Vec3,
    reach: f32,
    /// Lieux, puis vaisseau.
    places: Vec<Vec3>,
    ship: Vec3,
}

const MAP_SCALE: f64 = 1.0e-6;

impl Map {
    fn new(session: &Session) -> Self {
        let game = &session.game;
        // À l'arrêt, montrer le vol que donnerait un départ immédiat.
        let plan = game.flight().cloned().or_else(|| session.proposal.clone());
        let scaled = |position: DVec3| (position * MAP_SCALE).as_vec3();
        let ship = game
            .ship_state()
            .map_or(Vec3::ZERO, |(_, state)| scaled(to_scene(state.position)));
        let places: Vec<Vec3> = session
            .places()
            .unwrap_or_default()
            .iter()
            .map(|(position, _)| scaled(*position) + ship)
            .collect();
        let end = plan.as_ref().map_or(Vec3::ZERO, |plan| {
            scaled(to_scene(plan.relative(plan.arrival).position))
        });
        let start = plan
            .as_ref()
            .map_or(Vec3::ZERO, |plan| scaled(to_scene(plan.start.position)));
        Self {
            centre: (start + end) / 2.0,
            reach: start.distance(end).max(5.0) * 0.75,
            plan,
            places,
            ship,
        }
    }
}

fn draw_map(session: Res<Session>, mut gizmos: Gizmos) {
    if session.view != View::Map {
        return;
    }
    let map = Map::new(&session);
    let size = map.reach * 0.02;
    for place in &map.places {
        gizmos.sphere(*place, size, Color::srgb(0.5, 0.8, 1.0));
    }
    gizmos.sphere(map.ship, size * 0.6, Color::srgb(1.0, 0.75, 0.3));
    let Some(plan) = map.plan else {
        return;
    };
    let steps = 96_u64;
    let dates = (0..=steps).map(|step| {
        let length = plan.arrival.0 - plan.departure.0;
        SimTime(plan.departure.0 + length / steps * step)
    });
    let path = dates
        .clone()
        .map(|date| (to_scene(plan.relative(date).position) * MAP_SCALE).as_vec3());
    // Orange sous poussée, gris en balistique.
    let colours = dates.clone().map(|date| {
        if plan.is_thrusting(date) {
            Color::srgb(1.0, 0.65, 0.2)
        } else {
            Color::srgb(0.6, 0.65, 0.7)
        }
    });
    gizmos.linestrip_gradient(path.zip(colours));
    let system = session.game.system();
    if let (Some(frame), Some(target)) = (system.body(&plan.frame), system.body(&plan.target)) {
        let future = dates.map(|date| {
            let (target, frame) = (
                system.state(target, seconds(date)),
                system.state(frame, seconds(date)),
            );
            ((to_scene(target.position) - to_scene(frame.position)) * MAP_SCALE).as_vec3()
        });
        gizmos.linestrip(future, Color::srgb(0.25, 0.45, 0.7));
    }
}

/// Textes : tableau de bord, noms des lieux, aide et message.
fn read_out(
    session: Res<Session>,
    camera: Single<(&Camera, &Transform)>,
    mut labels: Query<(&Label, &mut Text, &mut Node, &mut Visibility)>,
    mut panel: Single<&mut Text, (With<Panel>, Without<Label>)>,
    mut help: Single<&mut Text, (With<Help>, Without<Label>, Without<Panel>)>,
    mut message: Single<&mut Text, (With<Message>, Without<Label>, Without<Panel>, Without<Help>)>,
) {
    let Ok(places) = session.places() else {
        return;
    };
    let game = &session.game;
    let bodies = &game.system().bodies;
    let (camera, transform) = *camera;
    let eye = GlobalTransform::from(*transform);
    let map = (session.view == View::Map).then(|| Map::new(&session));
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
        let screen = camera.world_to_viewport(&eye, point).ok();
        visibility.set_if_neq(shown(screen.is_some()));
        if let Some(screen) = screen {
            let name = session.say(&bodies[label.0].key, &[]);
            let value = format!("+ {name}\n   {}", view::distance(position.length()));
            text.set_if_neq(Text(value));
            node.left = px(screen.x - 5.0);
            node.top = px(screen.y - 10.0);
        }
    }

    let now = seconds(game.now());
    let mut lines = vec![match game.flight() {
        Some(plan) => {
            let name = session.say(&plan.target, &[]);
            session.say("client.flying", &[("place", &name)])
        }
        None => {
            let name = session.say(game.location().unwrap_or_default(), &[]);
            session.say("client.stopped", &[("place", &name)])
        }
    }];
    if let Some(plan) = game.flight() {
        let left = view::clock(seconds(plan.arrival) - now);
        lines.push(session.say("client.left", &[("time", &left)]));
    }
    if let Some(index) = bodies.iter().position(|body| body.key == session.focus()) {
        let (position, velocity) = places[index];
        let far = view::distance(position.length());
        let speed = format!("{:.0}", velocity.length());
        lines.push(session.say("client.distance", &[("distance", &far)]));
        lines.push(session.say("client.speed", &[("speed", &speed)]));
    }
    let (left, full) = (game.propellant_kg(), game.tank_kg());
    lines.push(session.say("client.propellant", &[("left", &left), ("full", &full)]));
    let rate = if session.paused {
        session.say("client.paused", &[])
    } else {
        format!("×{}", session.current_speed())
    };
    let date = view::clock(now);
    lines.push(session.say("client.clock", &[("time", &date), ("rate", &rate)]));
    if game
        .flight()
        .is_none_or(|plan| plan.target != session.target_key())
    {
        let name = session.say(session.target_key(), &[]);
        lines.push(session.say("client.target", &[("place", &name)]));
    }
    panel.set_if_neq(Text(lines.join("\n")));
    help.set_if_neq(Text(session.say("client.help", &[])));
    let words = if session.message.1 > 0.0 {
        session.message.0.clone()
    } else {
        String::new()
    };
    message.set_if_neq(Text(words));
}
