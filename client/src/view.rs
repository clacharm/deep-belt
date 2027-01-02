//! Calculs d'affichage, sans fenêtre : repère, vitesse du temps, champ d'étoiles.

use bevy::math::{DVec3, Vec3};
use deep_belt::system::Vector;

/// Vitesses du temps proposées au joueur.
pub const SPEEDS: [u32; 7] = [1, 10, 60, 300, 1_000, 3_000, 10_000];

/// Passe du repère de la simulation, dont le plan des orbites est (x, y), à celui de Bevy, où Y est en haut.
pub fn to_scene(vector: Vector) -> DVec3 {
    DVec3::new(vector[0], vector[2], -vector[1])
}

/// Vitesse réellement appliquée en vol.
///
/// Elle monte doucement après le départ et redescend avant l'arrivée, pour que l'on voie les deux.
pub fn allowed_speed(chosen: u32, since_departure: f64, before_arrival: f64) -> u32 {
    let after = (since_departure / 2.0).max(8.0);
    let before = (before_arrival / 4.0).max(1.0);
    chosen.min(after.min(before) as u32).max(1)
}

/// Plus grande vitesse du temps en orbite : un tour dure au moins 40 secondes à l'écran.
pub fn orbit_speed(period: f64) -> u32 {
    ((period / 40.0) as u32).max(1)
}

/// Nombres pseudo-aléatoires entre 0 et 1, toujours les mêmes : le décor ne change pas d'une fois à l'autre.
pub struct Noise(u64);

impl Noise {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn value(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1_u64 << 24) as f32
    }

    /// Direction uniforme sur la sphère.
    pub fn direction(&mut self) -> Vec3 {
        let height = self.value() * 2.0 - 1.0;
        let (sin, cos) = (self.value() * std::f32::consts::TAU).sin_cos();
        let radius = (1.0 - height * height).max(0.0).sqrt();
        Vec3::new(radius * cos, height, radius * sin)
    }
}

/// Vrai si un corps de ce centre et de ce rayon, plus proche que `point`, le cache à un œil placé à l'origine.
pub fn is_behind(point: DVec3, centre: DVec3, radius: f64) -> bool {
    let along = point.normalize_or_zero();
    let ahead = centre.dot(along);
    ahead > 0.0 && (centre - along * ahead).length() < radius
}

/// Distance lisible : mètres de près, kilomètres de loin.
pub fn distance(metres: f64) -> String {
    if metres < 10_000.0 {
        format!("{metres:.0} m")
    } else {
        format!("{:.0} km", metres / 1000.0)
    }
}

/// Durée en heures, minutes et secondes.
pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", total / 3_600, total / 60 % 60, total % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbital_plane_is_horizontal() {
        assert_eq!(to_scene([1.0, 0.0, 0.0]), DVec3::X);
        assert_eq!(to_scene([0.0, 1.0, 0.0]), DVec3::NEG_Z);
        assert_eq!(to_scene([0.0, 0.0, 1.0]), DVec3::Y);
    }

    #[test]
    fn a_near_rock_hides_a_far_place() {
        let rock = DVec3::new(0.0, 100.0, -1_800.0);
        assert!(is_behind(DVec3::new(0.0, 0.0, -9.0e7), rock, 600.0));
        assert!(!is_behind(DVec3::new(9.0e7, 0.0, -9.0e7), rock, 600.0));
        assert!(!is_behind(DVec3::new(0.0, 0.0, 9.0e7), rock, 600.0));
    }

    #[test]
    fn time_slows_near_both_ends() {
        assert_eq!(allowed_speed(10_000, 50_000.0, 50_000.0), 10_000);
        assert_eq!(allowed_speed(10_000, 0.0, 50_000.0), 8);
        assert_eq!(allowed_speed(10_000, 50_000.0, 400.0), 100);
        assert_eq!(allowed_speed(10_000, 50_000.0, 0.0), 1);
        assert_eq!(allowed_speed(1, 0.0, 0.0), 1);
    }

    #[test]
    fn scenery_is_always_the_same() {
        let (mut first, mut second) = (Noise::new(7), Noise::new(7));
        for _ in 0..100 {
            let direction = first.direction();
            assert_eq!(direction, second.direction());
            assert!((direction.length() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn readings_are_short() {
        assert_eq!(distance(1_800.4), "1800 m");
        assert_eq!(distance(99_999_000.0), "99999 km");
        assert_eq!(clock(3_725.9), "01:02:05");
    }
}
