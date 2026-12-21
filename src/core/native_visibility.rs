//! Native hiding on macOS 27: when to use it, which apps stay visible, and how a held
//! restriction is tracked so that any failure ends with every icon shown again.
//!
//! macOS 27 can restrict the menu bar to an allow-list of apps. The system then removes every
//! other app's icons from every menu bar at once, so the result does not depend on the width of
//! each display. The restriction comes from a private framework; the platform adapter that talks
//! to it implements [`VisibilityEngine`]. This technique was found in the open-source Hidden Bar
//! (MIT). It is not known to be what Bartender uses.
//!
//! Everything here fails open: an unknown position, an app that cannot be named, a missing
//! permission or an engine error lead to releasing the restriction and showing every icon.

use crate::core::layout::Rect;
use std::ops::Range;
use std::path::{Component, Path};
use std::time::{Duration, Instant};

/// The only macOS major version where the restriction has been checked.
pub const NATIVE_OS_MAJOR: u32 = 27;
/// System item identifiers that are always allowed. Identifiers a Mac lacks are ignored by macOS.
pub const SYSTEM_ITEMS: Range<i64> = 0..64;
/// Bundle prefix of Apple's own processes. Their icons are never hidden (clock, Control Center,
/// input menus and the like), because hiding them can break other system UI.
const SYSTEM_BUNDLE_PREFIX: &str = "com.apple.";
/// Longest bundle identifier accepted into the allow-list.
const MAX_BUNDLE_LEN: usize = 255;

/// What decides whether native hiding can run right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Environment {
    pub os_major: u32,
    /// The user's setting.
    pub enabled: bool,
    /// The private classes and selectors are present.
    pub engine_available: bool,
    /// Accessibility is granted; it is needed to read which side of the separator each app is on.
    pub accessibility: bool,
    /// Pinscher runs from `/Applications` and is the copy macOS resolves for its bundle id.
    /// Elsewhere macOS hides even allowed apps, Pinscher's own icon included (measured).
    pub in_applications: bool,
    /// Native hiding failed earlier in this session, or the last session ended while holding.
    pub blocked: bool,
}

/// Why the separator is used instead of native hiding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    Disabled,
    UnsupportedOs,
    EngineUnavailable,
    OutsideApplications,
    Blocked,
    AccessibilityMissing,
}

/// Which hiding mechanism to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Native,
    Separator(Fallback),
}

/// Picks the hiding mechanism. Every check must pass for native hiding.
#[must_use]
pub fn mode(env: Environment) -> Mode {
    let fallback = if !env.enabled {
        Fallback::Disabled
    } else if env.os_major != NATIVE_OS_MAJOR {
        Fallback::UnsupportedOs
    } else if !env.engine_available {
        Fallback::EngineUnavailable
    } else if !env.in_applications {
        Fallback::OutsideApplications
    } else if env.blocked {
        Fallback::Blocked
    } else if !env.accessibility {
        Fallback::AccessibilityMissing
    } else {
        return Mode::Native;
    };
    Mode::Separator(fallback)
}

/// Whether a method's Objective-C types, as the runtime reports them (return type first, then
/// every argument including `self` and `_cmd`), are the ones `expected`. Type qualifiers, class
/// names on objects and block signatures are ignored; an object never matches a block.
#[must_use]
pub fn types_match(observed: &[&str], expected: &[&str]) -> bool {
    fn normalize(encoding: &str) -> &str {
        let bare = encoding.trim_start_matches(['r', 'n', 'N', 'o', 'O', 'R', 'V']);
        if bare.starts_with("@?") {
            "@?"
        } else if bare.starts_with('@') {
            "@"
        } else {
            bare
        }
    }
    observed.len() == expected.len()
        && observed
            .iter()
            .zip(expected)
            .all(|(observed, expected)| normalize(observed) == *expected)
}

/// Another app's status items, read through Accessibility while nothing is hidden.
#[derive(Debug, Clone, PartialEq)]
pub struct AppRead {
    /// The app's bundle identifier, or `None` when it has none.
    pub bundle: Option<String>,
    /// Where the running copy's bundle is on disk, with symlinks resolved. Never logged.
    pub path: Option<String>,
    /// Where macOS resolves the app's bundle id to, with symlinks resolved, or `None` when it
    /// resolves to nothing. Never logged.
    pub resolved: Option<String>,
    /// Item frames in Accessibility's global coordinates (origin top-left).
    pub frames: Vec<Rect>,
    /// False when the app or one of its items did not answer, so some sides are unknown.
    pub complete: bool,
    /// True for a background-only process (no Dock icon, no windows), which macOS does not let
    /// own status items.
    pub background_only: bool,
    /// True when the first read failed with `CannotComplete` before the messaging timeout could
    /// run out: the process has no Accessibility server at all, as opposed to a hung app.
    pub refused: bool,
}

/// Where each display's menu bar and Pinscher's separator are, in Accessibility's global
/// coordinates. A side can only be decided on the bar that shows the separator.
#[derive(Debug, Clone, PartialEq)]
pub struct Geometry {
    /// The menu bar strip of every display.
    pub bars: Vec<Rect>,
    /// The whole frame of every display.
    pub screens: Vec<Rect>,
    /// Pinscher's separator.
    pub separator: Rect,
}

/// What the restriction allows: system items and app bundle identifiers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hold {
    pub system_items: Vec<i64>,
    /// Sorted and without duplicates, so equal choices compare equal.
    pub bundles: Vec<String>,
}

/// Why no allow-list could be built. The caller shows every icon instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The separator position is unknown, not finite or not on a known menu bar.
    InvalidBoundary,
    /// An item position is not finite.
    InvalidPosition,
    /// An item is not on any known menu bar, so its side cannot be decided.
    ItemOffBar,
    /// An item on the visible side has no usable bundle id, so it cannot be kept visible.
    UnnamedVisibleItem,
    /// An app could not be read completely and has no usable bundle id, so it cannot be kept
    /// visible.
    UnnamedPartialRead,
    /// An app that must stay visible runs outside `/Applications`, where macOS hides allowed
    /// apps anyway.
    VisibleAppOutsideApplications,
    /// An app that must stay visible has another running copy, or is not the copy macOS
    /// resolves for its bundle id, so macOS could match the wrong one.
    AmbiguousAppCopy,
    /// Pinscher's own bundle id is unusable; its icon could disappear.
    InvalidOwnBundle,
    /// No other app's item was read, so the read probably failed.
    NoItems,
}

/// Whether `bundle` belongs to macOS itself.
#[must_use]
pub fn is_system(bundle: &str) -> bool {
    bundle.starts_with(SYSTEM_BUNDLE_PREFIX)
}

fn usable(bundle: Option<&str>) -> Option<&str> {
    bundle.filter(|bundle| {
        !bundle.is_empty()
            && bundle.len() <= MAX_BUNDLE_LEN
            && !bundle.chars().any(char::is_control)
    })
}

fn is_finite(rect: &Rect) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|n| n.is_finite())
}

fn bar_of(bars: &[Rect], rect: &Rect) -> Option<usize> {
    let (x, y) = rect.center();
    bars.iter().position(|bar| bar.contains(x, y))
}

/// Whether `frame` is where macOS parks a status item it does not show: clear of every menu bar
/// and reaching the bottom edge of a known screen. Measured on macOS 27: (7, 1317) with 24x24 pt
/// on a 2056x1329 pt display.
fn is_parked(frame: &Rect, geometry: &Geometry) -> bool {
    let overlaps = |bar: &Rect| {
        frame.x < bar.x + bar.width
            && bar.x < frame.x + frame.width
            && frame.y < bar.y + bar.height
            && bar.y < frame.y + frame.height
    };
    !geometry.bars.iter().any(overlaps)
        && geometry.screens.iter().any(|screen| {
            let bottom = screen.y + screen.height;
            (screen.x..screen.x + screen.width).contains(&frame.x)
                && (screen.y..bottom).contains(&frame.y)
                && frame.y + frame.height >= bottom - PARKED_EDGE
        })
}

/// How close to the bottom edge of the screen, in points, a parked item reaches.
const PARKED_EDGE: f64 = 1.0;

