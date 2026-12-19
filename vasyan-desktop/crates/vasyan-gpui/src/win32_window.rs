#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;

    const SW_MAXIMIZE: i32 = 3;
    const SW_RESTORE: i32 = 9;
    const WM_NCLBUTTONDOWN: u32 = 0x00A1;
    const HTCAPTION: usize = 2;
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetActiveWindow() -> *mut c_void;
        fn IsZoomed(hwnd: *mut c_void) -> i32;
        fn ShowWindowAsync(hwnd: *mut c_void, cmd_show: i32) -> i32;
        fn ReleaseCapture() -> i32;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            hwnd_insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }

    pub fn toggle_maximize() {
        unsafe {
            let hwnd = GetActiveWindow();
            if hwnd.is_null() {
                return;
            }
            if IsZoomed(hwnd) != 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            } else {
                ShowWindowAsync(hwnd, SW_MAXIMIZE);
            }
        }
    }

    pub fn restore_if_maximized() {
        unsafe {
            let hwnd = GetActiveWindow();
            if hwnd.is_null() {
                return;
            }
            if IsZoomed(hwnd) != 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            }
        }
    }

    pub fn set_always_on_top(enabled: bool) {
        unsafe {
            let hwnd = GetActiveWindow();
            if hwnd.is_null() {
                return;
            }
            let after = if enabled {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            } as *mut c_void;
            SetWindowPos(
                hwnd,
                after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn start_drag() {
        unsafe {
            let hwnd = GetActiveWindow();
            if hwnd.is_null() {
                return;
            }
            ReleaseCapture();
            // Must be async (PostMessageW, never SendMessageW) to avoid re-entering
            // GPUI's window_procedure while App's RefCell is mutably borrowed.
            PostMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn toggle_maximize() {}
    pub fn restore_if_maximized() {}
    pub fn set_always_on_top(_enabled: bool) {}
    pub fn start_drag() {}
}

pub fn toggle_maximize() {
    imp::toggle_maximize();
}

pub fn restore_if_maximized() {
    imp::restore_if_maximized();
}

pub fn set_always_on_top(enabled: bool) {
    imp::set_always_on_top(enabled);
}

pub fn start_drag() {
    imp::start_drag();
}
