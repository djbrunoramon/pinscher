//! Reads and presses other apps' menu bar items through Accessibility.
//!
//! AX objects stay in this adapter; callers receive only core items and system error codes.

use crate::core::layout::{RawItem, Rect};
use crate::core::native_visibility::AppRead;
use crate::platform::permissions;
use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFRetained, CFString, CFType, CGPoint, CGSize};
use objc2_foundation::NSString;
use std::ptr::NonNull;

/// The Accessibility error code returned by a press operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PressError {
    pub code: AXError,
}

/// Status items of other running apps. Never requests permission.
#[must_use]
pub fn items() -> Vec<RawItem> {
    if !permissions::granted().accessibility {
        return Vec::new();
    }
    let own_pid = i32::try_from(std::process::id()).unwrap_or_default();
    let mut items = Vec::new();
    for app in NSWorkspace::sharedWorkspace().runningApplications() {
        let owner_pid = app.processIdentifier();
        if owner_pid == own_pid {
            continue;
        }
        let Ok(children) = children(owner_pid) else {
            continue;
        };
        let owner = app
            .bundleIdentifier()
            .or_else(|| app.localizedName())
            .map(|name| name.to_string())
            .unwrap_or_default();
        for child in children {
            let Some(frame) = frame(&child) else {
                continue;
            };
            items.push(RawItem {
                owner_pid,
                owner: owner.clone(),
                title: title(&child),
                frame,
            });
        }
    }
    items
}

/// Every other running app with its bundle id (or none), bundle path and status items, for native
/// hiding. An app whose first read says it has no extras menu bar comes back complete with no
/// items, so a second copy of a visible app is still seen. An app that did not answer (timeout,
/// or any error once its extras menu bar was found), or that has an item whose frame could not be
/// read, comes back incomplete. Never requests permission. Bundle ids and paths only feed the
/// allow-list and are never logged.
#[must_use]
pub fn app_items() -> Vec<AppRead> {
    let mut apps = Vec::new();
    if !permissions::granted().accessibility {
        return apps;
    }
    let own_pid = i32::try_from(std::process::id()).unwrap_or_default();
    for app in NSWorkspace::sharedWorkspace().runningApplications() {
        let owner_pid = app.processIdentifier();
        if owner_pid == own_pid {
            continue;
        }
        let bundle = app.bundleIdentifier().map(|id| id.to_string());
        let path = canonical(
            app.bundleURL()
                .and_then(|url| url.path())
                .map(|p| p.to_string()),
        );
        apps.push(AppRead {
            background_only: background_only(app.activationPolicy()),
            ..app_read(&Ax, &ax_app(owner_pid), bundle, path, resolved_path)
        });
    }
    apps
}

/// Finds the same title within four points of `x` and presses the closest item.
///
/// # Errors
/// Returns an AX error code if access is denied, the item disappeared or pressing failed.
pub fn press(owner_pid: i32, title: &str, x: f64) -> Result<(), PressError> {
    if !permissions::granted().accessibility {
        return Err(PressError {
            code: AXError::APIDisabled,
        });
    }
    if owner_pid <= 0 || !x.is_finite() {
        return Err(PressError {
            code: AXError::IllegalArgument,
        });
    }
    let children = children(owner_pid).map_err(|code| PressError { code })?;
    let child = children
        .into_iter()
        .filter_map(|child| {
            let distance = (frame(&child)?.x - x).abs();
            (distance <= 4.0 && self::title(&child) == title).then_some((child, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(child, _)| child)
        .ok_or(PressError {
            code: AXError::NoValue,
        })?;
    // SAFETY: `child` is a retained AXUIElement and AXPress is a standard AX action.
    let code = unsafe { child.perform_action(&CFString::from_str("AXPress")) };
    if code == AXError::Success {
        Ok(())
    } else {
        Err(PressError { code })
    }
}

/// Where macOS resolves `bundle` to, with symlinks resolved.
fn resolved_path(bundle: &str) -> Option<String> {
    let path = NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))?
        .path()?;
    canonical(Some(path.to_string()))
}

/// `path` with symlinks and `.`/`..` resolved, or `None` when it does not exist.
fn canonical(path: Option<String>) -> Option<String> {
    std::fs::canonicalize(path?)
        .ok()?
        .into_os_string()
        .into_string()
        .ok()
}

fn children(pid: i32) -> Result<Vec<CFRetained<AXUIElement>>, AXError> {
    let reads = extras_children(&Ax, &ax_app(pid)).map_err(ExtrasError::code)?;
    Ok(reads.into_iter().flatten().collect())
}

fn ax_app(pid: i32) -> CFRetained<AXUIElement> {
    // SAFETY: the pid comes from NSRunningApplication or is validated by `press`.
    unsafe { AXUIElement::new_application(pid) }
}

/// Why an app's extras menu bar could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExtrasError {
    /// The app has no extras menu bar: only the first read (`AXExtrasMenuBar`) can say so.
    Absent(AXError),
    /// A read failed, so the app may have items whose side is unknown.
    Failed(AXError),
    /// The first read failed with `CannotComplete` at once: the process has no Accessibility
    /// server. Still unread, so its side stays unknown unless it is background-only.
    Refused,
}

