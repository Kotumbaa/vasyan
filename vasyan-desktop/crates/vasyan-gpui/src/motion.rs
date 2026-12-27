use std::collections::HashMap;
use std::f32::consts::PI;
use std::time::Duration;

// Unified motion durations aligned with docs/DESIGN_SYSTEM.md (VasyanMotion)
#[allow(dead_code)]
pub const DURATION_PRESS: Duration = Duration::from_millis(110);
#[allow(dead_code)]
pub const DURATION_TAB: Duration = Duration::from_millis(120);
pub const DURATION_FAST: Duration = Duration::from_millis(140);
pub const DURATION_COVER: Duration = Duration::from_millis(180);
pub const DURATION_LYRICS: Duration = Duration::from_millis(200);
pub const DURATION_NORMAL: Duration = Duration::from_millis(220);
#[allow(dead_code)]
pub const DURATION_SHEET: Duration = Duration::from_millis(300);
pub const DURATION_BUFFERING: Duration = Duration::from_millis(900);

/// Strong UI ease-out curve: `cubic-bezier(0.23, 1.0, 0.32, 1.0)`.
pub fn ease_out_strong(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 || x >= 1.0 {
        return x;
    }
    const X1: f32 = 0.23;
    const Y1: f32 = 1.0;
    const X2: f32 = 0.32;
    const Y2: f32 = 1.0;

    // Solve Bx(u) = x via Newton-Raphson (5 iterations is exact to < 1e-6 for monotonic bezier)
    let mut u = x;
    for _ in 0..6 {
        let inv = 1.0 - u;
        let bx = 3.0 * inv * inv * u * X1 + 3.0 * inv * u * u * X2 + u * u * u;
        let dbx = 3.0 * inv * inv * X1
            + 6.0 * inv * u * (X2 - X1)
            + 3.0 * u * u * (1.0 - X2);
        let err = bx - x;
        if err.abs() < 1e-5 || dbx.abs() < 1e-6 {
            break;
        }
        u = (u - err / dbx).clamp(0.0, 1.0);
    }
    let inv = 1.0 - u;
    (3.0 * inv * inv * u * Y1 + 3.0 * inv * u * u * Y2 + u * u * u).clamp(0.0, 1.0)
}

/// Critically damped (or configurable) 1D physical spring.
/// Always animates from current `value` and preserves `velocity` on re-target (fully interruptible).
#[derive(Clone, Debug)]
pub struct Spring1D {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    damping_ratio: f32,
    response: f32,
}

impl Spring1D {
    pub fn critically_damped(initial: f32, response: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            damping_ratio: 1.0,
            response: response.max(0.08),
        }
    }

    pub fn set_target(&mut self, target: f32, reduced_motion: bool) {
        self.target = target;
        if reduced_motion {
            // Keep fast gentle opacity settle without spatial overshoot
            self.velocity = 0.0;
        }
    }

    #[allow(dead_code)]
    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn is_active(&self) -> bool {
        (self.target - self.value).abs() > 0.001 || self.velocity.abs() > 0.005
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        if !self.is_active() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }

        if reduced_motion {
            // Fast, calm linear-exponential crossfade (~140ms) with zero bounce
            let factor = (1.0 - (-dt * 24.0).exp()).clamp(0.12, 0.75);
            self.value += (self.target - self.value) * factor;
            self.velocity = 0.0;
            if (self.target - self.value).abs() <= 0.003 {
                self.value = self.target;
                return false;
            }
            return true;
        }

        // Sub-step if dt is large to keep semi-implicit Euler unconditionally stable
        let steps = if dt > 0.025 { 2 } else { 1 };
        let sub_dt = dt / (steps as f32);
        let omega = (2.0 * PI) / self.response;
        let stiffness = omega * omega;
        let damping = 2.0 * self.damping_ratio * omega;

        for _ in 0..steps {
            let displacement = self.value - self.target;
            let accel = -stiffness * displacement - damping * self.velocity;
            self.velocity += accel * sub_dt;
            self.value += self.velocity * sub_dt;
        }

        if (self.target - self.value).abs() < 0.001 && self.velocity.abs() < 0.005 {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }
}