/// The index of the bar that shows the separator, once every bar and the separator are valid.
fn separator_bar(geometry: Option<&Geometry>) -> Result<usize, Refusal> {
    let geometry = geometry.ok_or(Refusal::InvalidBoundary)?;
    let valid = |rect: &Rect| is_finite(rect) && rect.width > 0.0 && rect.height > 0.0;
    if geometry.bars.is_empty() || !geometry.bars.iter().all(valid) || !valid(&geometry.separator) {
        return Err(Refusal::InvalidBoundary);
    }
    bar_of(&geometry.bars, &geometry.separator).ok_or(Refusal::InvalidBoundary)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Hidden,
    Visible,
}

/// Which side an item is on. `None` for an empty frame, which shows nothing. An item on a bar
/// without the separator has no proven side, so it stays visible.
fn side(frame: &Rect, geometry: &Geometry, separator_bar: usize) -> Result<Option<Side>, Refusal> {
    if !is_finite(frame) {
        return Err(Refusal::InvalidPosition);
    }
    if frame.width <= 0.0 || frame.height <= 0.0 {
        return Ok(None);
    }
    let Some(bar) = bar_of(&geometry.bars, frame) else {
        // macOS parks a status item it does not show (hidden by its app, or turned off in System
        // Settings) at the bottom edge of a screen. It is in no menu bar, so it has no side.
        // Anywhere else off the bars, the side is unknown.
        let parked = is_parked(frame, geometry);
        return if parked {
            Ok(None)
        } else {
            Err(Refusal::ItemOffBar)
        };
    };
    Ok(Some(
        if bar == separator_bar && frame.x <= geometry.separator.x {
            Side::Hidden
        } else {
            Side::Visible
        },
    ))
}

/// Builds the allow-list: every app with at least one item that must stay visible on any bar
/// stays visible (the most visible side wins), and so do macOS's own items, Pinscher itself and
/// every app that was not read completely (some sides unknown). Only items on the bar that shows
/// the separator can be hidden.
///
/// # Errors
/// Returns a [`Refusal`] when the geometry is unknown, nothing was read or a visible item cannot
/// be named.
pub fn allow_list(
    apps: &[AppRead],
    geometry: Option<&Geometry>,
    own_bundle: &str,
) -> Result<Hold, Refusal> {
    let separator = separator_bar(geometry)?;
    let geometry = geometry.ok_or(Refusal::InvalidBoundary)?;
    let own = usable(Some(own_bundle)).ok_or(Refusal::InvalidOwnBundle)?;
    if apps.iter().all(|app| app.frames.is_empty()) {
        return Err(Refusal::NoItems);
    }
    let mut bundles = vec![own.to_owned()];
    for app in apps {
        let mut visible = false;
        for frame in &app.frames {
            visible |= side(frame, geometry, separator)? == Some(Side::Visible);
        }
        let bundle = usable(app.bundle.as_deref());
        // A background-only process cannot own status items. One with no Accessibility server
        // (macOS answers `CannotComplete` at once) leaves no side unknown; a hung one still does.
        let answered =
            app.complete || (app.background_only && app.refused && app.frames.is_empty());
        let keep = if !answered {
            bundle.ok_or(Refusal::UnnamedPartialRead)?
        } else if visible {
            bundle.ok_or(Refusal::UnnamedVisibleItem)?
        } else if let Some(bundle) =
            bundle.filter(|bundle| is_system(bundle) && !app.frames.is_empty())
        {
            bundle
        } else {
            continue;
        };
        if !is_system(keep) {
            check_copy(app, keep, apps)?;
        }
        bundles.push(keep.to_owned());
    }
    bundles.sort();
    bundles.dedup();
    Ok(Hold {
        system_items: SYSTEM_ITEMS.collect(),
        bundles,
    })
}

/// A third-party app that must stay visible has to be the only running copy of its bundle id,
/// sit where macOS keeps allowed apps visible, and be the copy macOS resolves for that bundle id.
/// Paths arrive with symlinks already resolved.
fn check_copy(app: &AppRead, bundle: &str, apps: &[AppRead]) -> Result<(), Refusal> {
    let path = app.path.as_deref();
    if !path.is_some_and(keeps_allowed_apps) {
        return Err(Refusal::VisibleAppOutsideApplications);
    }
    let another_copy = apps.iter().any(|other| {
        usable(other.bundle.as_deref()) == Some(bundle) && !same_path(other.path.as_deref(), path)
    });
    if another_copy || !same_path(app.resolved.as_deref(), path) {
        return Err(Refusal::AmbiguousAppCopy);
    }
    Ok(())
}

/// Whether macOS keeps an allowed app at `path` visible: inside `/Applications` (measured) or
/// macOS's own `/System` (Apple's agents).
fn keeps_allowed_apps(path: &str) -> bool {
    is_inside(path, "/Applications") || is_inside(path, "/System")
}

/// Whether `path` is absolute, strictly inside the folder `root` (compared by path component, so
/// `/ApplicationsX` is not inside `/Applications`) and free of `..`.
fn is_inside(path: &str, root: &str) -> bool {
    let path = Path::new(path);
    path.starts_with(root)
        && path != Path::new(root)
        && path
            .components()
            .all(|part| matches!(part, Component::RootDir | Component::Normal(_)))
}

/// Whether both paths name the same bundle, ignoring a trailing slash. Unknown never matches.
fn same_path(a: Option<&str>, b: Option<&str>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if Path::new(a) == Path::new(b))
}

/// Number of apps with icons on both sides. macOS hides an app's icons together, so these stay
/// visible as a whole; the UI says so.
#[must_use]
pub fn split_apps(apps: &[AppRead], geometry: Option<&Geometry>) -> usize {
    let Ok(separator) = separator_bar(geometry) else {
        return 0;
    };
    let Some(geometry) = geometry else {
        return 0;
    };
    let mut hidden = Vec::new();
    let mut visible = Vec::new();
    for app in apps {
        let Some(bundle) = usable(app.bundle.as_deref()).filter(|bundle| !is_system(bundle)) else {
            continue;
        };
        for frame in &app.frames {
            match side(frame, geometry, separator) {
                Ok(Some(Side::Hidden)) => hidden.push(bundle),
                Ok(Some(Side::Visible)) => visible.push(bundle),
                _ => {}
            }
        }
    }
    hidden.sort_unstable();
    hidden.dedup();
    hidden
        .iter()
        .filter(|bundle| visible.contains(bundle))
        .count()
}

/// Whether a held list still fits the displays: the same menu bars, with the separator on the
/// same bar. Anything else (a display added, moved or removed, or the separator on another bar
/// after a Space change) needs a fresh read while nothing is hidden.
#[must_use]
pub fn arrangement_matches(held: &Geometry, now: Option<&Geometry>) -> bool {
    let Some(now) = now else {
        return false;
    };
    match (separator_bar(Some(held)), separator_bar(Some(now))) {
        (Ok(before), Ok(after)) => before == after && held.bars == now.bars,
        _ => false,
    }
}

/// What changed while a list may be held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Displays were added, removed, moved or resized.
    Displays,
    /// The active Space changed.
    Space,
}

/// Whether a held list may be activated again after `change`. Another Space can show other apps,
/// or the same apps at other positions, behind identical bar and separator rectangles, so a Space
/// change never reuses the list: everything is shown and the next collapse reads again. A display
/// change reuses it only on the same arrangement (see [`arrangement_matches`]).
#[must_use]
pub fn can_reapply(change: Change, held: &Geometry, now: Option<&Geometry>) -> bool {
    change == Change::Displays && arrangement_matches(held, now)
}

/// Whether native hiding can keep Pinscher's own icon: the bundle at `bundle_path` must sit in
/// `/Applications` and be the copy macOS resolves for its bundle id (`resolved_path`).
///
/// Measured on macOS 27.0.1: an allowed app run from `/tmp` or `~/Applications` was hidden
/// anyway, while the same app in `/Applications` stayed visible. A second copy with the same
/// bundle id elsewhere could make macOS match the wrong one, so that is refused too.
#[must_use]
pub fn is_in_applications(bundle_path: &str, resolved_path: Option<&str>) -> bool {
    let is_app = Path::new(bundle_path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("app"));
    is_app && is_inside(bundle_path, "/Applications") && same_path(resolved_path, Some(bundle_path))
}

/// What to do at launch, given whether the previous session ended while holding a restriction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Startup {
    pub hide_on_launch: bool,
    /// Keep native hiding off for this session, so a crash during hiding cannot repeat in a loop.
    pub block_native: bool,
}

