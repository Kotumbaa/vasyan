use super::VasyanApp;
use gpui::{Context, Task, Timer};
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);

pub(super) struct SleepTimer {
    minutes: u8,
    deadline: Instant,
    // Dropping the timer cancels both GPUI tasks, including on logout.
    _expiry: Task<()>,
    label_refresh: Option<Task<()>>,
}

impl SleepTimer {
    fn minutes_left(&self, now: Instant) -> u64 {
        let left = self.deadline.saturating_duration_since(now);
        left.as_nanos().div_ceil(MINUTE.as_nanos()) as u64
    }

    // An idle player doesn't redraw. Wake only for visible minute changes.
    pub(super) fn refresh_label(&mut self, visible: bool, cx: &Context<VasyanApp>) {
        if !visible {
            self.label_refresh = None;
            return;
        }
        if self.label_refresh.is_some() {
            return;
        }
        let left = self.minutes_left(Instant::now());
        if left <= 1 {
            return;
        }
        let change = self.deadline - MINUTE * (left - 1) as u32;
        self.label_refresh = Some(cx.spawn(async move |this, cx| {
            Timer::at(change).await;
            let _ = this.update(cx, |app, cx| {
                if let Some(timer) = &mut app.sleep_timer {
                    timer.label_refresh = None;
                    cx.notify();
                }
            });
        }));
    }

    fn consume(timer: &mut Option<Self>, deadline: Instant) -> bool {
        timer
            .take_if(|active| active.deadline == deadline)
            .is_some()
    }
}

impl VasyanApp {
    pub(crate) fn sleep_timer_minutes(&self) -> Option<(u8, u64)> {
        self.sleep_timer
            .as_ref()
            .map(|timer| (timer.minutes, timer.minutes_left(Instant::now())))
    }

    pub(crate) fn set_sleep_timer(&mut self, minutes: u8, cx: &mut Context<Self>) {
        self.sleep_timer = (minutes > 0).then(|| {
            let deadline = Instant::now() + MINUTE * u32::from(minutes);
            let expiry = cx.spawn(async move |this, cx| {
                Timer::at(deadline).await;
                let _ = this.update(cx, |app, cx| {
                    if !SleepTimer::consume(&mut app.sleep_timer, deadline) {
                        return;
                    }
                    // Pending wave starts and exhausted queues can otherwise
                    // start playback after the player has already paused.
                    if app.wave_loading || (app.wave_refilling && app.wave_ended_at.is_some()) {
                        app.wave_generation = app.wave_generation.wrapping_add(1);
                        app.wave_loading = false;
                        app.wave_refilling = false;
                    }
                    if app.is_playing || app.is_buffering {
                        app.pause_at_current_position();
                        app.push_lan_state(true);
                    }
                    cx.notify();
                });
            });
            SleepTimer {
                minutes,
                deadline,
                _expiry: expiry,
                label_refresh: None,
            }
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timer(deadline: Instant) -> SleepTimer {
        SleepTimer {
            minutes: 15,
            deadline,
            _expiry: Task::ready(()),
            label_refresh: None,
        }
    }

    #[test]
    fn remaining_minutes_round_up_until_the_deadline() {
        let start = Instant::now();
        let timer = timer(start + MINUTE * 15);
        assert_eq!(timer.minutes_left(start), 15);
        assert_eq!(timer.minutes_left(start + MINUTE), 14);
        assert_eq!(
            timer.minutes_left(timer.deadline - Duration::from_millis(1)),
            1
        );
        assert_eq!(timer.minutes_left(timer.deadline), 0);
    }

    #[test]
    fn only_the_current_timer_can_fire_once() {
        let first = Instant::now() + MINUTE * 15;
        let second = first + MINUTE;
        let mut active = None;
        assert!(!SleepTimer::consume(&mut active, first));
        active = Some(timer(second));
        assert!(!SleepTimer::consume(&mut active, first));
        assert!(SleepTimer::consume(&mut active, second));
        assert!(!SleepTimer::consume(&mut active, second));
    }
}
