use crate::services::timer::FocusPhase;

pub const HOVER_DWELL_MS: u64 = 140;
pub const VOLUME_HUD_MS: u64 = 2_200;
pub const NOTIFICATION_HUD_MS: u64 = 4_800;
pub const PAUSE_AUTO_RETURN_MS: u64 = 8_000;
pub const MEDIA_CLOCK_CYCLE_MS: u64 = 10_000;
pub const MEDIA_CLOCK_TRACK_MS: u64 = 7_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandTab {
    Home,
    NowPlaying,
    Devices,
    Focus,
    Shelf,
    Notes,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandVisualState {
    Hidden,
    Idle,
    Compact,
    Split,
    VolumeHud,
    Notification,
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
        let initial = if initial.is_finite() { initial } else { 0.0 };
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        if target.is_finite() {
            self.target = target;
        }
    }

    pub fn is_animating(&self) -> bool {
        self.is_animating_eps(0.002, 0.01)
    }

    pub fn is_animating_eps(&self, val_eps: f32, vel_eps: f32) -> bool {
        if !self.value.is_finite() || !self.velocity.is_finite() || !self.target.is_finite() {
            return false;
        }
        (self.target - self.value).abs() > val_eps || self.velocity.abs() > vel_eps
    }

    /// Advances spring physics with clamped timestep so wakeups never overshoot wildly.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.step_tuned(dt_secs, 24.5, 0.80, 0.0015, 0.008)
    }

    pub fn step_geom(&mut self, dt_secs: f32) -> bool {
        self.step_tuned(dt_secs, 21.5, 0.86, 0.08, 0.3)
    }

    pub fn step_tuned(
        &mut self,
        dt_secs: f32,
        omega: f32,
        zeta: f32,
        val_eps: f32,
        vel_eps: f32,
    ) -> bool {
        if !self.target.is_finite() {
            self.target = 0.0;
        }
        if !self.value.is_finite() || !self.velocity.is_finite() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        if !self.is_animating_eps(val_eps, vel_eps) {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt_total = if dt_secs.is_finite() {
            dt_secs.clamp(0.0, 0.05)
        } else {
            0.0
        };
        if dt_total <= 0.0 {
            return false;
        }
        let damping = zeta * 2.0 * omega;
        let stiffness = omega * omega;
        let substeps = ((dt_total / 0.0035).ceil() as usize).clamp(1, 16);
        let h = dt_total / (substeps as f32);

        for _ in 0..substeps {
            let accel = stiffness * (self.target - self.value) - damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }

        if !self.is_animating_eps(val_eps, vel_eps) {
            self.value = self.target;
            self.velocity = 0.0;
        }
        true
    }
}

#[derive(Debug, Clone, Default)]
pub struct ActivitySnapshot {
    pub media_active: bool,
    pub media_playing: bool,
    pub media_key: String,
    pub focus_phase: Option<FocusPhase>,
    pub shelf_count: usize,
    pub volume_pct: u8,
    pub muted: bool,
}

#[derive(Debug, Clone)]
pub struct Arbiter {
    pub user_hidden: bool,
    pub game_hidden: bool,
    pub expanded: bool,
    pub pinned: bool,
    pub active_tab: IslandTab,
    pub hover_since_ms: Option<u64>,
    pub volume_hud_until_ms: Option<u64>,
    pub notification_until_ms: Option<u64>,
    pub volume_hovered: bool,
    pub dismissed_media_key: Option<String>,
    pub paused_since_ms: Option<u64>,
    pub last_active_media_key: String,
    pub was_media_playing: bool,
    pub compact_clock_cycle: bool,
    pub idle_show_clock: bool,
    pub media_cycle_epoch_ms: u64,
    pub media_cycle_frozen_at_ms: Option<u64>,
    pub pill_hovered: bool,
    pub pending_cycle_reset_on_leave: bool,
    pub media_cycle_armed: bool,
    pub expand_spring: SpringScalar,
    pub split_spring: SpringScalar,
    pub vol_expand_spring: SpringScalar,
    pub vol_level_spring: SpringScalar,
    pub vol_wave_springs: [SpringScalar; 3],
    pub geom_x: SpringScalar,
    pub geom_y: SpringScalar,
    pub geom_w: SpringScalar,
    pub geom_h: SpringScalar,
    pub geom_r: SpringScalar,
    pub geom_initialized: bool,
    pub screen_x: SpringScalar,
    pub screen_y: SpringScalar,
    pub screen_initialized: bool,
}

