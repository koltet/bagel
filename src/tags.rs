// "Tags" (the ⋯ menu: the playing song; a song's right-click menu: that song): a small window that shows
// and edits a song's tags (the fields Pretzel sets), and the code that saves them. Windows' property system does the reading and writing.
#![allow(static_mut_refs)]

use crate::draw::*;
use crate::library::*;
use crate::menus::set_lib_tab;
use crate::player::*;
use crate::state::*;
use crate::sys::*;
use crate::ui::{button_proc, delete_word};
use crate::util::*;
use crate::view::rebuild_view;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::{null, null_mut};

const COUNT: usize = 9;
const ARTIST: usize = 1;
const YEAR: usize = 4;
const TRACK_NO: usize = 5;
const GENRE: usize = 7;
static LABELS: [&[u16]; COUNT] = [w!("Title"), w!("Artist"), w!("Album"), w!("Album artist"), w!("Year"), w!("Track"), w!("Disc"),
                                  w!("Genre"), w!("Comment")];
static KEYS: [&PROPERTYKEY; COUNT] = [&PKEY_TITLE, &PKEY_MUSIC_ARTIST, &PKEY_MUSIC_ALBUM_TITLE, &PKEY_MUSIC_ALBUM_ARTIST, &PKEY_MEDIA_YEAR,
                                      &PKEY_MUSIC_TRACK_NUMBER, &PKEY_MUSIC_PART_OF_SET, &PKEY_MUSIC_GENRE, &PKEY_COMMENT];
pub type Tags = [WS; COUNT];

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------
pub unsafe fn read_tags(path: &WS) -> Option<Tags> {
    let mut ps: *mut c_void = null_mut();
    if !succeeded(SHGetPropertyStoreFromParsingName(path.ptr(), null_mut(), GPS_DEFAULT, &IID_IPROPERTY_STORE, &mut ps)) { return None }
    let tags = core::array::from_fn(|f| {
        let mut out = WS::new();
        let mut v = PROPVARIANT::default();
        let mut p: *mut u16 = null_mut();   // several artists / genres are joined with "; "
        if succeeded(ps_get_value(ps, KEYS[f], &mut v)) && v.vt != VT_EMPTY && succeeded(PropVariantToStringAlloc(&v, &mut p)) {
            out = WS::from_ptr(p);
            CoTaskMemFree(p as *mut c_void);
        }
        PropVariantClear(&mut v);
        out
    });
    com_release(ps);
    Some(tags)
}

// The ID3v2.4 tag at the start of a file without its year (TDRC), the same size. None: no such tag or
// frame, or a layout this doesn't handle (tag flags, a frame running past the end).
pub fn id3_without_year(tag: &[u8]) -> Option<Vec<u8>> {
    if tag.len() < 10 || tag[..4] != *b"ID3\x04" || tag[5] != 0 { return None }
    let mut out = tag[..10].to_vec();
    let mut p = 10;
    while p + 10 <= tag.len() && tag[p] != 0 {
        let end = p + 10 + syncsafe(&tag[p + 4..]);
        if end > tag.len() { return None }
        if tag[p..p + 4] != *b"TDRC" { out.extend_from_slice(&tag[p..end]); }
        p = end;
    }
    if out.len() == p { return None }
    out.resize(tag.len(), 0);
    Some(out)
}
fn syncsafe(b: &[u8]) -> usize { b[..4].iter().fold(0, |n, &x| n << 7 | (x & 127) as usize) }

// The whole ID3v2 tag (header included) of the open file `h`, or nothing.
unsafe fn read_id3(h: HANDLE) -> Vec<u8> {
    let mut tag = alloc::vec![0u8; 10];
    let mut n = 0u32;
    if ReadFile(h, tag.as_mut_ptr() as *mut c_void, 10, &mut n, null_mut()) == 0 || n != 10 || tag[..3] != *b"ID3" { return Vec::new() }
    let size = syncsafe(&tag[6..]);
    if size as u64 + 10 > GetFileSize(h, null_mut()) as u64 { return Vec::new() }
    tag.resize(10 + size, 0);
    if ReadFile(h, tag.as_mut_ptr().add(10) as *mut c_void, size as u32, &mut n, null_mut()) == 0 || n as usize != size { return Vec::new() }
    tag
}

