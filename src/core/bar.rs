//! Whether hidden icons are shown, and when a change is allowed.
//!
//! The menu bar lays items out right to left: the Pinscher icon sits on the right and the
//! separator somewhere to its left. Collapsing grows the separator so everything to its left is
//! pushed off screen. If the separator were to the right of the icon, collapsing would push the
//! icon itself away and leave the user with no way back (AM-06), so that is refused.

use std::time::Duration;

/// What the menu bar currently shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Visibility {
    /// Every item is visible; the separator is a thin divider.
    #[default]
    Expanded,
    /// Items left of the separator are pushed off screen.
    Collapsed,
}

/// Longest width macOS 27 still honors for a status item is roughly half the screen width; a
/// wider item is ignored (it takes no space and pushes nothing). Measured on macOS 27 with a
/// 2056 pt display: 950 pt hid the neighbours to its left, 1020 pt and above did not.
const COLLAPSED_SCREEN_FRACTION: f64 = 0.45;
/// Upper bound, in case the limit is absolute rather than relative to the screen.
const COLLAPSED_MAX_LENGTH: f64 = 900.0;
/// Width used when the screen size is unknown.
const COLLAPSED_FALLBACK_LENGTH: f64 = 600.0;

/// Width of a collapsed separator on a screen `screen_width` points wide.
///
/// Items to the left of a wide separator are pushed out of the visible menu bar. The width must
/// stay below what macOS accepts, or the separator stops working altogether.
#[must_use]
pub fn collapsed_length(screen_width: f64) -> f64 {
    if screen_width.is_finite() && screen_width > 0.0 {
        (screen_width * COLLAPSED_SCREEN_FRACTION).min(COLLAPSED_MAX_LENGTH)
    } else {
        COLLAPSED_FALLBACK_LENGTH
    }
}

/// Geometry in `AppKit` points. The screen number is only used within one snapshot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub number: u32,
    pub x: f64,
    pub y: f64,
    pub width: Option<f64>,
    pub usable_left: f64,
    pub scale: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct ItemPosition {
    pub screen: Screen,
    pub x: f64,
}

/// Compares two visible items only when both belong to the same display snapshot.
#[must_use]
pub fn same_screen_layout(icon: ItemPosition, separator: ItemPosition) -> Option<Layout> {
    let screen = icon.screen;
    if screen != separator.screen || !screen.y.is_finite() {
        return None;
    }
    let width = screen.width?;
    let icon_x = icon.x - screen.x;
    let separator_x = separator.x - screen.x;
    (width.is_finite()
        && [icon_x, separator_x]
            .iter()
            .all(|x| (0.0..width).contains(x)))
    .then_some(Layout {
        icon_x,
        separator_x,
    })
}

/// Whether macOS has moved one of our items into its own overflow, which is open.
///
/// macOS 27 does not push status items that lack room off screen: it moves them into its own
/// overflow ("Show Hidden Menu Bar Items"). While that overflow is open, it lays them out in the
/// segment left of the notch, next to the app menus, including a collapsed separator with its
/// full width. Collapsing then moves the hidden icons to the left of the screen instead of hiding
/// them. Only a notched screen has that segment; elsewhere this stays `false`.
#[must_use]
pub fn in_system_overflow(item: ItemPosition, width: f64) -> bool {
    let screen = item.screen;
    let right = item.x + width;
    width.is_finite()
        && width > 0.0
        && right.is_finite()
        && screen.usable_left.is_finite()
        && screen.usable_left > screen.x
        && item.x >= screen.x
        && right <= screen.usable_left
}

#[derive(Debug, Clone, Copy)]
pub struct BarSpace {
    pub screen: Screen,
    pub trailing: Option<f64>,
}

/// Caps the legacy length by the measured space on each affected bar.
/// Coordinates remain in points. The scale rounds each cap down to a device pixel.
/// Without a measured reserve on every bar or room to grow, leave both dividers thin.
#[must_use]
pub fn safe_collapsed_length(bars: &[BarSpace], thin: f64) -> Option<f64> {
    // Above 2^53, f64 cannot distinguish consecutive whole pixels.
    const MAX_EXACT_PIXELS: f64 = 9_007_199_254_740_992.0;
    if bars.is_empty() || !thin.is_finite() || thin <= 0.0 {
        return None;
    }
    bars.iter().try_fold(COLLAPSED_MAX_LENGTH, |limit, bar| {
        let screen = bar.screen;
        let width = screen.width?;
        let trailing = bar.trailing?;
        let left = screen.usable_left - screen.x;
        if !width.is_finite()
            || !trailing.is_finite()
            || trailing < 0.0
            || !(0.0..width).contains(&left)
            || !screen.scale.is_finite()
            || screen.scale < 1.0
        {
            return None;
        }
        let room = width - left - trailing;
        let cap = collapsed_length(width).min(room);
        if cap <= thin {
            return None;
        }
        let pixels = cap * screen.scale;
        if !pixels.is_finite() || pixels > MAX_EXACT_PIXELS {
            return None;
        }
        let rounded = pixels.floor() / screen.scale;
        (rounded.is_finite() && rounded > thin).then_some(limit.min(rounded.min(cap)))
    })
}

