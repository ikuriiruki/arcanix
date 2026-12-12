use iced::{Task, window};
#[derive(Debug, Clone, Copy)]
pub enum Finish {
    Acrylic,
    Mica,
    Solid,
}
#[cfg(windows)]
pub fn apply(id: window::Id, finish: Finish) -> Task<bool> {
    use raw_window_handle::RawWindowHandle;
    #[repr(C)]
    struct Margins(i32, i32, i32, i32);
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const i32, size: u32) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        fn SetWindowLongW(hwnd: isize, index: i32, value: i32) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            after: isize,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> i32;
    }
    window::run(id, move |w| {
        let Ok(handle) = w.window_handle() else {
            return false;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return false;
        };
        let hwnd = win.hwnd.get();
        let material = match finish {
            Finish::Acrylic => 3,
            Finish::Mica => 2,
            Finish::Solid => 1,
        };
        // SAFETY: the live HWND belongs to this window. DWM copies the four-byte
        // attributes and MARGINS during the synchronous calls.
        unsafe {
            // Avoid a second caption drawn by DWM behind the custom header.
            const GWL_STYLE: i32 = -16;
            const WS_CAPTION: i32 = 0x00c00000;
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            if style & WS_CAPTION != 0 {
                SetWindowLongW(hwnd, GWL_STYLE, style & !WS_CAPTION);
                SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x37); // FRAMECHANGED without moving or activating
            }
            DwmSetWindowAttribute(hwnd, 20, &1, 4);
            DwmSetWindowAttribute(hwnd, 33, &2, 4);
            let frame = DwmExtendFrameIntoClientArea(hwnd, &Margins(-1, -1, -1, -1));
            let result = DwmSetWindowAttribute(hwnd, 38, &material, 4);
            cfg!(feature = "gpu") && frame >= 0 && result >= 0
        }
    })
}
#[cfg(not(windows))]
pub fn apply(_: window::Id, _: Finish) -> Task<bool> {
    Task::done(false)
}
