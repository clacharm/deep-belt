//! Vol de démonstration qui enregistre des images, pour contrôler le rendu sans joueur.
//!
//! Le rendu se fait dans une image, sans fenêtre : une fenêtre recouverte par une autre donnerait du noir.

use std::{f32::consts::FRAC_PI_2, path::PathBuf, time::Duration};

use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};
use deep_belt::game::seconds;

use crate::{
    Label, Place, Session, Ship, View,
    computer::{Aim, Centre, Framing},
    fleet::FleetModel,
    models::Workshop,
    orders,
};

/// Moment où prendre une image.
#[derive(Clone, Copy)]
enum When {
    Docked,
    /// Secondes après le départ.
    After(f64),
    /// Secondes avant l'arrivée.
    Before(f64),
    Arrived,
    /// Secondes après la fin du vol, en orbite.
    Orbited(f64),
}

const SHOTS: [(&str, Shot, When); 18] = [
    ("01-dock", Shot::Dock, When::Docked),
    (
        "02-computer",
        Shot::Computer(Aim::Propellant, Framing::Transfer),
        When::Docked,
    ),
    (
        "03-orbits",
        Shot::Computer(Aim::Propellant, Framing::Orbits),
        When::Docked,
    ),
    (
        "04-system",
        Shot::Computer(Aim::Time, Framing::System),
        When::Docked,
    ),
    ("04b-centred", Shot::Centred, When::Docked),
    ("04c-help", Shot::Help, When::Docked),
    ("05-departure", Shot::Outside, When::After(60.0)),
    ("06-in-flight", Shot::Following, When::After(15_000.0)),
    ("07-braking", Shot::Outside, When::Before(3_000.0)),
    ("08-approach", Shot::Outside, When::Before(250.0)),
    ("09-approach-cockpit", Shot::Cockpit, When::Before(120.0)),
    ("10-arrival", Shot::Outside, When::Arrived),
    ("11-arrival-cockpit", Shot::Cockpit, When::Arrived),
    ("12-orbit", Shot::Orbit, When::Arrived),
    ("13-orbit-later", Shot::Outside, When::Orbited(9_000.0)),
    ("14-mining", Shot::Outside, When::Orbited(22_900.0)),
    ("15-robot", Shot::Robot, When::Orbited(22_900.0)),
    ("16-fleet", Shot::Fleet, When::Docked),
];

/// Ce que montre une image.
#[derive(Clone, Copy)]
enum Shot {
    /// À quai, avec un deuxième robot acheté.
    Dock,
    Outside,
    Cockpit,
    /// Robot au travail, vu de près.
    Robot,
    /// Calculateur, avec un objectif et une vue, au milieu du vol préparé.
    Computer(Aim, Framing),
    /// Calculateur centré sur le lieu choisi, liste classée par durée.
    Centred,
    /// Trajet chargé, avec toutes les touches.
    Help,
    /// Calculateur pendant un vol.
    Following,
    /// Mise en orbite, vue de dehors.
    Orbit,
    /// Planche des modèles de la flotte, hors de la partie.
    Fleet,
}

fn show(session: &mut Session, shot: Shot) {
    match shot {
        Shot::Dock => {
            session.view = View::Chase;
            session.buy_robot();
        }
        Shot::Outside | Shot::Fleet => {
            session.help = false;
            session.view = View::Chase;
        }
        Shot::Robot => session.view = View::Robot,
        Shot::Orbit => {
            session.view = View::Chase;
            session.toggle_orbit();
            session.toggle_robots();
        }
        Shot::Cockpit => session.view = View::Cockpit,
        Shot::Centred => {
            session.computer.framing = Framing::Transfer;
            session.computer.centre = Centre::Target;
            session.computer.by_time = true;
            session.open_computer();
            session.next_stop(true);
            session.computer.shown = 30.0;
        }
        Shot::Help => {
            session.next_stop(false);
            session.load();
            session.view = View::Chase;
            session.help = true;
        }
        Shot::Following => {
            session.help = false;
            session.computer.centre = Centre::Trip;
            session.computer.framing = Framing::Transfer;
            session.open_computer();
        }
        Shot::Computer(aim, framing) => {
            session.computer.choices.aim = aim;
            session.computer.framing = framing;
            session.open_computer();
            session.computer.shown = 50.0;
        }
    }
}

/// Nombre d'affichages avant de prendre l'image : la scène se pose.
const SETTLE: u32 = 150;

#[derive(Resource)]
struct Capture {
    folder: PathBuf,
    shot: usize,
    frames: u32,
    /// Date de la dernière image prise à l'arrêt, en secondes.
    stopped: f64,
    picture: Handle<Image>,
}

