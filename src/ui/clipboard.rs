use std::path::PathBuf;

/// Reads dropped/copied file paths (`CF_HDROP`) from the Windows clipboard.
#[cfg(windows)]
pub fn read_clipboard_file_paths() -> Vec<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    const CF_HDROP: u32 = 15;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd_new_owner: *mut core::ffi::c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn GetClipboardData(u_format: u32) -> *mut core::ffi::c_void;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragQueryFileW(
            h_drop: *mut core::ffi::c_void,
            i_file: u32,
            lpsz_file: *mut u16,
            cch: u32,
        ) -> u32;
    }

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }

    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP) == 0 {
            return Vec::new();
        }
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Vec::new();
        }
        let _guard = ClipboardGuard;

        let hdrop = GetClipboardData(CF_HDROP);
        if hdrop.is_null() {
            return Vec::new();
        }

        let count = DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0);
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0);
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let written = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1);
            if written > 0 {
                let os_str = OsString::from_wide(&buf[..written as usize]);
                out.push(PathBuf::from(os_str));
            }
        }
        out
    }
}

#[cfg(not(windows))]
pub fn read_clipboard_file_paths() -> Vec<PathBuf> {
    Vec::new()
}
