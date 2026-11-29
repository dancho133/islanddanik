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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPhase {
    Idle,
    Running,
    Paused,
    Completed,
}

#[derive(Debug, Clone)]
pub struct FocusTimer {
    pub duration_secs: u32,
    pub remaining_ms: u64,
    pub phase: FocusPhase,
    pub last_tick_ms: Option<u64>,
}

impl FocusTimer {
    pub fn new(minutes: u32) -> Self {
        let duration_secs = minutes.clamp(1, 180) * 60;
        Self {
            duration_secs,
            remaining_ms: (duration_secs as u64) * 1000,
            phase: FocusPhase::Idle,
            last_tick_ms: None,
        }
    }

    pub fn set_minutes(&mut self, minutes: u32) {
        self.duration_secs = minutes.clamp(1, 180) * 60;
        if self.phase == FocusPhase::Idle || self.phase == FocusPhase::Completed {
            self.remaining_ms = (self.duration_secs as u64) * 1000;
            self.phase = FocusPhase::Idle;
            self.last_tick_ms = None;
        }
    }

    pub fn toggle(&mut self, now_ms: u64) {
        match self.phase {
            FocusPhase::Idle => {
                self.remaining_ms = (self.duration_secs as u64) * 1000;
                self.phase = FocusPhase::Running;
                self.last_tick_ms = Some(now_ms);
            }
            FocusPhase::Running => {
                let _ = self.tick(now_ms);
                self.phase = FocusPhase::Paused;
                self.last_tick_ms = None;
            }
            FocusPhase::Paused => {
                self.phase = FocusPhase::Running;
                self.last_tick_ms = Some(now_ms);
            }
            FocusPhase::Completed => {
                self.remaining_ms = (self.duration_secs as u64) * 1000;
                self.phase = FocusPhase::Running;
                self.last_tick_ms = Some(now_ms);
            }
        }
    }

    pub fn reset(&mut self) {
        self.remaining_ms = (self.duration_secs as u64) * 1000;
        self.phase = FocusPhase::Idle;
        self.last_tick_ms = None;
    }

    /// Advances elapsed time; returns `true` if display text or phase changed.
    pub fn tick(&mut self, now_ms: u64) -> bool {
        if self.phase != FocusPhase::Running {
            return false;
        }
        let prev_secs = self.remaining_ms.div_ceil(1000);
        let prev = self.last_tick_ms.replace(now_ms).unwrap_or(now_ms);
        let elapsed = now_ms.saturating_sub(prev);
        self.remaining_ms = self.remaining_ms.saturating_sub(elapsed);
        if self.remaining_ms == 0 {
            self.phase = FocusPhase::Completed;
            self.last_tick_ms = None;
            return true;
        }
        self.remaining_ms.div_ceil(1000) != prev_secs
    }

    pub fn progress(&self) -> f32 {
        let total = (self.duration_secs as f64) * 1000.0;
        if total <= 0.0 {
            return 1.0;
        }
        (1.0 - (self.remaining_ms as f64) / total).clamp(0.0, 1.0) as f32
    }

    pub fn formatted_remaining(&self) -> String {
        let secs = self.remaining_ms.div_ceil(1000);
        format!("{:02}:{:02}", secs / 60, secs % 60)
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
}
