//! Robots visibles : posés sur le vaisseau, en route ou au travail sur un astéroïde.

use std::collections::BTreeMap;

use bevy::{mesh::VertexAttributeValues, prelude::*};
use deep_belt::game::seconds;
use simwright::engine::SimTime;

use crate::{Place, Session, Ship, Sky, View, fleet::FleetModel, models::Workshop, shown};

/// Au-delà, un robot est plus petit qu'un point : ses feux le remplacent.
const VISIBLE: f32 = 150.0;

/// Places sur le toit des conteneurs et de la cabine, une par robot au plus.
const ROOF: [Vec3; 9] = [
    Vec3::new(3.4, 4.4, 5.5),
    Vec3::new(-3.4, 4.4, 5.5),
    Vec3::new(3.4, 4.4, -3.2),
    Vec3::new(-3.4, 4.4, -3.2),
    Vec3::new(3.4, 4.4, 1.1),
    Vec3::new(-3.4, 4.4, 1.1),
    Vec3::new(3.4, 4.4, -7.4),
    Vec3::new(-3.4, 4.4, -7.4),
    Vec3::new(0.0, 3.0, -14.0),
];

/// Facette du relief : son centre et sa normale, pour un rocher de rayon 1.
#[derive(Debug, Clone, Copy)]
pub struct Facet {
    centre: Vec3,
    normal: Vec3,
}

/// Relief des astéroïdes, par rang dans le système.
#[derive(Resource, Default)]
pub struct Ground(pub BTreeMap<usize, Vec<Facet>>);

/// Facettes d'un maillage dont chaque triangle a ses propres sommets.
pub fn facets(mesh: &Mesh) -> Vec<Facet> {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return Vec::new();
    };
    let (triangles, _) = points.as_chunks::<3>();
    triangles
        .iter()
        .map(|corners| {
            let [a, b, c] = corners.map(Vec3::from_array);
            let centre = (a + b + c) / 3.0;
            let normal = (b - a).cross(c - a).normalize_or(centre.normalize_or(Vec3::Y));
            Facet { centre, normal }
        })
        .collect()
}

/// Facette où se poser : face au vaisseau, plutôt plate et éclairée.
fn landing(facets: &[Facet], towards: Vec3, sun: Vec3) -> Option<Facet> {
    let score = |facet: &Facet| {
        let up = facet.centre.normalize_or(Vec3::Y);
        up.dot(towards) + 0.05 * facet.normal.dot(up) + 0.05 * facet.normal.dot(sun).max(0.0)
    };
    facets
        .iter()
        .max_by(|a, b| score(a).total_cmp(&score(b)))
        .copied()
}

/// Robot dessiné, de même rang que dans la partie.
#[derive(Component)]
pub struct Body {
    index: usize,
    /// Départ du trajet en cours et facette choisie pour lui.
    landing: Option<(SimTime, Facet)>,
}

/// Crée les robots que le joueur vient d'acheter.
pub fn deliver(
    session: Res<Session>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    robots: Query<&Body>,
) {
    let game = &session.game;
    for index in robots.iter().count()..game.robots().len() {
        let mut workshop = Workshop {
            meshes: &mut meshes,
            materials: &mut materials,
        };
        // Un robot deux fois plus lourd est plus grand d'un quart.
        let tonnes = game.robots()[index].model.mass.milligrams() as f32 / 1.0e9;
        let scale = Transform::from_scale(Vec3::splat((tonnes / 1.3).cbrt()));
        let body = workshop.fleet(&mut commands, FleetModel::MiningRobot, scale);
        commands
            .entity(body)
            .insert(Body { index, landing: None })
            // Ses phares éclairent le sol, même du côté de la nuit.
            .with_child((
                PointLight {
                    intensity: 250_000.0,
                    range: 45.0,
                    color: Color::srgb(1.0, 0.9, 0.7),
                    ..default()
                },
                Transform::from_xyz(0.0, 4.0, -5.0),
            ));
    }
}