impl ExtrasError {
    fn code(self) -> AXError {
        match self {
            Self::Absent(code) | Self::Failed(code) => code,
            Self::Refused => AXError::CannotComplete,
        }
    }
}

/// The Accessibility reads behind [`app_read`], so tests can feed fake answers.
trait ExtrasSource {
    type Element;
    fn timeout(&self, element: &Self::Element) -> Result<(), AXError>;
    fn extras_bar(&self, app: &Self::Element) -> Result<Self::Element, AXError>;
    /// Every child of the bar; `None` for one that is not an AX element.
    fn children(&self, bar: &Self::Element) -> Result<Vec<Option<Self::Element>>, AXError>;
    fn frame(&self, element: &Self::Element) -> Option<Rect>;
    /// The clock used to tell an immediate refusal from a timeout.
    fn now(&self) -> std::time::Instant {
        std::time::Instant::now()
    }
}

/// The real Accessibility reads.
struct Ax;

impl ExtrasSource for Ax {
    type Element = CFRetained<AXUIElement>;

    fn timeout(&self, element: &Self::Element) -> Result<(), AXError> {
        timeout(element)
    }

    fn extras_bar(&self, app: &Self::Element) -> Result<Self::Element, AXError> {
        attribute(app, "AXExtrasMenuBar")?
            .downcast::<AXUIElement>()
            .map_err(|_| AXError::Failure)
    }

    fn children(&self, bar: &Self::Element) -> Result<Vec<Option<Self::Element>>, AXError> {
        let children = attribute(bar, "AXChildren")?
            .downcast::<CFArray>()
            .map_err(|_| AXError::Failure)?;
        // SAFETY: Accessibility attribute arrays contain CFTypes. Each child's AX type is checked
        // below before use; retaining them keeps them alive after the array is released.
        let children = unsafe { children.cast_unchecked::<CFType>() };
        Ok(children
            .iter()
            .map(|child| child.downcast::<AXUIElement>().ok())
            .collect())
    }

    fn frame(&self, element: &Self::Element) -> Option<Rect> {
        frame(element)
    }
}

/// Every child of the app's extras menu bar; `None` for one that is not an AX element or did not
/// accept a messaging timeout.
fn extras_children<S: ExtrasSource>(
    source: &S,
    app: &S::Element,
) -> Result<Vec<Option<S::Element>>, ExtrasError> {
    source.timeout(app).map_err(ExtrasError::Failed)?;
    let started = source.now();
    let extras = source.extras_bar(app).map_err(|code| match code {
        AXError::NoValue | AXError::AttributeUnsupported | AXError::NotImplemented => {
            ExtrasError::Absent(code)
        }
        AXError::CannotComplete if source.now().duration_since(started) < REFUSED_AT_ONCE => {
            ExtrasError::Refused
        }
        code => ExtrasError::Failed(code),
    })?;
    source.timeout(&extras).map_err(ExtrasError::Failed)?;
    let children = source.children(&extras).map_err(ExtrasError::Failed)?;
    Ok(children
        .into_iter()
        .map(|child| {
            let child = child?;
            source.timeout(&child).ok()?;
            Some(child)
        })
        .collect())
}