/// Horizontal screen position (left edge, in points) of the items Pinscher owns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub icon_x: f64,
    pub separator_x: f64,
}

/// Why a requested change was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// The separator is not to the left of the icon, so collapsing would hide the icon.
    SeparatorRightOfIcon,
    /// Item positions are unknown (for example, the menu bar is not on screen).
    LayoutUnknown,
    /// The affected bars have no verified room to grow the separator.
    NoSafeLength,
    /// The macOS overflow is open and shows our items next to the app menus.
    SystemOverflow,
}

/// What the platform layer must do after a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Show the given state.
    Apply(Visibility),
    /// Keep the current state and tell the user why.
    Blocked(Blocked),
    /// Nothing changes.
    None,
}

/// Wait before the first collapse after launch, so macOS has placed the status items.
pub const STARTUP_COLLAPSE_DELAY: Duration = Duration::from_millis(1500);
/// Wait between collapse attempts while the status items are still settling.
const STARTUP_RETRY_DELAY: Duration = Duration::from_secs(1);
/// Collapse attempts after which Pinscher stops trying on its own (about 20 s in all).
const STARTUP_MAX_ATTEMPTS: u8 = 20;

/// When to try the launch-time collapse again after it was `blocked`, or `None` to give up.
///
/// Right after login macOS may not have placed the status items yet, so positions are unknown
/// or briefly out of order. Trying again a moment later is safe: the collapse still goes through
/// the same order check, so it can never hide the Pinscher icon.
#[must_use]
pub fn startup_retry(attempt: u8) -> Option<Duration> {
    (attempt < STARTUP_MAX_ATTEMPTS).then_some(STARTUP_RETRY_DELAY)
}

/// How the always-hidden divider should be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Divider {
    /// A thin, visible divider: items left of it are shown.
    Thin,
    /// Grown so items left of it stay off screen even when the bar is expanded.
    Collapsed,
    /// Shrunk to a sliver that draws nothing, while the open macOS overflow lays it out left of
    /// the notch. The sliver stays there so Pinscher still sees that the overflow is open.
    Hidden,
}

/// Length of the hidden always-hidden divider: wide enough for macOS to keep its window on
/// screen, too narrow to show anything.
pub const OVERFLOW_DIVIDER_LENGTH: f64 = 1.0;
/// Refresh ticks (0.5 s each) the hidden divider must stay out of the overflow before it is
/// shown again.
pub const OVERFLOW_QUIET_TICKS: u32 = 4;
/// Longest wait, in ticks, after the divider kept going back into the overflow (about 64 s).
pub const OVERFLOW_QUIET_MAX_TICKS: u32 = 128;

/// A one-shot collapse request for the platform timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollapseTimer {
    pub generation: u64,
    pub after: Duration,
}

/// The show/hide state machine.
#[derive(Debug)]
pub struct Bar {
    visibility: Visibility,
    auto_hide: Option<Duration>,
    generation: u64,
    user_expanded: bool,
    revealing_all: bool,
    divider: OverflowLatch,
}

/// Keeps the always-hidden divider hidden while the macOS overflow may still be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OverflowLatch {
    hidden: bool,
    /// Ticks in a row the hidden divider stayed out of the overflow.
    quiet: u32,
    /// Quiet ticks needed before showing it again.
    release_after: u32,
    /// Ticks since the last automatic release, while a return to the overflow still counts as
    /// "it was open after all".
    since_release: Option<u32>,
}

impl Default for OverflowLatch {
    fn default() -> Self {
        Self {
            hidden: false,
            quiet: 0,
            release_after: OVERFLOW_QUIET_TICKS,
            since_release: None,
        }
    }
}

impl OverflowLatch {
    fn update(&mut self, wanted: Divider, in_system_overflow: bool) -> Divider {
        if in_system_overflow {
            if !self.hidden && self.since_release.is_some() {
                self.release_after = (self.release_after * 2).min(OVERFLOW_QUIET_MAX_TICKS);
            }
            self.hidden = true;
            self.quiet = 0;
            self.since_release = None;
            return Divider::Hidden;
        }
        if self.hidden {
            self.quiet += 1;
            if self.quiet < self.release_after {
                return Divider::Hidden;
            }
            self.hidden = false;
            self.quiet = 0;
            self.since_release = Some(0);
        } else if let Some(ticks) = self.since_release {
            let ticks = ticks + 1;
            if ticks >= self.release_after {
                *self = Self::default();
            } else {
                self.since_release = Some(ticks);
            }
        }
        wanted
    }
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            visibility: Visibility::Expanded,
            auto_hide: None,
            generation: 0,
            user_expanded: false,
            revealing_all: false,
            divider: OverflowLatch::default(),
        }
    }
}