impl Arbiter {
    pub fn new(user_hidden: bool) -> Self {
        Self {
            user_hidden,
            game_hidden: false,
            expanded: false,
            pinned: false,
            active_tab: IslandTab::Home,
            hover_since_ms: None,
            volume_hud_until_ms: None,
            notification_until_ms: None,
            volume_hovered: false,
            dismissed_media_key: None,
            paused_since_ms: None,
            last_active_media_key: String::new(),
            was_media_playing: false,
            compact_clock_cycle: true,
            idle_show_clock: true,
            media_cycle_epoch_ms: 0,
            media_cycle_frozen_at_ms: None,
            pill_hovered: false,
            pending_cycle_reset_on_leave: false,
            media_cycle_armed: false,
            expand_spring: SpringScalar::new(0.0),
            split_spring: SpringScalar::new(0.0),
            vol_expand_spring: SpringScalar::new(0.0),
            vol_level_spring: SpringScalar::new(0.5),
            vol_wave_springs: [
                SpringScalar::new(1.0),
                SpringScalar::new(0.90),
                SpringScalar::new(0.24),
            ],
            geom_x: SpringScalar::new(0.0),
            geom_y: SpringScalar::new(0.0),
            geom_w: SpringScalar::new(136.0),
            geom_h: SpringScalar::new(34.0),
            geom_r: SpringScalar::new(17.0),
            geom_initialized: false,
            screen_x: SpringScalar::new(0.0),
            screen_y: SpringScalar::new(0.0),
            screen_initialized: false,
        }
    }

    pub fn sync_screen_target(&mut self, x_px: f32, y_px: f32, preserve_continuity: bool) {
        if !preserve_continuity || !self.screen_initialized {
            self.screen_x = SpringScalar::new(x_px);
            self.screen_y = SpringScalar::new(y_px);
            self.screen_initialized = true;
            return;
        }
        self.screen_x.set_target(x_px);
        self.screen_y.set_target(y_px);
    }

    pub fn step_screen(&mut self, dt_secs: f32) -> bool {
        if !self.screen_initialized {
            return false;
        }
        let ax = self.screen_x.step_tuned(dt_secs, 22.0, 0.90, 0.35, 0.8);
        let ay = self.screen_y.step_tuned(dt_secs, 22.0, 0.90, 0.35, 0.8);
        ax || ay
    }

    pub fn on_notification_event(&mut self, now_ms: u64) {
        self.hover_since_ms = None;
        self.notification_until_ms = Some(now_ms.saturating_add(NOTIFICATION_HUD_MS));
    }

    pub fn dismiss_notification(&mut self) {
        self.notification_until_ms = None;
    }

    pub fn dismiss_media(&mut self, media_key: &str) {
        if !media_key.is_empty() {
            self.dismissed_media_key = Some(media_key.to_string());
        } else {
            self.dismissed_media_key = Some(self.last_active_media_key.clone());
        }
        self.paused_since_ms = None;
        if self.active_tab == IslandTab::NowPlaying {
            self.active_tab = IslandTab::Home;
        }
        if self.expanded {
            self.collapse();
        }
    }

    pub fn is_media_visible(&self, snap: &ActivitySnapshot) -> bool {
        if !snap.media_active {
            return false;
        }
        if let Some(ref dismissed) = self.dismissed_media_key
            && *dismissed == snap.media_key
        {
            return false;
        }
        true
    }

    pub fn sync_geom_targets(&mut self, target_rect: [f32; 4], target_r: f32) {
        if !self.geom_initialized {
            self.geom_x = SpringScalar::new(target_rect[0]);
            self.geom_y = SpringScalar::new(target_rect[1]);
            self.geom_w = SpringScalar::new(target_rect[2]);
            self.geom_h = SpringScalar::new(target_rect[3]);
            self.geom_r = SpringScalar::new(target_r);
            self.geom_initialized = true;
            return;
        }
        self.geom_x.set_target(target_rect[0]);
        self.geom_y.set_target(target_rect[1]);
        self.geom_w.set_target(target_rect[2]);
        self.geom_h.set_target(target_rect[3]);
        self.geom_r.set_target(target_r);
    }

