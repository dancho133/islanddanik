/// Formats seconds cleanly as `M:SS` or `H:MM:SS`.
pub fn format_duration(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{}:{:02}", m, s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimerMode {
    #[default]
    Countdown,
    Stopwatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPhase {
    Idle,
    Running,
    Paused,
    Completed,
}

#[derive(Debug, Clone)]
pub struct FocusTimer {
    pub mode: TimerMode,
    pub duration_secs: u32,
    pub remaining_ms: u64,
    pub elapsed_ms: u64,
    pub phase: FocusPhase,
    pub last_tick_ms: Option<u64>,
}

impl FocusTimer {
    pub fn new(minutes: u32) -> Self {
        let duration_secs = minutes.clamp(1, 180) * 60;
        Self {
            mode: TimerMode::Countdown,
            duration_secs,
            remaining_ms: (duration_secs as u64) * 1000,
            elapsed_ms: 0,
            phase: FocusPhase::Idle,
            last_tick_ms: None,
        }
    }

    pub fn set_mode(&mut self, mode: TimerMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.phase = FocusPhase::Idle;
        self.last_tick_ms = None;
        self.elapsed_ms = 0;
        self.remaining_ms = (self.duration_secs as u64) * 1000;
    }

    pub fn adjust_minutes(&mut self, delta: i32) {
        let cur = (self.duration_secs as i32) / 60;
        let next = (cur + delta).clamp(1, 180) as u32;
        self.set_minutes(next);
    }

    pub fn set_minutes(&mut self, minutes: u32) {
        let prev_total_ms = (self.duration_secs as u64) * 1000;
        self.duration_secs = minutes.clamp(1, 180) * 60;
        let new_total_ms = (self.duration_secs as u64) * 1000;
        match self.phase {
            FocusPhase::Idle | FocusPhase::Completed => {
                self.remaining_ms = new_total_ms;
                self.phase = FocusPhase::Idle;
                self.last_tick_ms = None;
            }
            FocusPhase::Running | FocusPhase::Paused => {
                let elapsed_ms = prev_total_ms.saturating_sub(self.remaining_ms);
                self.remaining_ms = new_total_ms.saturating_sub(elapsed_ms).min(new_total_ms);
                if self.remaining_ms == 0 {
                    self.phase = FocusPhase::Completed;
                    self.last_tick_ms = None;
                }
            }
        }
    }

    pub fn toggle(&mut self, now_ms: u64) {
        match self.phase {
            FocusPhase::Idle => {
                self.remaining_ms = (self.duration_secs as u64) * 1000;
                self.elapsed_ms = 0;
                self.phase = FocusPhase::Running;
                self.last_tick_ms = Some(now_ms);
            }
            FocusPhase::Running => {
                let _ = self.tick(now_ms);
                if self.phase == FocusPhase::Running {
                    self.phase = FocusPhase::Paused;
                    self.last_tick_ms = None;
                }
            }
            FocusPhase::Paused => {
                self.phase = FocusPhase::Running;
                self.last_tick_ms = Some(now_ms);
            }
            FocusPhase::Completed => {
                self.remaining_ms = (self.duration_secs as u64) * 1000;
                self.elapsed_ms = 0;
                self.phase = FocusPhase::Running;
                self.last_tick_ms = Some(now_ms);
            }
        }
    }

    pub fn reset(&mut self) {
        self.remaining_ms = (self.duration_secs as u64) * 1000;
        self.elapsed_ms = 0;
        self.phase = FocusPhase::Idle;
        self.last_tick_ms = None;
    }

    /// Advances elapsed time; returns `true` if display text or phase changed.
    pub fn tick(&mut self, now_ms: u64) -> bool {
        if self.phase != FocusPhase::Running {
            return false;
        }
        let prev = self.last_tick_ms.replace(now_ms).unwrap_or(now_ms);
        let elapsed = now_ms.saturating_sub(prev);
        match self.mode {
            TimerMode::Countdown => {
                let prev_secs = self.remaining_ms.div_ceil(1000);
                self.remaining_ms = self.remaining_ms.saturating_sub(elapsed);
                if self.remaining_ms == 0 {
                    self.phase = FocusPhase::Completed;
                    self.last_tick_ms = None;
                    return true;
                }
                self.remaining_ms.div_ceil(1000) != prev_secs
            }
            TimerMode::Stopwatch => {
                let prev_secs = self.elapsed_ms / 1000;
                self.elapsed_ms = self.elapsed_ms.saturating_add(elapsed);
                (self.elapsed_ms / 1000) != prev_secs
            }
        }
    }

    pub fn progress(&self) -> f32 {
        match self.mode {
            TimerMode::Countdown => {
                let total = (self.duration_secs as f64) * 1000.0;
                if total <= 0.0 {
                    return 1.0;
                }
                (1.0 - (self.remaining_ms as f64) / total).clamp(0.0, 1.0) as f32
            }
            TimerMode::Stopwatch => {
                ((self.elapsed_ms % 60_000) as f32) / 60_000.0
            }
        }
    }

    pub fn formatted_remaining(&self) -> String {
        let secs = match self.mode {
            TimerMode::Countdown => self.remaining_ms.div_ceil(1000),
            TimerMode::Stopwatch => self.elapsed_ms / 1000,
        };
        if secs >= 3600 {
            format_duration(secs)
        } else {
            format!("{:02}:{:02}", secs / 60, secs % 60)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_duration_handles_minutes_and_hours() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(3661), "1:01:01");
    }

    #[test]
    fn focus_timer_counts_down_pauses_and_completes() {
        let mut t = FocusTimer::new(1);
        assert_eq!(t.phase, FocusPhase::Idle);
        assert_eq!(t.formatted_remaining(), "01:00");

        t.toggle(1_000);
        assert_eq!(t.phase, FocusPhase::Running);
        assert!(t.tick(11_000));
        assert_eq!(t.formatted_remaining(), "00:50");

        // Pause freezes remaining time across ticks
        t.toggle(11_000);
        assert_eq!(t.phase, FocusPhase::Paused);
        assert!(!t.tick(50_000));
        assert_eq!(t.formatted_remaining(), "00:50");

        // Resume and run past end -> Completed cleanly clamped at 00:00
        t.toggle(50_000);
        assert!(t.tick(120_000));
        assert_eq!(t.phase, FocusPhase::Completed);
        assert_eq!(t.formatted_remaining(), "00:00");
        assert!((t.progress() - 1.0).abs() < 1e-4);

        t.reset();
        assert_eq!(t.phase, FocusPhase::Idle);
        assert_eq!(t.formatted_remaining(), "01:00");
    }

    #[test]
    fn stopwatch_and_minute_adjustments_work() {
        let mut t = FocusTimer::new(25);
        t.adjust_minutes(1);
        assert_eq!(t.duration_secs, 26 * 60);
        t.adjust_minutes(-5);
        assert_eq!(t.duration_secs, 21 * 60);

        t.set_mode(TimerMode::Stopwatch);
        assert_eq!(t.mode, TimerMode::Stopwatch);
        assert_eq!(t.formatted_remaining(), "00:00");
        t.toggle(1_000);
        assert!(t.tick(6_500));
        assert_eq!(t.formatted_remaining(), "00:05");
        t.reset();
        assert_eq!(t.formatted_remaining(), "00:00");
    }

    #[test]
    fn focus_timer_toggle_after_expiration_stays_completed_and_set_minutes_preserves_progress() {
        let mut t = FocusTimer::new(1);
        t.toggle(1_000);
        // Simulate wake from sleep 90s later; toggling must complete rather than overwrite Completed -> Paused.
        t.toggle(91_000);
        assert_eq!(t.phase, FocusPhase::Completed);
        assert_eq!(t.formatted_remaining(), "00:00");

        let mut p = FocusTimer::new(25);
        p.toggle(1_000);
        p.tick(1_000 + 10 * 60_000);
        p.set_minutes(15);
        assert_eq!(p.phase, FocusPhase::Running);
        assert_eq!(p.remaining_ms, 5 * 60_000);
        assert!((p.progress() - (10.0 / 15.0)).abs() < 1e-3);

        p.set_minutes(5);
        assert_eq!(p.phase, FocusPhase::Completed);
        assert_eq!(p.remaining_ms, 0);
    }
}