impl Bar {
    /// A new bar always starts expanded so nothing is hidden by surprise.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// Configures the one-shot delay used after a user expansion.
    pub fn set_auto_hide(&mut self, auto_hide: Option<Duration>) {
        self.auto_hide = auto_hide;
    }

    /// The timer request for the collapse that hides the icons right after launch.
    #[must_use]
    pub fn startup_collapse(&self, after: Duration) -> CollapseTimer {
        CollapseTimer {
            generation: self.generation,
            after,
        }
    }

    /// Returns the timer request for the current user expansion, if any.
    #[must_use]
    pub fn pending_collapse(&self) -> Option<CollapseTimer> {
        if self.visibility == Visibility::Expanded && self.user_expanded {
            self.auto_hide.map(|after| CollapseTimer {
                generation: self.generation,
                after,
            })
        } else {
            None
        }
    }

    /// Handles a timer callback, ignoring callbacks for older visibility generations.
    pub fn on_timer(&mut self, generation: u64, layout: Option<Layout>) -> Action {
        if generation != self.generation || self.visibility != Visibility::Expanded {
            return Action::None;
        }
        self.collapse(layout)
    }

    /// Expands and also shows the always-hidden section until the next collapse, so the user can
    /// see and ⌘-drag those items.
    pub fn reveal_all(&mut self) -> Action {
        self.revealing_all = true;
        self.visibility = Visibility::Expanded;
        self.user_expanded = true;
        self.generation = self.generation.wrapping_add(1);
        Action::Apply(Visibility::Expanded)
    }

    /// Ends an explicit temporary reveal, restoring the previous visibility when safe.
    pub fn finish_temporary_reveal(
        &mut self,
        previous: Visibility,
        layout: Option<Layout>,
    ) -> Action {
        self.revealing_all = false;
        self.generation = self.generation.wrapping_add(1);
        if previous == Visibility::Collapsed {
            match self.collapse(layout) {
                Action::Blocked(_) => Action::Apply(self.visibility),
                action => action,
            }
        } else {
            self.visibility = Visibility::Expanded;
            Action::Apply(Visibility::Expanded)
        }
    }

    /// Whether the always-hidden section is currently revealed.
    #[must_use]
    pub fn revealing_all(&self) -> bool {
        self.revealing_all
    }

    /// How to draw the always-hidden divider at `always_hidden_x`.
    ///
    /// It only grows when it sits left of the separator, which sits left of the icon; otherwise
    /// growing it could push the separator or the Pinscher icon itself off screen (AM-06).
    #[must_use]
    pub fn always_hidden_divider(&self, layout: Option<Layout>, always_hidden_x: f64) -> Divider {
        let ordered = layout.is_some_and(|layout| {
            [always_hidden_x, layout.separator_x, layout.icon_x]
                .iter()
                .all(|x| x.is_finite())
                && always_hidden_x < layout.separator_x
                && layout.separator_x < layout.icon_x
        });
        if ordered && !self.revealing_all {
            Divider::Collapsed
        } else {
            Divider::Thin
        }
    }

    /// How to draw the always-hidden divider, given whether the open macOS overflow shows it left
    /// of the notch.
    ///
    /// That divider is the leftmost Pinscher item, so it is always the first one macOS moves into
    /// its overflow; with the overflow open, even the thin divider would show next to the app
    /// menus. Once hidden it stays hidden until the bar is next collapsed or expanded, or until it
    /// stays out of the overflow for [`OVERFLOW_QUIET_TICKS`] refreshes. If macOS only fitted the
    /// sliver right of the notch and the overflow is still open, the divider goes back into it;
    /// each such return doubles the wait (up to [`OVERFLOW_QUIET_MAX_TICKS`]), so it never blinks
    /// on every refresh.
    pub fn overflow_divider(&mut self, wanted: Divider, in_system_overflow: bool) -> Divider {
        self.divider.update(wanted, in_system_overflow)
    }

    /// The divider at rest (thin) outside the refresh: hidden while the overflow shows it or the
    /// latch holds. Only reads the latch.
    #[must_use]
    pub fn resting_divider(&self, in_system_overflow: bool) -> Divider {
        if in_system_overflow || self.divider.hidden {
            Divider::Hidden
        } else {
            Divider::Thin
        }
    }

    /// Forgets that the divider was hidden for the macOS overflow, for a newly created divider.
    pub fn reset_overflow_divider(&mut self) {
        self.divider = OverflowLatch::default();
    }

    /// Reveals both sections and invalidates outstanding collapse requests.
    pub fn recover_expanded(&mut self) -> Action {
        if self.revealing_all && !self.user_expanded {
            return Action::None;
        }
        let action = self.reveal_all();
        self.user_expanded = false;
        action
    }

    /// Flips between expanded and collapsed. `layout` is only needed to collapse.
    pub fn toggle(&mut self, layout: Option<Layout>) -> Action {
        match self.visibility {
            Visibility::Expanded => self.collapse(layout),
            Visibility::Collapsed => self.expand(),
        }
    }

