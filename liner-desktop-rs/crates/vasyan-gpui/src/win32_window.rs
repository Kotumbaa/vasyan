#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;

    const SW_MAXIMIZE: i32 = 3;
    const SW_RESTORE: i32 = 9;
    const WM_NCLBUTTONDOWN: u32 = 0x00A1;
    const HTCAPTION: usize = 2;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetActiveWindow() -> *mut c_void;
        fn IsZoomed(hwnd: *mut c_void) -> i32;
        fn ShowWindowAsync(hwnd: *mut c_void, cmd_show: i32) -> i32;
        fn ReleaseCapture() -> i32;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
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
    pub fn start_drag() {}
}

pub fn toggle_maximize() {
    imp::toggle_maximize();
}

pub fn start_drag() {
    imp::start_drag();
}
