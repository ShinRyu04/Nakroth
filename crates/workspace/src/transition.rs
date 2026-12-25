// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/workbench/transition.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(super) struct Transition<const N: usize> {
    from: [f32; N],
    to: [f32; N],
    at: Instant,
    duration: Duration,
    curve: fn(f32) -> f32,
}

impl<const N: usize> Transition<N> {
    pub fn new(value: [f32; N], duration: Duration, curve: fn(f32) -> f32, now: Instant) -> Self {
        Self {
            from: value,
            to: value,
            at: now,
            duration,
            curve,
        }
    }

    /// Moves to `target` from the value at `now`, or jumps there without `animate` (reduced motion, also when it
    /// turns on mid-move).
    pub fn set(&mut self, target: [f32; N], now: Instant, animate: bool) {
        if !animate {
            (self.from, self.to) = (target, target);
            return;
        }
        if target == self.to {
            return;
        }
        self.from = self.value(now);
        self.to = target;
        self.at = now;
    }

    pub fn value(&self, now: Instant) -> [f32; N] {
        let progress = (now.saturating_duration_since(self.at).as_secs_f32()
            / self.duration.as_secs_f32())
        .min(1.);
        let eased = (self.curve)(progress);
        std::array::from_fn(|index| self.from[index] + (self.to[index] - self.from[index]) * eased)
    }

    pub fn moving(&self, now: Instant) -> bool {
        self.from != self.to && now < self.at + self.duration
    }
}

/// A CSS `cubic-bezier(x1, y1, x2, y2)` at `x`: the curve's parameter for `x` found by bisection, then its y.
pub(super) fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    if x <= 0. || x >= 1. {
        return x.clamp(0., 1.);
    }
    let bezier = |p1: f32, p2: f32, t: f32| {
        3. * p1 * t * (1. - t).powi(2) + 3. * p2 * t * t * (1. - t) + t.powi(3)
    };
    let (mut low, mut high) = (0., 1.);
    for _ in 0..24 {
        let mid = (low + high) / 2.;
        if bezier(x1, x2, mid) < x {
            low = mid
        } else {
            high = mid
        }
    }
    bezier(y1, y2, (low + high) / 2.)
}

pub(super) fn ease_out(x: f32) -> f32 {
    cubic_bezier(0., 0., 0.58, 1., x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_target_moves_from_the_value_shown_then() {
        let start = Instant::now();
        let ms = |millis| start + Duration::from_millis(millis);
        let mut transition =
            Transition::new([0.], Duration::from_millis(100), |progress| progress, start);
        transition.set([1.], start, true);
        assert!((transition.value(ms(40))[0] - 0.4).abs() < 1e-5);
        transition.set([0.], ms(40), true);
        assert!(
            (transition.value(ms(90))[0] - 0.2).abs() < 1e-5,
            "back from 0.4, half way"
        );
        assert_eq!(transition.value(ms(140)), [0.]);
        assert!(!transition.moving(ms(140)));
        transition.set([1.], ms(150), false);
        assert_eq!(transition.value(ms(150)), [1.]);
        assert!(!transition.moving(ms(150)));
    }
}
