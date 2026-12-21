//! The Pinscher icon and the separator, as `NSStatusItem`s.
//!
//! Holds no decisions: `core::bar` decides, this module only reads positions and applies state.

use crate::core::bar::{
    BarSpace, Blocked, Divider, ItemPosition, Layout, OVERFLOW_DIVIDER_LENGTH, Screen,
    in_system_overflow, safe_collapsed_length, same_screen_layout,
};
use crate::core::l10n::{Lang, Text, text};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::{
    NSCellImagePosition, NSEventMask, NSImage, NSScreen, NSStatusBar, NSStatusBarButton,
    NSStatusItem, NSVariableStatusItemLength, NSWindow,
};
use objc2_foundation::{NSNumber, NSSize, NSString};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The status items Pinscher owns.
#[derive(Debug, Clone)]
pub struct StatusBar {
    icon: Retained<NSStatusItem>,
    separator: Retained<NSStatusItem>,
    thin_width: Cell<Option<f64>>,
    always_hidden_thin_width: Cell<Option<f64>>,
    always_hidden: Rc<RefCell<Option<Retained<NSStatusItem>>>>,
}

impl StatusBar {
    /// Creates the icon (rightmost) and then the separator, which macOS places to its left on
    /// first launch. Autosave names keep any reordering the user does across launches.
    /// Clicks on the icon (left and right button) are sent to `action` on `target`.
    #[must_use]
    pub fn new(mtm: MainThreadMarker, lang: Lang, target: &AnyObject, action: Sel) -> Self {
        let bar = NSStatusBar::systemStatusBar();

        let icon = bar.statusItemWithLength(NSVariableStatusItemLength);
        icon.setAutosaveName(Some(&NSString::from_str("pinscher.icon")));
        if let Some(button) = icon.button(mtm) {
            set_icon(&button, text(lang, Text::IconAccessibility));
            button.setToolTip(Some(&NSString::from_str(text(lang, Text::IconTooltip))));
            // SAFETY: `target` outlives the status item (it is the app delegate) and `action`
            // is a method it implements with the `-(void)x:(id)sender` signature.
            unsafe {
                button.setTarget(Some(target));
                button.setAction(Some(action));
            }
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        }

        let separator = bar.statusItemWithLength(NSVariableStatusItemLength);
        separator.setAutosaveName(Some(&NSString::from_str("pinscher.separator")));
        if let Some(button) = separator.button(mtm) {
            set_symbol(
                &button,
                "line.diagonal",
                text(lang, Text::SeparatorAccessibility),
            );
        }

        Self {
            icon,
            separator,
            thin_width: Cell::new(None),
            always_hidden_thin_width: Cell::new(None),
            always_hidden: Rc::new(RefCell::new(None)),
        }
    }

    /// Local positions from two visible windows on the same display.
    #[must_use]
    pub fn layout(&self, mtm: MainThreadMarker) -> Option<Layout> {
        same_screen_layout(
            item_position(&self.icon, mtm)?,
            item_position(&self.separator, mtm)?,
        )
    }

    /// Computes the normal divider length from a fresh screen snapshot.
    ///
    /// # Errors
    ///
    /// Returns the reason collapse is unsafe when order or geometry is unverified.
    pub fn collapse_length(&self, mtm: MainThreadMarker) -> Result<f64, Blocked> {
        self.length_for(mtm, &self.separator, &self.thin_width)
    }