    /// Shows every item.
    pub fn expand(&mut self) -> Action {
        self.set(Visibility::Expanded)
    }

    /// Hides the items left of the separator, if that cannot hide the icon itself.
    pub fn collapse(&mut self, layout: Option<Layout>) -> Action {
        if self.visibility == Visibility::Collapsed {
            return Action::None;
        }
        match layout {
            None => Action::Blocked(Blocked::LayoutUnknown),
            Some(layout) if !layout.icon_x.is_finite() || !layout.separator_x.is_finite() => {
                Action::Blocked(Blocked::LayoutUnknown)
            }
            Some(layout) if layout.separator_x >= layout.icon_x => {
                Action::Blocked(Blocked::SeparatorRightOfIcon)
            }
            Some(_) => self.set(Visibility::Collapsed),
        }
    }

    fn set(&mut self, visibility: Visibility) -> Action {
        if self.visibility == visibility {
            return Action::None;
        }
        self.visibility = visibility;
        self.generation = self.generation.wrapping_add(1);
        self.divider = OverflowLatch::default();
        self.user_expanded = visibility == Visibility::Expanded;
        if visibility == Visibility::Collapsed {
            self.revealing_all = false;
        }
        Action::Apply(visibility)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_each_bars_reservation_or_expands_when_unmeasured() {
        let source = BarSpace {
            screen: EXTERNAL,
            trailing: Some(100.0),
        };
        let target = BarSpace {
            screen: Screen {
                usable_left: 1000.0,
                ..INTERNAL
            },
            trailing: Some(200.0),
        };
        assert_eq!(safe_collapsed_length(&[source, target], 20.0), Some(240.0));
        assert_eq!(
            safe_collapsed_length(
                &[
                    source,
                    BarSpace {
                        trailing: None,
                        ..target
                    }
                ],
                20.0
            ),
            None
        );
    }

    #[test]
    fn unsafe_pixel_conversion_refuses_collapse() {
        for scale in [
            f64::MAX,
            f64::from(f32::MAX),
            1e100,
            f64::INFINITY,
            f64::NAN,
        ] {
            let screen = Screen {
                usable_left: 1000.0,
                scale,
                ..INTERNAL
            };
            assert_eq!(
                safe_collapsed_length(
                    &[BarSpace {
                        screen,
                        trailing: Some(100.0)
                    }],
                    20.0
                ),
                None,
                "scale {scale}"
            );
        }
    }

    fn with_uniform_reservation(screens: &[Screen], trailing: f64, thin: f64) -> Option<f64> {
        let bars: Vec<_> = screens
            .iter()
            .map(|&screen| BarSpace {
                screen,
                trailing: Some(trailing),
            })
            .collect();
        safe_collapsed_length(&bars, thin)
    }

    const INTERNAL: Screen = Screen {
        number: 1,
        x: 0.0,
        y: 0.0,
        width: Some(1440.0),
        usable_left: 0.0,
        scale: 2.0,
    };
    const EXTERNAL: Screen = Screen {
        number: 2,
        x: -2560.0,
        y: 0.0,
        width: Some(2560.0),
        usable_left: -2560.0,
        scale: 1.0,
    };

    /// Notched 2056 pt display measured on macOS 27.0.1: the right segment starts at 1138 pt.
    const NOTCHED: Screen = Screen {
        number: 3,
        x: 0.0,
        y: 0.0,
        width: Some(2056.0),
        usable_left: 1138.0,
        scale: 2.0,
    };

    #[test]
    fn system_overflow_is_seen_only_when_an_item_sits_left_of_the_notch() {
        let at = |screen, x| ItemPosition { screen, x };
        // Overflow open: the collapsed separator and the optional divider were laid out next to
        // the app menus.
        assert!(in_system_overflow(at(NOTCHED, 403.0), 488.0));
        assert!(in_system_overflow(at(NOTCHED, 823.0), 31.5));
        // Overflow closed: the collapsed separator starts under the notch and ends on the right.
        assert!(!in_system_overflow(at(NOTCHED, 1121.0), 488.0));
        assert!(!in_system_overflow(at(NOTCHED, 1593.0), 31.5));
        // A screen without a notch has no left segment to tell apart.
        assert!(!in_system_overflow(at(INTERNAL, 403.0), 488.0));
        // A notched screen to the left of the main one keeps its own coordinates.
        let left = Screen {
            x: -2056.0,
            usable_left: -918.0,
            ..NOTCHED
        };
        assert!(in_system_overflow(at(left, -1653.0), 488.0));
        assert!(!in_system_overflow(at(left, -935.0), 488.0));
        for bad in [f64::NAN, f64::INFINITY, -1.0] {
            assert!(!in_system_overflow(at(NOTCHED, 403.0), bad));
            assert!(!in_system_overflow(at(NOTCHED, bad), 31.5));
        }
    }

    #[test]
    fn collapse_length_respects_every_affected_screen_in_points() {
        assert_eq!(
            with_uniform_reservation(&[INTERNAL], 100.0, 20.0),
            Some(648.0)
        );
        assert_eq!(
            with_uniform_reservation(&[EXTERNAL], 100.0, 20.0),
            Some(900.0)
        );
        assert_eq!(
            with_uniform_reservation(&[EXTERNAL, INTERNAL], 100.0, 20.0),
            Some(648.0)
        );
    }

    #[test]
    fn notch_and_scale_limit_the_separator_without_crossing_the_boundary() {
        let screen = Screen {
            usable_left: 890.2,
            ..INTERNAL
        };
        assert_eq!(
            with_uniform_reservation(&[screen, EXTERNAL], 100.0, 20.0),
            Some(449.5)
        );
        for usable_left in [1340.0, 1339.0, 1320.0] {
            assert_eq!(
                with_uniform_reservation(
                    &[Screen {
                        usable_left,
                        ..screen
                    }],
                    100.0,
                    20.0
                ),
                None,
            );
        }
    }

    #[test]
    fn unverified_width_or_removed_screen_prevents_collapse() {
        for width in [None, Some(0.0), Some(f64::NAN)] {
            assert_eq!(
                with_uniform_reservation(&[Screen { width, ..INTERNAL }], 100.0, 20.0),
                None
            );
        }
        assert_eq!(with_uniform_reservation(&[], 100.0, 20.0), None);
        assert_eq!(
            with_uniform_reservation(&[INTERNAL, EXTERNAL], 1420.0, 20.0),
            None
        );
    }

    #[test]
    fn ordering_uses_one_screen_including_when_external_is_left_or_above() {
        let icon = ItemPosition {
            screen: EXTERNAL,
            x: -100.0,
        };
        let separator = ItemPosition {
            screen: EXTERNAL,
            x: -200.0,
        };
        assert_eq!(
            same_screen_layout(icon, separator),
            Some(Layout {
                icon_x: 2460.0,
                separator_x: 2360.0
            }),
        );
        for screen in [
            INTERNAL,
            Screen {
                x: -2560.0,
                y: 1200.0,
                ..INTERNAL
            },
        ] {
            assert_eq!(
                same_screen_layout(
                    icon,
                    ItemPosition {
                        screen,
                        ..separator
                    }
                ),
                None
            );
        }
    }

    #[test]
    fn invalid_reconfiguration_recovers_once_and_cancels_pending_collapse() {
        let mut bar = Bar::default();
        bar.set_auto_hide(Some(Duration::from_secs(5)));
        let generation = bar.startup_collapse(Duration::ZERO).generation;
        assert_eq!(
            bar.collapse(Some(ORDERED)),
            Action::Apply(Visibility::Collapsed)
        );
        assert_eq!(with_uniform_reservation(&[], 100.0, 20.0), None);
        assert_eq!(bar.recover_expanded(), Action::Apply(Visibility::Expanded));
        assert_eq!(bar.visibility(), Visibility::Expanded);
        assert!(bar.revealing_all());
        assert_eq!(bar.pending_collapse(), None);
        assert_eq!(bar.on_timer(generation, Some(ORDERED)), Action::None);
        assert_eq!(bar.recover_expanded(), Action::None);
    }

    const ORDERED: Layout = Layout {
        icon_x: 1200.0,
        separator_x: 1100.0,
    };

    #[test]
    fn collapsed_length_stays_under_the_limit_macos_accepts() {
        // 2056 pt: 950 pt worked and 1020 pt did not.
        assert!((collapsed_length(2056.0) - 900.0).abs() < f64::EPSILON);
        assert!(collapsed_length(3440.0) <= 900.0);
    }

    #[test]
    fn collapsed_length_scales_down_on_small_screens() {
        assert!((collapsed_length(1440.0) - 648.0).abs() < f64::EPSILON);
        assert!(collapsed_length(1440.0) < 1440.0 / 2.0);
    }

    #[test]
    fn collapsed_length_falls_back_for_unknown_screens() {
        for width in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(
                (collapsed_length(width) - 600.0).abs() < f64::EPSILON,
                "{width}"
            );
        }
    }

