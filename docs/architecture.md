# Architecture

Pinscher is a native macOS menu bar app written in Rust. It uses AppKit through `objc2`; there is no Swift, web view, or cross-platform UI layer. The minimum supported OS is macOS 14.

## Layers

- `src/core/` holds platform-independent decisions and data. It does not call AppKit or CoreGraphics.
- `src/platform/` adapts macOS APIs to and from core types. Adapters do not make product decisions.
- `src/app.rs` connects platform events to core logic and applies the resulting platform actions.

```mermaid
flowchart LR
    User --> StatusBar[platform::status_bar]
    StatusBar --> App[app.rs]
    App --> Bar[core::bar]
    Bar --> App
    App --> StatusBar
    App --> Preferences[platform preferences and menu]
    App --> Config[core::config]
```

## Toggle flow

A click, shortcut or timer reaches the core through the application delegate. The platform reads the button windows and provides their local X coordinates only when both are visible on the same display. The core checks that the separator is to the left of the Pinscher icon.

The collapsed separator is an empty status item. Its preferred length remains 45% of a display’s width, capped at 900 points. For each relevant bar, the core limits the length to the unobscured top-right span minus that bar’s own measured trailing reserve, then uses the smallest cap. The calculation stays in points and rounds down to a device pixel. Invalid measurements or too little room to grow lead to expansion.

AppKit exposes the divider’s frame on its source bar. The basic path can therefore measure the necessary reserve on a single display or on the primary bar when Spaces are shared. When separate Spaces make additional bars relevant, the missing reserves lead to expansion. A smaller notch segment or a longer menu can leave less space on another bar, and the source bar’s reserve cannot bound that difference. This policy preserves the single-bar calculation while intentionally deferring multi-bar collapse until those measurements are available.

Only one separator grows at a time. When the normal section is collapsed, it also covers the items farther left in the always-hidden section. When the normal section is expanded, the always-hidden divider can grow after its own geometry and order checks.

The application delegate revalidates on display configuration and active Space notifications delivered on the main queue. A new safe length is applied only when it differs from the current setting. If revalidation fails, both separators return to variable length and pending auto-collapse work is cancelled. The system still handles the placement of other apps’ items. See the [manual multi-display validation](validacao-manual-multi-monitor.md) for the cases that need physical testing.

## Native hiding on macOS 27

On macOS 27 a status item has no window of its own: the system's `MenuBarAgent` lays out every bar and drops an item that is wider than about half the display. A single separator length therefore cannot hide items on displays with different free space. When native hiding is available, Pinscher instead asks macOS to show only an allow-list of apps, and `MenuBarAgent` removes the other apps from every bar at once.

```mermaid
flowchart LR
    App[app.rs and app/native.rs] --> Policy[core::native_visibility]
    Policy --> App
    App --> Engine[platform::native_visibility]
    Engine -->|private MenuBarClientCore| MenuBarAgent
    App --> Extras[platform::menu_extras via Accessibility]
    App --> Marker[platform::native_marker]
    Signals[platform::signals] --> App
```

- `core::native_visibility` is pure. `mode` picks native hiding only on macOS 27 with the option turned on by the user (it is off by default, under the `native_hiding_opt_in` key), the private classes present with the expected method signatures (`types_match`), Pinscher in `/Applications` as the copy macOS resolves for its bundle id, Accessibility granted and no earlier failure; otherwise the separator path above runs with a reason shown in Settings. `allow_list` places each item on the display bar that contains it and decides sides only on the bar that shows the separator; an app stays visible if any of its items is right of the separator or on another bar. It also keeps every `com.apple.*` bundle, system items 0 to 63, Pinscher itself and every app that was read only partly. It refuses an unnamed visible or partly read app, a visible third-party app outside `/Applications`, an item or separator off every known bar, unknown geometry or an empty read. `Controller` tracks activations by generation behind the `VisibilityEngine` trait, writes the marker before activating, swaps restrictions without a gap, drops late results, fails open on any error or on an activation that outlives its deadline, and keeps any generation it could not release until a retry succeeds.
- `platform::native_visibility` is the only code that touches the private API. It loads the framework with `dlopen`, checks classes, selectors and their argument and return types before any call, keeps an assertion until `invalidate` was sent, and posts activation results to the main queue only to a delegate that implements `nativeActivated:`. The private part comes from the open-source Hidden Bar, not from Bartender. See [risco-api-privada.md](risco-api-privada.md).
- Collapsing reads other apps' items through Accessibility while nothing is hidden, places them on each display's bar and holds the list. Expanding, "Reveal All", quitting, `SIGTERM`, `SIGINT` and `SIGHUP` release it. A display or Space change re-activates the held list only when the bars and the separator's bar are unchanged; otherwise every icon is shown again. A marker file without user data exists while a restriction may be held; finding it at launch skips hide-on-launch and native mode for that session. macOS also drops the restriction when the process exits.
- In native mode neither divider grows. The always-hidden section is hidden with the normal one and shown on expand.

## Configuration

`core::config` owns the TOML schema, defaults, validation, and warnings. The existing load/save functions receive their path from the platform and bound file size on both reads and writes. Verified section changes are rejected if they would exceed the schema limits.

## Logging

Logs use the `io.github.djbrunoramon.pinscher` subsystem and go to the unified macOS log. Log keys and error kinds only; do not log user paths, other apps' names, configuration values, or captured images.

## Advanced features

Accessibility discovers menu extras, including macOS 27's shared menu-bar items. The second bar uses bounded asynchronous ScreenCaptureKit captures of visible item frames. Before accepting a result, core checks geometry, identity and frame stability. Snapshots remain in memory and are cleared when capture access is revoked; missing snapshots use app icons. No automatic expansion is performed for capture.

The Layout tab reveals both dividers during an explicit arrangement session. Core produces an insertion-point drag plan within one menu-bar rectangle; platform checks the live identity, frame and divider geometry before posting the down and drag events. Timers release the mouse button without blocking the main thread. The delegate rediscovers the item and persists its section only after verifying the result. Saved sections are reapplied only through the user's restore action.

The insertion targets and event timing need validation with Accessibility enabled on each supported macOS version. A successful event post alone is never treated as a confirmed move.
