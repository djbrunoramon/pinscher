//! Adapter over macOS 27's private menu-bar allow-list (`MenuBarClientCore`).
//!
//! **Private API.** The framework is the one behind assessment (exam) mode. It is resolved at
//! runtime with `dlopen` and looked up by class and selector name, so a macOS build that changes
//! or removes it reports "unavailable" instead of crashing. Nothing is called before every class
//! and selector is confirmed present with the expected argument and return types. The technique
//! comes from the open-source Hidden Bar (MIT, consolelabs/hidden at 60449e8,
//! `HBNativeVisibilityShim.m`), reimplemented here; it is not known to be what Bartender uses. See `docs/risco-api-privada.md`.
//!
//! The restriction lives as long as the `MBAssessmentModeAssertion` object and the process: macOS
//! drops it when the holding process exits (checked on 27.0.1, also after `SIGKILL`).
//!
//! No decisions here: `core::native_visibility` decides what to hold and when.

use crate::core::native_visibility::{EngineError, Hold, VisibilityEngine, types_match};
use crate::platform::native_marker;
use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSArray, NSError, NSNumber, NSString};
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};

const FRAMEWORK: &CStr =
    c"/System/Library/PrivateFrameworks/MenuBarClientCore.framework/MenuBarClientCore";
const CONFIGURATION: &CStr = c"MBAssessmentModeConfiguration";
const ASSERTION: &CStr = c"MBAssessmentModeAssertion";
const RTLD_NOW: c_int = 0x2;
const RTLD_LOCAL: c_int = 0x4;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}

fn configuration_init() -> Sel {
    sel!(initWithAllowedSystemItems:allowedBundleIdentifiers:)
}

fn activate_selector() -> Sel {
    sel!(activateWithConfiguration:completionHandler:)
}

fn invalidate_selector() -> Sel {
    sel!(invalidate)
}

/// Expected types, return first, then `self`, `_cmd` and each argument (checked on 27.0.1).
const CONFIGURATION_INIT_TYPES: &[&str] = &["@", "@", ":", "@", "@"];
const ACTIVATE_TYPES: &[&str] = &["v", "@", ":", "@", "@?"];
const INVALIDATE_TYPES: &[&str] = &["v", "@", ":"];
/// `nativeActivated:` on the app delegate takes one `NSNumber` and returns nothing.
const DELIVER_TYPES: &[&str] = &["v", "@", ":", "@"];

/// Whether instances of `class` implement `selector` with the `expected` types.
fn implements(class: &AnyClass, selector: Sel, expected: &[&str]) -> bool {
    let Some(method) = class.instance_method(selector) else {
        return false;
    };
    let mut observed = vec![method.return_type().to_string_lossy().into_owned()];
    observed.extend(
        (0..method.arguments_count())
            .map(|index| method.argument_type(index))
            .map(|encoding| {
                encoding.map_or_else(String::new, |e| e.to_string_lossy().into_owned())
            }),
    );
    let observed: Vec<&str> = observed.iter().map(String::as_str).collect();
    types_match(&observed, expected)
}

