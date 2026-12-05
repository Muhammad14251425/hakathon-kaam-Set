//! Business rules: request state machine, matching rules, offer scoring.

pub mod scoring;
pub mod status;

use crate::error::AppError;

/// Allowed search / work radii in km.
pub const RADII: [i16; 3] = [1, 3, 5];

pub fn check_radius(r: i16) -> Result<(), AppError> {
    if RADII.contains(&r) {
        Ok(())
    } else {
        Err(AppError::validation("radius must be 1, 3 or 5 km"))
    }
}

/// The next radius step (1 -> 3 -> 5), or `None` at the maximum.
pub fn next_radius(r: i16) -> Option<i16> {
    match r {
        1 => Some(3),
        3 => Some(5),
        _ => None,
    }
}

pub fn check_latlng(lat: f64, lng: f64) -> Result<(), AppError> {
    if lat.is_finite()
        && lng.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lng)
    {
        Ok(())
    } else {
        Err(AppError::validation("invalid lat/lng"))
    }
}

/// Distances are always rounded to 0.1 km.
pub fn round_km(meters: f64) -> f64 {
    (meters / 100.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radius_rules() {
        assert!(check_radius(1).is_ok() && check_radius(3).is_ok() && check_radius(5).is_ok());
        assert!(check_radius(2).is_err() && check_radius(0).is_err());
        assert_eq!(next_radius(1), Some(3));
        assert_eq!(next_radius(3), Some(5));
        assert_eq!(next_radius(5), None);
    }

    #[test]
    fn rounding() {
        assert_eq!(round_km(1234.0), 1.2);
        assert_eq!(round_km(1250.0), 1.3);
        assert_eq!(round_km(49.0), 0.0);
    }

    #[test]
    fn latlng() {
        assert!(check_latlng(24.92, 67.09).is_ok());
        assert!(check_latlng(91.0, 0.0).is_err());
        assert!(check_latlng(f64::NAN, 0.0).is_err());
    }
}