/// Fast deterministic FNV-1a hash for hover keys without heap allocations.
pub fn hover_key(tag: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in tag.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn hover_key_indexed(prefix: &str, idx: usize) -> u64 {
    let mut h = hover_key(prefix);
    for b in idx.to_le_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[derive(Clone, Copy, Debug)]
struct HoverEntry {
    value: f32,
    target: f32,
}

/// Smooth VSync-driven hover transition map (auto-prunes settled entries at 0.0).
#[derive(Default)]
pub struct HoverMap {
    entries: HashMap<u64, HoverEntry>,
}

impl HoverMap {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    pub fn set(&mut self, key: u64, hovered: bool, reduced_motion: bool) -> bool {
        let target = if hovered { 1.0 } else { 0.0 };
        if reduced_motion {
            if hovered {
                self.entries.insert(key, HoverEntry { value: 1.0, target: 1.0 });
            } else {
                self.entries.remove(&key);
            }
            return true;
        }
        let entry = self.entries.entry(key).or_insert(HoverEntry {
            value: 0.0,
            target: 0.0,
        });
        if (entry.target - target).abs() > 0.001 {
            entry.target = target;
            return true;
        }
        false
    }

    pub fn get(&self, key: u64) -> f32 {
        self.entries.get(&key).map(|e| e.value).unwrap_or(0.0)
    }

    pub fn is_active(&self) -> bool {
        self.entries
            .values()
            .any(|e| (e.target - e.value).abs() > 0.002)
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        let mut changed = false;
        self.entries.retain(|_, e| {
            let diff = e.target - e.value;
            if diff.abs() > 0.002 {
                if reduced_motion {
                    e.value = e.target;
                } else {
                    // Snappy ease-out on hover-in (~110ms), slightly softer settle on hover-out (~150ms)
                    let speed = if e.target > e.value { 20.0 } else { 15.0 };
                    let factor = (1.0 - (-dt * speed).exp()).clamp(0.01, 0.65);
                    e.value += diff * factor;
                    if (e.target - e.value).abs() <= 0.002 {
                        e.value = e.target;
                    }
                }
                changed = true;
            }
            !(e.target == 0.0 && e.value <= 0.002)
        });
        changed
    }
}

/// Detects OS-level reduced motion preference.
#[cfg(target_os = "windows")]
pub fn system_reduced_motion() -> bool {
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut i32,
            f_win_ini: u32,
        ) -> i32;
    }
    let mut animations_enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut animations_enabled as *mut i32,
            0,
        )
    };
    ok != 0 && animations_enabled == 0
}

#[cfg(not(target_os = "windows"))]
pub fn system_reduced_motion() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ease_out_strong_monotonic_and_fast_start() {
        assert_eq!(ease_out_strong(0.0), 0.0);
        assert_eq!(ease_out_strong(1.0), 1.0);
        let q = ease_out_strong(0.25);
        let h = ease_out_strong(0.5);
        let tq = ease_out_strong(0.75);
        assert!(q > 0.5, "strong ease-out should pass 0.5 quickly, got {q}");
        assert!(q < h && h < tq && tq < 1.0);
    }

    #[test]
    fn test_spring_critically_damped_converges_and_interrupts() {
        let mut s = Spring1D::critically_damped(0.0, 0.28);
        s.set_target(1.0, false);
        let mut max_val = 0.0_f32;
        for _ in 0..80 {
            s.step(0.016, false);
            max_val = max_val.max(s.value);
        }
        assert!((s.value - 1.0).abs() < 0.01, "value={}", s.value);
        assert!(max_val <= 1.01, "critically damped should not overshoot, max={max_val}");

        // Interrupt mid-flight back to 0.0
        s.set_target(0.0, false);
        for _ in 0..10 {
            s.step(0.016, false);
        }
        let mid = s.value;
        assert!(mid > 0.0 && mid < 1.0, "expected mid-flight value, got {mid}");
        s.set_target(1.0, false);
        assert_eq!(s.value, mid, "re-targeting must preserve live presentation value");
    }
}
