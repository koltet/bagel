// Bagel: a lightweight native Windows music player. Raw Win32 + Media Foundation, no crates, no std.
#![no_std]
#![no_main]
#![windows_subsystem = "windows"]
#![allow(static_mut_refs, non_snake_case, dead_code)]

extern crate alloc;

mod sys;
mod util;
mod state;
mod library;
mod draw;
mod view;
mod player;
mod popup;
mod tags;
mod menus;
mod ui;

use alloc::boxed::Box;
use core::ffi::c_void;
use core::ptr::{null, null_mut};
use library::*;
use menus::exe_path;
use player::*;
use state::*;
use sys::*;
use util::*;

#[global_allocator]
static ALLOC: CrtAlloc = CrtAlloc;

#[cfg(feature = "selftest")]
mod selftest;

#[no_mangle]
pub unsafe extern "system" fn wWinMain(inst: HINSTANCE, _: HINSTANCE, cmd: *const u16, show: i32) -> i32 {
    G_LIB = Box::into_raw(Box::new(Library::new()));
    #[cfg(feature = "selftest")]
    { let _ = (inst, show, cmd); return selftest::self_test() }
    #[cfg(not(feature = "selftest"))]
    run(inst, show, arg_path(cmd))
}

// The file Explorer passes ("Open with": `"bagel.exe" "%1"`), without quotes; empty if none.
unsafe fn arg_path(cmd: *const u16) -> WS {
    let all = WS::from_ptr(cmd);
    let mut s = all.s();
    let blank = |c: &u16| *c == b' ' as u16 || *c == b'\t' as u16;
    while s.first().is_some_and(blank) { s = &s[1..]; }
    if s.first() == Some(&(b'"' as u16)) {
        s = &s[1..];
        if let Some(e) = s.iter().position(|&c| c == b'"' as u16) { s = &s[..e]; }
    }
    while s.last().is_some_and(blank) { s = &s[..s.len() - 1]; }
    WS::from_wide(s)
}