/// macOS drops the restriction when the holding process exits, so a dirty start only needs to
/// avoid hiding again right away.
#[must_use]
pub fn startup(dirty: bool, hide_on_launch: bool) -> Startup {
    Startup {
        hide_on_launch: hide_on_launch && !dirty,
        block_native: dirty,
    }
}

/// How long an activation may wait for macOS's answer. Past it, everything is released.
pub const ACTIVATION_DEADLINE: Duration = Duration::from_secs(5);

/// Why the engine could not do what was asked. Carries no names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineError {
    /// The private classes or selectors are missing, or their signatures changed.
    Unavailable,
    /// The objects could not be created.
    Rejected,
    /// macOS reported an error.
    Failed,
    /// The marker could not be written, so a crash could not be detected later.
    Persist,
    /// macOS did not answer an activation in time.
    Timeout,
}

/// The private restriction, as seen by core. Activation is asynchronous: its result reaches
/// [`Controller::on_result`] later, on the main thread.
pub trait VisibilityEngine {
    fn is_available(&self) -> bool;
    /// Starts activating `hold` under `generation`.
    ///
    /// # Errors
    /// Returns an error when the activation could not even start.
    fn activate(&mut self, generation: u64, hold: &Hold) -> Result<(), EngineError>;
    /// Drops the restriction started under `generation`, pending or active. Must be idempotent,
    /// and must keep what it needs to try again when it fails.
    ///
    /// # Errors
    /// Returns an error when macOS could not be told; the restriction may still be active.
    fn release(&mut self, generation: u64) -> Result<(), EngineError>;
    /// Records on disk whether a restriction may be held, so the next launch can tell that this
    /// one ended while holding.
    ///
    /// # Errors
    /// Returns [`EngineError::Persist`] when the record could not be written or removed.
    fn persist(&mut self, holding: bool) -> Result<(), EngineError>;
}

#[derive(Debug, Clone, PartialEq)]
enum State {
    Released,
    /// Waiting for `generation` until `deadline`; `previous` is still held until the new one
    /// lands.
    Pending {
        generation: u64,
        hold: Hold,
        geometry: Geometry,
        previous: Option<u64>,
        deadline: Instant,
    },
    Held {
        generation: u64,
        hold: Hold,
        geometry: Geometry,
    },
}

/// The result of a controller call, for the delegate to apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing changed.
    Unchanged,
    /// An activation is in flight.
    Pending,
    /// The restriction is active.
    Held,
    /// No restriction is held, and the marker is gone.
    Released,
    /// Something failed: nothing is held any more and the separator must be used from now on.
    FailedOpen(EngineError),
    /// Something failed and macOS could not be told to drop a restriction, so icons may still be
    /// hidden. The marker stays and [`Controller::tick`] keeps trying; quitting also drops it.
    ReleaseFailed(EngineError),
}

/// Tracks the restriction through generations, so a late answer never wins over a newer wish.
/// The marker is written before any activation and removed only once nothing may be held.
#[derive(Debug)]
pub struct Controller<E> {
    engine: E,
    state: State,
    next_generation: u64,
    /// Generations whose release failed; they may still be active.
    stuck: Vec<u64>,
}

impl<E: VisibilityEngine> Controller<E> {
    pub fn new(engine: E) -> Self {
        Self {
            engine,
            state: State::Released,
            next_generation: 1,
            stuck: Vec::new(),
        }
    }

    pub fn engine(&self) -> &E {
        &self.engine
    }

    /// Whether a restriction is held, being activated, or could not be confirmed released.
    #[must_use]
    pub fn is_holding(&self) -> bool {
        self.state != State::Released || !self.stuck.is_empty()
    }

    /// Asks for `hold`, decided on `geometry`. An identical hold on the same geometry, already
    /// held or in flight, is left alone.
    pub fn hold(&mut self, hold: Hold, geometry: Geometry, now: Instant) -> Outcome {
        match &self.state {
            State::Held {
                hold: current,
                geometry: decided,
                ..
            } if *current == hold && *decided == geometry => return Outcome::Unchanged,
            State::Pending {
                hold: current,
                geometry: decided,
                ..
            } if *current == hold && *decided == geometry => return Outcome::Pending,
            _ => {}
        }
        self.activate(hold, geometry, now)
    }

    /// Whether the held list may be activated again after `change`, now that the displays look
    /// like `now`; see [`can_reapply`]. False when nothing is held.
    #[must_use]
    pub fn can_reapply(&self, change: Change, now: Option<&Geometry>) -> bool {
        match &self.state {
            State::Held { geometry, .. } | State::Pending { geometry, .. } => {
                can_reapply(change, geometry, now)
            }
            State::Released => false,
        }
    }

    /// Activates the current hold again after a display change, swapping restrictions. The
    /// caller must first check [`Controller::can_reapply`].
    pub fn reapply(&mut self, now: Instant) -> Outcome {
        match &self.state {
            State::Held { hold, geometry, .. } | State::Pending { hold, geometry, .. } => {
                let (hold, geometry) = (hold.clone(), geometry.clone());
                self.activate(hold, geometry, now)
            }
            State::Released => Outcome::Unchanged,
        }
    }

    fn activate(&mut self, hold: Hold, geometry: Geometry, now: Instant) -> Outcome {
        if !self.engine.is_available() {
            return self.fail_open(EngineError::Unavailable);
        }
        // Without the marker a crash while hiding would go unnoticed: never activate then.
        if self.engine.persist(true).is_err() {
            return self.fail_open(EngineError::Persist);
        }
        let previous = match std::mem::replace(&mut self.state, State::Released) {
            State::Released => None,
            State::Held { generation, .. } => Some(generation),
            State::Pending {
                generation,
                previous,
                ..
            } => {
                // The superseded activation must never land.
                self.release_generation(generation);
                previous
            }
        };
        let generation = self.next_generation;
        self.next_generation += 1;
        if let Err(error) = self.engine.activate(generation, &hold) {
            if let Some(previous) = previous {
                self.release_generation(previous);
            }
            self.release_generation(generation);
            return self.settle(error);
        }
        self.state = State::Pending {
            generation,
            hold,
            geometry,
            previous,
            deadline: now + ACTIVATION_DEADLINE,
        };
        Outcome::Pending
    }

    /// Applies an activation result delivered by the engine.
    pub fn on_result(&mut self, generation: u64, result: Result<(), EngineError>) -> Outcome {
        let State::Pending {
            generation: pending,
            hold,
            geometry,
            previous,
            ..
        } = &self.state
        else {
            return self.drop_stale(generation, result);
        };
        if *pending != generation {
            return self.drop_stale(generation, result);
        }
        match result {
            Ok(()) => {
                let previous = *previous;
                self.state = State::Held {
                    generation,
                    hold: hold.clone(),
                    geometry: geometry.clone(),
                };
                if let Some(previous) = previous {
                    self.release_generation(previous);
                }
                Outcome::Held
            }
            Err(error) => self.fail_open(error),
        }
    }

    fn drop_stale(&mut self, generation: u64, result: Result<(), EngineError>) -> Outcome {
        if result.is_ok() {
            self.release_generation(generation);
        }
        Outcome::Unchanged
    }

    /// Releases everything. When macOS cannot be told, the generation is kept for
    /// [`Controller::tick`] and the marker stays.
    pub fn release(&mut self) -> Outcome {
        let was_holding = self.is_holding();
        let mut generations = self.generations();
        generations.append(&mut self.stuck);
        self.state = State::Released;
        let mut error = None;
        for generation in generations {
            error = self.release_generation(generation).or(error);
        }
        match error {
            Some(error) => Outcome::ReleaseFailed(error),
            None if was_holding => {
                self.clear_marker();
                Outcome::Released
            }
            None => Outcome::Unchanged,
        }
    }

    /// Runs on a timer while anything may be held: fails open when an activation outlived its
    /// deadline, and tries again to release what could not be released.
    pub fn tick(&mut self, now: Instant) -> Outcome {
        if let State::Pending { deadline, .. } = &self.state
            && now >= *deadline
        {
            return self.fail_open(EngineError::Timeout);
        }
        if self.stuck.is_empty() {
            return Outcome::Unchanged;
        }
        for generation in std::mem::take(&mut self.stuck) {
            self.release_generation(generation);
        }
        if self.is_holding() {
            return Outcome::Unchanged;
        }
        self.clear_marker();
        Outcome::Released
    }

