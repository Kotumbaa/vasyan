use gpui::{Point, ScrollDelta, ScrollHandle, ScrollWheelEvent, px};

pub struct SmoothScroll {
    pub handle: ScrollHandle,
    current_y: f32,
    target_y: f32,
    animating: bool,
}

impl SmoothScroll {
    pub fn new() -> Self {
        Self {
            handle: ScrollHandle::new(),
            current_y: 0.0,
            target_y: 0.0,
            animating: false,
        }
    }

    pub fn on_wheel(&mut self, event: &ScrollWheelEvent) {
        let delta_y = match event.delta {
            ScrollDelta::Pixels(p) => f32::from(p.y),
            ScrollDelta::Lines(l) => l.y * 54.0,
        };
        if delta_y.abs() < 0.01 {
            return;
        }

        let max_y = f32::from(self.handle.max_offset().height).max(0.0);
        if !self.animating {
            self.current_y = f32::from(self.handle.offset().y);
            self.target_y = self.current_y;
        }
        self.target_y = (self.target_y + delta_y).clamp(-max_y, 0.0);
        self.animating = true;
    }

    pub fn scroll_to_center_item(&mut self, ix: usize) {
        let viewport = self.handle.bounds();
        let viewport_h = f32::from(viewport.size.height);
        if viewport_h <= 1.0 {
            return;
        }
        let Some(item_bounds) = self.handle.bounds_for_item(ix) else {
            return;
        };

        let cur_offset_y = f32::from(self.handle.offset().y);
        let item_center_in_view = f32::from(item_bounds.center().y - viewport.top());
        let desired_center = viewport_h * 0.40;
        let shift = desired_center - item_center_in_view;

        let max_y = f32::from(self.handle.max_offset().height).max(0.0);
        if !self.animating {
            self.current_y = cur_offset_y;
        }
        self.target_y = (cur_offset_y + shift).clamp(-max_y, 0.0);
        self.animating = (self.target_y - self.current_y).abs() > 0.5;
    }

    pub fn reset(&mut self) {
        self.current_y = 0.0;
        self.target_y = 0.0;
        self.animating = false;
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
        if diff.abs() < 0.45 {
            self.current_y = self.target_y;
            self.animating = false;
        } else {
            let factor = 1.0 - (-dt_secs * 15.0).exp();
            self.current_y += diff * factor.clamp(0.05, 0.65);
        }

        let x = self.handle.offset().x;
        self.handle.set_offset(Point::new(x, px(self.current_y)));
        true
    }
}