unsafe fn open_file(path: &WS, access: u32) -> HANDLE { CreateFileW(path.ptr(), access, FILE_SHARE_READ, null_mut(), OPEN_EXISTING, 0, 0) }

unsafe fn write_start(path: &WS, data: &[u8]) -> bool {   // overwrites the first bytes of a file
    let h = open_file(path, GENERIC_WRITE);
    if h == INVALID_HANDLE_VALUE { return false }
    let mut n = 0u32;
    let ok = WriteFile(h, data.as_ptr() as *const c_void, data.len() as u32, &mut n, null_mut()) != 0 && n as usize == data.len();
    CloseHandle(h) != 0 && ok
}

unsafe fn set_value(ps: *mut c_void, f: usize, text: &WS) -> bool {
    let mut v = PROPVARIANT::default();   // points at our own strings (SetValue copies), so it is never cleared
    // Both are lists to Windows: "A; B" is two artists, but MP3s keep only the first of several genres, so
    // what was typed there stays one genre.
    let parts: Vec<WS> = text.s().split(|&c| f == ARTIST && c == b';' as u16).map(trim).filter(|p| !p.is_empty()).map(WS::from_wide).collect();
    let ptrs: Vec<*const u16> = parts.iter().map(|p| p.ptr()).collect();
    let number = wtoi(text.s());
    if f == YEAR || f == TRACK_NO {
        if number > 0 { v.vt = VT_UI4; v.data[0] = number as u64; }
    } else if f == ARTIST || f == GENRE {
        if !ptrs.is_empty() { v.vt = VT_VECTOR | VT_LPWSTR; v.data = [ptrs.len() as u64, ptrs.as_ptr() as u64]; }
    } else if !text.is_empty() {
        v.vt = VT_LPWSTR;
        v.data[0] = text.ptr() as u64;
    }   // left empty: removes the tag
    succeeded(ps_set_value(ps, KEYS[f], &v))
}
pub fn trim(mut s: &[u16]) -> &[u16] {
    while let [32, rest @ ..] = s { s = rest; }
    while let [rest @ .., 32] = s { s = rest; }
    s
}

// Saves the fields that are Some; everything else in the file (cover, other tags, audio) is left alone.
pub unsafe fn write_tags(path: &WS, new: &[Option<WS>; COUNT]) -> bool {
    // the player lets go of the file a moment after it is told to
    let started = GetTickCount64();
    let mut h = open_file(path, GENERIC_READ | GENERIC_WRITE);
    while h == INVALID_HANDLE_VALUE && GetTickCount64() - started < 2000 {
        Sleep(20);
        h = open_file(path, GENERIC_READ | GENERIC_WRITE);
    }
    if h == INVALID_HANDLE_VALUE { return false }
    // Windows reports success but leaves an existing ID3v2.4 year as it was; it does write one that isn't
    // there. So the old one is taken out first, and put back if saving fails.
    let tag = if new[YEAR].is_some() { read_id3(h) } else { Vec::new() };
    CloseHandle(h);
    let stripped = id3_without_year(&tag);
    if let Some(t) = &stripped { if !write_start(path, t) { write_start(path, &tag); return false } }

    let mut ps: *mut c_void = null_mut();
    let mut ok = succeeded(SHGetPropertyStoreFromParsingName(path.ptr(), null_mut(), GPS_READWRITE, &IID_IPROPERTY_STORE, &mut ps));
    if ok {
        for f in 0..COUNT { if let Some(t) = &new[f] { ok = ok && set_value(ps, f, t); } }
        ok = ok && succeeded(ps_commit(ps));
        com_release(ps);
    }
    if !ok && stripped.is_some() { write_start(path, &tag); }
    ok
}

// ---------------------------------------------------------------------------
// Window
// ---------------------------------------------------------------------------
const IDC_FIELD: i32 = 500;   // + field
static mut WND: HWND = 0;
static mut EDITS: [HWND; COUNT] = [0; COUNT];
static mut PATH: WS = WS::new();
static mut SHOWN: Tags = [const { WS::new() }; COUNT];   // the fields' text when the window opened

fn field_rect(f: usize) -> RECT { let y = s(12) + f as i32 * s(36); rc(s(112), y, s(404), y + s(30)) }

