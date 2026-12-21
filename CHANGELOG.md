# Changelog

All notable changes to Pinscher are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Native hiding on macOS 27: with Accessibility granted, apps left of the separator are removed from every menu bar through a private macOS allow-list, with the separator as fallback and recovery on quit, signals and crashes.

### Fixed

- On macOS 27, opening the system overflow menu (») no longer shows the hidden icons next to the Apple menu: Pinscher expands and asks to close it before collapsing again.
- With the macOS 27 overflow menu open, the always-hidden divider no longer shows next to the app menus, left of the notch: Pinscher shrinks it to an invisible 1 pt sliver until the bar is next collapsed or expanded. With the separator, other apps' icons that do not fit right of the notch are still placed there by macOS; native hiding removes them.
- Native hiding no longer refuses every collapse because of background-only processes that never answer Accessibility, or because of a status item that macOS parks in the body of the screen instead of showing it.

## [0.1.0] - 2026-11-06

First public release. Early development: the basics are solid, the advanced features are experimental.

### Added

- macOS menu bar app skeleton.
- Menu bar separator toggle.
- User configuration.
- English and Brazilian Portuguese localization.
- Continuous integration checks.
- Always-hidden separator and an explicit reveal action for arranging icons.
- Experimental secondary bar with bounded, memory-only ScreenCaptureKit snapshots and app-icon fallback.
- Layout tab with validated command-drag requests, verified persistence and explicit saved-layout restoration.
- Hide icons as soon as Pinscher starts (and after every login), with a Settings switch; if macOS has not placed the items yet it retries for about 20 seconds.
- App icon, and a menu bar icon of a miniature pinscher in profile.
- The Layout tab loads when Settings opens, follows the menu bar while it is visible, and shows each item's app icon and name.

### Fixed

- Collapsing works on macOS 27, which ignores status items wider than roughly half the screen.
- Builds signed with a certificate from your keychain keep the Accessibility and Screen Recording permissions between versions (an ad-hoc signature changed on every build).
- Reject non-finite divider positions and renew auto-hide after revealing all icons.
- Restore temporary reveals even when auto-hide is disabled.
- Preserve existing preferences when a save would exceed the file size limit.

[Unreleased]: https://github.com/djbrunoramon/pinscher/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/djbrunoramon/pinscher/releases/tag/v0.1.0
