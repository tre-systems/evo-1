use serde::{Deserialize, Serialize};

const FAST_STEERING_RESPONSE: f64 = 0.82;
pub(crate) const BALANCED_STEERING_RESPONSE: f64 = 0.08;
const EXTRA_SMOOTH_STEERING_RESPONSE: f64 = 0.03;

/// User-tunable steering, speed, and wandering parameters applied to agent movement.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct MotionSettings {
    pub smoothness: f64,
    pub speed_scale: f64,
    pub wander: f64,
}

impl Default for MotionSettings {
    fn default() -> Self {
        Self {
            smoothness: 0.5,
            speed_scale: 1.0,
            wander: 0.35,
        }
    }
}

impl MotionSettings {
    /// Builds normalized motion settings, clamping fields into valid bounds.
    pub fn new(smoothness: f64, speed_scale: f64, wander: f64) -> Self {
        Self {
            smoothness,
            speed_scale,
            wander,
        }
        .normalized()
    }

    /// Clamps fields and replaces non-finite inputs with default values.
    pub fn normalized(self) -> Self {
        let defaults = Self::default();
        Self {
            smoothness: finite_or_default(self.smoothness, defaults.smoothness).clamp(0.0, 1.0),
            speed_scale: finite_or_default(self.speed_scale, defaults.speed_scale).clamp(0.25, 2.4),
            wander: finite_or_default(self.wander, defaults.wander).clamp(0.0, 1.0),
        }
    }

    pub(crate) fn steering_response(self) -> f64 {
        let settings = self.normalized();
        if settings.smoothness <= 0.5 {
            BALANCED_STEERING_RESPONSE
                + (0.5 - settings.smoothness)
                    * ((FAST_STEERING_RESPONSE - BALANCED_STEERING_RESPONSE) / 0.5)
        } else {
            BALANCED_STEERING_RESPONSE
                - (settings.smoothness - 0.5)
                    * ((BALANCED_STEERING_RESPONSE - EXTRA_SMOOTH_STEERING_RESPONSE) / 0.5)
        }
    }

    pub(crate) fn wander_probability(self) -> f64 {
        0.08 * self.normalized().wander
    }
}

fn finite_or_default(value: f64, default: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        default
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothness_midpoint_matches_previous_maximum() {
        let midpoint_response = MotionSettings::new(0.5, 1.0, 0.0).steering_response();

        assert_eq!(midpoint_response, BALANCED_STEERING_RESPONSE);
        assert!(MotionSettings::new(0.0, 1.0, 0.0).steering_response() > midpoint_response);
        assert!(MotionSettings::new(1.0, 1.0, 0.0).steering_response() < midpoint_response);
    }

    #[test]
    fn motion_settings_normalize_clamps_bounds_and_handles_non_finite() {
        let normalized = MotionSettings::new(f64::NAN, 99.0, -5.0);
        assert_eq!(normalized.smoothness, MotionSettings::default().smoothness);
        assert_eq!(normalized.speed_scale, 2.4);
        assert_eq!(normalized.wander, 0.0);

        let low_speed = MotionSettings::new(-2.0, f64::INFINITY, f64::NEG_INFINITY);
        assert_eq!(low_speed.smoothness, 0.0);
        assert_eq!(low_speed.speed_scale, MotionSettings::default().speed_scale);
        assert_eq!(low_speed.wander, MotionSettings::default().wander);
    }
}