    #[test]
    fn starts_expanded() {
        assert_eq!(Bar::new().visibility(), Visibility::Expanded);
    }

    #[test]
    fn toggle_collapses_then_expands() {
        let mut bar = Bar::new();
        assert_eq!(
            bar.toggle(Some(ORDERED)),
            Action::Apply(Visibility::Collapsed)
        );
        assert_eq!(bar.visibility(), Visibility::Collapsed);
        assert_eq!(bar.toggle(None), Action::Apply(Visibility::Expanded));
        assert_eq!(bar.visibility(), Visibility::Expanded);
    }

    #[test]
    fn blocks_collapse_when_separator_right_of_icon() {
        let mut bar = Bar::new();
        let swapped = Layout {
            icon_x: 1100.0,
            separator_x: 1200.0,
        };
        assert_eq!(
            bar.toggle(Some(swapped)),
            Action::Blocked(Blocked::SeparatorRightOfIcon)
        );
        assert_eq!(bar.visibility(), Visibility::Expanded);
    }

    #[test]
    fn blocks_collapse_when_items_overlap() {
        let mut bar = Bar::new();
        let same = Layout {
            icon_x: 1100.0,
            separator_x: 1100.0,
        };
        assert_eq!(
            bar.collapse(Some(same)),
            Action::Blocked(Blocked::SeparatorRightOfIcon)
        );
    }