    pub fn effective_state(&self, now_ms: u64, snap: &ActivitySnapshot) -> IslandVisualState {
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
        if let Some(until) = self.notification_until_ms
            && now_ms < until
        {
            return IslandVisualState::Notification;
        }
        let focus_live = matches!(
            snap.focus_phase,
            Some(FocusPhase::Running | FocusPhase::Paused | FocusPhase::Completed)
        );
        let media_live = self.is_media_visible(snap);
        if media_live && focus_live {
            IslandVisualState::Split
        } else if self.media_shows_clock_phase(now_ms, snap) {
            IslandVisualState::Idle
        } else if media_live || focus_live || snap.shelf_count > 0 {
            IslandVisualState::Compact
        } else {
            IslandVisualState::Idle
        }
    }

    pub fn is_media_clock_cycle_eligible(&self, snap: &ActivitySnapshot) -> bool {
        let focus_live = matches!(
            snap.focus_phase,
            Some(FocusPhase::Running | FocusPhase::Paused | FocusPhase::Completed)
        );
        self.is_media_visible(snap)
            && snap.media_playing
            && !focus_live
            && self.idle_show_clock
            && self.compact_clock_cycle
    }

    pub fn media_shows_clock_phase(&self, now_ms: u64, snap: &ActivitySnapshot) -> bool {
        if !self.is_media_clock_cycle_eligible(snap) {
            return false;
        }
        let eval_now = self.media_cycle_frozen_at_ms.unwrap_or(now_ms);
        let elapsed = eval_now.saturating_sub(self.media_cycle_epoch_ms) % MEDIA_CLOCK_CYCLE_MS;
        elapsed >= MEDIA_CLOCK_TRACK_MS
    }

    pub fn next_media_cycle_transition_in_ms(
        &self,
        now_ms: u64,
        snap: &ActivitySnapshot,
    ) -> Option<u64> {
        if self.expanded
            || self.user_hidden
            || self.game_hidden
            || self.pill_hovered
            || self.media_cycle_frozen_at_ms.is_some()
            || !self.is_media_clock_cycle_eligible(snap)
        {
            return None;
        }
        let elapsed = now_ms.saturating_sub(self.media_cycle_epoch_ms) % MEDIA_CLOCK_CYCLE_MS;
        let rem = if elapsed < MEDIA_CLOCK_TRACK_MS {
            MEDIA_CLOCK_TRACK_MS - elapsed
        } else {
            MEDIA_CLOCK_CYCLE_MS - elapsed
        };
        Some(rem.max(1))
    }

    pub fn reset_media_cycle(&mut self, now_ms: u64) {
        if self.pill_hovered {
            self.pending_cycle_reset_on_leave = true;
        } else {
            self.media_cycle_epoch_ms = now_ms;
            self.media_cycle_frozen_at_ms = None;
            self.pending_cycle_reset_on_leave = false;
        }
    }

    pub fn on_pointer_enter(&mut self, now_ms: u64) {
        self.pill_hovered = true;
        if self.media_cycle_frozen_at_ms.is_none() {
            self.media_cycle_frozen_at_ms = Some(now_ms);
        }
        let notif_active = self.notification_until_ms.is_some_and(|u| now_ms < u);
        let vol_active = self.volume_hud_until_ms.is_some_and(|u| now_ms < u);
        if !self.expanded && !self.user_hidden && !self.game_hidden && !notif_active && !vol_active {
            self.hover_since_ms.get_or_insert(now_ms);
        }
    }

    pub fn on_pointer_leave(&mut self, now_ms: u64) {
        self.pill_hovered = false;
        self.hover_since_ms = None;
        self.volume_hovered = false;
        if self.pending_cycle_reset_on_leave {
            self.pending_cycle_reset_on_leave = false;
            self.media_cycle_frozen_at_ms = None;
            self.media_cycle_epoch_ms = now_ms;
        } else if let Some(frozen_at) = self.media_cycle_frozen_at_ms.take() {
            let paused_dur = now_ms.saturating_sub(frozen_at);
            self.media_cycle_epoch_ms = self.media_cycle_epoch_ms.saturating_add(paused_dur);
        }
    }

    pub fn on_volume_event(&mut self, now_ms: u64) {
        self.hover_since_ms = None;
        self.volume_hud_until_ms = Some(now_ms.saturating_add(VOLUME_HUD_MS));
    }

