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

The collapsed separator is an empty status item. Its preferred length remains 45% of a display’s width, capped at 900 points. The core checks each relevant display and also limits the length to its unobscured top-right span, less the space measured to the right of the separator on its source bar. The calculation stays in points and rounds each cap down using that screen’s backing scale. The app uses the smallest cap across the displays with separate Spaces, or the primary bar when Spaces are shared. An unverified bound or too little room to grow leads to expansion. The basic path estimates shared bar capacity from the source bar’s trailing space and the display bounds. The active app’s menus and the system’s final item placement can further limit visibility.

Only one separator grows at a time. When the normal section is collapsed, it also covers the items farther left in the always-hidden section. When the normal section is expanded, the always-hidden divider can grow after its own geometry and order checks.

The application delegate revalidates on display configuration and active Space notifications. A new safe length is applied only when it differs from the current setting. If revalidation fails, both separators return to variable length and pending auto-collapse work is cancelled. The system still handles the placement of other apps’ items. See the [manual multi-display validation](validacao-manual-multi-monitor.md) for the cases that need physical testing.

## Configuration

`core::config` owns the TOML schema, defaults, validation, and warnings. The existing load/save functions receive their path from the platform and bound file size on both reads and writes. Verified section changes are rejected if they would exceed the schema limits.

## Logging

Logs use the `io.github.djbrunoramon.pinscher` subsystem and go to the unified macOS log. Log keys and error kinds only; do not log user paths, other apps' names, configuration values, or captured images.

## Advanced features

Accessibility discovers menu extras, including macOS 27's shared menu-bar items. The second bar uses bounded asynchronous ScreenCaptureKit captures of visible item frames. Before accepting a result, core checks geometry, identity and frame stability. Snapshots remain in memory and are cleared when capture access is revoked; missing snapshots use app icons. No automatic expansion is performed for capture.

The Layout tab reveals both dividers during an explicit arrangement session. Core produces an insertion-point drag plan within one menu-bar rectangle; platform checks the live identity, frame and divider geometry before posting the down and drag events. Timers release the mouse button without blocking the main thread. The delegate rediscovers the item and persists its section only after verifying the result. Saved sections are reapplied only through the user's restore action.

The insertion targets and event timing need validation with Accessibility enabled on each supported macOS version. A successful event post alone is never treated as a confirmed move.