    fn fail_open(&mut self, error: EngineError) -> Outcome {
        for generation in self.generations() {
            self.release_generation(generation);
        }
        self.state = State::Released;
        self.settle(error)
    }

    /// After a failure, with nothing in flight: the marker goes only if every release worked.
    fn settle(&mut self, error: EngineError) -> Outcome {
        if self.stuck.is_empty() {
            self.clear_marker();
            Outcome::FailedOpen(error)
        } else {
            Outcome::ReleaseFailed(error)
        }
    }

    /// Releases one generation, keeping it for a retry when macOS could not be told.
    fn release_generation(&mut self, generation: u64) -> Option<EngineError> {
        let error = self.engine.release(generation).err()?;
        if !self.stuck.contains(&generation) {
            self.stuck.push(generation);
        }
        Some(error)
    }

    fn clear_marker(&mut self) {
        // A marker left behind only skips native hiding once at the next launch.
        let _ = self.engine.persist(false);
    }

    fn generations(&self) -> Vec<u64> {
        match &self.state {
            State::Released => Vec::new(),
            State::Held { generation, .. } => vec![*generation],
            State::Pending {
                generation,
                previous,
                ..
            } => std::iter::once(*generation).chain(*previous).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "io.github.djbrunoramon.pinscher";

    fn env() -> Environment {
        Environment {
            os_major: 27,
            enabled: true,
            engine_available: true,
            accessibility: true,
            in_applications: true,
            blocked: false,
        }
    }

    fn bar(x: f64, y: f64, width: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height: 24.0,
        }
    }

    fn frame(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            width: 20.0,
            height: 20.0,
        }
    }

    /// One built-in display, 3000 points wide, with the separator at `separator_x`.
    fn geo(separator_x: f64) -> Geometry {
        Geometry {
            bars: vec![bar(0.0, 0.0, 3000.0)],
            screens: Vec::new(),
            separator: Rect {
                x: separator_x,
                y: 0.0,
                width: 10.0,
                height: 24.0,
            },
        }
    }

    fn item(bundle: &str, x: f64) -> AppRead {
        item_at(bundle, x, 2.0)
    }

    fn item_at(bundle: &str, x: f64, y: f64) -> AppRead {
        AppRead {
            bundle: Some(bundle.to_owned()),
            path: Some(format!("/Applications/{bundle}.app")),
            resolved: Some(format!("/Applications/{bundle}.app")),
            frames: vec![frame(x, y)],
            complete: true,
            background_only: false,
            refused: false,
        }
    }

    fn partial(bundle: Option<&str>, frames: Vec<Rect>) -> AppRead {
        AppRead {
            bundle: bundle.map(str::to_owned),
            path: bundle.map(|bundle| format!("/Applications/{bundle}.app")),
            resolved: bundle.map(|bundle| format!("/Applications/{bundle}.app")),
            frames,
            complete: false,
            background_only: false,
            refused: false,
        }
    }

    #[test]
    fn method_types_match_the_contract_seen_on_macos_27() {
        // As read from MenuBarClientCore on macOS 27.0.1 (method_getTypeEncoding without offsets).
        assert!(types_match(
            &["@", "@", ":", "@", "@"],
            &["@", "@", ":", "@", "@"]
        ));
        assert!(types_match(
            &["v", "@", ":", "@", "@?"],
            &["v", "@", ":", "@", "@?"]
        ));
        assert!(types_match(&["v", "@", ":"], &["v", "@", ":"]));
        // Extended encodings and qualifiers still match.
        assert!(types_match(
            &["Vv", "@", ":", "@\"NSArray\"", "@?<v@?@\"NSError\">"],
            &["v", "@", ":", "@", "@?"]
        ));
    }

    #[test]
    fn a_changed_contract_does_not_match() {
        let expected = ["v", "@", ":", "@", "@?"];
        // A block became an object.
        assert!(!types_match(&["v", "@", ":", "@", "@"], &expected));
        // An object became an integer.
        assert!(!types_match(&["v", "@", ":", "q", "@?"], &expected));
        // An argument was added or removed.
        assert!(!types_match(&["v", "@", ":", "@"], &expected));
        assert!(!types_match(&["v", "@", ":", "@", "@?", "@"], &expected));
        // The return type changed.
        assert!(!types_match(&["B", "@", ":", "@", "@?"], &expected));
        assert!(!types_match(&[], &expected));
        // An object is not a block either way.
        assert!(!types_match(&["@?"], &["@"]));
    }

    #[test]
    fn native_only_when_every_check_passes() {
        assert_eq!(mode(env()), Mode::Native);
    }

    #[test]
    fn falls_back_to_the_separator_with_a_reason() {
        let cases = [
            (
                Environment {
                    enabled: false,
                    ..env()
                },
                Fallback::Disabled,
            ),
            (
                Environment {
                    os_major: 26,
                    ..env()
                },
                Fallback::UnsupportedOs,
            ),
            (
                Environment {
                    os_major: 28,
                    ..env()
                },
                Fallback::UnsupportedOs,
            ),
            (
                Environment {
                    engine_available: false,
                    ..env()
                },
                Fallback::EngineUnavailable,
            ),
            (
                Environment {
                    in_applications: false,
                    ..env()
                },
                Fallback::OutsideApplications,
            ),
            (
                Environment {
                    blocked: true,
                    ..env()
                },
                Fallback::Blocked,
            ),
            (
                Environment {
                    accessibility: false,
                    ..env()
                },
                Fallback::AccessibilityMissing,
            ),
        ];
        for (environment, fallback) in cases {
            assert_eq!(mode(environment), Mode::Separator(fallback));
        }
    }

