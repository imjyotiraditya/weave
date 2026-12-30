//! Curves and blends for animation.

/// `a` at 0, `b` at 1.
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Rises smoothly from 0 at `from` to 1 at `to`.
pub fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Moves from `value` towards `target`, by the same share of what is left in
/// every second whatever the frame rate. A higher `rate` is faster.
pub fn damp(value: f32, target: f32, rate: f32, dt: f32) -> f32 {
    lerp(target, value, (-rate * dt).exp())
}

/// How a movement speeds up and slows down between its start and end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Easing {
    /// The same speed from start to end.
    Linear,
    /// Starts and ends gently.
    #[default]
    Smooth,
    /// The curve CSS calls `cubic-bezier(x1, y1, x2, y2)`, with both x from 0 to 1.
    CubicBezier(f32, f32, f32, f32),
}

impl Easing {
    /// Progress of the movement when `t` of its time, 0 to 1, has passed.
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::Smooth => smoothstep(0.0, 1.0, t),
            Self::CubicBezier(..) if t == 0.0 || t == 1.0 => t,
            Self::CubicBezier(x1, y1, x2, y2) => {
                let along = |s: f32, a: f32, b: f32| {
                    let rest = 1.0 - s;
                    3.0 * rest * rest * s * a + 3.0 * rest * s * s * b + s * s * s
                };
                // The time grows along the curve, so halving finds the place.
                let (mut low, mut high) = (0.0, 1.0);
                for _ in 0..16 {
                    let middle = (low + high) / 2.0;
                    if along(middle, x1, x2) < t {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                along(low, y1, y2)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damping_does_not_depend_on_the_frame_rate() {
        let once = damp(0.0, 10.0, 4.0, 0.1);
        let twice = damp(damp(0.0, 10.0, 4.0, 0.05), 10.0, 4.0, 0.05);
        assert!((once - twice).abs() < 1e-4 && once > 0.0 && once < 10.0);
    }

    #[test]
    fn curves_start_and_end_in_place() {
        let bezier = Easing::CubicBezier(0.42, 0.0, 0.58, 1.0);
        for easing in [Easing::Linear, Easing::Smooth, bezier] {
            assert_eq!((easing.at(-1.0), easing.at(0.0)), (0.0, 0.0));
            assert_eq!((easing.at(1.0), easing.at(2.0)), (1.0, 1.0));
            assert!((easing.at(0.5) - 0.5).abs() < 1e-3, "{easing:?}");
        }
        assert!(bezier.at(0.2) < 0.1);
    }
}
