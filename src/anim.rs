//! Motion curve for panel, pane and popup transitions.

/// Length of every transition.
pub const MS: f32 = 300.0;

/// Ease-in-out (cubic): starts and stops gently, never overshoots.
/// Maps elapsed milliseconds to 0..=1, exactly 1 at `MS` and after.
pub fn ease(ms: f32) -> f32 {
    let t = (ms / MS).clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 }
}

/// `ease` from `a` to `b` as the two cubic pieces the Windows compositor plays:
/// (start in seconds, [c0, c1, c2, c3]) with v = c0 + c1·t + c2·t² + c3·t³, t counted from the piece's start.
pub fn pieces(a: f32, b: f32) -> [(f64, [f32; 4]); 2] {
    let (d, t) = (b - a, MS / 1000.0);
    let c3 = 4.0 * d / (t * t * t);
    [(0.0, [a, 0.0, 0.0, c3]), ((t / 2.0) as f64, [a + d / 2.0, 3.0 * d / t, -6.0 * d / (t * t), c3])]
}

pub fn lerp(a: i32, b: i32, e: f32) -> i32 {
    a + ((b - a) as f32 * e).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_runs_from_zero_to_one_without_overshoot() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(MS), 1.0);
        assert_eq!(ease(MS * 3.0), 1.0);
        let mut last = 0.0;
        for k in 1..=30 {
            let v = ease(MS * k as f32 / 30.0);
            assert!(v > last && v <= 1.0);
            last = v;
        }
        // symmetric: halfway in time is halfway in distance, and the ends are gentle
        assert!((ease(MS / 2.0) - 0.5).abs() < 1e-6);
        assert!(ease(MS / 10.0) < 0.01);
        assert_eq!(lerp(10, 20, 0.5), 15);
        assert_eq!(lerp(20, 10, 1.0), 10);
    }

    #[test]
    fn compositor_pieces_follow_ease() {
        let (a, b) = (-40.0f32, 260.0f32);
        let p = pieces(a, b);
        for k in 0..=60 {
            let ms = MS * k as f32 / 60.0;
            let sec = ms as f64 / 1000.0;
            let (at, c) = if sec < p[1].0 { p[0] } else { p[1] };
            let t = (sec - at) as f32;
            let v = c[0] + c[1] * t + c[2] * t * t + c[3] * t * t * t;
            assert!((v - (a + (b - a) * ease(ms))).abs() < 0.01, "{ms} ms: {v}");
        }
    }
}