    #[test]
    fn apps_right_of_the_separator_stay_visible() {
        let items = [
            item("com.example.left", 100.0),
            item("com.example.right", 900.0),
        ];
        let hold = allow_list(&items, Some(&geo(500.0)), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.right", OWN]);
        assert_eq!(hold.system_items, (0..64).collect::<Vec<_>>());
    }

    #[test]
    fn pinscher_is_always_allowed() {
        let hold = allow_list(&[item("com.example.left", 1.0)], Some(&geo(500.0)), OWN).unwrap();
        assert_eq!(hold.bundles, [OWN]);
    }

    #[test]
    fn refuses_when_nothing_was_read() {
        assert_eq!(
            allow_list(&[], Some(&geo(500.0)), OWN),
            Err(Refusal::NoItems)
        );
    }

    #[test]
    fn apps_that_did_not_answer_stay_visible() {
        let apps = [
            item("com.example.left", 1.0),
            partial(Some("com.example.silent"), vec![]),
        ];
        let hold = allow_list(&apps, Some(&geo(500.0)), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.silent", OWN]);
    }

    #[test]
    fn a_partly_read_app_stays_visible_next_to_a_healthy_one() {
        // One item answered on the hidden side, another timed out: its side is unknown.
        let apps = [
            item("com.example.healthy", 100.0),
            item("com.example.shown", 900.0),
            partial(Some("com.example.partial"), vec![frame(100.0, 2.0)]),
        ];
        let hold = allow_list(&apps, Some(&geo(500.0)), OWN).unwrap();
        assert_eq!(
            hold.bundles,
            ["com.example.partial", "com.example.shown", OWN]
        );
    }

    #[test]
    fn a_partly_read_app_without_a_name_refuses() {
        let healthy = item("com.example.healthy", 900.0);
        let child_failed = partial(None, vec![frame(100.0, 2.0)]);
        assert_eq!(
            allow_list(&[healthy.clone(), child_failed], Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedPartialRead)
        );
        let parent_failed = partial(None, vec![]);
        assert_eq!(
            allow_list(&[healthy.clone(), parent_failed], Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedPartialRead)
        );
        let empty_name = partial(Some(""), vec![]);
        assert_eq!(
            allow_list(&[healthy, empty_name], Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedPartialRead)
        );
    }

    #[test]
    fn an_unanswered_background_only_process_without_a_name_is_ignored() {
        // Regression: on macOS 27, background-only processes such as `universalaccessd` or a
        // `node` server have no bundle id and answer every Accessibility read with
        // `CannotComplete`. Counting them as partly read refused native hiding on every collapse.
        let healthy = item("com.example.healthy", 900.0);
        let daemon = AppRead {
            background_only: true,
            refused: true,
            ..partial(None, vec![])
        };
        // A named helper that macOS does not resolve (a browser's plugin process) is not kept
        // either, so it cannot fail the copy check.
        let helper = AppRead {
            background_only: true,
            refused: true,
            resolved: None,
            ..partial(Some("com.example.helper"), vec![])
        };
        let hold = allow_list(
            &[healthy.clone(), daemon, helper.clone(), helper],
            Some(&geo(500.0)),
            OWN,
        )
        .unwrap();
        assert_eq!(hold.bundles, ["com.example.healthy", OWN]);
        // An app that may own status items still refuses when unnamed and unread.
        assert_eq!(
            allow_list(
                &[healthy.clone(), partial(None, vec![])],
                Some(&geo(500.0)),
                OWN
            ),
            Err(Refusal::UnnamedPartialRead)
        );
        // Review A-3: a background-only process that timed out (hung) or failed in another way
        // may still own an item, so it refuses like any other unread app.
        let hung = AppRead {
            background_only: true,
            ..partial(None, vec![])
        };
        assert_eq!(
            allow_list(&[healthy.clone(), hung], Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedPartialRead)
        );
        // Refusing at once only counts for a background-only process.
        let regular = AppRead {
            refused: true,
            ..partial(None, vec![])
        };
        assert_eq!(
            allow_list(&[healthy.clone(), regular], Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedPartialRead)
        );
        // A background-only process with an item it could read is judged by that item.
        let with_item = AppRead {
            background_only: true,
            ..partial(None, vec![frame(900.0, 2.0)])
        };
        assert_eq!(
            allow_list(&[healthy, with_item], Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedPartialRead)
        );
    }

    #[test]
    fn apps_without_items_are_ignored() {
        let none = AppRead {
            bundle: Some("com.example.none".to_owned()),
            path: None,
            resolved: None,
            frames: vec![],
            complete: true,
            background_only: false,
            refused: false,
        };
        let hold = allow_list(
            &[item("com.example.left", 1.0), none],
            Some(&geo(500.0)),
            OWN,
        );
        assert_eq!(hold.unwrap().bundles, [OWN]);
    }

    #[test]
    fn a_visible_app_outside_applications_refuses() {
        // Measured: macOS hides an allowed app that runs outside /Applications.
        for path in [
            Some("/Users/someone/Applications/Tool.app"),
            Some("/tmp/Tool.app"),
            Some("/Applications/../tmp/Tool.app"),
            Some("/Applications/./../tmp/Tool.app"),
            Some("/ApplicationsX/Tool.app"),
            Some("/Applications.evil/Tool.app"),
            Some("/Systemic/Tool.app"),
            Some("Applications/Tool.app"),
            Some("/Applications"),
            None,
        ] {
            let mut tool = item("com.example.tool", 900.0);
            tool.path = path.map(str::to_owned);
            tool.resolved = tool.path.clone();
            assert_eq!(
                allow_list(&[tool.clone()], Some(&geo(500.0)), OWN),
                Err(Refusal::VisibleAppOutsideApplications),
                "{path:?}"
            );
            // Partly read apps are kept visible, so the same rule applies.
            tool.complete = false;
            assert_eq!(
                allow_list(&[item("com.example.a", 1.0), tool], Some(&geo(500.0)), OWN),
                Err(Refusal::VisibleAppOutsideApplications)
            );
        }
    }

    #[test]
    fn an_app_without_items_only_counts_as_another_copy() {
        // An app whose first read says it has no extras menu bar arrives complete and empty.
        let empty = |bundle: &str, path: &str| AppRead {
            bundle: Some(bundle.to_owned()),
            path: Some(path.to_owned()),
            resolved: None,
            frames: Vec::new(),
            complete: true,
            background_only: false,
            refused: false,
        };
        let tool = item("com.example.tool", 900.0);
        let copy = empty("com.example.tool", "/Users/someone/Tools/Tool.app");
        assert_eq!(
            allow_list(&[tool.clone(), copy], Some(&geo(500.0)), OWN),
            Err(Refusal::AmbiguousAppCopy)
        );
        let finder = empty(
            "com.apple.finder",
            "/System/Library/CoreServices/Finder.app",
        );
        let hold = allow_list(&[tool, finder], Some(&geo(500.0)), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.tool", OWN]);
    }

    #[test]
    fn two_running_copies_of_a_visible_app_refuse() {
        let tool = item("com.example.tool", 900.0);
        let mut copy = item("com.example.tool", 100.0);
        copy.path = Some("/Applications/Old/Tool.app".to_owned());
        assert_eq!(
            allow_list(&[tool.clone(), copy], Some(&geo(500.0)), OWN),
            Err(Refusal::AmbiguousAppCopy)
        );
        // The same copy seen twice is not ambiguous.
        let hold = allow_list(&[tool.clone(), tool], Some(&geo(500.0)), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.tool", OWN]);
    }

    #[test]
    fn a_copy_that_macos_does_not_resolve_for_its_bundle_refuses() {
        for resolved in [
            Some("/Applications/Other/Tool.app"),
            Some("/Users/someone/Applications/com.example.tool.app"),
            None,
        ] {
            let mut tool = item("com.example.tool", 900.0);
            tool.resolved = resolved.map(str::to_owned);
            assert_eq!(
                allow_list(&[tool], Some(&geo(500.0)), OWN),
                Err(Refusal::AmbiguousAppCopy),
                "{resolved:?}"
            );
        }
        // A trailing slash is the same copy.
        let mut tool = item("com.example.tool", 900.0);
        tool.resolved = Some("/Applications/com.example.tool.app/".to_owned());
        assert!(allow_list(&[tool], Some(&geo(500.0)), OWN).is_ok());
    }

    #[test]
    fn a_symlink_in_applications_resolved_elsewhere_refuses() {
        // The platform resolves symlinks: a link in /Applications to a copy elsewhere reaches
        // core as the target path.
        let mut tool = item("com.example.tool", 900.0);
        tool.path = Some("/Users/someone/Tools/Tool.app".to_owned());
        tool.resolved = Some("/Users/someone/Tools/Tool.app".to_owned());
        assert_eq!(
            allow_list(&[tool.clone()], Some(&geo(500.0)), OWN),
            Err(Refusal::VisibleAppOutsideApplications)
        );
        // Running copy resolved through the link, system copy not (or the other way round).
        tool.path = Some("/Applications/com.example.tool.app".to_owned());
        assert_eq!(
            allow_list(&[tool], Some(&geo(500.0)), OWN),
            Err(Refusal::AmbiguousAppCopy)
        );
    }

    #[test]
    fn a_hidden_app_outside_applications_is_fine() {
        let mut tool = item("com.example.tool", 100.0);
        tool.path = Some("/Users/someone/Applications/Tool.app".to_owned());
        assert_eq!(
            allow_list(&[tool], Some(&geo(500.0)), OWN).unwrap().bundles,
            [OWN]
        );
    }

    #[test]
    fn visible_apps_in_applications_or_from_macos_are_fine() {
        let mut nested = item("com.example.helper", 900.0);
        nested.path = Some("/Applications/Tool.app/Contents/Library/Helper.app".to_owned());
        nested.resolved.clone_from(&nested.path);
        let mut apple = item("com.apple.TextInputMenuAgent", 900.0);
        apple.path = Some("/System/Library/CoreServices/TextInputMenuAgent.app".to_owned());
        let hold = allow_list(&[nested, apple], Some(&geo(500.0)), OWN).unwrap();
        assert_eq!(
            hold.bundles,
            ["com.apple.TextInputMenuAgent", "com.example.helper", OWN]
        );
    }

    #[test]
    fn system_items_are_never_hidden_by_default() {
        let items = [
            item("com.apple.controlcenter", 100.0),
            item("com.apple.systemuiserver", 900.0),
        ];
        let hold = allow_list(&items, Some(&geo(500.0)), OWN).unwrap();
        assert!(hold.bundles.contains(&"com.apple.controlcenter".to_owned()));
        assert!(
            hold.bundles
                .contains(&"com.apple.systemuiserver".to_owned())
        );
        assert!(
            SYSTEM_ITEMS
                .clone()
                .all(|id| hold.system_items.contains(&id))
        );
    }

    #[test]
    fn an_app_with_several_items_is_visible_if_any_item_is() {
        let items = [
            item("com.example.multi", 100.0),
            item("com.example.multi", 900.0),
        ];
        let hold = allow_list(&items, Some(&geo(500.0)), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.multi", OWN]);
        assert_eq!(split_apps(&items, Some(&geo(500.0))), 1);
    }

    #[test]
    fn counts_each_split_app_once_and_ignores_system_and_whole_apps() {
        let items = [
            item("com.example.a", 100.0),
            item("com.example.a", 120.0),
            item("com.example.a", 900.0),
            item("com.example.b", 100.0),
            item("com.apple.controlcenter", 100.0),
            item("com.apple.controlcenter", 900.0),
        ];
        assert_eq!(split_apps(&items, Some(&geo(500.0))), 1);
    }

    #[test]
    fn duplicates_collapse_so_equal_choices_compare_equal() {
        let one = allow_list(
            &[item("com.example.b", 900.0), item("com.example.a", 950.0)],
            Some(&geo(500.0)),
            OWN,
        );
        let other = allow_list(
            &[
                item("com.example.a", 900.0),
                item("com.example.b", 910.0),
                item("com.example.a", 990.0),
            ],
            Some(&geo(500.0)),
            OWN,
        );
        assert_eq!(one, other);
    }

    #[test]
    fn refuses_when_a_visible_item_cannot_be_named() {
        let items = [AppRead {
            bundle: None,
            path: None,
            resolved: None,
            frames: vec![frame(900.0, 2.0)],
            complete: true,
            background_only: false,
            refused: false,
        }];
        assert_eq!(
            allow_list(&items, Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedVisibleItem)
        );
        let empty = [item("", 900.0)];
        assert_eq!(
            allow_list(&empty, Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedVisibleItem)
        );
        let control = [item("com.example\u{0}evil", 900.0)];
        assert_eq!(
            allow_list(&control, Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedVisibleItem)
        );
        let long = [item(&"a".repeat(300), 900.0)];
        assert_eq!(
            allow_list(&long, Some(&geo(500.0)), OWN),
            Err(Refusal::UnnamedVisibleItem)
        );
    }

    #[test]
    fn unnamed_items_on_the_hidden_side_are_simply_hidden() {
        let items = [AppRead {
            bundle: None,
            path: None,
            resolved: None,
            frames: vec![frame(100.0, 2.0)],
            complete: true,
            background_only: false,
            refused: false,
        }];
        assert_eq!(
            allow_list(&items, Some(&geo(500.0)), OWN).unwrap().bundles,
            [OWN]
        );
    }

    #[test]
    fn refuses_unknown_geometry() {
        let items = [item("com.example.a", 1.0)];
        assert_eq!(allow_list(&items, None, OWN), Err(Refusal::InvalidBoundary));
        let mut nan = geo(500.0);
        nan.separator.x = f64::NAN;
        assert_eq!(
            allow_list(&items, Some(&nan), OWN),
            Err(Refusal::InvalidBoundary)
        );
        let mut no_bars = geo(500.0);
        no_bars.bars.clear();
        assert_eq!(
            allow_list(&items, Some(&no_bars), OWN),
            Err(Refusal::InvalidBoundary)
        );
        let mut infinite_bar = geo(500.0);
        infinite_bar.bars.push(bar(f64::INFINITY, 0.0, 10.0));
        assert_eq!(
            allow_list(&items, Some(&infinite_bar), OWN),
            Err(Refusal::InvalidBoundary)
        );
        assert_eq!(
            allow_list(&[item("com.example.a", f64::NAN)], Some(&geo(500.0)), OWN),
            Err(Refusal::InvalidPosition)
        );
        assert_eq!(
            allow_list(&items, Some(&geo(500.0)), ""),
            Err(Refusal::InvalidOwnBundle)
        );
    }

    #[test]
    fn a_separator_off_every_bar_is_refused() {
        let mut lost = geo(500.0);
        lost.separator.y = 400.0;
        assert_eq!(
            allow_list(&[item("com.example.a", 1.0)], Some(&lost), OWN),
            Err(Refusal::InvalidBoundary)
        );
    }

    #[test]
    fn an_item_off_every_bar_keeps_everything_shown() {
        let items = [
            item("com.example.a", 900.0),
            item_at("com.example.b", 100.0, 400.0),
        ];
        assert_eq!(
            allow_list(&items, Some(&geo(500.0)), OWN),
            Err(Refusal::ItemOffBar)
        );
    }

    #[test]
    fn an_item_parked_in_the_body_of_a_screen_has_no_side() {
        // Measured on macOS 27: a status item that macOS does not show (its app hides it, or it is
        // turned off in System Settings) is parked at the bottom-left corner of the screen, at
        // (7, 1317) on a 2056x1329 pt display. It is in no menu bar, and refusing because of it
        // stopped native hiding on every collapse.
        let mut geometry = geo(500.0);
        geometry.screens = vec![Rect {
            x: 0.0,
            y: 0.0,
            width: 2056.0,
            height: 1329.0,
        }];
        let items = [
            item("com.example.shown", 900.0),
            item("com.example.hidden", 100.0),
            AppRead {
                frames: vec![Rect {
                    x: 7.0,
                    y: 1317.0,
                    width: 24.0,
                    height: 24.0,
                }],
                ..item("com.example.parked", 0.0)
            },
        ];
        let hold = allow_list(&items, Some(&geometry), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.shown", OWN]);
        // Outside every known screen, the side stays unknown.
        let lost = [
            item("com.example.shown", 900.0),
            item_at("com.example.lost", 100.0, 2000.0),
        ];
        assert_eq!(
            allow_list(&lost, Some(&geometry), OWN),
            Err(Refusal::ItemOffBar)
        );
    }

    fn parked_at(bundle: &str, x: f64, y: f64) -> AppRead {
        AppRead {
            frames: vec![Rect {
                x,
                y,
                width: 24.0,
                height: 24.0,
            }],
            ..item(bundle, 0.0)
        }
    }

    #[test]
    fn only_an_item_at_the_bottom_edge_of_a_screen_counts_as_parked() {
        // Review A-1: anything else off the bars (an item being dragged or animated, a bar taller
        // than measured, another manager drawing items below the bar) keeps its side unknown.
        let mut geometry = geo(500.0);
        geometry.screens = vec![Rect {
            x: 0.0,
            y: 0.0,
            width: 2056.0,
            height: 1329.0,
        }];
        let shown = item("com.example.shown", 900.0);
        for y in [30.0, 600.0, 1290.0] {
            assert_eq!(
                allow_list(
                    &[shown.clone(), parked_at("com.example.odd", 7.0, y)],
                    Some(&geometry),
                    OWN
                ),
                Err(Refusal::ItemOffBar),
                "{y}"
            );
        }
        // Overlapping the bar, with the center below it, is not parked either.
        assert_eq!(
            allow_list(
                &[shown.clone(), parked_at("com.example.odd", 7.0, 20.0)],
                Some(&geometry),
                OWN
            ),
            Err(Refusal::ItemOffBar)
        );
        assert!(
            allow_list(
                &[shown, parked_at("com.example.parked", 7.0, 1317.0)],
                Some(&geometry),
                OWN
            )
            .is_ok()
        );
    }

    #[test]
    fn an_item_parked_on_an_external_display_is_ignored_and_its_bar_still_counts() {
        let mut geometry = with_external(bar(1512.0, 0.0, 2560.0));
        geometry.screens = vec![
            Rect {
                x: 0.0,
                y: 0.0,
                width: 1512.0,
                height: 982.0,
            },
            Rect {
                x: 1512.0,
                y: 0.0,
                width: 2560.0,
                height: 1440.0,
            },
        ];
        let items = [
            item_at("com.example.external", 2000.0, 2.0),
            item("com.example.hidden", 100.0),
            parked_at("com.example.parked", 1519.0, 1428.0),
        ];
        let hold = allow_list(&items, Some(&geometry), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.external", OWN]);
        let lost = [
            item_at("com.example.external", 2000.0, 2.0),
            parked_at("com.example.odd", 1519.0, 700.0),
        ];
        assert_eq!(
            allow_list(&lost, Some(&geometry), OWN),
            Err(Refusal::ItemOffBar)
        );
    }

    /// Built-in display at the origin, 1512 points wide, with the separator at 800.
    fn with_external(external: Rect) -> Geometry {
        Geometry {
            bars: vec![bar(0.0, 0.0, 1512.0), external],
            screens: Vec::new(),
            separator: Rect {
                x: 800.0,
                y: 0.0,
                width: 10.0,
                height: 24.0,
            },
        }
    }

    #[test]
    fn items_on_an_external_display_on_the_left_stay_visible() {
        let geometry = with_external(bar(-1920.0, 0.0, 1920.0));
        let items = [
            // Numerically left of the separator, but on another bar.
            item_at("com.example.external", -300.0, 2.0),
            item("com.example.hidden", 100.0),
            item("com.example.shown", 900.0),
        ];
        let hold = allow_list(&items, Some(&geometry), OWN).unwrap();
        assert_eq!(
            hold.bundles,
            ["com.example.external", "com.example.shown", OWN]
        );
    }

    #[test]
    fn items_on_an_external_display_on_the_right_stay_visible() {
        let geometry = with_external(bar(1512.0, 0.0, 2560.0));
        let items = [
            item_at("com.example.external", 2000.0, 2.0),
            item("com.example.hidden", 100.0),
        ];
        let hold = allow_list(&items, Some(&geometry), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.external", OWN]);
    }

    #[test]
    fn with_the_separator_on_the_right_display_the_left_one_stays_visible() {
        let mut geometry = with_external(bar(1512.0, 0.0, 2560.0));
        geometry.separator.x = 2200.0;
        let items = [
            item("com.example.builtin", 1200.0),
            item_at("com.example.hidden", 2000.0, 2.0),
            item_at("com.example.shown", 2300.0, 2.0),
        ];
        let hold = allow_list(&items, Some(&geometry), OWN).unwrap();
        assert_eq!(
            hold.bundles,
            ["com.example.builtin", "com.example.shown", OWN]
        );
    }

    #[test]
    fn items_on_an_external_display_above_stay_visible() {
        let geometry = with_external(bar(0.0, -1080.0, 1920.0));
        // Same x as a hidden item on the built-in bar, different y.
        let items = [
            item_at("com.example.above", 100.0, -1078.0),
            item("com.example.hidden", 100.0),
        ];
        let hold = allow_list(&items, Some(&geometry), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.above", OWN]);
    }

    #[test]
    fn an_app_hidden_on_one_bar_but_shown_on_another_stays_visible() {
        let geometry = with_external(bar(-1920.0, 0.0, 1920.0));
        let items = [
            item("com.example.both", 100.0),
            item_at("com.example.both", -300.0, 2.0),
        ];
        let hold = allow_list(&items, Some(&geometry), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.both", OWN]);
        assert_eq!(split_apps(&items, Some(&geometry)), 1);
    }

    #[test]
    fn negative_coordinates_with_the_separator_on_the_left_display_work() {
        let geometry = Geometry {
            bars: vec![bar(-2560.0, 0.0, 2560.0), bar(0.0, 0.0, 1512.0)],
            screens: Vec::new(),
            separator: Rect {
                x: -1000.0,
                y: 0.0,
                width: 10.0,
                height: 24.0,
            },
        };
        let items = [
            item("com.example.left", -2400.0),
            item("com.example.right", -300.0),
        ];
        let hold = allow_list(&items, Some(&geometry), OWN).unwrap();
        assert_eq!(hold.bundles, ["com.example.right", OWN]);
    }

    #[test]
    fn the_arrangement_must_match_to_reuse_a_list() {
        let held = with_external(bar(-1920.0, 0.0, 1920.0));
        assert!(arrangement_matches(&held, Some(&held)));
        // The separator moved within its bar: still the same arrangement.
        let mut shifted = held.clone();
        shifted.separator.x = 700.0;
        assert!(arrangement_matches(&held, Some(&shifted)));
        // Space change: the separator now shows on the other display.
        let mut space = held.clone();
        space.separator.x = -500.0;
        assert!(!arrangement_matches(&held, Some(&space)));
        // A display moved from the left to above.
        let moved = with_external(bar(0.0, -1080.0, 1920.0));
        assert!(!arrangement_matches(&held, Some(&moved)));
        // A display was unplugged.
        assert!(!arrangement_matches(&held, Some(&geo(800.0))));
        assert!(!arrangement_matches(&held, None));
    }

    #[test]
    fn the_controller_reports_whether_the_held_arrangement_still_matches() {
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        let other = with_external(bar(-1920.0, 0.0, 1920.0));
        assert!(!controller.can_reapply(Change::Displays, Some(&other)));
        assert!(!controller.can_reapply(Change::Displays, None));
    }

    #[test]
    fn a_space_change_never_reuses_the_list_even_on_the_same_geometry() {
        let held = with_external(bar(-1920.0, 0.0, 1920.0));
        assert!(can_reapply(Change::Displays, &held, Some(&held)));
        // Another Space can show other apps at other positions behind identical rectangles.
        assert!(!can_reapply(Change::Space, &held, Some(&held)));
        assert!(!can_reapply(Change::Space, &geo(500.0), Some(&geo(500.0))));
        assert!(!can_reapply(Change::Displays, &held, Some(&geo(500.0))));
    }

    #[test]
    fn the_controller_expands_on_a_space_change_with_the_same_geometry() {
        let mut controller = Controller::new(FakeEngine::default());
        assert!(!controller.can_reapply(Change::Displays, Some(&geo(500.0))));
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        assert!(controller.can_reapply(Change::Displays, Some(&geo(500.0))));
        assert!(!controller.can_reapply(Change::Space, Some(&geo(500.0))));
    }

    #[test]
    fn only_the_resolved_copy_in_applications_qualifies() {
        let app = "/Applications/Pinscher.app";
        assert!(is_in_applications(app, Some(app)));
        assert!(is_in_applications(app, Some("/Applications/Pinscher.app/")));
        let nested = "/Applications/Utilities/Pinscher.app";
        assert!(is_in_applications(nested, Some(nested)));
        // Measured: ~/Applications and other folders hide even allowed apps.
        let home = "/Users/someone/Applications/Pinscher.app";
        assert!(!is_in_applications(home, Some(home)));
        let downloads = "/Users/someone/Downloads/Pinscher.app";
        assert!(!is_in_applications(downloads, Some(downloads)));
        // macOS resolves the bundle id to another copy.
        assert!(!is_in_applications(app, Some(home)));
        assert!(!is_in_applications(app, None));
        assert!(!is_in_applications(
            "/Applications/../tmp/Pinscher.app",
            Some("/Applications/../tmp/Pinscher.app")
        ));
        assert!(!is_in_applications(
            "/repo/target/debug",
            Some("/repo/target/debug")
        ));
        assert!(!is_in_applications(
            "/ApplicationsX/Pinscher.app",
            Some("/ApplicationsX/Pinscher.app")
        ));
    }

    #[test]
    fn dirty_start_skips_hiding_and_native_mode_once() {
        assert_eq!(
            startup(true, true),
            Startup {
                hide_on_launch: false,
                block_native: true
            }
        );
        assert_eq!(
            startup(false, true),
            Startup {
                hide_on_launch: true,
                block_native: false
            }
        );
        assert!(!startup(false, false).hide_on_launch);
    }

    #[derive(Debug, Default)]
    #[allow(clippy::struct_excessive_bools)]
    struct FakeEngine {
        unavailable: bool,
        fail_activate: bool,
        fail_release: bool,
        fail_persist: bool,
        active: Vec<u64>,
        released: Vec<u64>,
        activations: Vec<(u64, Hold)>,
        marker: bool,
        /// Whether the marker was written before each activation.
        marked_before_activation: Vec<bool>,
    }

    fn now() -> Instant {
        Instant::now()
    }

    impl VisibilityEngine for FakeEngine {
        fn is_available(&self) -> bool {
            !self.unavailable
        }
        fn activate(&mut self, generation: u64, hold: &Hold) -> Result<(), EngineError> {
            if self.fail_activate {
                return Err(EngineError::Rejected);
            }
            self.marked_before_activation.push(self.marker);
            self.active.push(generation);
            self.activations.push((generation, hold.clone()));
            Ok(())
        }
        fn release(&mut self, generation: u64) -> Result<(), EngineError> {
            self.released.push(generation);
            if self.fail_release {
                // macOS was not told: the restriction stays active.
                return Err(EngineError::Failed);
            }
            self.active.retain(|active| *active != generation);
            Ok(())
        }
        fn persist(&mut self, holding: bool) -> Result<(), EngineError> {
            if self.fail_persist {
                return Err(EngineError::Persist);
            }
            self.marker = holding;
            Ok(())
        }
    }

    fn hold_of(bundles: &[&str]) -> Hold {
        Hold {
            system_items: SYSTEM_ITEMS.collect(),
            bundles: bundles.iter().map(|b| (*b).to_owned()).collect(),
        }
    }

    #[test]
    fn hold_then_result_then_release() {
        let mut controller = Controller::new(FakeEngine::default());
        assert_eq!(
            controller.hold(hold_of(&[OWN]), geo(500.0), now()),
            Outcome::Pending
        );
        assert!(controller.is_holding());
        assert_eq!(controller.on_result(1, Ok(())), Outcome::Held);
        assert_eq!(
            controller.hold(hold_of(&[OWN]), geo(500.0), now()),
            Outcome::Unchanged
        );
        assert_eq!(controller.release(), Outcome::Released);
        assert!(!controller.is_holding());
        assert_eq!(controller.engine().active.len(), 0);
        assert_eq!(controller.release(), Outcome::Unchanged);
    }

    #[test]
    fn unavailable_engine_fails_open() {
        let mut controller = Controller::new(FakeEngine {
            unavailable: true,
            ..FakeEngine::default()
        });
        assert_eq!(
            controller.hold(hold_of(&[OWN]), geo(500.0), now()),
            Outcome::FailedOpen(EngineError::Unavailable)
        );
        assert!(!controller.is_holding());
        assert_eq!(controller.engine().activations.len(), 0);
    }

    #[test]
    fn activation_error_fails_open_and_keeps_nothing() {
        let mut controller = Controller::new(FakeEngine {
            fail_activate: true,
            ..FakeEngine::default()
        });
        assert_eq!(
            controller.hold(hold_of(&[OWN]), geo(500.0), now()),
            Outcome::FailedOpen(EngineError::Rejected)
        );
        assert!(!controller.is_holding());
    }

    #[test]
    fn asynchronous_error_fails_open() {
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        assert_eq!(
            controller.on_result(1, Err(EngineError::Failed)),
            Outcome::FailedOpen(EngineError::Failed)
        );
        assert!(!controller.is_holding());
        assert_eq!(controller.engine().active.len(), 0);
    }

    #[test]
    fn a_failed_release_keeps_the_restriction_and_the_marker_until_confirmed() {
        let mut controller = Controller::new(FakeEngine {
            fail_release: true,
            ..FakeEngine::default()
        });
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        controller.on_result(1, Ok(()));
        assert_eq!(
            controller.release(),
            Outcome::ReleaseFailed(EngineError::Failed)
        );
        assert!(controller.is_holding());
        assert!(controller.engine().marker);
        assert_eq!(controller.engine().active, [1]);
        // Still failing: nothing changes.
        assert_eq!(controller.tick(now()), Outcome::Unchanged);
        assert!(controller.engine().marker);
        // The retry on the next tick succeeds.
        controller.engine.fail_release = false;
        assert_eq!(controller.tick(now()), Outcome::Released);
        assert!(!controller.is_holding());
        assert!(!controller.engine().marker);
        assert_eq!(controller.engine().active.len(), 0);
    }

    #[test]
    fn a_failure_that_cannot_release_keeps_the_marker() {
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        controller.engine.fail_release = true;
        assert_eq!(
            controller.on_result(1, Err(EngineError::Failed)),
            Outcome::ReleaseFailed(EngineError::Failed)
        );
        assert!(controller.is_holding());
        assert!(controller.engine().marker);
    }

    #[test]
    fn the_marker_is_written_before_activating_and_cleared_after_release() {
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        assert_eq!(controller.engine().marked_before_activation, [true]);
        controller.on_result(1, Ok(()));
        assert!(controller.engine().marker);
        assert_eq!(controller.release(), Outcome::Released);
        assert!(!controller.engine().marker);
    }

    #[test]
    fn a_refused_marker_write_never_activates() {
        let mut controller = Controller::new(FakeEngine {
            fail_persist: true,
            ..FakeEngine::default()
        });
        assert_eq!(
            controller.hold(hold_of(&[OWN]), geo(500.0), now()),
            Outcome::FailedOpen(EngineError::Persist)
        );
        assert_eq!(controller.engine().activations.len(), 0);
        assert!(!controller.is_holding());
    }

    #[test]
    fn a_missing_callback_fails_open_after_the_deadline() {
        let start = now();
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), start);
        assert_eq!(
            controller.tick(start + Duration::from_secs(1)),
            Outcome::Unchanged
        );
        assert_eq!(
            controller.tick(start + ACTIVATION_DEADLINE),
            Outcome::FailedOpen(EngineError::Timeout)
        );
        assert!(!controller.is_holding());
        assert_eq!(controller.engine().active.len(), 0);
        assert!(!controller.engine().marker);
        // A callback that arrives after all is released at once.
        assert_eq!(controller.on_result(1, Ok(())), Outcome::Unchanged);
        assert!(controller.engine().released.contains(&1));
    }

    #[test]
    fn a_swap_without_callback_releases_the_previous_hold_too() {
        let start = now();
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), start);
        controller.on_result(1, Ok(()));
        controller.reapply(start);
        assert_eq!(controller.engine().active, [1, 2]);
        assert_eq!(
            controller.tick(start + ACTIVATION_DEADLINE),
            Outcome::FailedOpen(EngineError::Timeout)
        );
        assert_eq!(controller.engine().active.len(), 0);
    }

    #[test]
    fn a_held_restriction_has_no_deadline() {
        let start = now();
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), start);
        controller.on_result(1, Ok(()));
        assert_eq!(
            controller.tick(start + ACTIVATION_DEADLINE * 10),
            Outcome::Unchanged
        );
        assert!(controller.is_holding());
    }

    #[test]
    fn a_late_success_after_expanding_is_released_at_once() {
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        assert_eq!(controller.release(), Outcome::Released);
        assert_eq!(controller.on_result(1, Ok(())), Outcome::Unchanged);
        assert!(!controller.is_holding());
        assert_eq!(controller.engine().released, [1, 1]);
    }

    #[test]
    fn a_newer_wish_supersedes_a_pending_one() {
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        assert_eq!(
            controller.hold(hold_of(&["com.example.a", OWN]), geo(500.0), now()),
            Outcome::Pending
        );
        assert_eq!(controller.engine().released, [1]);
        assert_eq!(controller.on_result(1, Ok(())), Outcome::Unchanged);
        assert_eq!(controller.on_result(2, Ok(())), Outcome::Held);
        assert_eq!(controller.engine().active, [2]);
    }

    #[test]
    fn reapply_swaps_restrictions_after_the_new_one_lands() {
        let mut controller = Controller::new(FakeEngine::default());
        assert_eq!(controller.reapply(now()), Outcome::Unchanged);
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        controller.on_result(1, Ok(()));
        assert_eq!(controller.reapply(now()), Outcome::Pending);
        // The old restriction stays until the new one is active: no flash of hidden icons.
        assert_eq!(controller.engine().active, [1, 2]);
        assert_eq!(controller.on_result(2, Ok(())), Outcome::Held);
        assert_eq!(controller.engine().active, [2]);
        assert_eq!(controller.engine().activations[1].1, hold_of(&[OWN]));
    }

    #[test]
    fn a_failed_reapply_releases_the_old_restriction_too() {
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        controller.on_result(1, Ok(()));
        controller.reapply(now());
        assert_eq!(
            controller.on_result(2, Err(EngineError::Failed)),
            Outcome::FailedOpen(EngineError::Failed)
        );
        assert_eq!(controller.engine().active.len(), 0);
    }

    #[test]
    fn a_stale_error_changes_nothing() {
        let mut controller = Controller::new(FakeEngine::default());
        controller.hold(hold_of(&[OWN]), geo(500.0), now());
        controller.on_result(1, Ok(()));
        assert_eq!(
            controller.on_result(7, Err(EngineError::Failed)),
            Outcome::Unchanged
        );
        assert!(controller.is_holding());
    }
}
