use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::sync::{Arc, Mutex};

fn is_supported_image_source(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|s| s.to_str())
            .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "pdf" | "docx"))
            .unwrap_or(false)
}

/// Collects `.pdf` and `.docx` files from dropped/pasted paths, expanding direct children of
/// dropped folders (sorted by file name) while preserving order and deduplicating paths.
pub fn collect_supported_image_source_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for path in paths {
        if is_supported_image_source(path) {
            if seen.insert(path.clone()) {
                out.push(path.clone());
            }
        } else if path.is_dir() {
            if let Ok(entries) = fs::read_dir(path) {
                let mut children: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| is_supported_image_source(p))
                    .collect();
                children.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
                for child in children {
                    if seen.insert(child.clone()) {
                        out.push(child);
                    }
                }
            }
        }
    }

    out
}

#[cfg(windows)]
mod win32_impl {
    use super::*;
    use core::ffi::c_void;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::ptr;

    const WM_COPYGLOBALDATA: u32 = 0x0049;
    const WM_COPYDATA: u32 = 0x004A;
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_DROPFILES: u32 = 0x0233;
    const MSGFLT_ALLOW: u32 = 1;
    const DROP_SUBCLASS_ID: usize = 0x4B49_4E44;

    type SubclassProc =
        unsafe extern "system" fn(*mut c_void, u32, usize, isize, usize, usize) -> isize;

    #[link(name = "ole32")]
    extern "system" {
        fn RevokeDragDrop(hwnd: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn ChangeWindowMessageFilterEx(
            hwnd: *mut c_void,
            message: u32,
            action: u32,
            pchangefilterstruct: *mut c_void,
        ) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragAcceptFiles(hwnd: *mut c_void, f_accept: i32);
        fn DragQueryFileW(
            h_drop: *mut c_void,
            i_file: u32,
            lpsz_file: *mut u16,
            cch: u32,
        ) -> u32;
        fn DragFinish(h_drop: *mut c_void);
    }

    #[link(name = "comctl32")]
    extern "system" {
        fn SetWindowSubclass(
            hwnd: *mut c_void,
            pfn_subclass: Option<SubclassProc>,
            uid_subclass: usize,
            dw_ref_data: usize,
        ) -> i32;
        fn RemoveWindowSubclass(
            hwnd: *mut c_void,
            pfn_subclass: Option<SubclassProc>,
            uid_subclass: usize,
        ) -> i32;
        fn DefSubclassProc(
            hwnd: *mut c_void,
            u_msg: u32,
            w_param: usize,
            l_param: isize,
        ) -> isize;
    }

    struct DropSubclassState {
        dropped_queue: Arc<Mutex<Vec<PathBuf>>>,
        egui_ctx: egui::Context,
    }

    unsafe fn read_hdrop_paths(h_drop: *mut c_void) -> Vec<PathBuf> {
        let count = DragQueryFileW(h_drop, u32::MAX, ptr::null_mut(), 0);
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            let len = DragQueryFileW(h_drop, i, ptr::null_mut(), 0);
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let written = DragQueryFileW(h_drop, i, buf.as_mut_ptr(), len + 1);
            if written > 0 {
                let os_str = OsString::from_wide(&buf[..written as usize]);
                out.push(PathBuf::from(os_str));
            }
        }
        out
    }

    unsafe extern "system" fn drop_subclass_proc(
        hwnd: *mut c_void,
        u_msg: u32,
        w_param: usize,
        l_param: isize,
        uid_subclass: usize,
        dw_ref_data: usize,
    ) -> isize {
        match u_msg {
            WM_DROPFILES => {
                let h_drop = w_param as *mut c_void;
                let paths = read_hdrop_paths(h_drop);
                DragFinish(h_drop);

                if !paths.is_empty() && dw_ref_data != 0 {
                    let state = &*(dw_ref_data as *const DropSubclassState);
                    if let Ok(mut queue) = state.dropped_queue.lock() {
                        queue.extend(paths);
                    }
                    state.egui_ctx.request_repaint();
                }
                0
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(drop_subclass_proc), uid_subclass);
                if dw_ref_data != 0 {
                    drop(Box::from_raw(dw_ref_data as *mut DropSubclassState));
                }
                DefSubclassProc(hwnd, u_msg, w_param, l_param)
            }
            _ => DefSubclassProc(hwnd, u_msg, w_param, l_param),
        }
    }

    /// Replaces OLE drag-and-drop with `WM_DROPFILES` and allows Explorer drop messages across UIPI
    /// when the application runs elevated.
    pub fn install_win32_file_drop<W: HasWindowHandle>(
        window: &W,
        egui_ctx: egui::Context,
        dropped_queue: Arc<Mutex<Vec<PathBuf>>>,
    ) -> bool {
        let Ok(handle) = window.window_handle() else {
            return false;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return false;
        };
        let hwnd = win32.hwnd.get() as *mut c_void;
        if hwnd.is_null() {
            return false;
        }

        let state_ptr = Box::into_raw(Box::new(DropSubclassState {
            dropped_queue,
            egui_ctx,
        }));

        unsafe {
            let _ = RevokeDragDrop(hwnd);
            let _ = ChangeWindowMessageFilterEx(hwnd, WM_DROPFILES, MSGFLT_ALLOW, ptr::null_mut());
            let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, ptr::null_mut());
            let _ =
                ChangeWindowMessageFilterEx(hwnd, WM_COPYGLOBALDATA, MSGFLT_ALLOW, ptr::null_mut());
            DragAcceptFiles(hwnd, 1);

            if SetWindowSubclass(
                hwnd,
                Some(drop_subclass_proc),
                DROP_SUBCLASS_ID,
                state_ptr as usize,
            ) == 0
            {
                drop(Box::from_raw(state_ptr));
                return false;
            }
        }

        true
    }
}

#[cfg(windows)]
pub use win32_impl::install_win32_file_drop;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_collect_supported_image_source_files() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp_root = std::env::temp_dir().join(format!("kindle_win_drop_test_{nanos}"));
        let sub_dir = tmp_root.join("folder");
        fs::create_dir_all(&sub_dir).unwrap();

        let direct_pdf = tmp_root.join("sample.PDF");
        let ignored_txt = tmp_root.join("notes.txt");
        let dir_docx = sub_dir.join("b.docx");
        let dir_pdf = sub_dir.join("a.pdf");
        let dir_ignored = sub_dir.join("c.epub");

        fs::write(&direct_pdf, b"%PDF-1.4").unwrap();
        fs::write(&ignored_txt, b"text").unwrap();
        fs::write(&dir_docx, b"docx").unwrap();
        fs::write(&dir_pdf, b"%PDF-1.4").unwrap();
        fs::write(&dir_ignored, b"epub").unwrap();

        let collected = collect_supported_image_source_files(&[
            direct_pdf.clone(),
            ignored_txt.clone(),
            direct_pdf.clone(),
            sub_dir.clone(),
            tmp_root.join("missing.pdf"),
        ]);

        assert_eq!(collected, vec![direct_pdf, dir_pdf, dir_docx]);

        let _ = fs::remove_dir_all(&tmp_root);
    }
}
