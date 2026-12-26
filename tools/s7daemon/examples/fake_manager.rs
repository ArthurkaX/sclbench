//! A stand-in for SIMATIC Manager to smoke-test the daemon under wine: an MDI frame of the class
//! `s7tgtopx` whose children carry titles of the real format (`<name> -- <path>`, from the VM's
//! raw/daemon-detect.txt) and, as the Manager's project windows, a hidden and a visible
//! tree/list pair with `plant / SIMATIC 300(1) / CPU314 / S7 Program / Blocks` selected in the tree
//! and FC999, FB6 in the list. Copy the built exe to `s7tgtopx.exe`, start it, then run
//! `s7daemon.exe --detect`. Titles may be given as arguments.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use windows_sys::core::w;

    static mut CLIENT: HWND = std::ptr::null_mut();
    unsafe extern "system" fn frame(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == WM_DESTROY {
            unsafe { PostQuitMessage(0) };
            return 0;
        }
        unsafe { DefFrameProcW(h, CLIENT, m, wp, lp) }
    }
    unsafe extern "system" fn child(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe { DefMDIChildProcW(h, m, wp, lp) }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    /// The Manager's tree and list in a project window; `shown` false: the hidden pair.
    unsafe fn panes(parent: HWND, inst: HINSTANCE, shown: bool) {
        let vis = if shown { WS_VISIBLE } else { 0 };
        unsafe {
            let tv = CreateWindowExW(
                0,
                w!("SysTreeView32"),
                std::ptr::null(),
                WS_CHILD | vis,
                0,
                0,
                180,
                160,
                parent,
                24 as HMENU,
                inst,
                std::ptr::null(),
            );
            let lv = CreateWindowExW(
                0,
                w!("SysListView32"),
                std::ptr::null(),
                WS_CHILD | vis | LVS_LIST,
                190,
                0,
                200,
                160,
                parent,
                25 as HMENU,
                inst,
                std::ptr::null(),
            );
            let path = if shown {
                ["plant", "SIMATIC 300(1)", "CPU314", "S7 Program", "Blocks"]
            } else {
                ["Generic1", "x", "x", "x", "x"]
            };
            let mut item: HTREEITEM = TVI_ROOT;
            let mut texts = Vec::new();
            for p in path {
                texts.push(wide(p));
                let mut ins: TVINSERTSTRUCTW = std::mem::zeroed();
                ins.hParent = item;
                ins.hInsertAfter = TVI_LAST;
                ins.Anonymous.item.mask = TVIF_TEXT;
                ins.Anonymous.item.pszText = texts.last_mut().unwrap().as_mut_ptr();
                item =
                    SendMessageW(tv, TVM_INSERTITEMW, 0, &ins as *const _ as LPARAM) as HTREEITEM;
            }
            SendMessageW(tv, TVM_SELECTITEM, TVGN_CARET as usize, item as LPARAM);
            for (i, name) in ["System data", "FC999", "FB6", "OB1"].iter().enumerate() {
                let mut t = wide(name);
                let mut it: LVITEMW = std::mem::zeroed();
                it.mask = LVIF_TEXT;
                it.iItem = i as i32;
                it.pszText = t.as_mut_ptr();
                SendMessageW(lv, LVM_INSERTITEMW, 0, &it as *const _ as LPARAM);
            }
            if shown {
                for i in [1usize, 2] {
                    let mut st: LVITEMW = std::mem::zeroed();
                    st.stateMask = LVIS_SELECTED;
                    st.state = LVIS_SELECTED;
                    SendMessageW(lv, LVM_SETITEMSTATE, i, &st as *const _ as LPARAM);
                }
            }
        }
    }
    let mut titles: Vec<String> = std::env::args().skip(1).collect();
    if titles.is_empty() {
        titles = vec![
            r"plant -- C:\S7Proj\plantB".into(),
            r"plant -- C:\S7Proj\plantA".into(),
        ];
    }
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_TREEVIEW_CLASSES | ICC_LISTVIEW_CLASSES,
        };
        InitCommonControlsEx(&icc);
        let inst = GetModuleHandleW(std::ptr::null());
        let fc = WNDCLASSW {
            lpfnWndProc: Some(frame),
            hInstance: inst,
            lpszClassName: w!("s7tgtopx"),
            ..std::mem::zeroed()
        };
        let cc = WNDCLASSW {
            lpfnWndProc: Some(child),
            hInstance: inst,
            lpszClassName: w!("FakeS7Child"),
            ..std::mem::zeroed()
        };
        RegisterClassW(&fc);
        RegisterClassW(&cc);
        let f = CreateWindowExW(
            0,
            w!("s7tgtopx"),
            w!("SIMATIC Manager - plant"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            50,
            50,
            800,
            500,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            std::ptr::null(),
        );
        let ccs = CLIENTCREATESTRUCT {
            hWindowMenu: std::ptr::null_mut(),
            idFirstChild: 1000,
        };
        CLIENT = CreateWindowExW(
            0,
            w!("MDICLIENT"),
            std::ptr::null(),
            WS_CHILD | WS_CLIPCHILDREN | WS_VISIBLE,
            0,
            0,
            780,
            450,
            f,
            std::ptr::null_mut(),
            inst,
            &ccs as *const _ as *const _,
        );
        for t in &titles {
            let wt = wide(t);
            let c = CreateMDIWindowW(
                w!("FakeS7Child"),
                wt.as_ptr(),
                WS_VISIBLE | WS_OVERLAPPEDWINDOW,
                10,
                10,
                420,
                220,
                CLIENT,
                inst,
                0,
            );
            panes(c, inst, false);
            panes(c, inst, true);
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
