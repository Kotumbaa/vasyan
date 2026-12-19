use gpui::{Point, ScrollDelta, ScrollHandle, ScrollWheelEvent, UniformListScrollHandle, px};
use std::time::{Duration, Instant};

pub struct SmoothScroll {
    pub handle: ScrollHandle,
    pub uniform: UniformListScrollHandle,
    current_y: f32,
    target_y: f32,
    animating: bool,
    last_user_scroll: Option<Instant>,
}

impl SmoothScroll {
    pub fn new() -> Self {
        let uniform = UniformListScrollHandle::new();
        let handle = uniform.0.borrow().base_handle.clone();
        Self {
            handle,
            uniform,
            current_y: 0.0,
            target_y: 0.0,
            animating: false,
            last_user_scroll: None,
        }
    }

    pub fn on_wheel(&mut self, event: &ScrollWheelEvent, reduced_motion: bool) {
        self.last_user_scroll = Some(Instant::now());
        let max_y = f32::from(self.handle.max_offset().height).max(0.0);

        match event.delta {
            // Precision touchpad / trackpad already provides native 1:1 OS momentum — apply immediately.
            ScrollDelta::Pixels(p) => {
                let dy = f32::from(p.y);
                if dy.abs() < 0.01 {
                    return;
                }
                let base = if self.animating {
                    self.current_y
                } else {
                    f32::from(self.handle.offset().y)
                };
                let next = (base + dy).clamp(-max_y, 0.0);
                self.current_y = next;
                self.target_y = next;
                self.animating = false;
                let x = self.handle.offset().x;
                self.handle.set_offset(Point::new(x, px(next)));
            }
            // Discrete mouse wheel notches — smoothly damp unless reduced_motion is enabled.
            ScrollDelta::Lines(l) => {
                let dy = l.y * 54.0;
                if dy.abs() < 0.01 {
                    return;
                }
                if reduced_motion {
                    let next = (f32::from(self.handle.offset().y) + dy).clamp(-max_y, 0.0);
                    self.current_y = next;
                    self.target_y = next;
                    self.animating = false;
                    let x = self.handle.offset().x;
                    self.handle.set_offset(Point::new(x, px(next)));
                    return;
                }
                if !self.animating {
                    self.current_y = f32::from(self.handle.offset().y);
                    self.target_y = self.current_y;
                }
                self.target_y = (self.target_y + dy).round().clamp(-max_y, 0.0);
                self.animating = (self.target_y - self.current_y).abs() > 0.08;
            }
        }
    }

    pub fn user_scrolled_recently(&self, cooldown: Duration) -> bool {
        self.last_user_scroll
            .map(|t| t.elapsed() < cooldown)
            .unwrap_or(false)
    }

    pub fn resume_following(&mut self) {
        self.last_user_scroll = None;
    }

    pub fn scroll_to_center_item(&mut self, ix: usize, reduced_motion: bool) {
        let viewport = self.handle.bounds();
        let viewport_h = f32::from(viewport.size.height);
        if viewport_h <= 1.0 {
            return;
        }
        let Some(item_bounds) = self.handle.bounds_for_item(ix) else {
            return;
        };

        let cur_offset_y = f32::from(self.handle.offset().y);
        // GPUI stores unscrolled child bounds. Applying offset again causes drift.
        let item_center_in_content = f32::from(item_bounds.center().y - viewport.top());
        let desired_center = viewport_h * 0.40;

        let max_y = f32::from(self.handle.max_offset().height).max(0.0);
        let next_target = (desired_center - item_center_in_content)
            .round()
            .clamp(-max_y, 0.0);

        if reduced_motion {
            self.current_y = next_target;
            self.target_y = next_target;
            self.animating = false;
            let x = self.handle.offset().x;
            self.handle.set_offset(Point::new(x, px(next_target)));
            return;
        }

        if !self.animating {
            self.current_y = cur_offset_y;
        }
        self.target_y = next_target;
        self.animating = (self.target_y - self.current_y).abs() > 0.5;
    }

    pub fn reset(&mut self) {
        self.current_y = 0.0;
        self.target_y = 0.0;
        self.animating = false;
        self.last_user_scroll = None;
        self.handle.set_offset(Point::new(px(0.0), px(0.0)));
    }

    pub fn is_animating(&self) -> bool {
        self.animating
    }

    pub fn tick(&mut self, dt_secs: f32) -> bool {
        if !self.animating {
            return false;
        }
        let max_y = f32::from(self.handle.max_offset().height).max(0.0);
        self.target_y = self.target_y.clamp(-max_y, 0.0);

        let diff = self.target_y - self.current_y;
        if diff.abs() < 0.08 {
            self.current_y = self.target_y;
            self.animating = false;
        } else {
            let factor = 1.0 - (-dt_secs * 14.0).exp();
            self.current_y += diff * factor.clamp(0.01, 0.65);
        }

        let x = self.handle.offset().x;
        self.handle.set_offset(Point::new(x, px(self.current_y)));
        true
    }
}