    #[test]
    fn blocks_collapse_when_layout_unknown() {
        let mut bar = Bar::new();
        assert_eq!(bar.toggle(None), Action::Blocked(Blocked::LayoutUnknown));
        assert_eq!(bar.visibility(), Visibility::Expanded);
    }

    #[test]
    fn repeated_requests_are_no_ops() {
        let mut bar = Bar::new();
        assert_eq!(bar.expand(), Action::None);
        bar.collapse(Some(ORDERED));
        assert_eq!(bar.collapse(Some(ORDERED)), Action::None);
        assert_eq!(bar.collapse(None), Action::None);
    }

    #[test]
    fn expanding_never_needs_layout() {
        let mut bar = Bar::new();
        bar.collapse(Some(ORDERED));
        assert_eq!(bar.expand(), Action::Apply(Visibility::Expanded));
    }

    #[test]
    fn auto_hide_schedules_after_user_expand() {
        let mut bar = Bar::new();
        bar.set_auto_hide(Some(Duration::from_secs(5)));
        bar.collapse(Some(ORDERED));

        assert_eq!(bar.expand(), Action::Apply(Visibility::Expanded));
        assert_eq!(
            bar.pending_collapse(),
            Some(CollapseTimer {
                generation: 2,
                after: Duration::from_secs(5),
            })
        );
    }

    #[test]
    fn auto_hide_off_schedules_nothing() {
        let mut bar = Bar::new();
        bar.set_auto_hide(None);
        bar.collapse(Some(ORDERED));
        bar.expand();

        assert_eq!(bar.pending_collapse(), None);
    }

    #[test]
    fn timer_collapses_when_current() {
        let mut bar = Bar::new();
        bar.set_auto_hide(Some(Duration::from_secs(5)));
        bar.collapse(Some(ORDERED));
        bar.expand();

        assert_eq!(
            bar.on_timer(2, Some(ORDERED)),
            Action::Apply(Visibility::Collapsed)
        );
        assert_eq!(bar.visibility(), Visibility::Collapsed);
    }

    #[test]
    fn stale_timer_is_ignored() {
        let mut bar = Bar::new();
        bar.set_auto_hide(Some(Duration::from_secs(5)));
        bar.collapse(Some(ORDERED));
        bar.expand();
        bar.collapse(Some(ORDERED));
        bar.expand();

        assert_eq!(bar.on_timer(2, Some(ORDERED)), Action::None);
        assert_eq!(bar.visibility(), Visibility::Expanded);
    }

    #[test]
    fn timer_respects_order_guard() {
        let mut bar = Bar::new();
        bar.set_auto_hide(Some(Duration::from_secs(5)));
        bar.collapse(Some(ORDERED));
        bar.expand();
        let swapped = Layout {
            icon_x: 1100.0,
            separator_x: 1200.0,
        };

        assert_eq!(
            bar.on_timer(2, Some(swapped)),
            Action::Blocked(Blocked::SeparatorRightOfIcon)
        );
        assert_eq!(bar.visibility(), Visibility::Expanded);
    }

    #[test]
    fn launch_expansion_does_not_schedule() {
        let mut bar = Bar::new();
        bar.set_auto_hide(Some(Duration::from_secs(5)));

        assert_eq!(bar.pending_collapse(), None);
    }

    #[test]
    fn always_hidden_divider_collapses_when_ordered() {
        let bar = Bar::new();
        assert_eq!(
            bar.always_hidden_divider(Some(ORDERED), 900.0),
            Divider::Collapsed
        );
    }

    #[test]
    fn always_hidden_divider_stays_thin_when_out_of_order() {
        let bar = Bar::new();
        // Right of the separator: growing it would hide the separator and the icon.
        assert_eq!(
            bar.always_hidden_divider(Some(ORDERED), 1150.0),
            Divider::Thin
        );
        assert_eq!(bar.always_hidden_divider(None, 900.0), Divider::Thin);
    }

