use gpui::{Point, ScrollDelta, ScrollHandle, ScrollWheelEvent, UniformListScrollHandle, px};
use std::time::{Duration, Instant};
use std::{cell::Cell, rc::Rc};

pub const TRACK_PITCH: f32 = 66.0;

#[derive(Clone)]
pub struct SmoothScroll {
    pub handle: ScrollHandle,
    pub uniform: UniformListScrollHandle,
    pub track_list_top: Rc<Cell<f32>>,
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
            track_list_top: Rc::new(Cell::new(0.0)),
            current_y: 0.0,
            target_y: 0.0,
            animating: false,
            last_user_scroll: None,
        }
    }

    pub fn on_wheel(&mut self, event: &ScrollWheelEvent, reduced_motion: bool) {
        if let ScrollDelta::Pixels(p) = event.delta {
            // Horizontal swipes must not interrupt lyric follow or move vertical lists.
            if f32::from(p.y).abs() < 0.01 || f32::from(p.x).abs() > f32::from(p.y).abs() {
                return;
            }
        }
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
                self.target_y = (self.target_y + dy).clamp(-max_y, 0.0);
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

        // Read a single laid-out frame before mutating the handle. GPUI stores
        // child bounds in unscrolled coordinates, even for wrapped text.
        let offset = self.handle.offset();
        let max_y = f32::from(self.handle.max_offset().height).max(0.0);
        let center = f32::from(item_bounds.center().y - viewport.top());
        self.center_item(viewport_h, center, max_y, offset, reduced_motion);
    }

    fn center_item(
        &mut self,
        viewport_h: f32,
        center: f32,
        max_y: f32,
        offset: Point<gpui::Pixels>,
        reduced_motion: bool,
    ) {
        let next_target = (viewport_h * 0.40 - center)
            .round()
            .clamp(-max_y, 0.0);

        if reduced_motion {
            self.current_y = next_target;
            self.target_y = next_target;
            self.animating = false;
            self.handle.set_offset(Point::new(offset.x, px(next_target)));
            return;
        }

        if !self.animating {
            self.current_y = f32::from(offset.y);
        }
        self.target_y = next_target;
        self.animating = (self.target_y - self.current_y).abs() > 0.5;
    }

    pub fn first_track_row(&self) -> usize {
        ((-f32::from(self.handle.offset().y) - self.track_list_top.get()) / TRACK_PITCH) as usize
    }

    pub fn reset(&mut self) {
        self.track_list_top.set(0.0);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_line_retargets_without_drift_or_restarting_motion() {
        let mut scroll = SmoothScroll::new();
        let offset = Point::new(px(0.0), px(-120.0));
        scroll.center_item(500.0, 620.0, 900.0, offset, false);
        assert_eq!((scroll.current_y, scroll.target_y), (-120.0, -420.0));
        scroll.current_y = -230.0;
        scroll.center_item(500.0, 660.0, 900.0, offset, false);
        assert_eq!((scroll.current_y, scroll.target_y), (-230.0, -460.0));
        assert!(scroll.is_animating());
        scroll.center_item(500.0, 660.0, 900.0, offset, true);
        assert_eq!(scroll.handle.offset().y, px(-460.0));
        assert!(!scroll.is_animating());
    }
}