/// Place chaque robot selon son travail.
pub fn place(
    session: Res<Session>,
    time: Res<Time>,
    ground: Res<Ground>,
    ship: Single<&Transform, (With<Ship>, Without<Body>)>,
    places: Query<(&Place, &Transform), Without<Body>>,
    mut robots: Query<(&mut Body, &mut Transform, &mut Visibility)>,
) {
    let game = &session.game;
    let here = game.location();
    let bodies = &game.system().bodies;
    let rock = places
        .iter()
        .find(|(place, _)| here == Some(bodies[place.0].key.as_str()));
    for (mut body, mut transform, mut visibility) in &mut robots {
        let Some(robot) = game.robots().get(body.index) else {
            continue;
        };
        let roof = ROOF[body.index % ROOF.len()];
        let home = (ship.translation + ship.rotation * roof, ship.rotation);
        let target = robot.trip(game.engine()).zip(rock);
        let Some(((since, until), (place, rock))) = target else {
            body.landing = None;
            (transform.translation, transform.rotation) = home;
            // Du poste de pilotage, on ne voit pas le toit.
            visibility.set_if_neq(shown(matches!(session.view, View::Chase | View::Robot)));
            continue;
        };
        let turn = rock.rotation;
        if body.landing.is_none_or(|(date, _)| date != since) {
            // Partis ensemble, les robots se posent côte à côte.
            let up = -rock.translation.normalize_or(Vec3::Y);
            let (right, _) = up.any_orthonormal_pair();
            let rank = body.index.div_ceil(2) as f32 * if body.index.is_multiple_of(2) { 1.0 } else { -1.0 };
            let angle = (45.0 / rock.scale.x).min(0.4) * rank;
            let towards = turn.inverse() * (up + right * angle).normalize_or(up);
            let sun = turn.inverse() * session.sun();
            let facets = ground.0.get(&place.0);
            body.landing = facets
                .and_then(|facets| landing(facets, towards, sun))
                .map(|facet| (since, facet));
        }
        let Some((_, facet)) = body.landing else {
            continue;
        };
        let normal = turn * facet.normal;
        let site = rock.translation + turn * (facet.centre * rock.scale);
        let part = (seconds(game.now()) - seconds(since)) / (seconds(until) - seconds(since));
        // Un quart du temps pour aller, autant pour revenir, le reste au sol.
        let away = ((part.min(1.0 - part) * 4.0).clamp(0.0, 1.0)) as f32;
        let away = away * away * (3.0 - 2.0 * away);
        // Au sol, il fait face à un côté de la pente, et la foreuse le fait vibrer.
        let (front, _) = normal.any_orthonormal_pair();
        let standing = Transform::default().looking_to(front, normal).rotation;
        let drilling = away >= 1.0 && !session.paused;
        let shake = if drilling {
            Quat::from_rotation_x(0.012 * (time.elapsed_secs() * 47.0).sin())
        } else {
            Quat::IDENTITY
        };
        transform.translation = home.0.lerp(site, away);
        transform.rotation = home.1.slerp(standing, away) * shake;
        visibility.set_if_neq(shown(session.view != View::Computer));
    }
}

/// Place la caméra derrière le robot suivi : celui choisi, ou le premier dehors.
pub fn follow(
    session: Res<Session>,
    robots: Query<(&Body, &Transform), (Without<Camera3d>, Without<Sky>)>,
    mut camera: Single<&mut Transform, (With<Camera3d>, Without<Sky>)>,
    mut sky: Single<&mut Transform, (With<Sky>, Without<Camera3d>)>,
) {
    if session.view != View::Robot {
        return;
    }
    let game = &session.game;
    let out = || {
        let robots = game.robots();
        robots
            .iter()
            .position(|robot| robot.trip(game.engine()).is_some())
    };
    let index = session.chosen.or_else(out).unwrap_or(0);
    let Some((_, robot)) = robots.iter().find(|(body, _)| body.index == index) else {
        return;
    };
    let look =
        robot.rotation * Quat::from_euler(EulerRot::YXZ, session.orbit.x + 0.7, session.orbit.y - 0.3, 0.0);
    camera.rotation = look;
    camera.translation =
        robot.translation + robot.rotation * Vec3::Y * 1.2 + look * Vec3::new(0.0, 0.0, 13.0);
    sky.translation = camera.translation;
}

/// Dessine les feux des robots trop loin de la caméra pour que leur forme se voie.
pub fn lights(
    session: Res<Session>,
    robots: Query<(&Body, &Transform)>,
    camera: Single<&Transform, With<Camera3d>>,
    mut gizmos: Gizmos,
) {
    if session.view == View::Computer {
        return;
    }
    let bright = Color::linear_rgb(6.0, 3.5, 0.6);
    for (body, robot) in &robots {
        let far = robot.translation.distance(camera.translation) > VISIBLE;
        if body.landing.is_none() || !far {
            continue;
        }
        for radius in [2.0, 4.0, 6.0] {
            gizmos.sphere(robot.translation, radius, bright);
        }
        if session.view != View::Robot {
            gizmos.line(Vec3::ZERO, robot.translation, Color::srgba(0.9, 0.6, 0.2, 0.25));
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::models::asteroid_mesh;

    /// Ajouter les phares ne retire aucune pièce du modèle.
    #[test]
    fn a_delivered_robot_keeps_its_parts() {
        let arguments = crate::Arguments {
            content: concat!(env!("CARGO_MANIFEST_DIR"), "/../content").into(),
            scenario: "space:first_trip".to_owned(),
            lang: Some("fr".to_owned()),
            capture: None,
        };
        let mut app = App::new();
        app.insert_resource(crate::session(&arguments).unwrap())
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_systems(Update, deliver);
        app.update();
        let world = app.world_mut();
        let parts = world
            .query_filtered::<&Children, With<Body>>()
            .single(world)
            .unwrap();
        assert!(parts.len() > 10, "{}", parts.len());
    }

    /// Le robot se pose sur le relief, du côté du vaisseau, et non à l'intérieur ou au-dessus.
    #[test]
    fn a_robot_lands_on_the_ground_facing_the_ship() {
        let facets = facets(&asteroid_mesh(4));
        assert!(facets.len() > 10_000);
        for towards in [Vec3::X, Vec3::NEG_Y, Vec3::new(0.6, 0.0, -0.8)] {
            let facet = landing(&facets, towards, Vec3::Z).unwrap();
            assert!(facet.centre.normalize().dot(towards) > 0.9);
            // La normale sort du rocher.
            assert!(facet.normal.dot(facet.centre.normalize()) > 0.5);
            assert!((0.3..=1.0).contains(&facet.centre.length()));
        }
    }
}