/// One app's read for native hiding: complete with no items when it has no extras menu bar,
/// incomplete when any read failed or an item's frame could not be read. Bundle id and path are
/// always kept, so the copy check sees every running copy.
fn app_read<S: ExtrasSource>(
    source: &S,
    app: &S::Element,
    bundle: Option<String>,
    path: Option<String>,
    resolve: impl Fn(&str) -> Option<String>,
) -> AppRead {
    let children = match extras_children(source, app) {
        Err(ExtrasError::Absent(_)) => {
            return AppRead {
                bundle,
                path,
                resolved: None,
                frames: Vec::new(),
                complete: true,
                background_only: false,
                refused: false,
            };
        }
        read => read,
    };
    // Only apps with an extras menu bar pay for asking macOS where their bundle id resolves.
    let resolved = bundle.as_deref().and_then(resolve);
    let children = match children {
        Ok(children) => children,
        Err(error) => {
            return AppRead {
                bundle,
                path,
                resolved,
                frames: Vec::new(),
                complete: false,
                background_only: false,
                refused: error == ExtrasError::Refused,
            };
        }
    };
    let frames: Vec<Option<Rect>> = children
        .iter()
        .map(|child| child.as_ref().and_then(|child| source.frame(child)))
        .collect();
    AppRead {
        bundle,
        path,
        resolved,
        complete: frames.iter().all(Option::is_some),
        frames: frames.into_iter().flatten().collect(),
        background_only: false,
        refused: false,
    }
}

/// A `CannotComplete` faster than this on the first read comes from a process with no
/// Accessibility server; a hung app takes the whole messaging timeout (0.25 s).
const REFUSED_AT_ONCE: std::time::Duration = std::time::Duration::from_millis(100);

/// Whether macOS runs the process as background-only (no Dock icon, no windows).
fn background_only(policy: NSApplicationActivationPolicy) -> bool {
    policy == NSApplicationActivationPolicy::Prohibited
}

fn timeout(element: &AXUIElement) -> Result<(), AXError> {
    // SAFETY: `element` is a valid AXUIElement and 0.25 is a positive timeout in seconds.
    let code = unsafe { element.set_messaging_timeout(0.25) };
    if code == AXError::Success {
        Ok(())
    } else {
        Err(code)
    }
}

fn attribute(element: &AXUIElement, name: &str) -> Result<CFRetained<CFType>, AXError> {
    let mut value = std::ptr::null();
    // SAFETY: `value` is a writable out pointer, and both inputs live through this call.
    let code = unsafe {
        element.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut value))
    };
    if code != AXError::Success {
        return Err(code);
    }
    let value = NonNull::new(value.cast_mut()).ok_or(AXError::NoValue)?;
    // SAFETY: the successful AX Copy function returned an owned (+1) CF object.
    Ok(unsafe { CFRetained::from_raw(value) })
}

fn title(element: &AXUIElement) -> String {
    ["AXTitle", "AXDescription", "AXIdentifier"]
        .into_iter()
        .find_map(|name| {
            let value = attribute(element, name).ok()?.downcast::<CFString>().ok()?;
            let value = value.to_string();
            (!value.is_empty()).then_some(value)
        })
        .unwrap_or_default()
}

