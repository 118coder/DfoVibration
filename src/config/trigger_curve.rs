//! Shared trigger response curve for the graph and the motor output.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct TriggerCurvePoint {
    pub travel_pct: f64,
    pub strength_pct: f64,
}

impl TriggerCurvePoint {
    pub(crate) fn bounded(self) -> Self {
        // Store tenths of a percent so malformed tiny spans can't overflow interpolation.
        let bounded = |value: f64| (value.max(0.0).min(100.0) * 10.0).round() / 10.0;
        Self {
            travel_pct: bounded(self.travel_pct),
            strength_pct: bounded(self.strength_pct),
        }
    }
}

pub(crate) struct TriggerCurve {
    pub(crate) points: [TriggerCurvePoint; 3],
    tangents: Option<[f64; 3]>,
}

impl TriggerCurve {
    pub(crate) fn new(mut points: [TriggerCurvePoint; 3]) -> Self {
        // Stable order makes ties deterministic when two handles share a travel value.
        points.sort_by(|a, b| a.travel_pct.total_cmp(&b.travel_pct));
        let [a, b, c] = points;
        let left_span = b.travel_pct - a.travel_pct;
        let right_span = c.travel_pct - b.travel_pct;
        let tangents = if left_span == 0.0 || right_span == 0.0 {
            None
        } else {
            let left = (b.strength_pct - a.strength_pct) / left_span;
            let right = (c.strength_pct - b.strength_pct) / right_span;
            let middle = if left * right <= 0.0 {
                0.0
            } else {
                // Weighted harmonic mean keeps each segment monotone through its two points.
                let left_weight = 2.0 * right_span + left_span;
                let right_weight = right_span + 2.0 * left_span;
                (left_weight + right_weight) / (left_weight / left + right_weight / right)
            };
            Some([left, middle, right])
        };
        Self { points, tangents }
    }

    pub(crate) fn segment_strength(&self, segment: usize, t: f64) -> f64 {
        let a = self.points[segment].strength_pct;
        let b = self.points[segment + 1].strength_pct;
        let difference = b - a;
        let Some(tangents) = self.tangents else {
            return a + difference * t;
        };
        let span = self.points[segment + 1].travel_pct - self.points[segment].travel_pct;
        let start_slope = tangents[segment] * span;
        let end_slope = tangents[segment + 1] * span;
        // Hermite interpolation, with the linear part kept explicit.
        let strength = a + difference * t
            + t * (1.0 - t)
                * ((1.0 - t) * (start_slope - difference) - t * (end_slope - difference));
        strength.clamp(a.min(b), a.max(b))
    }

    pub(crate) fn strength_at(&self, travel_pct: f64) -> f64 {
        let [a, b, c] = self.points;
        if travel_pct < a.travel_pct {
            return 0.0;
        }
        if travel_pct >= c.travel_pct {
            return c.strength_pct;
        }
        let segment = usize::from(travel_pct >= b.travel_pct);
        let start = self.points[segment].travel_pct;
        let end = self.points[segment + 1].travel_pct;
        self.segment_strength(segment, (travel_pct - start) / (end - start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(travel_pct: f64, strength_pct: f64) -> TriggerCurvePoint {
        TriggerCurvePoint { travel_pct, strength_pct }
    }

    #[test]
    fn curve_passes_through_handles_and_changes_rate() {
        let curve = TriggerCurve::new([point(20.0, 27.0), point(50.0, 44.0), point(78.0, 74.0)]);
        for (travel, strength) in [(0.0, 0.0), (19.99, 0.0), (20.0, 27.0), (50.0, 44.0), (78.0, 74.0), (100.0, 74.0)] {
            assert_eq!(curve.strength_at(travel), strength);
        }
        assert!(curve.strength_at(35.0) < 35.5);
        assert!(curve.strength_at(64.0) < 59.0);
    }

    #[test]
    fn crossed_handles_can_fade_linearly_from_full_strength() {
        let curve = TriggerCurve::new([point(100.0, 0.0), point(50.0, 50.0), point(0.0, 100.0)]);
        for travel in 0..=100 {
            assert!((curve.strength_at(f64::from(travel)) - f64::from(100 - travel)).abs() < 1e-9);
        }
    }

    #[test]
    fn coincident_travel_uses_the_last_point_at_that_position() {
        let curve = TriggerCurve::new([point(20.0, 27.0), point(20.0, 48.0), point(80.0, 0.0)]);
        assert_eq!(curve.strength_at(19.0), 0.0);
        assert_eq!(curve.strength_at(20.0), 48.0);
        assert_eq!(curve.strength_at(50.0), 24.0);
        let curve = TriggerCurve::new([point(35.0, 25.0), point(35.0, 0.0), point(35.0, 75.0)]);
        assert_eq!(curve.strength_at(34.0), 0.0);
        assert_eq!(curve.strength_at(35.0), 75.0);
    }

    #[test]
    fn steep_segments_and_turning_points_have_no_overshoot() {
        let curve = TriggerCurve::new([point(0.0, 0.0), point(1.0, 98.0), point(100.0, 0.0)]);
        let mut previous = 0.0;
        for step in 0..=1000 {
            let x = f64::from(step) / 10.0;
            let y = curve.strength_at(x);
            assert!((0.0..=98.0).contains(&y));
            assert!(if x <= 1.0 { y >= previous } else { y <= previous });
            previous = y;
        }
    }
}