/// Prépare Bevy sans fenêtre, et le vol de démonstration.
pub fn install(app: &mut App, folder: PathBuf) {
    let no_window = WindowPlugin {
        primary_window: None,
        exit_condition: ExitCondition::DontExit,
        ..default()
    };
    app.add_plugins((
        DefaultPlugins.set(no_window).disable::<WinitPlugin>(),
        ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1.0 / 60.0)),
    ));
    let mut picture = Image::new_target_texture(1280, 720, TextureFormat::Rgba8UnormSrgb, None);
    picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let picture = app.world_mut().resource_mut::<Assets<Image>>().add(picture);
    app.insert_resource(Capture {
        folder,
        shot: 0,
        frames: 0,
        stopped: 0.0,
        picture,
    })
    .add_systems(PostStartup, aim_at_picture)
    .add_systems(Update, run.before(orders))
    // Après la fenêtre, qui place la caméra à chaque affichage.
    .add_systems(PostUpdate, stage_fleet.before(TransformSystems::Propagate));
}

/// Hauteur de la planche : assez loin de la partie pour que rien d'autre n'y paraisse.
const SHEET: Vec3 = Vec3::new(0.0, 20_000.0, 0.0);

/// Lumière d'appoint de la planche, à ne pas confondre avec le Soleil.
#[derive(Component)]
struct FillLight;

/// Monte la planche de la flotte, puis y dirige la caméra et la lumière.
fn stage_fleet(
    capture: Res<Capture>,
    mut staged: Local<bool>,
    mut commands: Commands,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    mut camera: Single<&mut Transform, (With<Camera3d>, Without<DirectionalLight>)>,
    mut sun: Single<&mut Transform, (With<DirectionalLight>, Without<Camera3d>, Without<FillLight>)>,
    mut hidden: Query<&mut Visibility, Or<(With<Node>, With<Label>, With<Place>, With<Ship>)>>,
) {
    if !matches!(SHOTS.get(capture.shot), Some((_, Shot::Fleet, _))) {
        return;
    }
    if !*staged {
        *staged = true;
        let mut workshop = Workshop {
            meshes: &mut meshes,
            materials: &mut materials,
        };
        // Côte à côte, l'avant tourné de trois quarts vers la caméra.
        // Les petits devant, les deux grands un peu en retrait.
        for (model, x, z, turn) in [
            (FleetModel::MiningRobot, -11.1, 3.5, -1.95),
            (FleetModel::LoadingDrone, -5.0, 3.8, -2.25),
            (FleetModel::GuardRobot, -0.9, 3.5, 2.85),
            (FleetModel::Refinery, 3.9, -0.5, -0.75 - FRAC_PI_2),
            (FleetModel::Depot, 13.0, -1.0, 2.75),
        ] {
            let place = Transform::from_translation(SHEET + Vec3::new(x, 0.0, z))
                .with_rotation(Quat::from_rotation_y(turn));
            workshop.fleet(&mut commands, model, place);
        }
        // L'Écope derrière, de profil, pour l'échelle.
        commands
            .spawn((
                Transform::from_translation(SHEET + Vec3::new(0.0, 5.0, -24.0))
                    .with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
                Visibility::default(),
            ))
            .with_children(|parent| workshop.ship(parent));
        // Lumière d'appoint, pour lire les faces à l'ombre.
        commands.spawn((
            FillLight,
            DirectionalLight {
                illuminance: 2_500.0,
                color: Color::srgb(0.7, 0.8, 1.0),
                ..default()
            },
            Transform::default().looking_to(Vec3::new(0.8, -0.3, -0.5), Vec3::Y),
        ));
    }
    **camera = Transform::from_translation(SHEET + Vec3::new(0.8, 10.0, 17.2))
        .looking_at(SHEET + Vec3::new(0.8, 2.3, 0.0), Vec3::Y);
    **sun = Transform::default().looking_to(Vec3::new(-0.45, -0.7, -0.55), Vec3::Y);
    for mut visibility in &mut hidden {
        *visibility = Visibility::Hidden;
    }
}

fn aim_at_picture(mut commands: Commands, capture: Res<Capture>, camera: Single<Entity, With<Camera3d>>) {
    commands.entity(*camera).insert((
        RenderTarget::Image(capture.picture.clone().into()),
        IsDefaultUiCamera,
    ));
}

fn run(
    mut capture: ResMut<Capture>,
    mut session: ResMut<Session>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let Some((name, view, when)) = SHOTS.get(capture.shot).copied() else {
        exit.write(AppExit::Success);
        return;
    };
    let now = seconds(session.game.now());
    let ready = match (when, session.game.flight()) {
        (When::Docked, _) | (When::Arrived, None) => {
            capture.stopped = now;
            true
        }
        (When::Orbited(wait), _) => now - capture.stopped >= wait,
        (When::Arrived, Some(_)) => false,
        (When::After(wait), Some(plan)) => now - seconds(plan.departure) >= wait,
        (When::Before(left), Some(plan)) => seconds(plan.arrival) - now <= left,
        (When::After(_) | When::Before(_), None) => {
            session.load();
            session.depart();
            false
        }
    };
    if !ready {
        return;
    }
    session.paused = true;
    if capture.frames == 0 {
        show(&mut session, view);
    }
    capture.frames += 1;
    if capture.frames == SETTLE {
        let path = capture.folder.join(format!("{name}.png"));
        commands
            .spawn(Screenshot::image(capture.picture.clone()))
            .observe(save_to_disk(path));
    }
    if capture.frames == SETTLE + 30 {
        session.paused = false;
        capture.frames = 0;
        capture.shot += 1;
    }
}