    pub fn toggle_expanded(&mut self) {
        self.expanded = !self.expanded;
        self.hover_since_ms = None;
        self.volume_hud_until_ms = None;
        self.expand_spring.set_target(if self.expanded { 1.0 } else { 0.0 });
    }

    pub fn expand_tab(&mut self, tab: IslandTab) {
        self.active_tab = tab;
        self.expanded = true;
        self.hover_since_ms = None;
        self.volume_hud_until_ms = None;
        self.expand_spring.set_target(1.0);
    }

    pub fn collapse(&mut self) {
        if self.pinned {
            return;
        }
        self.expanded = false;
        self.hover_since_ms = None;
        self.volume_hovered = false;
        self.expand_spring.set_target(0.0);
    }

    /// Advances media auto-return, hover dwell, volume HUD expiry, and 144Hz springs.
    pub fn tick(&mut self, now_ms: u64, dt_secs: f32, snap: &ActivitySnapshot) -> bool {
        let mut changed = false;

        // Track change or resume from pause clears prior dismiss lock automatically.
        let track_changed = !snap.media_key.is_empty() && snap.media_key != self.last_active_media_key;
        if track_changed {
            self.last_active_media_key = snap.media_key.clone();
            self.dismissed_media_key = None;
            self.paused_since_ms = None;
        }
        let resumed_playing = snap.media_playing && !self.was_media_playing;
        if resumed_playing {
            self.dismissed_media_key = None;
            self.paused_since_ms = None;
        }
        self.was_media_playing = snap.media_playing;

        let eligible = self.is_media_clock_cycle_eligible(snap);
        if track_changed || resumed_playing || (eligible && !self.media_cycle_armed) {
            self.reset_media_cycle(now_ms);
        }
        self.media_cycle_armed = eligible;

        if snap.media_active && !snap.media_playing && self.is_media_visible(snap) {
            let since = *self.paused_since_ms.get_or_insert(now_ms);
            if !self.expanded && now_ms.saturating_sub(since) >= PAUSE_AUTO_RETURN_MS {
                self.dismissed_media_key = Some(snap.media_key.clone());
                self.paused_since_ms = None;
                changed = true;
            }
        } else {
            self.paused_since_ms = None;
        }

        let vol_hud_active = self
            .volume_hud_until_ms
            .is_some_and(|until| now_ms < until);
        let notif_active = self
            .notification_until_ms
            .is_some_and(|until| now_ms < until);
        if self.user_hidden || self.game_hidden || vol_hud_active || notif_active {
            self.hover_since_ms = None;
        }
        if !self.expanded
            && !self.user_hidden
            && !self.game_hidden
            && !vol_hud_active
            && !notif_active
            && let Some(enter_ms) = self.hover_since_ms
            && now_ms.saturating_sub(enter_ms) >= HOVER_DWELL_MS
        {
            self.expanded = true;
            self.hover_since_ms = None;
            self.volume_hud_until_ms = None;
            // Smart default tab: NowPlaying when active media is visible, otherwise Home Clock + Apps!
            if self.is_media_visible(snap) {
                self.active_tab = IslandTab::NowPlaying;
            } else if matches!(snap.focus_phase, Some(FocusPhase::Running | FocusPhase::Paused)) {
                self.active_tab = IslandTab::Focus;
            } else if snap.shelf_count > 0 {
                self.active_tab = IslandTab::Shelf;
            } else {
                self.active_tab = IslandTab::Home;
            }
            changed = true;
        }

        if let Some(until) = self.volume_hud_until_ms
            && now_ms >= until
        {
            self.volume_hud_until_ms = None;
            changed = true;
        }
        if let Some(until) = self.notification_until_ms
            && now_ms >= until
        {
            self.notification_until_ms = None;
            changed = true;
        }

        let state = self.effective_state(now_ms, snap);
        self.expand_spring
            .set_target(if state == IslandVisualState::Expanded { 1.0 } else { 0.0 });
        self.split_spring
            .set_target(if state == IslandVisualState::Split { 1.0 } else { 0.0 });
        self.vol_expand_spring
            .set_target(if self.volume_hovered { 1.0 } else { 0.0 });
        let target_vol_level = if snap.muted {
            0.0
        } else {
            (snap.volume_pct as f32) / 100.0
        };
        self.vol_level_spring.set_target(target_vol_level);

        let target_waves = crate::sensors::audio::volume_wave_levels(snap.volume_pct, snap.muted);
        let mut anim_waves = false;
        for i in 0..3 {
            self.vol_wave_springs[i].set_target(target_waves[i]);
            anim_waves |= self.vol_wave_springs[i].step(dt_secs);
        }

        let anim_e = self.expand_spring.step(dt_secs);
        let anim_s = self.split_spring.step(dt_secs);
        let anim_v = self.vol_expand_spring.step(dt_secs);
        let anim_vl = self.vol_level_spring.step(dt_secs);
        let anim_gx = self.geom_x.step_geom(dt_secs);
        let anim_gy = self.geom_y.step_geom(dt_secs);
        let anim_gw = self.geom_w.step_geom(dt_secs);
        let anim_gh = self.geom_h.step_geom(dt_secs);
        let anim_gr = self.geom_r.step_geom(dt_secs);
        let anim_sx = self.step_screen(dt_secs);

        changed
            || anim_e
            || anim_s
            || anim_v
            || anim_vl
            || anim_waves
            || anim_gx
            || anim_gy
            || anim_gw
            || anim_gh
            || anim_gr
            || anim_sx
    }