unsafe fn edit_text(h: HWND) -> WS {
    let mut buf = alloc::vec![0u16; GetWindowTextLengthW(h).max(0) as usize + 1];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    WS::from_wide(trim(&buf[..n.max(0) as usize]))
}

unsafe fn close(h: HWND) {
    EnableWindow(G_HWND, 1);   // first, or Windows activates some other app's window
    DestroyWindow(h);
}

unsafe fn save(h: HWND) {
    let new: [Option<WS>; COUNT] = core::array::from_fn(|f| { let t = edit_text(EDITS[f]); if t == SHOWN[f] { None } else { Some(t) } });
    if new.iter().all(|t| t.is_none()) { close(h); return }
    let path = PATH.clone();
    let held = release_file(&path);
    let ok = write_tags(&path, &new);
    if held { resume_file(); }
    if !ok {   // the window stays open with what was typed
        MessageBoxW(h, w!("Couldn't save the tags. The file may be read-only, open in another app, or in a format Windows can't tag.").as_ptr(),
                    APP_NAME.as_ptr(), MB_ICONWARNING);
        return;
    }
    let year_kept = match &new[YEAR] { Some(y) => read_tags(&path).is_some_and(|t| wtoi(t[YEAR].s()) != wtoi(y.s())), None => false };
    if year_kept { MessageBoxW(h, w!("Saved, except for the year, which couldn't be changed in this file.").as_ptr(), APP_NAME.as_ptr(), MB_ICONWARNING); }
    close(h);
    let t = find_track(path.ptr());   // a rescan may have moved it
    if t < 0 { return }
    reread_meta(t as u32);
    build_albums();
    if (G_OPEN_KIND == OPEN_ALBUM || G_OPEN_KIND == OPEN_ARTIST) && G_OPEN_INDEX < 0 { set_lib_tab(G_LIB_TAB); }   // its last song moved out
    else { rebuild_view(); }
    set_now_playing();
}

