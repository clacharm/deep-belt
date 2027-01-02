//! Formes de L'Écope, des stations, des astéroïdes et du ciel, faites de volumes simples.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

use crate::view::Noise;

/// Distance du ciel dessiné, en mètres.
const SKY: f32 = 5.0e7;

/// Flamme du moteur, visible quand il pousse.
#[derive(Component)]
pub struct Flame;

/// Atelier commun aux modèles.
pub struct Workshop<'a> {
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<StandardMaterial>,
}

impl Workshop<'_> {
    pub(crate) fn paint(&mut self, color: Color, metallic: f32) -> Handle<StandardMaterial> {
        self.materials.add(StandardMaterial {
            base_color: color,
            metallic,
            perceptual_roughness: 0.6,
            ..default()
        })
    }

    pub(crate) fn glow(&mut self, color: LinearRgba) -> Handle<StandardMaterial> {
        self.materials.add(StandardMaterial {
            base_color: Color::BLACK,
            emissive: color,
            ..default()
        })
    }

    pub(crate) fn part(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        mesh: impl Into<Mesh>,
        material: &Handle<StandardMaterial>,
        transform: Transform,
    ) {
        parent.spawn((
            Mesh3d(self.meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            transform,
        ));
    }

    /// L'Écope, 40 m de long, le nez vers -Z.
    pub fn ship(&mut self, parent: &mut ChildSpawnerCommands) {
        let hull = self.paint(Color::srgb(0.55, 0.57, 0.6), 0.5);
        let rust = self.paint(Color::srgb(0.62, 0.3, 0.14), 0.2);
        let dark = self.paint(Color::srgb(0.1, 0.1, 0.12), 0.6);
        let radiator = self.paint(Color::srgb(0.85, 0.85, 0.82), 0.1);
        let window = self.glow(LinearRgba::rgb(2.0, 5.0, 8.0));
        let lamp = self.glow(LinearRgba::rgb(30.0, 3.0, 1.0));
        let flame = self.glow(LinearRgba::rgb(8.0, 20.0, 60.0));
        let along = Quat::from_rotation_x(FRAC_PI_2);

        // Poutre centrale, cabine, hublots.
        self.part(
            parent,
            Cuboid::new(2.2, 2.2, 28.0),
            &dark,
            Transform::from_xyz(0.0, 0.0, 1.0),
        );
        self.part(
            parent,
            Cuboid::new(7.0, 5.0, 7.0),
            &hull,
            Transform::from_xyz(0.0, 0.5, -14.0),
        );
        self.part(
            parent,
            ConicalFrustum {
                radius_top: 1.6,
                radius_bottom: 3.4,
                height: 4.0,
            },
            &hull,
            Transform::from_xyz(0.0, 0.3, -19.4).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
        );
        for side in [-1.8, 0.0, 1.8] {
            self.part(
                parent,
                Cuboid::new(1.2, 0.9, 0.2),
                &window,
                Transform::from_xyz(side, 2.1, -17.5),
            );
            self.part(
                parent,
                Cuboid::new(1.0, 0.7, 0.2),
                &window,
                Transform::from_xyz(side, 1.9, -10.45),
            );
        }
        // Quatre conteneurs de soute autour de la poutre.
        for (x, y) in [(-3.4, 2.4), (3.4, 2.4), (-3.4, -2.4), (3.4, -2.4)] {
            let material = if x * y > 0.0 { &rust } else { &hull };
            for z in [-5.0, 4.0] {
                self.part(
                    parent,
                    Cuboid::new(4.4, 4.0, 8.0),
                    material,
                    Transform::from_xyz(x, y, z),
                );
            }
        }
        // Radiateurs, réservoirs, moteurs.
        for side in [-1.0_f32, 1.0] {
            self.part(
                parent,
                Cuboid::new(12.0, 0.15, 7.0),
                &radiator,
                Transform::from_xyz(side * 9.0, 0.0, 11.5),
            );
            self.part(
                parent,
                Sphere::new(2.3),
                &hull,
                Transform::from_xyz(side * 2.6, 0.0, 15.0),
            );
            self.part(
                parent,
                ConicalFrustum {
                    radius_top: 0.8,
                    radius_bottom: 2.0,
                    height: 4.0,
                },
                &dark,
                Transform::from_xyz(side * 2.6, 0.0, 19.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
            );
            self.part(
                parent,
                Sphere::new(0.35),
                &lamp,
                Transform::from_xyz(side * 15.0, 0.3, 11.5),
            );
            let mesh = Cone {
                radius: 1.5,
                height: 1.0,
            };
            parent
                .spawn((
                    Flame,
                    Transform::from_xyz(side * 2.6, 0.0, 21.0),
                    Visibility::Hidden,
                ))
                .with_child((
                    Mesh3d(self.meshes.add(mesh)),
                    MeshMaterial3d(flame.clone()),
                    NotShadowCaster,
                    Transform::from_xyz(0.0, 0.0, 0.5).with_rotation(along),
                ));
        }
        // Bras de forage replié sous la cabine.
        self.part(
            parent,
            Cylinder::new(0.4, 13.0),
            &rust,
            Transform::from_xyz(0.0, -3.6, -14.0).with_rotation(along),
        );
        self.part(
            parent,
            Cone {
                radius: 1.1,
                height: 2.4,
            },
            &dark,
            Transform::from_xyz(0.0, -3.6, -21.5).with_rotation(-along),
        );
    }

    /// Station en anneau, de rayon 1. L'axe est Y.
    pub fn station(&mut self, parent: &mut ChildSpawnerCommands) {
        let hull = self.paint(Color::srgb(0.6, 0.6, 0.62), 0.4);
        let dark = self.paint(Color::srgb(0.16, 0.17, 0.2), 0.5);
        let panel = self.paint(Color::srgb(0.06, 0.1, 0.3), 0.7);
        let light = self.glow(LinearRgba::rgb(14.0, 9.0, 3.0));
        let beacon = self.glow(LinearRgba::rgb(2.0, 30.0, 8.0));

        self.part(
            parent,
            Torus::new(0.66, 0.82).mesh().major_resolution(96),
            &hull,
            Transform::IDENTITY,
        );
        self.part(parent, Cylinder::new(0.15, 0.7), &hull, Transform::IDENTITY);
        self.part(parent, Cylinder::new(0.2, 0.16), &dark, Transform::IDENTITY);
        for index in 0..4_u8 {
            let turn = Quat::from_rotation_y(f32::from(index) * FRAC_PI_2);
            let at = |place: Vec3| Transform::from_translation(turn * place).with_rotation(turn);
            self.part(
                parent,
                Cuboid::new(0.6, 0.035, 0.05),
                &dark,
                at(Vec3::new(0.42, 0.0, 0.0)),
            );
        }
        for side in [-1.0_f32, 1.0] {
            self.part(
                parent,
                Cuboid::new(0.95, 0.006, 0.24),
                &panel,
                Transform::from_xyz(0.0, side * 0.42, 0.0),
            );
            self.part(
                parent,
                Sphere::new(0.018),
                &beacon,
                Transform::from_xyz(0.0, side * 0.44, 0.0),
            );
        }
        for index in 0..48_u8 {
            let turn = Quat::from_rotation_y(f32::from(index) / 48.0 * TAU);
            let transform =
                Transform::from_translation(turn * Vec3::new(0.822, 0.0, 0.0)).with_rotation(turn);
            self.part(parent, Cuboid::new(0.006, 0.018, 0.045), &light, transform);
        }
    }

    /// Rocher irrégulier, de rayon maximal 1.
    pub fn asteroid(&mut self, parent: &mut ChildSpawnerCommands, mesh: Mesh) {
        let rock = self.materials.add(StandardMaterial {
            base_color: Color::srgb(0.27, 0.25, 0.235),
            perceptual_roughness: 1.0,
            reflectance: 0.1,
            ..default()
        });
        // À cette taille, les ombres portées seraient crénelées : l'éclairage des facettes suffit.
        parent.spawn((
            Mesh3d(self.meshes.add(mesh)),
            MeshMaterial3d(rock),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }

    /// Montants du poste de pilotage, devant la caméra.
    pub fn cockpit(&mut self, parent: &mut ChildSpawnerCommands) {
        let frame = self.materials.add(StandardMaterial {
            base_color: Color::srgb(0.085, 0.095, 0.11),
            unlit: true,
            ..default()
        });
        let edge = self.materials.add(StandardMaterial {
            base_color: Color::srgb(0.03, 0.06, 0.075),
            unlit: true,
            ..default()
        });
        // Tableau de bord, puis montants obliques et traverse haute.
        self.part(
            parent,
            Cuboid::new(4.0, 0.5, 0.1),
            &frame,
            Transform::from_xyz(0.0, -0.92, -1.2),
        );
        self.part(
            parent,
            Cuboid::new(4.0, 0.012, 0.1),
            &edge,
            Transform::from_xyz(0.0, -0.665, -1.19),
        );
        self.part(
            parent,
            Cuboid::new(4.0, 0.3, 0.1),
            &frame,
            Transform::from_xyz(0.0, 0.84, -1.2),
        );
        for side in [-1.0_f32, 1.0] {
            let tilt = |x: f32| {
                Transform::from_xyz(side * x, 0.0, -1.2).with_rotation(Quat::from_rotation_z(side * 0.22))
            };
            self.part(parent, Cuboid::new(0.07, 2.2, 0.1), &frame, tilt(0.62));
            self.part(parent, Cuboid::new(0.3, 2.4, 0.1), &frame, tilt(1.35));
        }
    }

    /// Étoiles lointaines, autour de la caméra.
    pub fn stars(&mut self) -> impl Bundle + use<> {
        let mut noise = Noise::new(20_268);
        let (mut positions, mut colors) = (Vec::new(), Vec::new());
        for _ in 0..2_500 {
            let direction = noise.direction();
            let (right, up) = direction.any_orthonormal_pair();
            let bright = noise.value().powi(4);
            let size = SKY * (0.0005 + 0.0011 * bright);
            let warm = noise.value();
            let light = 0.25 + 2.5 * bright;
            for (x, y) in [
                (-1.0, -1.0),
                (1.0, -1.0),
                (1.0, 1.0),
                (-1.0, -1.0),
                (1.0, 1.0),
                (-1.0, 1.0),
            ] {
                positions.push(direction * SKY + (right * x + up * y) * size);
                colors.push([
                    light * (0.75 + 0.25 * warm),
                    light * 0.88,
                    light * (1.0 - 0.3 * warm),
                    1.0,
                ]);
            }
        }
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        let material = StandardMaterial {
            unlit: true,
            cull_mode: None,
            ..default()
        };
        (
            Mesh3d(self.meshes.add(mesh)),
            MeshMaterial3d(self.materials.add(material)),
            NotShadowCaster,
        )
    }

    /// Le Soleil, agrandi pour rester visible depuis la ceinture.
    pub fn sun(&mut self, direction: Vec3) -> impl Bundle + use<> {
        let material = self.glow(LinearRgba::rgb(900.0, 800.0, 620.0));
        (
            Mesh3d(self.meshes.add(Sphere::new(SKY * 0.004))),
            MeshMaterial3d(material),
            NotShadowCaster,
            Transform::from_translation(direction * SKY * 0.9),
        )
    }
}

/// Sphère creusée de bosses et de cratères, à facettes.
/// Relief d'un rocher, de rayon maximal 1.
pub fn asteroid_mesh(seed: u64) -> Mesh {
    let mut noise = Noise::new(seed);
    // Des ondes de plus en plus serrées et de moins en moins hautes : du relief à toutes les tailles.
    let waves: Vec<(Vec3, f32, f32)> = (0..26_u8)
        .map(|index| {
            let pitch = 1.6 * 1.15_f32.powi(i32::from(index));
            (
                noise.direction() * pitch,
                noise.value() * TAU,
                0.1 / pitch.powf(0.85),
            )
        })
        .collect();
    let craters: Vec<(Vec3, f32)> = (0..70)
        .map(|_| (noise.direction(), 0.06 + 0.34 * noise.value().powi(4)))
        .collect();
    let stretch = Vec3::new(1.0, 0.78, 0.86);
    let height = |direction: Vec3| {
        let bumps: f32 = waves
            .iter()
            .map(|(wave, phase, size)| size * (direction.dot(*wave) + phase).sin())
            .sum();
        // Un fond en cuvette et un bord relevé.
        let holes: f32 = craters
            .iter()
            .map(|(centre, radius)| {
                let from_centre = direction.distance(*centre) / radius;
                if from_centre < 1.0 {
                    radius * (0.3 * from_centre.powi(2) - 0.22)
                } else {
                    radius * 0.08 * (1.0 - (from_centre - 1.0) / 0.35).max(0.0)
                }
            })
            .sum();
        direction * (1.0 + bumps + holes) * stretch
    };
    // Une icosphère de 70 découpes est toujours acceptée ; sinon, un maillage plus simple suffit.
    let sphere = Sphere::new(1.0).mesh();
    let mut mesh = sphere.ico(70).unwrap_or_else(|_| sphere.uv(96, 48));
    if let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        for point in points.iter_mut() {
            *point = height(Vec3::from_array(*point).normalize_or_zero()).to_array();
        }
        let largest = points
            .iter()
            .map(|point| Vec3::from_array(*point).length())
            .fold(f32::MIN_POSITIVE, f32::max);
        for point in points.iter_mut() {
            *point = (Vec3::from_array(*point) / largest).to_array();
        }
    }
    mesh.with_duplicated_vertices().with_computed_flat_normals()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La roche dessinée reste dans le rayon annoncé : le vaisseau s'arrête toujours dehors.
    #[test]
    fn asteroid_stays_inside_its_radius() {
        let mesh = asteroid_mesh(3);
        let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("positions");
        };
        let sizes: Vec<f32> = points
            .iter()
            .map(|point| Vec3::from_array(*point).length())
            .collect();
        assert!(sizes.iter().all(|size| (0.3..=1.0001).contains(size)));
    }
}