    pub fn is_animating(&self) -> bool {
        self.expand_spring.is_animating()
            || self.split_spring.is_animating()
            || self.vol_expand_spring.is_animating()
            || self.vol_level_spring.is_animating()
            || self.vol_wave_springs.iter().any(|s| s.is_animating())
            || self.geom_x.is_animating_eps(0.08, 0.3)
            || self.geom_y.is_animating_eps(0.08, 0.3)
            || self.geom_w.is_animating_eps(0.08, 0.3)
            || self.geom_h.is_animating_eps(0.08, 0.3)
            || self.geom_r.is_animating_eps(0.08, 0.3)
            || (self.screen_initialized
                && (self.screen_x.is_animating_eps(0.35, 0.8)
                    || self.screen_y.is_animating_eps(0.35, 0.8)))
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
            media_key: "spotifast|Track|Artist".into(),
            focus_phase: Some(FocusPhase::Running),
            shelf_count: 0,
            volume_pct: 60,
            muted: false,
        };
        assert_eq!(arb.effective_state(100, &snap), IslandVisualState::Split);

        arb.game_hidden = true;
        assert_eq!(arb.effective_state(100, &snap), IslandVisualState::Hidden);

        arb.user_hidden = true;
        arb.game_hidden = false;
        assert_eq!(arb.effective_state(100, &snap), IslandVisualState::Hidden);