pub unsafe extern "system" fn tags_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = core::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let of = SelectObject(dc, G_FONT);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, DIM);
            for f in 0..COUNT {
                let r = field_rect(f);
                draw_text(dc, LABELS[f], &rc(s(16), r.top, r.left - s(8), r.bottom), DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                box_fill(dc, &r, EDIT_BG, if GetFocus() == EDITS[f] { ACCENT } else { TRACK });
            }
            SelectObject(dc, of);
            EndPaint(h, &ps);
            return 0;
        }
        WM_DRAWITEM => {
            let di = &*(lp as *const DRAWITEMSTRUCT);
            let lit = di.hwndItem == G_HOT_BUTTON || di.itemState & (ODS_SELECTED | ODS_FOCUS) != 0;
            let fill = if di.CtlID == IDOK as u32 { ACCENT } else if lit { BUTTON_DOWN } else { BUTTON_HOT };
            box_fill(di.hDC, &di.rcItem, fill, if lit { TEXT } else { fill });
            let of = SelectObject(di.hDC, G_FONT);
            SetBkMode(di.hDC, TRANSPARENT);
            SetTextColor(di.hDC, TEXT);
            draw_text(di.hDC, if di.CtlID == IDOK as u32 { w!("Save") } else { w!("Cancel") }, &di.rcItem, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(di.hDC, of);
            return 1;
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(wp as HDC, TEXT);
            SetBkColor(wp as HDC, EDIT_BG);
            return G_EDIT_BRUSH;
        }
        WM_COMMAND => {
            let id = loword(wp) as i32;
            let notify = hiword(wp) as u32;
            // Enter saves from anywhere but the Cancel button (IsDialogMessage sends IDOK there too)
            if id == IDCANCEL || (id == IDOK && loword(GetWindowLongPtrW(GetFocus(), GWLP_ID) as usize) as i32 == IDCANCEL) { close(h); }
            else if id == IDOK { save(h); }
            else if id >= IDC_FIELD && (notify == EN_SETFOCUS || notify == EN_KILLFOCUS) { InvalidateRect(h, &field_rect((id - IDC_FIELD) as usize), 0); }
            return 0;
        }
        WM_CLOSE => { close(h); return 0 }
        WM_DESTROY => { WND = 0; return 0 }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

// Shows a song's tags until saved or closed. Playback carries on and a rescan may renumber the tracks
// meanwhile, so the window goes by path.
pub unsafe fn show_tags(path: WS) {
    if WND != 0 || path.is_empty() { return }
    PATH = path;
    let Some(tags) = read_tags(&PATH) else {
        MessageBoxW(G_HWND, w!("Couldn't read this song's tags.").as_ptr(), APP_NAME.as_ptr(), MB_ICONWARNING);
        return;
    };
    let inst = GetModuleHandleW(null());
    let h = CreateWindowExW(WS_EX_CONTROLPARENT | WS_EX_DLGMODALFRAME, w!("BagelTags").as_ptr(), w!("Tags").as_ptr(),
                            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN, 0, 0, s(420), s(420), G_HWND, 0, inst, null_mut());
    if h == 0 { return }
    WND = h;
    // dark title bar in the window's black, square corners (as the main window)
    for (attr, v) in [(20u32, 1u32), (35, BG), (33, 1)] { DwmSetWindowAttribute(h, attr, &v as *const u32 as *const c_void, 4); }
    let child = |cls: &[u16], style: u32, r: RECT, id: i32| {
        let c = CreateWindowExW(0, cls.as_ptr(), w!("").as_ptr(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                                r.left, r.top, r.right - r.left, r.bottom - r.top, h, id as isize, inst, null_mut());
        SendMessageW(c, WM_SETFONT, G_FONT as usize, 0);
        c
    };
    for f in 0..COUNT {
        let mut r = field_rect(f);
        inflate(&mut r, -s(8), -s(5));
        offset(&mut r, 0, s(1));
        EDITS[f] = child(w!("EDIT"), ES_AUTOHSCROLL | if f == YEAR || f == TRACK_NO { ES_NUMBER } else { 0 }, r, IDC_FIELD + f as i32);
        SetWindowTextW(EDITS[f], tags[f].ptr());
        SHOWN[f] = edit_text(EDITS[f]);   // not tags[f]: an edit may show it differently (line breaks)
    }
    let last = field_rect(COUNT - 1);
    let (right, y, bw) = (last.right, last.bottom + s(12), s(88));
    for (id, x) in [(IDOK, right - 2 * bw - s(8)), (IDCANCEL, right - bw)] {
        SetWindowSubclass(child(w!("BUTTON"), BS_OWNERDRAW, rc(x, y, x + bw, y + s(30)), id), button_proc, 1, 0);
    }
    // fit the window to its contents, centred over the main window but on screen
    let (mut wr, mut cr, mut pr) = (RECT::default(), RECT::default(), RECT::default());
    GetWindowRect(h, &mut wr);
    GetClientRect(h, &mut cr);
    GetWindowRect(G_HWND, &mut pr);
    let ww = right + s(16) + (wr.right - wr.left) - cr.right;
    let wh = y + s(30) + s(16) + (wr.bottom - wr.top) - cr.bottom;
    let mut mi = MONITORINFO { cbSize: core::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    GetMonitorInfoW(MonitorFromRect(&pr, MONITOR_DEFAULTTONEAREST), &mut mi);
    let x = ((pr.left + pr.right - ww) / 2).min(mi.rcWork.right - ww).max(mi.rcWork.left);
    let top = ((pr.top + pr.bottom - wh) / 2).min(mi.rcWork.bottom - wh).max(mi.rcWork.top);
    SetWindowPos(h, 0, x, top, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);

    EnableWindow(G_HWND, 0);
    ShowWindow(h, SW_SHOW);
    SetFocus(EDITS[0]);
    // its own loop: the main one takes Space, K and the arrows as player keys
    let mut msg: MSG = core::mem::zeroed();
    while IsWindow(h) != 0 {
        if GetMessageW(&mut msg, 0, 0, 0) <= 0 { PostQuitMessage(msg.wParam as i32); break }
        if msg.message == WM_KEYDOWN && msg.wParam as u32 == VK_BACK && GetKeyState(VK_CONTROL as i32) < 0 && EDITS.contains(&msg.hwnd) {
            delete_word(msg.hwnd);
            continue;
        }
        if IsDialogMessageW(h, &mut msg) != 0 { continue }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}