fn frame(element: &AXUIElement) -> Option<Rect> {
    let position = attribute(element, "AXPosition")
        .ok()?
        .downcast::<AXValue>()
        .ok()?;
    let size = attribute(element, "AXSize")
        .ok()?
        .downcast::<AXValue>()
        .ok()?;
    let mut point = CGPoint::default();
    let mut dimensions = CGSize::default();
    // SAFETY: AXValue checks the requested type. Each out pointer has the correct size and
    // alignment for its requested CGPoint/CGSize and lives through the call.
    let valid = unsafe {
        position.value(AXValueType::CGPoint, NonNull::from(&mut point).cast())
            && size.value(AXValueType::CGSize, NonNull::from(&mut dimensions).cast())
    };
    (valid
        && [point.x, point.y, dimensions.width, dimensions.height]
            .iter()
            .all(|n| n.is_finite()))
    .then_some(Rect {
        x: point.x,
        y: point.y,
        width: dimensions.width,
        height: dimensions.height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One app's fake answers: the `AXExtrasMenuBar` read, then the `AXChildren` read.
    type FakeApp = (Result<(), AXError>, Result<Vec<Option<Rect>>, AXError>);

    struct FakeAx {
        apps: Vec<FakeApp>,
        /// How long the `AXExtrasMenuBar` read takes, as a hung app's timeout would.
        delay: std::time::Duration,
        /// Fake time spent so far; no real sleeping.
        spent: std::cell::Cell<std::time::Duration>,
    }

    #[derive(Debug, Clone)]
    enum Element {
        App(usize),
        Bar(usize),
        Item(Option<Rect>),
    }

    impl ExtrasSource for FakeAx {
        type Element = Element;

        fn timeout(&self, _element: &Element) -> Result<(), AXError> {
            Ok(())
        }

        fn extras_bar(&self, app: &Element) -> Result<Element, AXError> {
            let Element::App(index) = app else {
                return Err(AXError::Failure);
            };
            self.spent.set(self.spent.get() + self.delay);
            self.apps[*index].0.map(|()| Element::Bar(*index))
        }

        fn children(&self, bar: &Element) -> Result<Vec<Option<Element>>, AXError> {
            let Element::Bar(index) = bar else {
                return Err(AXError::Failure);
            };
            self.apps[*index]
                .1
                .clone()
                .map(|frames| frames.into_iter().map(|f| Some(Element::Item(f))).collect())
        }

        fn now(&self) -> std::time::Instant {
            // A fixed origin plus the fake time spent, so tests never depend on the real clock.
            static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            *ORIGIN.get_or_init(std::time::Instant::now) + self.spent.get()
        }

        fn frame(&self, element: &Element) -> Option<Rect> {
            match element {
                Element::Item(frame) => *frame,
                _ => None,
            }
        }
    }

    fn item() -> Rect {
        Rect {
            x: 100.0,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        }
    }

    fn reads(source: &FakeAx) -> Vec<AppRead> {
        (0..source.apps.len())
            .map(|index| {
                app_read(
                    source,
                    &Element::App(index),
                    Some(format!("com.example.app{index}")),
                    None,
                    |_| None,
                )
            })
            .collect()
    }

    #[test]
    fn a_missing_extras_bar_is_a_complete_read_without_items() {
        for code in [
            AXError::NoValue,
            AXError::AttributeUnsupported,
            AXError::NotImplemented,
        ] {
            let source = FakeAx {
                delay: std::time::Duration::ZERO,
                spent: std::cell::Cell::default(),
                apps: vec![
                    (Ok(()), Ok(vec![Some(item())])),
                    (Err(code), Ok(Vec::new())),
                ],
            };
            let reads = reads(&source);
            assert!(reads[0].complete);
            assert_eq!(
                reads[1],
                AppRead {
                    bundle: Some("com.example.app1".into()),
                    path: None,
                    resolved: None,
                    frames: Vec::new(),
                    complete: true,
                    background_only: false,
                    refused: false,
                },
                "{code:?}"
            );
        }
    }

    #[test]
    fn a_failed_children_read_keeps_the_app_as_incomplete() {
        for code in [
            AXError::NoValue,
            AXError::AttributeUnsupported,
            AXError::NotImplemented,
            AXError::CannotComplete,
        ] {
            let source = FakeAx {
                delay: std::time::Duration::ZERO,
                spent: std::cell::Cell::default(),
                apps: vec![(Ok(()), Ok(vec![Some(item())])), (Ok(()), Err(code))],
            };
            let reads = reads(&source);
            assert!(reads[0].complete);
            let failed = &reads[1];
            assert!(!failed.complete, "{code:?}");
            assert_eq!(failed.bundle.as_deref(), Some("com.example.app1"));
        }
    }

    #[test]
    fn a_failed_extras_bar_read_other_than_absent_is_incomplete() {
        let source = FakeAx {
            delay: std::time::Duration::ZERO,
            spent: std::cell::Cell::default(),
            apps: vec![(Err(AXError::CannotComplete), Ok(Vec::new()))],
        };
        assert!(!reads(&source)[0].complete);
    }

    #[test]
    fn only_an_immediate_cannot_complete_on_the_first_read_counts_as_refused() {
        // Review A-3: a process without an Accessibility server answers `CannotComplete` at once;
        // a hung app answers the same code only after the messaging timeout.
        let refused = |first: Result<(), AXError>, children, delay| {
            let source = FakeAx {
                delay,
                spent: std::cell::Cell::default(),
                apps: vec![(first, children)],
            };
            let read = reads(&source)[0].clone();
            assert!(!read.complete);
            read.refused
        };
        let at_once = std::time::Duration::ZERO;
        assert!(refused(
            Err(AXError::CannotComplete),
            Ok(Vec::new()),
            at_once
        ));
        assert!(!refused(
            Err(AXError::CannotComplete),
            Ok(Vec::new()),
            REFUSED_AT_ONCE
        ));
        assert!(!refused(Err(AXError::Failure), Ok(Vec::new()), at_once));
        assert!(!refused(Ok(()), Err(AXError::CannotComplete), at_once));
    }

    #[test]
    fn only_the_prohibited_policy_is_background_only() {
        assert!(background_only(NSApplicationActivationPolicy::Prohibited));
        assert!(!background_only(NSApplicationActivationPolicy::Regular));
        assert!(!background_only(NSApplicationActivationPolicy::Accessory));
    }

    #[test]
    fn an_unreadable_item_frame_makes_the_app_incomplete() {
        let source = FakeAx {
            delay: std::time::Duration::ZERO,
            spent: std::cell::Cell::default(),
            apps: vec![(Ok(()), Ok(vec![Some(item()), None]))],
        };
        let read = reads(&source)[0].clone();
        assert!(!read.complete);
        assert_eq!(read.frames, vec![item()]);
    }

    #[test]
    fn the_resolved_bundle_path_is_asked_only_for_apps_with_extras() {
        let source = FakeAx {
            delay: std::time::Duration::ZERO,
            spent: std::cell::Cell::default(),
            apps: vec![
                (Ok(()), Ok(vec![Some(item())])),
                (Err(AXError::NoValue), Ok(Vec::new())),
            ],
        };
        let asked = std::cell::Cell::new(0);
        let resolve = |bundle: &str| {
            asked.set(asked.get() + 1);
            Some(format!("/Applications/{bundle}.app"))
        };
        let read = app_read(
            &source,
            &Element::App(0),
            Some("com.example.a".into()),
            None,
            resolve,
        );
        assert_eq!(
            read.resolved.as_deref(),
            Some("/Applications/com.example.a.app")
        );
        let absent = app_read(
            &source,
            &Element::App(1),
            Some("com.example.b".into()),
            None,
            resolve,
        );
        assert_eq!(absent.resolved, None);
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn a_second_copy_without_extras_still_makes_the_visible_copy_ambiguous() {
        use crate::core::native_visibility::{Geometry, Refusal, allow_list};
        let visible = Rect { x: 900.0, ..item() };
        let source = FakeAx {
            delay: std::time::Duration::ZERO,
            spent: std::cell::Cell::default(),
            apps: vec![
                (Ok(()), Ok(vec![Some(visible)])),
                (Err(AXError::NoValue), Ok(Vec::new())),
            ],
        };
        let tool = "com.example.tool";
        let system = format!("/Applications/{tool}.app");
        let running = app_read(
            &source,
            &Element::App(0),
            Some(tool.into()),
            Some(system.clone()),
            |_| Some(system.clone()),
        );
        let copy = app_read(
            &source,
            &Element::App(1),
            Some(tool.into()),
            Some("/Users/someone/Tools/Tool.app".into()),
            |_| Some(system.clone()),
        );
        let apps = [running, copy];
        let bar = Rect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 24.0,
        };
        let geometry = Geometry {
            bars: vec![bar],
            screens: Vec::new(),
            separator: Rect {
                x: 500.0,
                y: 0.0,
                width: 10.0,
                height: 24.0,
            },
        };
        assert_eq!(
            allow_list(&apps, Some(&geometry), "io.github.example.own"),
            Err(Refusal::AmbiguousAppCopy)
        );
    }

    #[test]
    fn paths_are_compared_with_symlinks_resolved() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("Real").join("Tool.app");
        std::fs::create_dir_all(&real).unwrap();
        let link = dir.path().join("Tool.app");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let canonical_real = canonical(Some(real.to_string_lossy().into_owned()));
        assert!(canonical_real.is_some());
        assert_eq!(
            canonical(Some(link.to_string_lossy().into_owned())),
            canonical_real
        );
        let dotted = dir
            .path()
            .join("Real")
            .join("..")
            .join("Real")
            .join("Tool.app");
        assert_eq!(
            canonical(Some(dotted.to_string_lossy().into_owned())),
            canonical_real
        );
        assert_eq!(
            canonical(Some(
                dir.path()
                    .join("missing.app")
                    .to_string_lossy()
                    .into_owned()
            )),
            None
        );
        assert_eq!(canonical(None), None);
    }
}