        arb.user_hidden = false;
        assert_eq!(arb.effective_state(100, &snap), IslandVisualState::Split);
    }

    #[test]
    fn hover_dwell_expands_after_140ms_and_click_outside_collapses() {
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot::default();
        assert_eq!(arb.effective_state(1_000, &snap), IslandVisualState::Idle);

        arb.on_pointer_enter(1_000);
        arb.tick(1_100, 1.0 / 144.0, &snap);
        assert!(!arb.expanded, "should not expand before 140ms dwell");

        arb.tick(1_145, 1.0 / 144.0, &snap);
        assert!(arb.expanded, "should expand once dwell exceeds 140ms");
        assert_eq!(arb.effective_state(1_145, &snap), IslandVisualState::Expanded);

        arb.on_pointer_leave(1_150);
        assert!(arb.expanded);
        arb.collapse();
        assert!(!arb.expanded);
    }

    #[test]
    fn media_clock_cycle_alternates_7500ms_track_and_2500ms_clock_and_respects_shelf() {
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot {
            media_active: true,
            media_playing: true,
            media_key: "spotifast|Только сегодня|Basta".into(),
            shelf_count: 3,
            ..Default::default()
        };
        arb.tick(1_000, 1.0 / 144.0, &snap);
        assert_eq!(arb.effective_state(1_000, &snap), IslandVisualState::Compact);
        assert_eq!(arb.effective_state(8_499, &snap), IslandVisualState::Compact);
        assert_eq!(
            arb.next_media_cycle_transition_in_ms(1_000, &snap),
            Some(7_500)
        );

        // Even with shelf_count > 0, clock phase wins cleanly at +7.5s for 2.5s
        assert_eq!(arb.effective_state(8_500, &snap), IslandVisualState::Idle);
        assert_eq!(arb.effective_state(10_999, &snap), IslandVisualState::Idle);
        assert_eq!(
            arb.next_media_cycle_transition_in_ms(8_500, &snap),
            Some(2_500)
        );

        // At +10.0s loops back cleanly to Track (Compact)
        assert_eq!(arb.effective_state(11_000, &snap), IslandVisualState::Compact);
    }

    #[test]
    fn media_clock_cycle_freezes_while_hovered_and_defers_track_reset_until_leave() {
        let mut arb = Arbiter::new(false);
        let mut snap = ActivitySnapshot {
            media_active: true,
            media_playing: true,
            media_key: "spotifast|Track A|Artist".into(),
            ..Default::default()
        };
        arb.tick(1_000, 1.0 / 144.0, &snap);
        arb.on_pointer_enter(5_000);
        assert_eq!(arb.next_media_cycle_transition_in_ms(5_000, &snap), None);
        // Past normal 8_500 clock transition, pill stays frozen on Compact during hover
        assert_eq!(arb.effective_state(9_500, &snap), IslandVisualState::Compact);

        // Leaving at 7_000 shifted pause duration (+2_000) so Track stays up until 10_500
        arb.on_pointer_leave(7_000);
        assert_eq!(arb.effective_state(10_499, &snap), IslandVisualState::Compact);
        assert_eq!(arb.effective_state(10_500, &snap), IslandVisualState::Idle);

        // Track change during hover defers cycle epoch reset until pointer leave
        arb.on_pointer_enter(11_000);
        snap.media_key = "spotifast|Track B|Artist".into();
        arb.tick(11_050, 1.0 / 144.0, &snap);
        assert!(arb.pending_cycle_reset_on_leave);
        arb.on_pointer_leave(11_100);
        assert_eq!(arb.effective_state(11_100, &snap), IslandVisualState::Compact);
        assert_eq!(arb.effective_state(18_599, &snap), IslandVisualState::Compact);
        assert_eq!(arb.effective_state(18_600, &snap), IslandVisualState::Idle);
    }

    #[test]
    fn media_clock_cycle_respects_disabled_flags() {
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot {
            media_active: true,
            media_playing: true,
            media_key: "spotifast|Track|Artist".into(),
            ..Default::default()
        };
        arb.tick(1_000, 1.0 / 144.0, &snap);
        assert_eq!(arb.effective_state(8_600, &snap), IslandVisualState::Idle);

        arb.compact_clock_cycle = false;
        assert_eq!(arb.effective_state(8_600, &snap), IslandVisualState::Compact);

        arb.compact_clock_cycle = true;
        arb.idle_show_clock = false;
        assert_eq!(arb.effective_state(8_600, &snap), IslandVisualState::Compact);
    }

    #[test]
    fn volume_hud_expires_and_spring_settles_cleanly_at_144hz() {
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot::default();
        arb.on_volume_event(10_000);
        assert_eq!(arb.effective_state(10_500, &snap), IslandVisualState::VolumeHud);
        assert_eq!(
            arb.effective_state(10_000 + VOLUME_HUD_MS + 10, &snap),
            IslandVisualState::Idle
        );

        arb.toggle_expanded();
        for i in 0..240 {
            arb.tick(20_000 + i * 7, 1.0 / 144.0, &snap);
        }
        assert!(
            !arb.is_animating(),
            "144Hz spring should settle completely within 1.6s: val={}, vel={}",
            arb.expand_spring.value,
            arb.expand_spring.velocity
        );
        assert!((arb.expand_spring.value - 1.0).abs() < 1e-4);
    }

    #[test]
    fn media_dismiss_and_pause_timeout_return_to_idle_clock_until_resumed_or_new_track() {
        let mut arb = Arbiter::new(false);
        arb.active_tab = IslandTab::NowPlaying;
        let mut snap = ActivitySnapshot {
            media_active: true,
            media_playing: true,
            media_key: "spotifast|Song A|Artist".into(),
            ..Default::default()
        };
        arb.tick(1_000, 1.0 / 144.0, &snap);
        assert_eq!(arb.effective_state(1_000, &snap), IslandVisualState::Compact);

        // User dismisses media ("throw away to clock")
        arb.dismiss_media(&snap.media_key);
        assert_eq!(arb.active_tab, IslandTab::Home);
        assert_eq!(arb.effective_state(1_050, &snap), IslandVisualState::Idle);

        // Same track paused stays dismissed -> stays on Idle clock
        snap.media_playing = false;
        arb.tick(2_000, 1.0 / 144.0, &snap);
        assert_eq!(arb.effective_state(2_000, &snap), IslandVisualState::Idle);

        // Resuming or switching to a new track wakes media back up cleanly
        snap.media_key = "spotifast|Song B|Artist".into();
        snap.media_playing = true;
        arb.tick(3_000, 1.0 / 144.0, &snap);
        assert_eq!(arb.effective_state(3_000, &snap), IslandVisualState::Compact);

        // Prolonged pause (> PAUSE_AUTO_RETURN_MS) also drops cleanly back to clock
        snap.media_playing = false;
        arb.tick(4_000, 1.0 / 144.0, &snap);
        assert_eq!(arb.effective_state(4_000, &snap), IslandVisualState::Compact);
        arb.tick(4_000 + PAUSE_AUTO_RETURN_MS + 100, 1.0 / 144.0, &snap);
        assert_eq!(
            arb.effective_state(4_000 + PAUSE_AUTO_RETURN_MS + 100, &snap),
            IslandVisualState::Idle
        );
    }

    #[test]
    fn notification_state_shows_temporarily_and_can_be_dismissed() {
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot::default();
        arb.on_notification_event(5_000);
        assert_eq!(arb.effective_state(5_100, &snap), IslandVisualState::Notification);
        arb.tick(5_000 + NOTIFICATION_HUD_MS + 5, 1.0 / 144.0, &snap);
        assert_eq!(arb.effective_state(5_000 + NOTIFICATION_HUD_MS + 5, &snap), IslandVisualState::Idle);

        arb.on_notification_event(20_000);
        assert_eq!(arb.effective_state(20_100, &snap), IslandVisualState::Notification);
        arb.dismiss_notification();
        assert_eq!(arb.effective_state(20_200, &snap), IslandVisualState::Idle);
    }

    #[test]
    fn volume_event_cancels_pending_hover_dwell() {
        let mut arb = Arbiter::new(false);
        let snap = ActivitySnapshot::default();
        arb.on_pointer_enter(1_000);
        arb.on_volume_event(1_050);
        assert_eq!(arb.hover_since_ms, None);
        arb.on_pointer_enter(1_100);
        arb.tick(1_400, 1.0 / 144.0, &snap);
        assert!(!arb.expanded);
        assert_eq!(arb.effective_state(1_400, &snap), IslandVisualState::VolumeHud);
    }

    #[test]
    fn screen_spring_glides_across_monitors_without_teleport() {
        let mut arb = Arbiter::new(false);
        arb.sync_screen_target(-1600.0, 24.0, false);
        assert!((arb.screen_x.value - (-1600.0)).abs() < 1e-4);

        arb.sync_screen_target(704.0, 0.0, true);
        let mut prev = arb.screen_x.value;
        for _ in 0..240 {
            arb.step_screen(1.0 / 144.0);
            let cur = arb.screen_x.value;
            assert!(
                (cur - prev).abs() < 160.0,
                "single 144Hz frame must not jump discontinuously: prev={prev} cur={cur}"
            );
            prev = cur;
        }
        assert!(
            (arb.screen_x.value - 704.0).abs() < 1.0 && !arb.screen_x.is_animating_eps(0.35, 0.8),
            "screen_x must converge smoothly to target: {}",
            arb.screen_x.value
        );
    }

    #[test]
    fn spring_scalar_guards_against_nan_inf_and_zero_dt() {
        let s_nan = SpringScalar::new(f32::NAN);
        assert_eq!(s_nan.value, 0.0);
        assert_eq!(s_nan.target, 0.0);

        let mut s = SpringScalar::new(10.0);
        s.set_target(f32::INFINITY);
        assert_eq!(s.target, 10.0);
        s.set_target(20.0);
        s.step_tuned(f32::NAN, 21.5, 0.86, 0.08, 0.3);
        s.step_tuned(0.0, 21.5, 0.86, 0.08, 0.3);
        s.step_tuned(-0.016, 21.5, 0.86, 0.08, 0.3);
        assert!(s.value.is_finite() && s.velocity.is_finite());
        assert_eq!(s.value, 10.0);

        s.value = f32::NAN;
        s.velocity = f32::INFINITY;
        assert!(!s.is_animating_eps(0.01, 0.01));
        s.step_tuned(1.0 / 60.0, 21.5, 0.86, 0.08, 0.3);
        assert!(s.value.is_finite() && s.velocity.is_finite());
    }
}
