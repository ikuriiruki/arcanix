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
    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn SetWindowSubclass(hwnd: isize, proc_: Subclass, id: usize, data: usize) -> i32;
        fn DefSubclassProc(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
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
        fn GetWindowDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
        fn GetWindowRect(hwnd: isize, rect: *mut [i32; 4]) -> i32;
        fn FillRect(dc: isize, rect: *const [i32; 4], brush: isize) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetStockObject(kind: i32) -> isize;
    }
    type Subclass = unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize;
    const GWL_STYLE: i32 = -16;
    const WS_CAPTION: u32 = 0x00c00000;
    /// Paints the window's GDI surface black, which reads as clear glass under
    /// the frame extended into the client area.
    unsafe fn blank(hwnd: isize) {
        // SAFETY: plain GDI calls on a live window; the DC is released.
        unsafe {
            let mut r = [0; 4];
            GetWindowRect(hwnd, &mut r);
            let dc = GetWindowDC(hwnd);
            FillRect(dc, &[0, 0, r[2] - r[0], r[3] - r[1]], GetStockObject(4)); // BLACK_BRUSH
            ReleaseDC(hwnd, dc);
        }
    }
    // The GPU frame is a DirectComposition visual over the window's GDI surface,
    // and wherever the glass is see-through that surface shows. DefWindowProc
    // paints a classic caption (icon, title, buttons) into it on creation,
    // activation, title and icon changes; winit also re-adds WS_CAPTION whenever
    // its window flags change. Keep the caption style off and the surface empty.
    unsafe extern "system" fn no_caption(
        hwnd: isize,
        msg: u32,
        w: usize,
        l: isize,
        _: usize,
        _: usize,
    ) -> isize {
        const WM_SETTEXT: u32 = 0x000c;
        const WM_STYLECHANGING: u32 = 0x007c;
        const WM_SETICON: u32 = 0x0080;
        const WM_NCPAINT: u32 = 0x0085;
        const WM_NCACTIVATE: u32 = 0x0086;
        // SAFETY: lParam layouts follow each message's contract; everything else
        // is forwarded untouched to the next window procedure.
        unsafe {
            match msg {
                WM_STYLECHANGING if w as i32 == GWL_STYLE => {
                    (*(l as *mut [u32; 2]))[1] &= !WS_CAPTION // STYLESTRUCT { old, new }
                }
                WM_NCPAINT => return 0,
                // lParam -1: track activation without repainting the frame.
                WM_NCACTIVATE => return DefSubclassProc(hwnd, msg, w, -1),
                WM_SETTEXT | WM_SETICON => {
                    let r = DefSubclassProc(hwnd, msg, w, l);
                    blank(hwnd);
                    return r;
                }
                _ => {}
            }
            DefSubclassProc(hwnd, msg, w, l)
        }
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
        // SAFETY: the live HWND belongs to this window, and window::run executes on
        // its owning thread, as subclassing requires. DWM copies the four-byte
        // attributes and MARGINS during the synchronous calls.
        unsafe {
            SetWindowSubclass(hwnd, no_caption, 1, 0);
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            if style & WS_CAPTION != 0 {
                SetWindowLongW(hwnd, GWL_STYLE, (style & !WS_CAPTION) as i32);
                SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x37); // FRAMECHANGED without moving or activating
            }
            DwmSetWindowAttribute(hwnd, 20, &1, 4);
            DwmSetWindowAttribute(hwnd, 33, &2, 4);
            let frame = DwmExtendFrameIntoClientArea(hwnd, &Margins(-1, -1, -1, -1));
            let result = DwmSetWindowAttribute(hwnd, 38, &material, 4);
            if cfg!(feature = "gpu") {
                blank(hwnd) // the software renderer presents through this very surface
            }
            cfg!(feature = "gpu") && frame >= 0 && result >= 0
        }
    })
}
#[cfg(not(windows))]
pub fn apply(_: window::Id, _: Finish) -> Task<bool> {
    Task::done(false)
}
