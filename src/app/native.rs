//! Wires macOS 27 native hiding into the delegate: picks the mode, builds the allow-list from
//! Accessibility, applies controller outcomes and fails open on every error.
//!
//! The private restriction itself lives in `platform::native_visibility`; every decision lives in
//! `core::native_visibility`.

use super::AppDelegate;
use crate::core::bar::Visibility;
use crate::core::l10n::Text;
use crate::core::native_visibility::{
    self as policy, Change, Controller, Environment, Fallback, Mode, Outcome, Refusal, Startup,
};
use crate::core::permissions::Permission;
use crate::platform::native_visibility::{self as engine, NativeEngine};
use crate::platform::status_bar::StatusBar;
use crate::platform::{menu_extras, native_marker, permissions};
use objc2::{DefinedClass, MainThreadOnly, sel};
use std::time::Instant;

pub(super) type NativeController = Controller<NativeEngine>;

impl AppDelegate {
    /// Probes the engine and handles a dirty previous session. Never activates or prompts.
    pub(super) fn start_native(&self) -> Startup {
        let dirty = native_marker::exists();
        let hide_on_launch = self.ivars().config.borrow().auto_hide.hide_on_launch;
        let startup = policy::startup(dirty, hide_on_launch);
        if dirty {
            // macOS already dropped the restriction with the old process; just do not hide again.
            tracing::warn!("previous session ended while hiding natively");
            let _ = native_marker::set(false);
            self.set_warning(Text::NativeStatusBlocked);
        }
        self.ivars().native_blocked.set(startup.block_native);
        *self.ivars().native.borrow_mut() = Some(Controller::new(NativeEngine::new()));
        tracing::info!(mode = ?self.native_mode(), "hiding mode");
        startup
    }

    fn environment(&self) -> Environment {
        let available = self
            .ivars()
            .native
            .borrow()
            .as_ref()
            .is_some_and(|native| policy::VisibilityEngine::is_available(native.engine()));
        Environment {
            os_major: engine::os_major(),
            enabled: self.ivars().config.borrow().advanced.native_hiding,
            engine_available: available,
            accessibility: permissions::granted().accessibility,
            in_applications: engine::in_applications(),
            blocked: self.ivars().native_blocked.get(),
        }
    }

    pub(super) fn native_mode(&self) -> Mode {
        policy::mode(self.environment())
    }

    pub(super) fn native_mode_active(&self) -> bool {
        self.native_mode() == Mode::Native
    }

    pub(super) fn native_needs_accessibility(&self) -> bool {
        self.native_mode() == Mode::Separator(Fallback::AccessibilityMissing)
    }

    /// Settings text for the current mode, or `None` when the option is off.
    pub(super) fn native_status(&self) -> Option<Text> {
        match self.native_mode() {
            Mode::Native => Some(Text::NativeStatusActive),
            Mode::Separator(Fallback::Disabled) => None,
            Mode::Separator(Fallback::UnsupportedOs) => Some(Text::NativeStatusUnsupportedOs),
            Mode::Separator(Fallback::EngineUnavailable) => {
                Some(Text::NativeStatusEngineUnavailable)
            }
            Mode::Separator(Fallback::OutsideApplications) => {
                Some(Text::NativeStatusOutsideApplications)
            }
            Mode::Separator(Fallback::Blocked) => Some(Text::NativeStatusBlocked),
            Mode::Separator(Fallback::AccessibilityMissing) => {
                Some(Text::NativeStatusAccessibilityMissing)
            }
        }
    }

    /// Handles a visibility change in native mode. `None` means native mode is off and the
    /// separator path must run.
    pub(super) fn apply_native_visibility(
        &self,
        status: &StatusBar,
        visibility: Visibility,
    ) -> Option<bool> {
        if !self.native_mode_active() {
            return None;
        }
        let mtm = self.mtm();
        // Native hiding never grows a separator.
        status.apply(mtm, None);
        let _ = status.apply_always_hidden(mtm, super::resting_divider(status, mtm));
        if visibility == Visibility::Expanded {
            self.release_native();
            return Some(self.ivars().bar.borrow().visibility() == visibility);
        }
        // Positions are read now, while nothing is hidden.
        let apps = menu_extras::app_items();
        let geometry = status.native_geometry(mtm);
        let hold = policy::allow_list(&apps, geometry.as_ref(), &engine::own_bundle())
            .and_then(|hold| Ok((hold, geometry.clone().ok_or(Refusal::InvalidBoundary)?)));
        let (hold, geometry) = match hold {
            Ok(decided) => decided,
            Err(refusal) => {
                tracing::info!(?refusal, "native hiding refused");
                // Right after login the items may not be readable yet; the launch-time collapse
                // tries again a moment later, with everything shown meanwhile.
                if matches!(
                    refusal,
                    Refusal::NoItems | Refusal::InvalidBoundary | Refusal::ItemOffBar
                ) && self.ivars().startup_collapse.get()
                {
                    self.ivars().bar.borrow_mut().recover_expanded();
                    if self.retry_startup_collapse() {
                        return Some(false);
                    }
                }
                match refusal {
                    Refusal::UnnamedVisibleItem => self.set_warning(Text::WarningNativeUnnamedItem),
                    Refusal::UnnamedPartialRead => {
                        self.set_warning(Text::WarningNativeUnreadableApp);
                    }
                    Refusal::VisibleAppOutsideApplications => {
                        self.set_warning(Text::WarningNativeAppOutsideApplications);
                    }
                    Refusal::AmbiguousAppCopy => {
                        self.set_warning(Text::WarningNativeAmbiguousAppCopy);
                    }
                    _ => {}
                }
                self.recover_native_expanded();
                return Some(false);
            }
        };
        if policy::split_apps(&apps, Some(&geometry)) > 0 {
            self.set_warning(Text::WarningNativeSplitApps);
        }
        tracing::debug!(
            apps = apps.len(),
            incomplete = apps.iter().filter(|app| !app.complete).count(),
            allowed = hold.bundles.len(),
            "native hold"
        );
        let outcome = self.with_native(|native| native.hold(hold, geometry, Instant::now()));
        Some(self.apply_native_outcome(outcome))
    }

