use crate::services::timer::FocusPhase;

pub const HOVER_DWELL_MS: u64 = 140;
pub const VOLUME_HUD_MS: u64 = 2_200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandTab {
    NowPlaying,
    Devices,
    Focus,
    Shelf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandVisualState {
    Hidden,
    Idle,
    Compact,
    Split,
    VolumeHud,
    Expanded,
}

#[derive(Debug, Clone, Copy)]
pub struct SpringScalar {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl SpringScalar {
    pub fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn is_animating(&self) -> bool {
        (self.target - self.value).abs() > 0.002 || self.velocity.abs() > 0.01
    }

    /// Advances spring physics with clamped timestep so wakeups never overshoot wildly.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if !self.is_animating() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt_total = dt_secs.clamp(0.0, 0.05);
        let omega = 18.5_f32;
        let damping = 0.78_f32 * 2.0 * omega;
        let stiffness = omega * omega;
        let substeps = ((dt_total / 0.008).ceil() as usize).clamp(1, 8);
        let h = dt_total / (substeps as f32);

        for _ in 0..substeps {
            let accel = stiffness * (self.target - self.value) - damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }

        if !self.is_animating() {
            self.value = self.target;
            self.velocity = 0.0;
        }
        true
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ActivitySnapshot {
    pub media_active: bool,
    pub media_playing: bool,
    pub focus_phase: Option<FocusPhase>,
    pub shelf_count: usize,
}

#[derive(Debug, Clone)]
pub struct Arbiter {
    pub user_hidden: bool,
    pub game_hidden: bool,
    pub expanded: bool,
    pub active_tab: IslandTab,
    pub hover_since_ms: Option<u64>,
    pub volume_hud_until_ms: Option<u64>,
    pub expand_spring: SpringScalar,
    pub split_spring: SpringScalar,
}

impl Arbiter {
    pub fn new(user_hidden: bool) -> Self {
        Self {
            user_hidden,
            game_hidden: false,
            expanded: false,
            active_tab: IslandTab::NowPlaying,
            hover_since_ms: None,
            volume_hud_until_ms: None,
            expand_spring: SpringScalar::new(0.0),
            split_spring: SpringScalar::new(0.0),
        }
    }

    pub fn effective_state(&self, now_ms: u64, snap: ActivitySnapshot) -> IslandVisualState {
        if self.user_hidden || self.game_hidden {
            return IslandVisualState::Hidden;
        }
        if self.expanded {
            return IslandVisualState::Expanded;
        }
        if let Some(until) = self.volume_hud_until_ms
            && now_ms < until
        {
            return IslandVisualState::VolumeHud;
        }
        let focus_live = matches!(
            snap.focus_phase,
            Some(FocusPhase::Running | FocusPhase::Paused | FocusPhase::Completed)
        );
        if snap.media_active && focus_live {
            IslandVisualState::Split
        } else if snap.media_active || focus_live || snap.shelf_count > 0 {
            IslandVisualState::Compact
        } else {
            IslandVisualState::Idle
        }
    }

    pub fn on_pointer_enter(&mut self, now_ms: u64) {
        if !self.expanded && !self.user_hidden && !self.game_hidden {
            self.hover_since_ms.get_or_insert(now_ms);
        }
    }

    pub fn on_pointer_leave(&mut self) {
        self.hover_since_ms = None;
    }

    pub fn on_volume_event(&mut self, now_ms: u64) {
        self.volume_hud_until_ms = Some(now_ms.saturating_add(VOLUME_HUD_MS));
    }

    pub fn toggle_expanded(&mut self) {
        self.expanded = !self.expanded;
        self.hover_since_ms = None;
        self.volume_hud_until_ms = None;
        self.expand_spring.set_target(if self.expanded { 1.0 } else { 0.0 });
    }

    pub fn collapse(&mut self) {
        self.expanded = false;
        self.hover_since_ms = None;
        self.expand_spring.set_target(0.0);
    }

    /// Advances hover dwell, volume HUD expiry, and spring physics. Returns `true` if redraw is needed.
    pub fn tick(&mut self, now_ms: u64, dt_secs: f32, snap: ActivitySnapshot) -> bool {
        let mut changed = false;

        if !self.expanded
            && let Some(enter_ms) = self.hover_since_ms
            && now_ms.saturating_sub(enter_ms) >= HOVER_DWELL_MS
        {
            self.expanded = true;
            self.hover_since_ms = None;
            self.volume_hud_until_ms = None;
            changed = true;
        }

        if let Some(until) = self.volume_hud_until_ms
            && now_ms >= until
        {
            self.volume_hud_until_ms = None;
            changed = true;
        }

        let state = self.effective_state(now_ms, snap);
        self.expand_spring
            .set_target(if state == IslandVisualState::Expanded { 1.0 } else { 0.0 });
        self.split_spring
            .set_target(if state == IslandVisualState::Split { 1.0 } else { 0.0 });

        let anim_e = self.expand_spring.step(dt_secs);
        let anim_s = self.split_spring.step(dt_secs);
        changed || anim_e || anim_s
    }

    pub fn is_animating(&self) -> bool {
        self.expand_spring.is_animating() || self.split_spring.is_animating()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_hidden_and_game_hidden_stay_orthogonal() {
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot {
            media_active: true,
            media_playing: true,
            focus_phase: Some(FocusPhase::Running),
            shelf_count: 0,
        };
        assert_eq!(arb.effective_state(100, snap), IslandVisualState::Split);

        arb.game_hidden = true;
        assert_eq!(arb.effective_state(100, snap), IslandVisualState::Hidden);

        arb.user_hidden = true;
        arb.game_hidden = false;
        assert_eq!(arb.effective_state(100, snap), IslandVisualState::Hidden);

        arb.user_hidden = false;
        assert_eq!(arb.effective_state(100, snap), IslandVisualState::Split);
    }

    #[test]
    fn hover_dwell_expands_after_140ms_and_click_outside_collapses() {
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot::default();
        assert_eq!(arb.effective_state(1_000, snap), IslandVisualState::Idle);

        arb.on_pointer_enter(1_000);
        arb.tick(1_100, 0.016, snap);
        assert!(!arb.expanded, "should not expand before 140ms dwell");

        arb.tick(1_145, 0.016, snap);
        assert!(arb.expanded, "should expand once dwell exceeds 140ms");
        assert_eq!(arb.effective_state(1_145, snap), IslandVisualState::Expanded);

        // Moving pointer off pill while expanded does NOT auto-yank collapse; collapse() does.
        arb.on_pointer_leave();
        assert!(arb.expanded);
        arb.collapse();
        assert!(!arb.expanded);
    }

    #[test]
    fn volume_hud_expires_and_spring_settles_cleanly() {
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot::default();
        arb.on_volume_event(10_000);
        assert_eq!(arb.effective_state(10_500, snap), IslandVisualState::VolumeHud);
        assert_eq!(
            arb.effective_state(10_000 + VOLUME_HUD_MS + 10, snap),
            IslandVisualState::Idle
        );

        arb.toggle_expanded();
        for i in 0..120 {
            arb.tick(20_000 + i * 16, 0.016, snap);
        }
        assert!(
            !arb.is_animating(),
            "spring should settle completely within 2s: val={}, vel={}",
            arb.expand_spring.value,
            arb.expand_spring.velocity
        );
        assert!((arb.expand_spring.value - 1.0).abs() < 1e-4);
    }
}
