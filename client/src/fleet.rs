//! Les robots de la flotte et le dépôt, faits de volumes simples.
//!
//! Les longueurs sont en mètres, comme celles de la scène. Chaque modèle a son origine au sol, au centre :
//! Y vers le haut, l'avant vers -Z. Aucun modèle ne dépend de la partie.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use crate::models::Workshop;

/// Un modèle de la flotte. La racine d'un modèle posé porte ce composant.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FleetModel {
    /// Robot minier trapu, foreuse à l’avant : 3,7 × 2,3 × 4,5 m.
    MiningRobot,
    /// Drone de chargement, châssis ouvert et conteneur : 4,6 × 2 × 4 m.
    LoadingDrone,
    /// Robot garde élancé, capteurs et feu d’alerte : 2,4 × 4,3 × 2 m.
    GuardRobot,
    /// Robot raffineur : four, réservoir et radiateurs : 6,5 × 5,6 × 7,1 m.
    Refinery,
    /// Dépôt au sol : bacs, panneaux solaires et balise : 10 × 6,5 × 10 m.
    Depot,
}

impl Workshop<'_> {
    /// Pose un modèle et rend sa racine. La retirer (`despawn`) retire aussi toutes ses pièces.
    pub fn fleet(&mut self, commands: &mut Commands, model: FleetModel, transform: Transform) -> Entity {
        commands
            .spawn((model, transform, Visibility::default()))
            .with_children(|parent| match model {
                FleetModel::MiningRobot => self.mining_robot(parent),
                FleetModel::LoadingDrone => self.loading_drone(parent),
                FleetModel::GuardRobot => self.guard_robot(parent),
                FleetModel::Refinery => self.refinery(parent),
                FleetModel::Depot => self.depot(parent),
            })
            .id()
    }

    /// Barre ronde d'un point à un autre.
    fn strut(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        from: Vec3,
        to: Vec3,
        radius: f32,
        material: &Handle<StandardMaterial>,
    ) {
        let along = to - from;
        let turn = Quat::from_rotation_arc(Vec3::Y, along.normalize_or(Vec3::Y));
        self.part(
            parent,
            Cylinder::new(radius, along.length()),
            material,
            Transform::from_translation((from + to) / 2.0).with_rotation(turn),
        );
    }

    fn mining_robot(&mut self, parent: &mut ChildSpawnerCommands) {
        let yellow = self.paint(Color::srgb(0.85, 0.58, 0.06), 0.2);
        let dark = self.paint(Color::srgb(0.13, 0.13, 0.15), 0.5);
        let steel = self.paint(Color::srgb(0.6, 0.62, 0.65), 0.6);
        let ore = self.paint(Color::srgb(0.36, 0.27, 0.22), 0.0);
        let lamp = self.glow(LinearRgba::rgb(14.0, 12.0, 7.0));
        let at = Transform::from_xyz;

        // Caisse basse et large, benne à minerai sur l'arrière.
        self.part(parent, Cuboid::new(1.9, 0.65, 1.9), &yellow, at(0.0, 0.88, 0.0));
        self.part(parent, Cuboid::new(1.6, 0.18, 1.6), &dark, at(0.0, 0.48, 0.0));
        for side in [-0.75_f32, 0.75] {
            self.part(parent, Cuboid::new(0.1, 0.45, 0.95), &yellow, at(side, 1.42, 0.4));
        }
        self.part(parent, Cuboid::new(1.6, 0.45, 0.1), &yellow, at(0.0, 1.42, 0.9));
        for (x, z, size) in [(-0.35, 0.45, 0.3), (0.2, 0.6, 0.34), (0.3, 0.2, 0.24)] {
            self.part(parent, Sphere::new(size).mesh().uv(7, 5), &ore, at(x, 1.38, z));
        }
        // Quatre pattes d'atterrissage écartées, à patins.
        for (x, z) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let hip = Vec3::new(x * 0.9, 0.9, z * 0.75);
            let knee = Vec3::new(x * 1.45, 1.05, z * 1.2);
            let foot = Vec3::new(x * 1.55, 0.08, z * 1.35);
            self.strut(parent, hip, knee, 0.12, &dark);
            self.strut(parent, knee, foot, 0.09, &steel);
            self.part(
                parent,
                Sphere::new(0.15),
                &yellow,
                Transform::from_translation(knee),
            );
            self.part(parent, Cylinder::new(0.3, 0.1), &dark, at(foot.x, 0.05, foot.z));
        }
        // Bras articulé et grosse foreuse pointée vers le sol.
        let shoulder = Vec3::new(0.0, 1.2, -0.85);
        let elbow = Vec3::new(0.0, 2.05, -1.7);
        let wrist = Vec3::new(0.0, 1.15, -2.35);
        let tip = Vec3::new(0.0, 0.1, -2.75);
        self.strut(parent, shoulder, elbow, 0.15, &yellow);
        self.strut(parent, elbow, wrist, 0.12, &yellow);
        for joint in [shoulder, elbow, wrist] {
            self.part(
                parent,
                Sphere::new(0.2),
                &dark,
                Transform::from_translation(joint),
            );
        }
        let point = (tip - wrist).normalize_or(Vec3::NEG_Y);
        let turn = Quat::from_rotation_arc(Vec3::Y, point);
        self.strut(parent, wrist, wrist + point * 0.45, 0.28, &dark);
        self.part(
            parent,
            Cone {
                radius: 0.34,
                height: 0.7,
            },
            &steel,
            Transform::from_translation(wrist + point * 0.8).with_rotation(turn),
        );
        // Phares.
        for side in [-0.6_f32, 0.6] {
            self.part(
                parent,
                Cuboid::new(0.28, 0.16, 0.06),
                &lamp,
                at(side, 0.95, -0.98),
            );
        }
    }

    fn loading_drone(&mut self, parent: &mut ChildSpawnerCommands) {
        let frame = self.paint(Color::srgb(0.8, 0.82, 0.85), 0.5);
        let cargo = self.paint(Color::srgb(0.08, 0.42, 0.45), 0.2);
        let rib = self.paint(Color::srgb(0.05, 0.22, 0.25), 0.3);
        let dark = self.paint(Color::srgb(0.13, 0.13, 0.15), 0.6);
        let jet = self.glow(LinearRgba::rgb(3.0, 10.0, 35.0));
        let at = Transform::from_xyz;

        // Châssis léger : deux patins, quatre montants, un cadre en haut.
        for x in [-1.15_f32, 1.15] {
            self.strut(
                parent,
                Vec3::new(x, 0.06, -1.7),
                Vec3::new(x, 0.06, 1.7),
                0.06,
                &frame,
            );
            self.strut(
                parent,
                Vec3::new(x, 1.75, -1.5),
                Vec3::new(x, 1.75, 1.5),
                0.07,
                &frame,
            );
            for z in [-1.4_f32, 1.4] {
                self.strut(parent, Vec3::new(x, 0.06, z), Vec3::new(x, 1.75, z), 0.05, &frame);
            }
        }
        for z in [-1.4_f32, 1.4] {
            self.strut(
                parent,
                Vec3::new(-1.15, 1.75, z),
                Vec3::new(1.15, 1.75, z),
                0.07,
                &frame,
            );
        }
        // Conteneur suspendu, à nervures.
        self.part(parent, Cuboid::new(2.0, 1.4, 2.5), &cargo, at(0.0, 0.95, 0.0));
        for z in [-0.8_f32, 0.0, 0.8] {
            self.part(parent, Cuboid::new(2.08, 1.48, 0.12), &rib, at(0.0, 0.95, z));
        }
        self.strut(
            parent,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::new(0.0, 1.75, 0.0),
            0.12,
            &dark,
        );
        self.strut(
            parent,
            Vec3::new(-1.15, 1.75, 0.0),
            Vec3::new(1.15, 1.75, 0.0),
            0.06,
            &frame,
        );
        // Quatre petits propulseurs au bout de bras.
        for (x, z) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let pod = Vec3::new(x * 2.0, 1.75, z * 1.75);
            self.strut(parent, Vec3::new(x * 1.15, 1.75, z * 1.4), pod, 0.06, &frame);
            self.part(
                parent,
                Sphere::new(0.27),
                &frame,
                Transform::from_translation(pod),
            );
            self.part(
                parent,
                ConicalFrustum {
                    radius_top: 0.14,
                    radius_bottom: 0.3,
                    height: 0.45,
                },
                &dark,
                at(pod.x, pod.y - 0.35, pod.z),
            );
            self.part(
                parent,
                Cylinder::new(0.22, 0.06),
                &jet,
                at(pod.x, pod.y - 0.6, pod.z),
            );
        }
    }

    fn guard_robot(&mut self, parent: &mut ChildSpawnerCommands) {
        let shell = self.paint(Color::srgb(0.32, 0.36, 0.46), 0.5);
        let white = self.paint(Color::srgb(0.85, 0.86, 0.88), 0.3);
        let dark = self.paint(Color::srgb(0.12, 0.12, 0.14), 0.6);
        let eye = self.glow(LinearRgba::rgb(1.0, 9.0, 12.0));
        let alert = self.glow(LinearRgba::rgb(40.0, 1.5, 0.5));
        let at = Transform::from_xyz;

        // Trépied fin.
        let hub = Vec3::new(0.0, 1.3, 0.0);
        for index in 0..3_u8 {
            let turn = Quat::from_rotation_y(f32::from(index) * TAU / 3.0);
            let foot = turn * Vec3::new(0.0, 0.06, -1.1);
            self.strut(parent, hub, foot, 0.09, &shell);
            self.part(parent, Cylinder::new(0.16, 0.1), &shell, at(foot.x, 0.05, foot.z));
        }
        // Mât, corps étroit, tête à capteurs.
        self.strut(parent, hub, Vec3::new(0.0, 3.0, 0.0), 0.13, &white);
        self.part(parent, Capsule3d::new(0.34, 0.65), &shell, at(0.0, 1.9, 0.0));
        self.part(parent, Cuboid::new(0.95, 0.5, 0.55), &shell, at(0.0, 3.15, 0.0));
        let forward = Quat::from_rotation_x(FRAC_PI_2);
        self.part(
            parent,
            Cylinder::new(0.2, 0.18),
            &dark,
            at(-0.18, 3.15, -0.32).with_rotation(forward),
        );
        self.part(
            parent,
            Cylinder::new(0.13, 0.04),
            &eye,
            at(-0.18, 3.15, -0.42).with_rotation(forward),
        );
        self.part(parent, Sphere::new(0.07), &eye, at(0.24, 3.15, -0.29));
        // Antenne radar sur un côté, fouet sur l'autre.
        self.strut(
            parent,
            Vec3::new(0.45, 2.35, 0.0),
            Vec3::new(0.8, 2.5, 0.0),
            0.04,
            &dark,
        );
        self.strut(
            parent,
            Vec3::new(0.0, 2.35, 0.0),
            Vec3::new(0.45, 2.35, 0.0),
            0.04,
            &dark,
        );
        self.part(
            parent,
            ConicalFrustum {
                radius_top: 0.42,
                radius_bottom: 0.08,
                height: 0.18,
            },
            &white,
            at(0.85, 2.55, 0.0).with_rotation(Quat::from_rotation_z(-1.0)),
        );
        self.strut(
            parent,
            Vec3::new(-0.42, 3.4, 0.1),
            Vec3::new(-0.62, 4.3, 0.1),
            0.02,
            &white,
        );
        // Feu d'alerte rouge.
        self.part(parent, Cylinder::new(0.22, 0.12), &dark, at(0.0, 3.46, 0.0));
        self.part(parent, Capsule3d::new(0.16, 0.14), &alert, at(0.0, 3.68, 0.0));
    }

    fn refinery(&mut self, parent: &mut ChildSpawnerCommands) {
        let hull = self.paint(Color::srgb(0.5, 0.48, 0.45), 0.4);
        let brick = self.paint(Color::srgb(0.5, 0.17, 0.08), 0.2);
        let dark = self.paint(Color::srgb(0.13, 0.13, 0.15), 0.5);
        let tank = self.paint(Color::srgb(0.88, 0.86, 0.8), 0.3);
        let fin = self.paint(Color::srgb(0.75, 0.77, 0.8), 0.6);
        let fire = self.glow(LinearRgba::rgb(25.0, 6.0, 0.6));
        let at = Transform::from_xyz;

        // Châssis massif sur quatre gros vérins.
        self.part(parent, Cuboid::new(5.0, 0.6, 7.0), &dark, at(0.0, 0.9, 0.0));
        for (x, z) in [(-2.4_f32, -3.0_f32), (2.4, -3.0), (-2.4, 3.0), (2.4, 3.0)] {
            self.strut(parent, Vec3::new(x, 0.1, z), Vec3::new(x, 0.9, z), 0.28, &hull);
            self.part(parent, Cylinder::new(0.55, 0.2), &dark, at(x, 0.1, z));
        }
        // Four à l'avant, gueule ardente, cheminée.
        self.part(parent, Cylinder::new(1.6, 2.8), &brick, at(-0.5, 2.6, -1.6));
        for height in [1.55, 2.6, 3.7] {
            self.part(parent, Cylinder::new(1.68, 0.18), &dark, at(-0.5, height, -1.6));
        }
        self.part(
            parent,
            Sphere::new(1.55),
            &brick,
            at(-0.5, 3.85, -1.6).with_scale(Vec3::new(1.0, 0.5, 1.0)),
        );
        self.part(parent, Cuboid::new(1.3, 0.75, 0.3), &dark, at(-0.5, 2.05, -3.15));
        self.part(parent, Cuboid::new(1.0, 0.48, 0.3), &fire, at(-0.5, 2.05, -3.22));
        self.strut(
            parent,
            Vec3::new(-1.1, 3.8, -1.2),
            Vec3::new(-1.1, 5.5, -1.2),
            0.32,
            &hull,
        );
        self.part(parent, Torus::new(0.28, 0.46), &fire, at(-1.1, 5.5, -1.2));
        // Réservoir sphérique à l'arrière, relié au four.
        self.part(parent, Sphere::new(1.6), &tank, at(-0.3, 2.75, 1.9));
        self.part(parent, Torus::new(1.52, 1.72), &dark, at(-0.3, 2.75, 1.9));
        self.strut(
            parent,
            Vec3::new(-0.5, 4.4, -1.6),
            Vec3::new(-0.3, 4.7, 0.2),
            0.2,
            &hull,
        );
        self.strut(
            parent,
            Vec3::new(-0.3, 4.7, 0.2),
            Vec3::new(-0.3, 4.1, 1.7),
            0.2,
            &hull,
        );
        // Radiateurs en lames sur les deux flancs.
        for side in [-1.0_f32, 1.0] {
            self.strut(
                parent,
                Vec3::new(side * 2.8, 1.5, -2.6),
                Vec3::new(side * 2.8, 1.5, 2.8),
                0.14,
                &brick,
            );
            for index in 0..7_u8 {
                let z = -2.4 + f32::from(index) * 0.82;
                self.part(parent, Cuboid::new(0.75, 2.3, 0.1), &fin, at(side * 2.85, 2.4, z));
            }
        }
    }

    fn depot(&mut self, parent: &mut ChildSpawnerCommands) {
        let pad = self.paint(Color::srgb(0.2, 0.2, 0.22), 0.3);
        let wall = self.paint(Color::srgb(0.55, 0.57, 0.6), 0.4);
        let stripe = self.paint(Color::srgb(0.85, 0.58, 0.06), 0.2);
        let ore = self.paint(Color::srgb(0.36, 0.27, 0.22), 0.0);
        let dark = self.paint(Color::srgb(0.13, 0.13, 0.15), 0.5);
        let panel = self.paint(Color::srgb(0.05, 0.12, 0.45), 0.7);
        let line = self.paint(Color::srgb(0.7, 0.72, 0.78), 0.5);
        let beacon = self.glow(LinearRgba::rgb(2.0, 35.0, 8.0));
        let at = Transform::from_xyz;

        // Dalle, puis trois bacs ouverts devant, chacun avec son tas.
        self.part(parent, Cuboid::new(10.0, 0.2, 10.0), &pad, at(0.0, 0.1, 0.0));
        for (x, fill) in [(-3.2_f32, 1.0_f32), (0.0, 0.75), (3.2, 0.45)] {
            let z = -2.6;
            for side in [-1.35_f32, 1.35] {
                self.part(parent, Cuboid::new(0.16, 1.3, 2.86), &wall, at(x + side, 0.85, z));
                self.part(parent, Cuboid::new(2.54, 1.3, 0.16), &wall, at(x, 0.85, z + side));
                self.part(
                    parent,
                    Cuboid::new(2.86, 0.16, 0.2),
                    &stripe,
                    at(x, 1.56, z + side),
                );
                self.part(
                    parent,
                    Cuboid::new(0.2, 0.16, 2.86),
                    &stripe,
                    at(x + side, 1.56, z),
                );
            }
            let height = 1.9 * fill;
            self.part(
                parent,
                Cone { radius: 1.3, height }.mesh().resolution(9),
                &ore,
                at(x, 0.2 + height / 2.0 + 0.6 * fill, z),
            );
            self.part(
                parent,
                Cuboid::new(2.54, 1.2 * fill, 2.54),
                &ore,
                at(x, 0.2 + 0.6 * fill, z),
            );
        }
        // Panneaux solaires inclinés vers l'avant.
        let tilt = Quat::from_rotation_x(-0.75);
        for x in [-2.5_f32, 2.0] {
            let centre = Vec3::new(x, 2.5, 2.4);
            self.strut(parent, Vec3::new(x, 0.2, 2.4), centre, 0.12, &dark);
            let place =
                |offset: Vec3| Transform::from_translation(centre + tilt * offset).with_rotation(tilt);
            self.part(parent, Cuboid::new(4.0, 0.1, 2.6), &panel, place(Vec3::ZERO));
            for step in [-2.0_f32, -1.0, 0.0, 1.0, 2.0] {
                self.part(
                    parent,
                    Cuboid::new(0.06, 0.04, 2.6),
                    &line,
                    place(Vec3::new(step, 0.07, 0.0)),
                );
            }
            for step in [-1.3_f32, 0.0, 1.3] {
                self.part(
                    parent,
                    Cuboid::new(4.0, 0.04, 0.06),
                    &line,
                    place(Vec3::new(0.0, 0.07, step)),
                );
            }
        }
        // Balise au bout d'un mât.
        let foot = Vec3::new(4.5, 0.2, 4.3);
        let top = Vec3::new(4.5, 6.0, 4.3);
        self.strut(parent, foot, top, 0.11, &wall);
        for height in [2.0, 4.0] {
            self.part(
                parent,
                Cylinder::new(0.18, 0.5),
                &stripe,
                at(foot.x, height, foot.z),
            );
        }
        self.part(
            parent,
            Sphere::new(0.35),
            &beacon,
            Transform::from_translation(top + Vec3::Y * 0.2),
        );
        self.part(
            parent,
            Torus::new(0.5, 0.58),
            &dark,
            Transform::from_translation(top + Vec3::Y * 0.2),
        );
    }
}