    #[test]
    fn always_hidden_divider_draws_nothing_while_the_macos_overflow_shows_it() {
        // Regression: with the macOS 27 overflow open, the thin divider (a "/") was drawn in the
        // segment left of the notch, next to the app menus.
        for wanted in [Divider::Thin, Divider::Collapsed] {
            let mut bar = Bar::new();
            assert_eq!(bar.overflow_divider(wanted, false), wanted);
            assert_eq!(bar.overflow_divider(wanted, true), Divider::Hidden);
        }
        // The hidden divider keeps a sliver so Pinscher still sees the overflow open. macOS
        // reports 3 pt for the 1 pt length.
        for width in [OVERFLOW_DIVIDER_LENGTH, 3.0] {
            let left_of_notch = ItemPosition {
                screen: NOTCHED,
                x: 844.0,
            };
            assert!(in_system_overflow(left_of_notch, width));
            let right_of_notch = ItemPosition {
                screen: NOTCHED,
                x: 1172.0,
            };
            assert!(!in_system_overflow(right_of_notch, width));
        }
    }

    #[test]
    fn hidden_divider_stays_hidden_until_the_bar_changes() {
        // If macOS fits the shrunk divider right of the notch while the overflow is still open,
        // growing it back would send it to the overflow again and make it blink every tick.
        let mut bar = Bar::new();
        bar.set_auto_hide(Some(Duration::from_secs(5)));
        assert_eq!(bar.overflow_divider(Divider::Thin, true), Divider::Hidden);
        assert_eq!(
            bar.overflow_divider(Divider::Collapsed, false),
            Divider::Hidden
        );
        // Recovering from the open overflow is not a change by the user.
        bar.collapse(Some(ORDERED));
        bar.recover_expanded();
        assert_eq!(bar.overflow_divider(Divider::Thin, true), Divider::Hidden);
        assert_eq!(bar.overflow_divider(Divider::Thin, false), Divider::Hidden);
        // The next collapse or expand, by the user or the auto-hide timer, looks again.
        bar.expand();
        bar.collapse(Some(ORDERED));
        assert_eq!(bar.overflow_divider(Divider::Thin, false), Divider::Thin);
        assert_eq!(bar.overflow_divider(Divider::Thin, true), Divider::Hidden);
        bar.expand();
        assert_eq!(
            bar.overflow_divider(Divider::Collapsed, false),
            Divider::Collapsed
        );
    }

    #[test]
    fn hidden_divider_comes_back_once_the_overflow_stays_closed() {
        // Review A-2: after the overflow closes with the bar expanded, the divider must come back
        // (and push the always-hidden section again) without waiting for the next toggle.
        let mut bar = Bar::new();
        assert_eq!(bar.overflow_divider(Divider::Thin, true), Divider::Hidden);
        for _ in 1..OVERFLOW_QUIET_TICKS {
            assert_eq!(
                bar.overflow_divider(Divider::Collapsed, false),
                Divider::Hidden
            );
        }
        assert_eq!(
            bar.overflow_divider(Divider::Collapsed, false),
            Divider::Collapsed
        );
        // Still open after all: it went back into the overflow, so the next try waits twice as
        // long and the divider never blinks every tick.
        assert_eq!(
            bar.overflow_divider(Divider::Collapsed, true),
            Divider::Hidden
        );
        for _ in 1..2 * OVERFLOW_QUIET_TICKS {
            assert_eq!(bar.overflow_divider(Divider::Thin, false), Divider::Hidden);
        }
        assert_eq!(bar.overflow_divider(Divider::Thin, false), Divider::Thin);
        // The wait is capped.
        for _ in 0..12 {
            assert_eq!(bar.overflow_divider(Divider::Thin, true), Divider::Hidden);
            let mut ticks = 1;
            while bar.overflow_divider(Divider::Thin, false) == Divider::Hidden {
                ticks += 1;
            }
            assert!(ticks <= OVERFLOW_QUIET_MAX_TICKS);
        }
        // Once it stays out long enough, the wait goes back to the short one.
        for _ in 0..OVERFLOW_QUIET_MAX_TICKS {
            bar.overflow_divider(Divider::Thin, false);
        }
        assert_eq!(bar.overflow_divider(Divider::Thin, true), Divider::Hidden);
        for _ in 1..OVERFLOW_QUIET_TICKS {
            bar.overflow_divider(Divider::Thin, false);
        }
        assert_eq!(bar.overflow_divider(Divider::Thin, false), Divider::Thin);
    }

    #[test]
    fn reading_the_divider_outside_the_refresh_does_not_count_as_a_tick() {
        // Review N-2: only the 0.5 s refresh advances the latch; recovery, collapse and native
        // paths only read it.
        let mut bar = Bar::new();
        assert_eq!(bar.overflow_divider(Divider::Thin, true), Divider::Hidden);
        for _ in 0..10 * OVERFLOW_QUIET_TICKS {
            assert_eq!(bar.resting_divider(false), Divider::Hidden);
        }
        for _ in 1..OVERFLOW_QUIET_TICKS {
            assert_eq!(bar.overflow_divider(Divider::Thin, false), Divider::Hidden);
        }
        assert_eq!(bar.overflow_divider(Divider::Thin, false), Divider::Thin);
        assert_eq!(bar.resting_divider(false), Divider::Thin);
        // Seen in the overflow, it is hidden at once even before the next refresh.
        assert_eq!(bar.resting_divider(true), Divider::Hidden);
    }

