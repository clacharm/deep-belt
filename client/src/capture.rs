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

use crate::{Session, View, orders};

/// Moment où prendre une image.
#[derive(Clone, Copy)]
enum When {
    Docked,
    /// Secondes après le départ.
    After(f64),
    /// Secondes avant l'arrivée.
    Before(f64),
    Arrived,
}

const SHOTS: [(&str, View, When); 8] = [
    ("1-dock", View::Chase, When::Docked),
    ("2-departure", View::Chase, When::After(60.0)),
    ("3-map", View::Map, When::After(15_000.0)),
    ("4-braking", View::Chase, When::Before(3_000.0)),
    ("5-approach", View::Chase, When::Before(250.0)),
    ("6-approach-cockpit", View::Cockpit, When::Before(120.0)),
    ("7-arrival", View::Chase, When::Arrived),
    ("8-arrival-cockpit", View::Cockpit, When::Arrived),
];

/// Nombre d'affichages avant de prendre l'image : la scène se pose.
const SETTLE: u32 = 150;

#[derive(Resource)]
struct Capture {
    folder: PathBuf,
    shot: usize,
    frames: u32,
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
        (When::Docked, _) | (When::Arrived, None) => true,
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
    session.view = view;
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
