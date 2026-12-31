//! Telling a shaken pointer from one that is merely moving.

use crate::settings::Shake;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Slow,
    Fast,
}

/// `samples` are `(time, x, y)` within the shake window.
pub(crate) fn detect(samples: &[(f32, f32, f32)], settings: &Shake) -> Option<Kind> {
    let mut reversals = 0;
    let mut previous: Option<f32> = None;
    // Distance along the path, and `(time, distance)` at the first and latest reversal.
    let mut path = 0.0;
    let mut first = None;
    let mut last = (0.0, 0.0);
    for pair in samples.windows(2) {
        let dx = pair[1].1 - pair[0].1;
        let dy = pair[1].2 - pair[0].2;
        let distance = dx.hypot(dy);
        path += distance;
        if distance < settings.min_step {
            continue;
        }
        // Option, because 0.0 is a real direction (straight down).
        let direction = dx.atan2(dy);
        if let Some(previous) = previous {
            let turn = (direction - previous + PI).rem_euclid(TAU) - PI;
            if turn.abs() > 2.2 {
                reversals += 1;
                last = (pair[1].0, path);
                first.get_or_insert(last);
            }
        }
        previous = Some(direction);
    }
    if reversals < settings.reversals {
        return None;
    }
    let first = first?;
    let speed = (last.1 - first.1) / (last.0 - first.0).max(0.001);
    Some(if speed >= settings.fast_speed {
        Kind::Fast
    } else {
        Kind::Slow
    })
}
