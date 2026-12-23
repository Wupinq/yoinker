use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[cfg(windows)]
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        dw_attribute: u32,
        pv_attribute: *const core::ffi::c_void,
        cb_attribute: u32,
    ) -> i32;
}

/// Applies pitch-black Windows 11 dark titlebar styling to the native HWND.
/// Safe no-op on older Windows versions or non-Windows targets.
pub fn apply_dark_titlebar(window: &slint::Window) {
    #[cfg(windows)]
    {
        let wh = window.window_handle();
        let Ok(handle) = wh.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return;
        };
        let hwnd = win32.hwnd.get();

        // DWMWA_USE_IMMERSIVE_DARK_MODE = 20
        let dark: i32 = 1;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                20,
                (&dark as *const i32).cast(),
                core::mem::size_of::<i32>() as u32,
            );
            // DWMWA_CAPTION_COLOR = 35 (COLORREF: 0x00BBGGRR -> pure black)
            let caption_black: u32 = 0x0000_0000;
            let _ = DwmSetWindowAttribute(
                hwnd,
                35,
                (&caption_black as *const u32).cast(),
                core::mem::size_of::<u32>() as u32,
            );
            // DWMWA_TEXT_COLOR = 36 (pure white)
            let text_white: u32 = 0x00FF_FFFF;
            let _ = DwmSetWindowAttribute(
                hwnd,
                36,
                (&text_white as *const u32).cast(),
                core::mem::size_of::<u32>() as u32,
            );
            // DWMWA_BORDER_COLOR = 34 (subtle #202024)
            let border_dark: u32 = 0x0024_2020;
            let _ = DwmSetWindowAttribute(
                hwnd,
                34,
                (&border_dark as *const u32).cast(),
                core::mem::size_of::<u32>() as u32,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}