    fn length_for(
        &self,
        mtm: MainThreadMarker,
        divider: &NSStatusItem,
        thin: &Cell<Option<f64>>,
    ) -> Result<f64, Blocked> {
        let icon = item_position(&self.icon, mtm);
        let separator = item_position(divider, mtm);
        let result = (|| {
            if self.in_system_overflow(mtm) {
                return Err(Blocked::SystemOverflow);
            }
            let icon = icon.ok_or(Blocked::LayoutUnknown)?;
            let separator = separator.ok_or(Blocked::LayoutUnknown)?;
            let layout = same_screen_layout(icon, separator).ok_or(Blocked::LayoutUnknown)?;
            if layout.separator_x >= layout.icon_x {
                return Err(Blocked::SeparatorRightOfIcon);
            }
            let frame = item_window(divider, mtm)
                .ok_or(Blocked::LayoutUnknown)?
                .frame();
            if divider.length().is_sign_negative() {
                thin.set(Some(frame.size.width));
            }
            let width = separator.screen.width.ok_or(Blocked::NoSafeLength)?;
            let trailing = width - (frame.max().x - separator.screen.x);
            let screens = NSScreen::screens(mtm);
            let affected = if NSScreen::screensHaveSeparateSpaces(mtm) {
                screens
                    .iter()
                    .map(|screen| screen_geometry(&screen))
                    .collect::<Option<Vec<_>>>()
            } else {
                screens
                    .firstObject()
                    .and_then(|screen| screen_geometry(&screen))
                    .map(|screen| vec![screen])
            }
            .ok_or(Blocked::LayoutUnknown)?;
            if !affected.contains(&separator.screen) {
                return Err(Blocked::LayoutUnknown);
            }
            safe_collapsed_length(
                &affected
                    .iter()
                    .map(|&screen| BarSpace {
                        screen,
                        // AppKit exposes our divider's frame on the source bar only.
                        trailing: (screen == separator.screen).then_some(trailing),
                    })
                    .collect::<Vec<_>>(),
                thin.get().ok_or(Blocked::NoSafeLength)?,
            )
            .ok_or(Blocked::NoSafeLength)
        })();
        tracing::debug!(
            icon_screen = icon.map(|item| item.screen.number),
            separator_screen = separator.map(|item| item.screen.number),
            screen_width = separator.and_then(|item| item.screen.width),
            requested_length = result.ok(),
            reason = ?result.err(),
            "separator geometry",
        );
        result
    }

    /// Whether the open macOS overflow is showing one of our items next to the app menus.
    #[must_use]
    pub fn in_system_overflow(&self, mtm: MainThreadMarker) -> bool {
        let always_hidden = self.always_hidden.borrow();
        [
            Some(&self.icon),
            Some(&self.separator),
            always_hidden.as_ref(),
        ]
        .into_iter()
        .flatten()
        .any(|item| {
            item_position(item, mtm)
                .zip(item_window(item, mtm))
                .is_some_and(|(position, window)| {
                    in_system_overflow(position, window.frame().size.width)
                })
        })
    }

    /// Whether the open macOS overflow is showing the always-hidden divider next to the app menus.
    #[must_use]
    pub fn always_hidden_in_system_overflow(&self, mtm: MainThreadMarker) -> bool {
        self.always_hidden.borrow().as_ref().is_some_and(|item| {
            item_position(item, mtm)
                .zip(item_window(item, mtm))
                .is_some_and(|(position, window)| {
                    in_system_overflow(position, window.frame().size.width)
                })
        })
    }

    pub fn log_recovery(&self, mtm: MainThreadMarker, reason: Blocked) {
        let icon = item_position(&self.icon, mtm);
        let separator = item_position(&self.separator, mtm);
        tracing::debug!(
            icon_screen = icon.map(|item| item.screen.number),
            separator_screen = separator.map(|item| item.screen.number),
            screen_width = separator.and_then(|item| item.screen.width),
            requested_length = NSVariableStatusItemLength,
            ?reason,
            "recovering expanded menu bar",
        );
    }

    /// A length of `None` restores the normal separator.
    pub fn apply(&self, mtm: MainThreadMarker, length: Option<f64>) {
        apply_length(&self.separator, mtm, length);
    }

    /// Adds or removes the optional divider, preserving its autosaved position.
    pub fn set_always_hidden(&self, mtm: MainThreadMarker, lang: Lang, enabled: bool) {
        let mut slot = self.always_hidden.borrow_mut();
        if enabled && slot.is_none() {
            let item =
                NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
            item.setAutosaveName(Some(&NSString::from_str("pinscher.always-hidden")));
            if let Some(button) = item.button(mtm) {
                set_symbol(
                    &button,
                    "line.diagonal",
                    text(lang, Text::AlwaysHiddenAccessibility),
                );
            }
            *slot = Some(item);
        } else if !enabled && let Some(item) = slot.take() {
            NSStatusBar::systemStatusBar().removeStatusItem(&item);
            self.always_hidden_thin_width.set(None);
        }
    }

