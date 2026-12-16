use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSColor, NSTitlebarSeparatorStyle, NSView,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

use crate::settings::Theme;

pub fn apply_window_theme(window: &Window, theme: &Theme) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // Winit provides a live NSView for the borrowed Window on the AppKit main thread.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let Some(ns_window) = view.window() else {
        return;
    };

    let red = f64::from((theme.bg >> 16) & 0xff) / 255.0;
    let green = f64::from((theme.bg >> 8) & 0xff) / 255.0;
    let blue = f64::from(theme.bg & 0xff) / 255.0;
    let background = NSColor::colorWithDeviceRed_green_blue_alpha(red, green, blue, 1.0);
    ns_window.setBackgroundColor(Some(&background));
    ns_window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);

    let brightness = 0.299 * red + 0.587 * green + 0.114 * blue;
    let appearance_name = unsafe {
        if brightness < 0.5 {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    ns_window.setAppearance(NSAppearance::appearanceNamed(appearance_name).as_deref());
}
