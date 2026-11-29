//! The platform half of the screen-reader bridge: UI Automation on Windows, NSAccessibility
//! on macOS and AT-SPI on other Unix systems. It uses nothing from the rest of GitDesk, so
//! every platform's half can be type-checked from one machine.

use accesskit::{ActionHandler, ActionRequest, ActivationHandler, Rect, TreeUpdate};
use raw_window_handle::RawWindowHandle;
use std::sync::{Arc, Mutex, PoisonError};

/// The last tree the window painted. A screen reader that starts later begins from it, and
/// AT-SPI asks for it from its own thread.
#[derive(Clone, Default)]
pub struct Latest(Arc<Mutex<Option<TreeUpdate>>>);
impl Latest {
    /// Keeps `update` as the latest tree. False when it is the tree already kept.
    pub fn replace(&self, update: &TreeUpdate) -> bool {
        let mut latest = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if latest.as_ref() == Some(update) {
            return false;
        }
        *latest = Some(update.clone());
        true
    }
}
impl ActivationHandler for Latest {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

struct Actions<F>(F);
impl<F: FnMut(ActionRequest)> ActionHandler for Actions<F> {
    fn do_action(&mut self, request: ActionRequest) {
        (self.0)(request);
    }
}

#[cfg(windows)]
type Platform = accesskit_windows::SubclassingAdapter;
#[cfg(target_os = "macos")]
type Platform = accesskit_macos::SubclassingAdapter;
#[cfg(all(unix, not(target_os = "macos")))]
type Platform = accesskit_unix::Adapter;

#[cfg(all(unix, not(target_os = "macos")))]
struct Deactivated;
#[cfg(all(unix, not(target_os = "macos")))]
impl accesskit::DeactivationHandler for Deactivated {
    fn deactivate_accessibility(&mut self) {}
}

pub struct Adapter(Platform);

impl Adapter {
    /// Attaches to a window. On Windows and macOS this must happen before the window is first
    /// shown. `act` receives what the screen reader asks for, possibly on another thread.
    pub fn new(
        window: RawWindowHandle,
        latest: Latest,
        act: impl FnMut(ActionRequest) + Send + 'static,
    ) -> Option<Self> {
        #[cfg(windows)]
        {
            let RawWindowHandle::Win32(handle) = window else {
                return None;
            };
            let hwnd = accesskit_windows::HWND(handle.hwnd.get() as _);
            Some(Self(Platform::new(hwnd, latest, Actions(act))))
        }
        #[cfg(target_os = "macos")]
        {
            let RawWindowHandle::AppKit(handle) = window else {
                return None;
            };
            // SAFETY: the handle is the content view of a window that is open, which keeps
            // the view alive; the adapter retains it from here on.
            Some(Self(unsafe {
                Platform::new(handle.ns_view.as_ptr(), latest, Actions(act))
            }))
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            // AT-SPI registers the application on the session bus; it takes no window handle.
            let _ = window;
            Some(Self(Platform::new(latest, Actions(act), Deactivated)))
        }
    }

    /// Hands a newly painted tree to the screen reader, if one is listening.
    pub fn update(&mut self, update: TreeUpdate) {
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(events) = self.0.update_if_active(|| update) {
            events.raise();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        self.0.update_if_active(|| update);
    }

    /// Whether the window is the one taking keyboard input. UI Automation watches the window
    /// itself, so only the other two are told.
    pub fn window_active(&mut self, active: bool) {
        #[cfg(windows)]
        let _ = active;
        #[cfg(target_os = "macos")]
        if let Some(events) = self.0.update_view_focus_state(active) {
            events.raise();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        self.0.update_window_focus_state(active);
    }

    /// Where the window is on screen, in physical pixels. Only AT-SPI has to be told, and
    /// only X11 knows.
    pub fn window_bounds(&mut self, bounds: Rect) {
        #[cfg(all(unix, not(target_os = "macos")))]
        self.0.set_root_window_bounds(bounds, bounds);
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        let _ = bounds;
    }
}
