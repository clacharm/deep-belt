//! Vol de démonstration qui enregistre des images, pour contrôler le rendu sans joueur.
//!
//! Le rendu se fait dans une image, sans fenêtre : une fenêtre recouverte par une autre donnerait du noir.

use std::{path::PathBuf, time::Duration};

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
    Session, View,
    computer::{Aim, Framing},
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

const SHOTS: [(&str, Shot, When); 14] = [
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
];

/// Ce que montre une image.
#[derive(Clone, Copy)]
enum Shot {
    /// À quai, avec un deuxième robot acheté.
    Dock,
    Outside,
    Cockpit,
    /// Calculateur, avec un objectif et une vue, au milieu du vol préparé.
    Computer(Aim, Framing),
    /// Calculateur pendant un vol.
    Following,
    /// Mise en orbite, vue de dehors.
    Orbit,
}

fn show(session: &mut Session, shot: Shot) {
    match shot {
        Shot::Dock => {
            session.view = View::Chase;
            session.buy_robot();
        }
        Shot::Outside => session.view = View::Chase,
        Shot::Orbit => {
            session.view = View::Chase;
            session.toggle_orbit();
            session.toggle_robots();
        }
        Shot::Cockpit => session.view = View::Cockpit,
        Shot::Following => {
            session.computer.framing = Framing::Transfer;
            session.open_computer();
        }
        Shot::Computer(aim, framing) => {
            session.computer.aim = aim;
            session.computer.framing = framing;
            session.open_computer();
            session.computer.shown = 50;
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
    .add_systems(Update, run.before(orders));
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