/// Both private classes, once every needed selector has been confirmed with its signature.
fn classes() -> Option<(&'static AnyClass, &'static AnyClass)> {
    // SAFETY: the path is a NUL-terminated constant; dlopen has no other preconditions. A system
    // framework that is missing or refuses to load returns null, which is handled. The handle
    // is intentionally never closed: the classes it registers must stay valid.
    let handle = unsafe { dlopen(FRAMEWORK.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
    if handle.is_null() {
        return None;
    }
    let configuration = AnyClass::get(CONFIGURATION)?;
    let assertion = AnyClass::get(ASSERTION)?;
    (implements(
        configuration,
        configuration_init(),
        CONFIGURATION_INIT_TYPES,
    ) && implements(assertion, activate_selector(), ACTIVATE_TYPES)
        && implements(assertion, invalidate_selector(), INVALIDATE_TYPES))
    .then_some((configuration, assertion))
}

/// The engine. Holds each assertion by generation until core releases it.
#[derive(Debug)]
pub struct NativeEngine {
    available: bool,
    assertions: HashMap<u64, Retained<AnyObject>>,
}

impl NativeEngine {
    /// Probes the framework once. Never activates anything.
    #[must_use]
    pub fn new() -> Self {
        Self {
            available: classes().is_some(),
            assertions: HashMap::new(),
        }
    }
}

impl Default for NativeEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl VisibilityEngine for NativeEngine {
    fn is_available(&self) -> bool {
        self.available
    }

    fn activate(&mut self, generation: u64, hold: &Hold) -> Result<(), EngineError> {
        let (configuration_class, assertion_class) = classes().ok_or(EngineError::Unavailable)?;
        let system: Vec<Retained<NSNumber>> = hold
            .system_items
            .iter()
            .map(|id| NSNumber::new_i64(*id))
            .collect();
        let bundles: Vec<Retained<NSString>> = hold
            .bundles
            .iter()
            .map(|bundle| NSString::from_str(bundle))
            .collect();
        // The framework indexes into both lists, so they must be NSArrays.
        let system = NSArray::from_retained_slice(&system);
        let bundles = NSArray::from_retained_slice(&bundles);
        // SAFETY: `alloc` on a class confirmed to exist returns an allocated instance or nil.
        let allocated: Allocated<AnyObject> = unsafe { msg_send![configuration_class, alloc] };
        // SAFETY: the class responds to this initializer (checked in `classes`); it takes two
        // NSArrays (NSNumber and NSString elements) and returns a new object or nil.
        let configuration: Option<Retained<AnyObject>> = unsafe {
            msg_send![allocated, initWithAllowedSystemItems: &*system, allowedBundleIdentifiers: &*bundles]
        };
        let configuration = configuration.ok_or(EngineError::Rejected)?;
        // SAFETY: `new` on an NSObject subclass confirmed to exist returns a +1 object or nil.
        let assertion: Option<Retained<AnyObject>> = unsafe { msg_send![assertion_class, new] };
        let assertion = assertion.ok_or(EngineError::Rejected)?;

        let completion = RcBlock::new(move |error: *mut NSError| {
            let ok = error.is_null();
            let context = Box::into_raw(Box::new((generation, ok))).cast::<c_void>();
            // SAFETY: the main queue is a process-lifetime static. `deliver` takes back the box
            // created right above, exactly once, on the main thread.
            unsafe { dispatch_async_f(&raw const _dispatch_main_q, context, deliver) };
        });
        // SAFETY: the assertion responds to this selector (checked in `classes`); it takes the
        // configuration object and a block with one NSError argument, which it copies. The block
        // captures only plain data, so running it on another thread is sound.
        unsafe {
            let _: () = msg_send![&*assertion, activateWithConfiguration: &*configuration, completionHandler: &*completion];
        }
        self.assertions.insert(generation, assertion);
        Ok(())
    }

    fn release(&mut self, generation: u64) -> Result<(), EngineError> {
        let Some(assertion) = self.assertions.get(&generation) else {
            return Ok(());
        };
        // SAFETY: `respondsToSelector:` is NSObject API and takes a selector.
        let responds: bool =
            unsafe { msg_send![&**assertion, respondsToSelector: invalidate_selector()] };
        if !responds {
            // Keep the assertion: dropping it would lose the only handle that can release it.
            return Err(EngineError::Unavailable);
        }
        // SAFETY: the object responds to `invalidate`, whose signature (no arguments, void) was
        // checked in `classes`.
        unsafe {
            let _: () = msg_send![&**assertion, invalidate];
        }
        self.assertions.remove(&generation);
        Ok(())
    }

    fn persist(&mut self, holding: bool) -> Result<(), EngineError> {
        native_marker::set(holding).map_err(|_| EngineError::Persist)
    }
}

/// Runs on the main queue and hands an activation result to the app delegate.
extern "C" fn deliver(context: *mut c_void) {
    // SAFETY: `context` is the box leaked by the completion block, taken back only here.
    let (generation, ok) = *unsafe { Box::from_raw(context.cast::<(u64, bool)>()) };
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(delegate) = NSApplication::sharedApplication(mtm).delegate() else {
        return;
    };
    let Ok(generation) = i64::try_from(generation) else {
        return;
    };
    let selector = sel!(nativeActivated:);
    // SAFETY: `respondsToSelector:` is NSObject API and takes a selector.
    let responds: bool = unsafe { msg_send![&*delegate, respondsToSelector: selector] };
    let delegate: &AnyObject = delegate.as_ref();
    if !responds || !implements(delegate.class(), selector, DELIVER_TYPES) {
        // Without the delegate the deadline in core fails open.
        tracing::warn!("activation result has no receiver");
        return;
    }
    // Positive: success; negative: failure.
    let value = NSNumber::new_i64(if ok { generation } else { -generation });
    // SAFETY: the delegate responds to `nativeActivated:` with the signature checked right above
    // (one object argument, void return); this runs on the main thread.
    unsafe {
        let _: () = msg_send![delegate, nativeActivated: &*value];
    }
}

/// The running macOS major version.
#[must_use]
pub fn os_major() -> u32 {
    let version = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
    u32::try_from(version.majorVersion).unwrap_or_default()
}

/// Whether this app runs from `/Applications` and is the copy macOS resolves for its bundle id.
#[must_use]
pub fn in_applications() -> bool {
    let bundle = objc2_foundation::NSBundle::mainBundle();
    let path = bundle.bundlePath().to_string();
    let resolved = bundle.bundleIdentifier().and_then(|id| {
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .URLForApplicationWithBundleIdentifier(&id)
            .and_then(|url| url.path())
            .map(|path| path.to_string())
    });
    crate::core::native_visibility::is_in_applications(&path, resolved.as_deref())
}

/// Pinscher's own bundle id, or the constant when running unbundled.
#[must_use]
pub fn own_bundle() -> String {
    objc2_foundation::NSBundle::mainBundle()
        .bundleIdentifier()
        .map_or_else(|| crate::BUNDLE_ID.to_owned(), |id| id.to_string())
}
