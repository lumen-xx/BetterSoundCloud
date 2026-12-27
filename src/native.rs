//! What only macOS itself can do with the window.

#[cfg(target_os = "macos")]
pub use mac::{full_screen, hide_app, hide_buttons};
#[cfg(not(target_os = "macos"))]
pub use other::{full_screen, hide_app, hide_buttons};

#[cfg(target_os = "macos")]
mod mac {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSWindowButton};

    /// Like ⌘H: a click on the Dock icon brings the window back.
    pub fn hide_app() {
        if let Some(main) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main).hide(None);
        }
    }

    /// The app draws its own; the frame of the window stays as it is.
    pub fn hide_buttons() {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        for window in NSApplication::sharedApplication(main).windows() {
            for button in [
                NSWindowButton::CloseButton,
                NSWindowButton::MiniaturizeButton,
                NSWindowButton::ZoomButton,
            ] {
                if let Some(button) = window.standardWindowButton(button) {
                    button.setHidden(true);
                }
            }
        }
    }

    /// Into full screen and back, like the green button.
    pub fn full_screen() {
        if let Some(main) = MainThreadMarker::new()
            && let Some(window) = NSApplication::sharedApplication(main).keyWindow()
        {
            window.toggleFullScreen(None);
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod other {
    pub fn hide_app() {}
    pub fn hide_buttons() {}
    pub fn full_screen() {}
}