    #[test]
    fn re_enabling_the_divider_starts_it_visible() {
        let mut bar = Bar::new();
        assert_eq!(bar.overflow_divider(Divider::Thin, true), Divider::Hidden);
        bar.reset_overflow_divider();
        assert_eq!(bar.overflow_divider(Divider::Thin, false), Divider::Thin);
    }

    #[test]
    fn reveal_all_shows_always_hidden_until_next_collapse() {
        let mut bar = Bar::new();
        assert_eq!(bar.reveal_all(), Action::Apply(Visibility::Expanded));
        assert!(bar.revealing_all());
        assert_eq!(
            bar.always_hidden_divider(Some(ORDERED), 900.0),
            Divider::Thin
        );
        bar.collapse(Some(ORDERED));
        assert!(!bar.revealing_all());
        bar.expand();
        assert_eq!(
            bar.always_hidden_divider(Some(ORDERED), 900.0),
            Divider::Collapsed
        );
    }

    #[test]
    fn reveal_all_from_collapsed_expands_and_schedules_auto_hide() {
        let mut bar = Bar::new();
        bar.set_auto_hide(Some(Duration::from_secs(5)));
        bar.collapse(Some(ORDERED));
        assert_eq!(bar.reveal_all(), Action::Apply(Visibility::Expanded));
        assert!(bar.pending_collapse().is_some());
    }
    #[test]
    fn reveal_all_restarts_auto_hide_when_already_expanded() {
        let mut bar = Bar::new();
        bar.set_auto_hide(Some(Duration::from_secs(5)));
        bar.reveal_all();
        let first = bar
            .pending_collapse()
            .expect("user reveal schedules a timer");
        bar.reveal_all();
        let second = bar.pending_collapse().unwrap();
        assert_ne!(first.generation, second.generation);
        assert_eq!(bar.on_timer(first.generation, Some(ORDERED)), Action::None);
    }

    #[test]
    fn invalid_positions_never_collapse_dividers() {
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let layout = Layout {
                icon_x: invalid,
                separator_x: 1100.0,
            };
            let mut bar = Bar::new();
            assert_eq!(
                bar.collapse(Some(layout)),
                Action::Blocked(Blocked::LayoutUnknown)
            );
            assert_eq!(
                bar.always_hidden_divider(Some(layout), 900.0),
                Divider::Thin
            );
        }
    }
    #[test]
    fn temporary_reveal_restores_always_hidden_even_without_auto_hide() {
        let mut bar = Bar::new();
        bar.set_auto_hide(None);
        bar.reveal_all();
        assert_eq!(
            bar.finish_temporary_reveal(Visibility::Expanded, Some(ORDERED)),
            Action::Apply(Visibility::Expanded)
        );
        assert!(!bar.revealing_all());
        assert_eq!(
            bar.always_hidden_divider(Some(ORDERED), 900.0),
            Divider::Collapsed
        );
        bar.reveal_all();
        assert_eq!(
            bar.finish_temporary_reveal(Visibility::Collapsed, Some(ORDERED)),
            Action::Apply(Visibility::Collapsed)
        );
    }

    #[test]
    fn startup_collapse_targets_the_current_generation_and_collapses() {
        let mut bar = Bar::new();
        let request = bar.startup_collapse(STARTUP_COLLAPSE_DELAY);
        assert_eq!(request.after, STARTUP_COLLAPSE_DELAY);
        assert_eq!(
            bar.on_timer(request.generation, Some(ORDERED)),
            Action::Apply(Visibility::Collapsed)
        );
    }

    #[test]
    fn startup_collapse_is_dropped_when_the_user_acts_first() {
        let mut bar = Bar::new();
        let request = bar.startup_collapse(STARTUP_COLLAPSE_DELAY);
        bar.collapse(Some(ORDERED));
        bar.expand();
        assert_eq!(
            bar.on_timer(request.generation, Some(ORDERED)),
            Action::None
        );
        assert_eq!(bar.visibility(), Visibility::Expanded);
    }

    #[test]
    fn startup_collapse_never_hides_the_icon_even_when_unsettled() {
        let mut bar = Bar::new();
        let request = bar.startup_collapse(STARTUP_COLLAPSE_DELAY);
        let swapped = Layout {
            icon_x: 100.0,
            separator_x: 900.0,
        };
        assert_eq!(
            bar.on_timer(request.generation, Some(swapped)),
            Action::Blocked(Blocked::SeparatorRightOfIcon)
        );
        assert_eq!(
            bar.on_timer(request.generation, None),
            Action::Blocked(Blocked::LayoutUnknown)
        );
        assert_eq!(bar.visibility(), Visibility::Expanded);
    }

    #[test]
    fn startup_retries_for_a_while_then_gives_up() {
        assert_eq!(startup_retry(0), Some(Duration::from_secs(1)));
        assert_eq!(startup_retry(19), Some(Duration::from_secs(1)));
        assert_eq!(startup_retry(20), None);
    }
}
