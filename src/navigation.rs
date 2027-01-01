//! Transferts rectilignes idéalisés.

use thiserror::Error;

#[derive(Debug, Error)]
#[error("distance et accélération positives et finies requises, résultat hors limites possible")]
pub struct InvalidTransfer;

/// Durée en secondes et vitesse de pointe en m/s pour deux phases symétriques.
///
/// # Errors
/// Rejette les valeurs non positives, non finies ou hors plage numérique.
pub fn transfer(distance_m: f64, acceleration: f64) -> Result<(f64, f64), InvalidTransfer> {
    let duration = 2.0 * (distance_m / acceleration).sqrt();
    let peak = (distance_m * acceleration).sqrt();
    if [acceleration, distance_m, duration, peak]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0)
    {
        Ok((duration, peak))
    } else {
        Err(InvalidTransfer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symmetric_flight() {
        assert_eq!(transfer(100.0, 4.0).unwrap(), (10.0, 20.0));
    }

    #[test]
    fn invalid_inputs() {
        for value in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(transfer(value, 1.0).is_err());
            assert!(transfer(1.0, value).is_err());
        }
    }
}