#[allow(dead_code)]
unsafe fn run(inst: HINSTANCE, show: i32, open: WS) -> i32 {
    if !open.is_empty() {   // already running: hand the file to that window instead
        let other = FindWindowW(w!("BagelMain").as_ptr(), null());
        if other != 0 {
            let cds = COPYDATASTRUCT { dwData: COPY_OPEN, cbData: (open.len() * 2) as u32, lpData: open.ptr() as *const c_void };
            SendMessageW(other, WM_COPYDATA, 0, &cds as *const COPYDATASTRUCT as LPARAM);
            return 0;
        }
    }
    G_RAND_STATE = GetTickCount64() as u32 | 1;
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    if !succeeded(CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)) { return 1 }

    let gdip_in = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: null_mut(), SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
    let mut gdip_token = 0usize;
    GdiplusStartup(&mut gdip_token, &gdip_in, null_mut());   // left running until the process exits

    let icc = INITCOMMONCONTROLSEX { dwSize: core::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                                     dwICC: ICC_LISTVIEW_CLASSES | ICC_BAR_CLASSES | ICC_STANDARD_CLASSES };
    InitCommonControlsEx(&icc);

    let mut old = exe_path();
    old.a(".old");
    DeleteFileW(old.ptr());   // left by the last update (see on_update_checked)
    init_settings_path();
    let first_run = !G_SETTINGS_PATH.is_empty() && GetFileAttributesW(G_SETTINGS_PATH.ptr()) == INVALID_FILE_ATTRIBUTES;
    load_settings();
    load_playlists();
    if first_run {   // no settings yet: library = every fixed drive (system folders are skipped by the scan)
        let drives = GetLogicalDrives();
        for i in 0..26u16 {
            let root = [b'A' as u16 + i, b':' as u16, b'\\' as u16, 0];
            if drives & (1 << i) != 0 && GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED { G_FOLDERS.push(WS::from_wide(&root[..3])); }
        }
        save_settings();
    }
    G_BG_BRUSH = CreateSolidBrush(BG);
    G_EDIT_BRUSH = CreateSolidBrush(EDIT_BG);

    G_THUMB_WAKE = CreateEventW(null_mut(), 0, 0, null());
    let th = CreateThread(null_mut(), 0, thumb_thread, null_mut(), 0, null_mut());
    if th != 0 { SetThreadPriority(th, THREAD_PRIORITY_BELOW_NORMAL); CloseHandle(th); }

    let arrow = LoadCursorW(0, IDC_ARROW as *const u16);
    let mut sc: WNDCLASSEXW = core::mem::zeroed();
    sc.cbSize = core::mem::size_of::<WNDCLASSEXW>() as u32;
    sc.lpfnWndProc = Some(ui::scroll_proc);
    sc.hInstance = inst;
    sc.hCursor = arrow;
    sc.lpszClassName = w!("BagelScroll").as_ptr();
    RegisterClassExW(&sc);
    sc.lpfnWndProc = Some(menus::queue_proc);
    sc.lpszClassName = w!("BagelQueue").as_ptr();
    RegisterClassExW(&sc);
    sc.lpfnWndProc = Some(tags::tags_proc);
    sc.hbrBackground = G_BG_BRUSH;
    sc.lpszClassName = w!("BagelTags").as_ptr();
    RegisterClassExW(&sc);

    let mut pc: WNDCLASSEXW = core::mem::zeroed();
    pc.cbSize = sc.cbSize;
    pc.style = CS_DROPSHADOW;
    pc.lpfnWndProc = Some(popup::popup_proc);
    pc.hInstance = inst;
    pc.hCursor = arrow;
    pc.lpszClassName = w!("BagelPopup").as_ptr();
    RegisterClassExW(&pc);

    let mut wc: WNDCLASSEXW = core::mem::zeroed();
    wc.cbSize = sc.cbSize;
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = Some(ui::wnd_proc);
    wc.hInstance = inst;
    wc.hCursor = arrow;
    wc.hbrBackground = G_BG_BRUSH;
    wc.lpszClassName = w!("BagelMain").as_ptr();
    wc.hIcon = LoadIconW(inst, 1 as *const u16);
    if wc.hIcon == 0 { wc.hIcon = LoadIconW(0, IDI_APPLICATION as *const u16); }
    RegisterClassExW(&wc);

    let sys_dpi = GetDpiForSystem() as i32;
    let hwnd = CreateWindowExW(WS_EX_CONTROLPARENT, wc.lpszClassName, w!("Bagel Player").as_ptr(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                               CW_USEDEFAULT, CW_USEDEFAULT, MulDiv(960, sys_dpi, 96), MulDiv(640, sys_dpi, 96), 0, 0, inst, null_mut());
    if hwnd == 0 { return 1 }
    let dark: i32 = 1;
    DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const c_void, 4);          // DWMWA_USE_IMMERSIVE_DARK_MODE
    let caption: COLORREF = BG;   // title bar blends into the window (Windows 11)
    DwmSetWindowAttribute(hwnd, 35, &caption as *const u32 as *const c_void, 4);       // DWMWA_CAPTION_COLOR
    let no_border: COLORREF = 0xFFFF_FFFE;   // DWMWA_COLOR_NONE: no accent-coloured outline when active
    DwmSetWindowAttribute(hwnd, 34, &no_border as *const u32 as *const c_void, 4);     // DWMWA_BORDER_COLOR
    let corners: i32 = 1;   // DWMWCP_DONOTROUND: square corners on Windows 11, by request
    DwmSetWindowAttribute(hwnd, 33, &corners as *const i32 as *const c_void, 4);       // DWMWA_WINDOW_CORNER_PREFERENCE

    if !init_engine() {
        MessageBoxW(hwnd, w!("Could not initialise Media Foundation audio playback.").as_ptr(), APP_NAME.as_ptr(), MB_ICONERROR);
    } else {
        apply_volume();
    }

    ShowWindow(hwnd, show);
    SetFocus(G_LIST);
    UpdateWindow(hwnd);
    view::update_status();
    register_open_with();
    play_path(&open);
    if !G_FOLDERS.is_empty() { start_scan(); }

    let mut msg: MSG = core::mem::zeroed();
    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
        if msg.message == WM_KEYDOWN {
            let focus = GetFocus();
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let typing = focus == G_SEARCH || focus == G_RENAME_EDIT;
            let k = msg.wParam as u32;
            if ctrl && k == VK_BACK && (msg.hwnd == G_SEARCH || msg.hwnd == G_RENAME_EDIT) { ui::delete_word(msg.hwnd); continue }
            if k == VK_SPACE && !typing && !ctrl { toggle_play(); continue }
            if G_KEY_LOCAL != 0 && k == G_KEY_LOCAL && !typing && !ctrl { toggle_play(); continue }
            if ctrl && k == b'F' as u32 {   // leaves the full view: the search box is hidden there
                menus::set_full_view(false);
                SetFocus(G_SEARCH);
                SendMessageW(G_SEARCH, EM_SETSEL, 0, -1);
                continue;
            }
            // Left / Right skip 5 s wherever the focus is (not while typing), so the seek bar never takes them
            if (k == VK_LEFT || k == VK_RIGHT) && !typing && !ctrl && !G_ENGINE.is_null() && G_LOADED {
                seek_by(if k == VK_LEFT { -5.0 } else { 5.0 });
                continue;
            }
            // Up / Down: volume ±5% the same way (the song list no longer moves its selection with them)
            if (k == VK_UP || k == VK_DOWN) && !typing && !ctrl { step_volume(if k == VK_UP { 5 } else { -5 }); continue }
        }
        if IsDialogMessageW(hwnd, &mut msg) != 0 { continue }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    if !G_ENGINE.is_null() { me_shutdown(G_ENGINE); com_release(G_ENGINE); }
    MFShutdown();
    if G_RELAUNCH {
        let mut si: STARTUPINFOW = core::mem::zeroed();
        si.cb = core::mem::size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = core::mem::zeroed();
        let exe = exe_path();
        if CreateProcessW(exe.ptr(), null_mut(), null_mut(), null_mut(), 0, 0, null_mut(), null(), &mut si, &mut pi) != 0 {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
    }
    CoUninitialize();
    0
}