    #[must_use]
    pub fn separator_x(&self, mtm: MainThreadMarker) -> Option<f64> {
        left_edge(&self.separator, mtm)
    }

    /// Every display's menu bar strip and the separator's frame, in Accessibility's top-left
    /// global coordinates, for native hiding. `None` when the separator is not on screen.
    #[must_use]
    pub fn native_geometry(
        &self,
        mtm: MainThreadMarker,
    ) -> Option<crate::core::native_visibility::Geometry> {
        let screens = NSScreen::screens(mtm);
        let primary_top = screens.firstObject()?.frame().max().y;
        let separator = item_window(&self.separator, mtm)?.frame();
        let thickness = NSStatusBar::systemStatusBar().thickness();
        let bars = screens
            .iter()
            .map(|screen| {
                let frame = screen.frame();
                // The strip above the usable area, or the notch inset, or the system thickness
                // when the menu bar hides itself.
                let height = (frame.max().y - screen.visibleFrame().max().y)
                    .max(screen.safeAreaInsets().top)
                    .max(thickness);
                crate::core::layout::Rect {
                    x: frame.origin.x,
                    y: primary_top - frame.max().y,
                    width: frame.size.width,
                    height,
                }
            })
            .collect();
        let screens = screens
            .iter()
            .map(|screen| {
                let frame = screen.frame();
                crate::core::layout::Rect {
                    x: frame.origin.x,
                    y: primary_top - frame.max().y,
                    width: frame.size.width,
                    height: frame.size.height,
                }
            })
            .collect();
        Some(crate::core::native_visibility::Geometry {
            bars,
            screens,
            separator: crate::core::layout::Rect {
                x: separator.origin.x,
                y: primary_top - separator.max().y,
                width: separator.size.width,
                height: separator.size.height,
            },
        })
    }

    #[must_use]
    pub fn always_hidden_x(&self, mtm: MainThreadMarker) -> Option<f64> {
        left_edge(self.always_hidden.borrow().as_ref()?, mtm)
    }

    pub fn always_hidden_local_x(&self, mtm: MainThreadMarker) -> Option<f64> {
        let slot = self.always_hidden.borrow();
        let layout = same_screen_layout(
            item_position(&self.icon, mtm)?,
            item_position(slot.as_ref()?, mtm)?,
        )?;
        Some(layout.separator_x)
    }

    /// Applies the core's order-checked divider state.
    ///
    /// # Errors
    ///
    /// Returns the reason collapse is unsafe after restoring the thin divider.
    pub fn apply_always_hidden(
        &self,
        mtm: MainThreadMarker,
        divider: Divider,
    ) -> Result<(), Blocked> {
        let slot = self.always_hidden.borrow();
        if let Some(item) = slot.as_ref() {
            let result = match divider {
                Divider::Collapsed => self
                    .length_for(mtm, item, &self.always_hidden_thin_width)
                    .map(Some),
                Divider::Thin => Ok(None),
                Divider::Hidden => Ok(Some(OVERFLOW_DIVIDER_LENGTH)),
            };
            apply_length(item, mtm, result.ok().flatten());
            result?;
        }
        Ok(())
    }

    /// Menu bar and owned item frames in AX's top-left global coordinate space.
    #[must_use]
    pub fn geometry(
        &self,
        mtm: MainThreadMarker,
    ) -> Option<(
        crate::core::layout::Rect,
        crate::core::layout::Rect,
        crate::core::drag::DividerFrames,
    )> {
        let window = self.icon.button(mtm)?.window()?;
        let screen = window.screen()?;
        let primary_top = NSScreen::screens(mtm).firstObject()?.frame().max().y;
        let convert = |r: objc2_foundation::NSRect| crate::core::layout::Rect {
            x: r.origin.x,
            y: primary_top - r.max().y,
            width: r.size.width,
            height: r.size.height,
        };
        let icon = convert(window.frame());
        let screen_frame = screen.frame();
        let bounds = crate::core::layout::Rect {
            x: screen_frame.origin.x,
            y: primary_top - screen_frame.max().y,
            width: screen_frame.size.width,
            height: icon.height,
        };
        let separator = convert(self.separator.button(mtm)?.window()?.frame());
        let always_hidden = self.always_hidden.borrow().as_ref().and_then(|item| {
            item.button(mtm)?
                .window()
                .map(|window| convert(window.frame()))
        });
        Some((
            bounds,
            icon,
            crate::core::drag::DividerFrames {
                separator,
                always_hidden,
            },
        ))
    }