    /// Re-activates the held list after a display change, or shows everything after a Space
    /// change. Returns whether native mode handled the change.
    pub(super) fn reapply_native(&self, change: Change) -> bool {
        let holding = self.native_holding();
        if !holding {
            return false;
        }
        if !self.native_mode_active() {
            self.recover_native_expanded();
            return true;
        }
        // A list decided on another arrangement or Space may hide what should now be visible;
        // reading again needs everything shown, so expand instead.
        let now = self
            .ivars()
            .status_bar
            .get()
            .and_then(|status| status.native_geometry(self.mtm()));
        let matches = self
            .ivars()
            .native
            .borrow()
            .as_ref()
            .is_some_and(|native| native.can_reapply(change, now.as_ref()));
        if !matches {
            tracing::info!(?change, "arrangement changed while hiding natively");
            self.recover_native_expanded();
            return true;
        }
        let outcome = self.with_native(|native| native.reapply(Instant::now()));
        self.apply_native_outcome(outcome);
        true
    }

    /// Drops any held restriction. Safe to call at any time.
    pub(super) fn release_native(&self) {
        if !self.native_holding() {
            return;
        }
        let outcome = self.with_native(NativeController::release);
        self.apply_native_outcome(outcome);
    }

    pub(super) fn on_native_result(&self, value: i64) {
        let generation = value.unsigned_abs();
        let result = if value > 0 {
            Ok(())
        } else {
            Err(policy::EngineError::Failed)
        };
        let outcome = self.with_native(|native| native.on_result(generation, result));
        self.apply_native_outcome(outcome);
    }

    /// Runs every half second while anything may be held: activation deadline, release retry
    /// and Accessibility revoked.
    pub(super) fn on_native_tick(&self) {
        let outcome = self.with_native(|native| native.tick(Instant::now()));
        self.apply_native_outcome(outcome);
        self.check_native_permission();
    }

    /// Accessibility revoked while hiding: show everything.
    fn check_native_permission(&self) {
        if self.native_holding() && !permissions::granted().accessibility {
            tracing::info!("accessibility revoked while hiding natively");
            self.set_warning(Text::WarningNativeAccessibilityRevoked);
            self.recover_native_expanded();
        }
    }

    /// The Settings checkbox. Turning it on asks for Accessibility (user initiated); turning it
    /// off shows everything.
    pub(super) fn set_native_hiding(&self, enabled: bool) {
        self.ivars().config.borrow_mut().advanced.native_hiding = enabled;
        if enabled {
            if !permissions::granted().accessibility {
                let _ = permissions::request(Permission::Accessibility);
            }
        } else {
            self.recover_native_expanded();
        }
        self.save_config();
        self.refresh_settings();
    }

    fn native_holding(&self) -> bool {
        self.ivars()
            .native
            .borrow()
            .as_ref()
            .is_some_and(NativeController::is_holding)
    }

    fn with_native(&self, call: impl FnOnce(&mut NativeController) -> Outcome) -> Outcome {
        self.ivars()
            .native
            .borrow_mut()
            .as_mut()
            .map_or(Outcome::Unchanged, call)
    }

    /// Applies an outcome. Returns false when it failed open. The marker is the controller's.
    fn apply_native_outcome(&self, outcome: Outcome) -> bool {
        match outcome {
            Outcome::Pending | Outcome::Held => {
                self.watch_native();
                true
            }
            Outcome::Released => {
                self.ivars().native_timer.borrow_mut().cancel();
                true
            }
            Outcome::Unchanged => true,
            Outcome::FailedOpen(error) => {
                tracing::warn!(?error, "native hiding failed; using the separator");
                self.ivars().native_timer.borrow_mut().cancel();
                self.ivars().native_blocked.set(true);
                self.set_warning(Text::WarningNativeFailed);
                self.show_everything();
                false
            }
            Outcome::ReleaseFailed(error) => {
                // macOS may still hide icons. Keep the marker and retry on the timer; quitting
                // also drops the restriction.
                tracing::error!(?error, "native restriction could not be released");
                self.watch_native();
                self.ivars().native_blocked.set(true);
                self.set_warning(Text::WarningNativeReleaseFailed);
                self.show_everything();
                false
            }
        }
    }

    fn watch_native(&self) {
        self.ivars()
            .native_timer
            .borrow_mut()
            .observe_layout(self.as_target(), sel!(nativeTick:));
    }

    /// Releases and shows every icon (fail open).
    fn recover_native_expanded(&self) {
        let outcome = self.with_native(NativeController::release);
        if let Outcome::FailedOpen(_) | Outcome::ReleaseFailed(_) = outcome {
            self.apply_native_outcome(outcome);
            return;
        }
        self.ivars().native_timer.borrow_mut().cancel();
        self.show_everything();
    }

    fn show_everything(&self) {
        self.ivars().bar.borrow_mut().recover_expanded();
        self.ivars().timer.borrow_mut().cancel();
        self.ivars().startup_collapse.set(false);
        if let Some(status) = self.ivars().status_bar.get() {
            status.apply(self.mtm(), None);
            let _ =
                status.apply_always_hidden(self.mtm(), super::resting_divider(status, self.mtm()));
        }
    }
}