    /// The icon's button, used to anchor menus and panels.
    #[must_use]
    pub fn icon_button(&self, mtm: MainThreadMarker) -> Option<Retained<NSStatusBarButton>> {
        self.icon.button(mtm)
    }
}

/// The menu bar icon: the pinscher template image shipped in the app bundle, or, when running
/// outside a bundle (`cargo run`), a system symbol.
fn set_icon(button: &NSStatusBarButton, description: &str) {
    if let Some(image) = NSImage::imageNamed(&NSString::from_str("PinscherTemplate")) {
        image.setSize(NSSize::new(18.0, 18.0));
        image.setTemplate(true);
        button.setImage(Some(&image));
    } else {
        set_symbol(button, "dog.fill", description);
    }
}

fn set_symbol(button: &NSStatusBarButton, symbol: &str, description: &str) {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(symbol),
        Some(&NSString::from_str(description)),
    );
    if let Some(image) = image {
        image.setTemplate(true);
        button.setImage(Some(&image));
    } else {
        tracing::warn!(symbol, "SF Symbol missing; using text");
        button.setTitle(&NSString::from_str(description));
    }
}

fn apply_length(item: &NSStatusItem, mtm: MainThreadMarker, length: Option<f64>) {
    let requested = length.unwrap_or(NSVariableStatusItemLength);
    if length_needs_update(item.length(), requested) {
        item.setLength(requested);
        if let Some(button) = item.button(mtm) {
            button.setImagePosition(if length.is_some() {
                NSCellImagePosition::NoImage
            } else {
                NSCellImagePosition::ImageOnly
            });
        }
    }
}

fn item_window(item: &NSStatusItem, mtm: MainThreadMarker) -> Option<Retained<NSWindow>> {
    let window = item.button(mtm)?.window()?;
    window.isVisible().then_some(window)
}

fn item_position(item: &NSStatusItem, mtm: MainThreadMarker) -> Option<ItemPosition> {
    let window = item_window(item, mtm)?;
    Some(ItemPosition {
        screen: screen_geometry(window.screen()?.as_ref())?,
        x: window.frame().origin.x,
    })
}

fn screen_number(screen: &NSScreen) -> Option<u32> {
    Some(
        screen
            .deviceDescription()
            .objectForKey(&NSString::from_str("NSScreenNumber"))?
            .downcast::<NSNumber>()
            .ok()?
            .unsignedIntValue(),
    )
}

fn screen_geometry(screen: &NSScreen) -> Option<Screen> {
    let frame = screen.frame();
    let right_area = screen.auxiliaryTopRightArea();
    Some(Screen {
        number: screen_number(screen)?,
        x: frame.origin.x,
        y: frame.origin.y,
        width: Some(frame.size.width),
        usable_left: if screen.safeAreaInsets().top > 0.0 || right_area.size.width > 0.0 {
            // If the notch is reported without a usable right segment, leave no room.
            if right_area.size.width > 0.0 {
                right_area.origin.x
            } else {
                frame.max().x
            }
        } else {
            frame.origin.x
        },
        scale: screen.backingScaleFactor(),
    })
}

fn left_edge(item: &NSStatusItem, mtm: MainThreadMarker) -> Option<f64> {
    Some(item_window(item, mtm)?.frame().origin.x)
}

fn length_needs_update(current: f64, requested: f64) -> bool {
    !current.is_finite() || (current - requested).abs() > f64::EPSILON
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_writes_variable_length_when_current_length_is_invalid() {
        for current in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(length_needs_update(current, NSVariableStatusItemLength));
        }
        assert!(!length_needs_update(
            NSVariableStatusItemLength,
            NSVariableStatusItemLength
        ));
    }
}
