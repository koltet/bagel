// Popup menu drawn by us (settings, sort, loop, queue, right-click menus). Native menus can't drop the
// hover highlight on a disabled line, and owner-drawing one item turns the whole native menu light.
// Behaves like a menu: a click anywhere else in Bagel closes it (and is swallowed, by the modal loop),
// switching apps closes it, Esc closes, arrows + Enter pick. The main window keeps activation, so its
// title bar doesn't dim. (Mouse capture isn't used: without a button held down it doesn't reliably
// redirect clicks on other windows.)
#![allow(static_mut_refs)]

use crate::draw::*;
use crate::state::*;
use crate::sys::*;
use crate::util::*;
use alloc::vec::Vec;
use core::ptr::{null, null_mut};

// PI_DROPDOWN opens/closes the `child` rows under it in place (opening one closes any other).
pub const PI_ITEM: i32 = 0;
pub const PI_HEADER: i32 = 1;
pub const PI_DROPDOWN: i32 = 2;
pub const PI_SEPARATOR: i32 = 3;   // a thin line between groups
// PI_SWITCH: a two-part pill, `text` | `sub`; `checked` = the right half is on. Picking a half keeps the
// popup open and posts WM_COMMAND `id` with lParam 0/1 to the main window.
pub const PI_SWITCH: i32 = 4;

#[derive(Clone)]
pub struct PopupItem {
    pub id: i32,
    pub text: WS,
    pub kind: i32,
    pub checked: bool,     // accent diamond in the left column
    pub enabled: bool,
    pub child: bool,       // hidden until the dropdown above it is opened
    pub track: i32,        // song row: cover, `text` as title, `sub` as the dim second line
    pub sub: WS,
    pub editable: bool,    // song row with a drag handle (reorder) and a × on hover (drop it); the caller
                           // reads the edited rows back from G_POP_ITEMS
    pub slide: i32,        // drawn this many px off its slot; eases to 0 (rows gliding into place)
    pub slide_x: i32,
    pub title: bool,       // header drawn as a section title (bold, bright) over the headers below it
}
impl PopupItem {
    pub fn new(id: i32, text: WS) -> PopupItem {
        PopupItem { id, text, kind: PI_ITEM, checked: false, enabled: true, child: false, track: -1, sub: WS::new(),
                    editable: false, slide: 0, slide_x: 0, title: false }
    }
    pub fn item(id: i32, text: &str) -> PopupItem { PopupItem::new(id, WS::from_str(text)) }
    pub fn header(text: &str) -> PopupItem { PopupItem { kind: PI_HEADER, ..PopupItem::item(0, text) } }
    pub fn separator() -> PopupItem { PopupItem { kind: PI_SEPARATOR, ..PopupItem::item(0, "") } }
    pub fn checked(mut self, on: bool) -> PopupItem { self.checked = on; self }
    pub fn enabled(mut self, on: bool) -> PopupItem { self.enabled = on; self }
    pub fn child(mut self) -> PopupItem { self.child = true; self }
    pub fn kind(mut self, k: i32) -> PopupItem { self.kind = k; self }
}

pub static mut G_POP_ITEMS: Vec<PopupItem> = Vec::new();
static mut G_POP_RECTS: Vec<RECT> = Vec::new();
pub static mut G_POP_WND: HWND = 0;                  // the open popup, so arriving covers can repaint it
static mut G_POP_HOT: i32 = -1;
static mut G_POP_RESULT: i32 = 0;
static mut G_POP_W: i32 = 0;
static mut G_POP_DRAG: i32 = -1;                     // editable row being dragged by its handle
static mut G_POP_FLOAT: HWND = 0;                    // the dragged row, in its own window so it can leave the popup
static mut G_POP_GRAB: POINT = POINT { x: 0, y: 0 }; // pointer minus the row's corner at the press (client coords)
static mut G_POP_DRAG_POS: POINT = POINT { x: 0, y: 0 };   // the dragged row's corner (client coords)
const IDT_POP_FG: usize = 1;
const IDT_POP_SLIDE: usize = 2;
static mut G_POP_CHECK_COL: bool = false;
static mut G_POP_GROW_UP: bool = false;
pub static mut G_POP_CAPTURE: bool = false;          // key-capture popup: the next key (not a modifier) closes it...
pub static mut G_POP_KEY: u32 = 0;                   // ...and lands here (VK_ESCAPE = cancelled)
static mut G_POP_OPEN: i32 = -1;                     // index of the open dropdown, or -1
static mut G_POP_SCROLL: i32 = 0;                    // a popup taller than G_POP_MAX_H scrolls (wheel); rows are
static mut G_POP_MAX_H: i32 = 0;                     // laid out G_POP_SCROLL px up, so their rects stay client coords
static mut G_POP_CONTENT_H: i32 = 0;

pub const POP_BELOW: i32 = 0;
pub const POP_ABOVE: i32 = 1;
pub const POP_AT_CURSOR: i32 = 2;

// A child row is shown while the dropdown it sits under is open.
unsafe fn pop_shown(mut i: i32) -> bool {
    if !G_POP_ITEMS[i as usize].child { return true }
    while i > 0 && G_POP_ITEMS[i as usize].kind != PI_DROPDOWN { i -= 1; }
    i == G_POP_OPEN
}

unsafe fn pop_selectable(i: i32) -> bool {
    let it = &G_POP_ITEMS[i as usize];
    it.kind != PI_HEADER && it.kind != PI_SEPARATOR && it.enabled && pop_shown(i)
}

// Stacks the visible rows (closed children get empty rects), scrolled up by G_POP_SCROLL, and returns the
// popup height: the content's, capped at G_POP_MAX_H (the rest scrolls).
unsafe fn pop_layout() -> i32 {
    loop {
        let mut y = s(6) - G_POP_SCROLL;
        G_POP_RECTS.clear();
        for i in 0..G_POP_ITEMS.len() {
            let it = &G_POP_ITEMS[i];
            let row_h = if !pop_shown(i as i32) { 0 } else if it.kind == PI_HEADER { s(28) } else if it.kind == PI_SEPARATOR { s(13) }
                        else if it.track >= 0 { s(48) } else if it.kind == PI_SWITCH { s(38) } else { s(32) };
            G_POP_RECTS.push(rc(0, y, G_POP_W, y + row_h));
            y += row_h;
        }
        G_POP_CONTENT_H = y + s(6) + G_POP_SCROLL;
        let h = if G_POP_MAX_H > 0 { G_POP_CONTENT_H.min(G_POP_MAX_H) } else { G_POP_CONTENT_H };
        let max_scroll = 0.max(G_POP_CONTENT_H - h);
        if G_POP_SCROLL > max_scroll {   // content shrank (a row removed): pull back and lay out again
            G_POP_SCROLL = max_scroll;
            continue;
        }
        return h;
    }
}

// Hot row = the one under the pointer (after scrolling moved the rows under it).
unsafe fn pop_hot_from_cursor(h: HWND) {
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    ScreenToClient(h, &mut pt);
    let mut rcl = RECT::default();
    GetClientRect(h, &mut rcl);
    let mut hot = -1;
    if pt_in(&rcl, pt) {
        for i in 0..G_POP_RECTS.len() { if pt_in(&G_POP_RECTS[i], pt) && pop_selectable(i as i32) { hot = i as i32; } }
    }
    G_POP_HOT = hot;
}

// Re-stacks after rows open/close or go away; the popup grows/shrinks away from its button.
unsafe fn pop_resize(h: HWND) {
    let mut wr = RECT::default();
    GetWindowRect(h, &mut wr);
    let ph = pop_layout();
    SetWindowPos(h, 0, wr.left, if G_POP_GROW_UP { wr.bottom - ph } else { wr.top }, G_POP_W, ph, SWP_NOZORDER | SWP_NOACTIVATE);
    InvalidateRect(h, null(), 0);
}

unsafe fn pop_toggle(h: HWND, i: i32) {
    G_POP_OPEN = if G_POP_OPEN == i { -1 } else { i };
    pop_resize(h);
}

// An editable song row's × (drawn only while the row is hot) and drag handle (always drawn).
fn pop_handle_rect(r: &RECT) -> RECT { rc(r.right - s(38), r.top, r.right - s(8), r.bottom) }
fn pop_remove_rect(r: &RECT) -> RECT { rc(r.right - s(68), r.top, r.right - s(40), r.bottom) }

unsafe fn pop_in_handle(i: i32, pt: POINT) -> bool {
    if i < 0 || !G_POP_ITEMS[i as usize].editable { return false }
    pt_in(&pop_handle_rect(&G_POP_RECTS[i as usize]), pt)
}

// While dragging: the dragged row floats under the pointer in G_POP_FLOAT (kept within one row's height of
// the song rows), and once its middle is over another row's slot it takes that slot. The rows it passes
// move one slot over but get a `slide` that keeps them where they were drawn, which IDT_POP_SLIDE eases
// back to 0, so they glide aside. All song rows are the same height, so the rects stay put and only the
// items move.
unsafe fn pop_drag_to(h: HWND, pt: POINT) {
    let (mut first, mut last) = (-1i32, -1i32);
    for i in 0..G_POP_ITEMS.len() {
        if G_POP_ITEMS[i].editable { if first < 0 { first = i as i32; } last = i as i32; }
    }
    if first < 0 { return }
    let fr = G_POP_RECTS[first as usize];
    let (row_h, top0) = (fr.bottom - fr.top, fr.top);
    G_POP_DRAG_POS = POINT {
        x: clampi(pt.x - G_POP_GRAB.x, -row_h, row_h),
        y: clampi(pt.y - G_POP_GRAB.y, top0 - row_h, G_POP_RECTS[last as usize].top + row_h),
    };
    let mut org = G_POP_DRAG_POS;
    ClientToScreen(h, &mut org);
    SetWindowPos(G_POP_FLOAT, 0, org.x, org.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    let mid = G_POP_DRAG_POS.y + row_h / 2 - top0;
    let target = clampi(first + if mid < 0 { -1 } else { mid / row_h.max(1) }, first, last);
    if target == G_POP_DRAG { return }
    let dir = if target > G_POP_DRAG { 1 } else { -1 };   // rows between shift the other way, by one slot
    let mut i = G_POP_DRAG + dir;
    while i != target + dir { G_POP_ITEMS[i as usize].slide += dir * row_h; i += dir; }
    let moved = G_POP_ITEMS.remove(G_POP_DRAG as usize);
    G_POP_ITEMS.insert(target as usize, moved);
    G_POP_DRAG = target;
    G_POP_HOT = target;
    SetTimer(h, IDT_POP_SLIDE, 10, null_mut());
    InvalidateRect(h, null(), 0);
}

// One easing step for the sliding rows; stops the timer once they've all settled.
unsafe fn pop_slide_step(h: HWND) {
    let mut moving = false;
    for i in 0..G_POP_ITEMS.len() {
        if i as i32 == G_POP_DRAG { continue }
        let it = &mut G_POP_ITEMS[i];
        it.slide = it.slide * 2 / 3;   // truncates toward 0, so it always arrives
        it.slide_x = it.slide_x * 2 / 3;
        moving |= it.slide != 0 || it.slide_x != 0;
    }
    if !moving { KillTimer(h, IDT_POP_SLIDE); }
    InvalidateRect(h, null(), 0);
}

// A rounded, non-activating popup window, shown. The owner keeps the floating row above the popup.
unsafe fn pop_create(x: i32, y: i32, w: i32, h: i32, owner: HWND) -> HWND {
    let p = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w!("BagelPopup").as_ptr(), w!("").as_ptr(),
                            WS_POPUP, x, y, w, h, owner, 0, GetModuleHandleW(null()), null_mut());
    if p == 0 { return 0 }
    let corners: i32 = 1;   // DWMWCP_DONOTROUND: square corners on Windows 11, by request
    let border: COLORREF = rgb(40, 40, 40);
    DwmSetWindowAttribute(p, 33, &corners as *const i32 as *const _, 4);   // DWMWA_WINDOW_CORNER_PREFERENCE
    DwmSetWindowAttribute(p, 34, &border as *const u32 as *const _, 4);    // DWMWA_BORDER_COLOR
    ShowWindow(p, SW_SHOWNA);
    p
}

// Which half of a PI_SWITCH row the cursor is over (true = right).
unsafe fn pop_switch_right(h: HWND, r: &RECT) -> bool {
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    ScreenToClient(h, &mut pt);
    pt.x >= (r.left + r.right) / 2
}

unsafe fn pop_pick(h: HWND, i: i32) {
    let kind = G_POP_ITEMS[i as usize].kind;
    if kind == PI_DROPDOWN { pop_toggle(h, i); return }
    if kind == PI_SWITCH {   // click: the half under the cursor; Enter: the other half
        let checked = G_POP_ITEMS[i as usize].checked;
        let right = if GetKeyState(VK_RETURN as i32) < 0 { !checked } else { pop_switch_right(h, &G_POP_RECTS[i as usize]) };
        if right != checked {
            G_POP_ITEMS[i as usize].checked = right;
            PostMessageW(G_HWND, WM_COMMAND, G_POP_ITEMS[i as usize].id as usize, right as isize);
            InvalidateRect(h, null(), 0);
        }
        return;
    }
    G_POP_RESULT = G_POP_ITEMS[i as usize].id;
    DestroyWindow(h);
}

unsafe fn pop_move_hot(h: HWND, dir: i32) {
    let n = G_POP_ITEMS.len() as i32;
    for step in 1..=n {
        let start = if G_POP_HOT < 0 { if dir > 0 { -1 } else { 0 } } else { G_POP_HOT };
        let i = (start + dir * step + n * 2) % n;
        if pop_selectable(i) { G_POP_HOT = i; InvalidateRect(h, null(), 0); return }
    }
}

unsafe fn pop_paint(h: HWND) {
    let mut ps: PAINTSTRUCT = core::mem::zeroed();
    let wdc = BeginPaint(h, &mut ps);
    let mut rcl = RECT::default();
    GetClientRect(h, &mut rcl);
    let dc = CreateCompatibleDC(wdc);   // double-buffered: hover changes repaint the whole popup
    let bmp = CreateCompatibleBitmap(wdc, rcl.right, rcl.bottom);
    let ob = SelectObject(dc, bmp);
    fill_solid(dc, &rcl, EDIT_BG);
    let of = SelectObject(dc, G_FONT);
    SetBkMode(dc, TRANSPARENT);
    let pad_l = if G_POP_CHECK_COL { s(32) } else { s(16) };
    // the floating window draws just the dragged row; the popup leaves that row's slot empty and draws
    // the hot row last, so a row gliding back after a drop stays on top
    let fl = h == G_POP_FLOAT;
    let n = G_POP_ITEMS.len() as i32;
    let lift = if fl { G_POP_DRAG } else { G_POP_HOT };
    for k in 0..=n {
        let i = if k < n { k } else { lift };
        if if k < n { fl || i == lift } else { lift < 0 } { continue }
        if !fl && i == G_POP_DRAG { continue }
        if i < 0 || i >= n { continue }
        let it = &G_POP_ITEMS[i as usize];
        let mut r = G_POP_RECTS[i as usize];
        if r.bottom == r.top { continue }   // closed dropdown child
        if fl { let t = r.top; offset(&mut r, 0, -t); } else { offset(&mut r, it.slide_x, it.slide); }
        let indent = if it.child { s(16) } else { 0 };
        if it.kind == PI_SWITCH {
            let track = rc(r.left + s(12), r.top + s(3), r.right - s(12), r.bottom - s(3));
            let mid = (track.left + track.right) / 2;
            box_fill(dc, &track, rgb(26, 26, 26), rgb(26, 26, 26));
            let mut on = if it.checked { rc(mid, track.top, track.right, track.bottom) } else { rc(track.left, track.top, mid, track.bottom) };
            inflate(&mut on, -s(3), -s(3));
            box_fill(dc, &on, BUTTON_DOWN, BUTTON_DOWN);
            let hot_right = i == G_POP_HOT && pop_switch_right(h, &r);
            for half in 0..2 {
                let t = if half == 1 { rc(mid, track.top, track.right, track.bottom) } else { rc(track.left, track.top, mid, track.bottom) };
                let lit = half == it.checked as i32 || (i == G_POP_HOT && half == hot_right as i32);
                SetTextColor(dc, if lit { TEXT } else { DIM });
                draw_text(dc, if half == 1 { it.sub.s() } else { it.text.s() }, &t, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            }
            continue;
        }
        if i == G_POP_HOT {
            let pill = rc(r.left + s(4), r.top + s(1), r.right - s(4), r.bottom - s(1));
            box_fill(dc, &pill, BUTTON_HOT, BUTTON_HOT);
        }
        if it.checked {   // a small accent diamond
            let rad = s(4) as f32 + 0.5;
            let cx = (s(16) + indent) as f32 + 0.5;
            let cy = ((r.top + r.bottom) / 2) as f32 + 0.5;
            fill_diamond(dc, cx, cy, rad, ACCENT);
        }
        if it.track >= 0 {   // song row: cover, title over a dim artist line, × while hot
            let hot = i == G_POP_HOT;
            let sz = crate::library::thumb_size();
            let (x, y) = (r.left + s(12), (r.top + r.bottom - sz) / 2);
            if it.editable {   // drag handle: three lines (MDL2 GlobalNavButton)
                let hr = pop_handle_rect(&r);
                SelectObject(dc, G_FONT_ICON);
                SetTextColor(dc, if i == G_POP_DRAG { TEXT } else { DIM });
                draw_text(dc, w!("\u{E700}"), &hr, DT_VCENTER | DT_SINGLELINE | DT_CENTER);
                SelectObject(dc, G_FONT);
            }
            let track = it.track as u32;
            let editable = it.editable;
            draw_cover(dc, &rc(x, y, x + sz, y + sz), track, false, 0, if hot { BUTTON_HOT } else { EDIT_BG });
            let it = &G_POP_ITEMS[i as usize];   // re-read: covers can't change the items, but keep borrows short
            // text stops before the handle, and before the × too while it shows
            let right = r.right - if !editable { s(16) } else if hot { s(72) } else { s(44) };
            let mid = (r.top + r.bottom) / 2;
            let mut t1 = rc(x + sz + s(12), r.top + s(5), right, mid + s(1));
            let mut t2 = rc(t1.left, mid + s(1), right, r.bottom - s(5));
            let f = DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
            SelectObject(dc, G_FONT);
            SetTextColor(dc, TEXT);
            DrawTextW(dc, it.text.ptr(), -1, &mut t1, f | DT_BOTTOM);
            SetTextColor(dc, DIM);
            DrawTextW(dc, it.sub.ptr(), -1, &mut t2, f | DT_TOP);
            if editable && hot {
                let xr = pop_remove_rect(&r);
                SelectObject(dc, G_FONT_ICON);
                draw_text(dc, w!("\u{E711}"), &xr, DT_VCENTER | DT_SINGLELINE | DT_CENTER);   // MDL2 Cancel
                SelectObject(dc, G_FONT);
            }
            continue;
        }
        if it.kind == PI_SEPARATOR {
            let y = (r.top + r.bottom) / 2;
            fill_solid(dc, &rc(r.left + s(16), y, r.right - s(16), y + 1.max(s(1))), rgb(52, 52, 52));
            continue;
        }
        SetTextColor(dc, if it.title || (it.kind != PI_HEADER && it.enabled) { TEXT } else { DIM });
        let mut t = rc(r.left + pad_l + indent, r.top, r.right - s(16), r.bottom);
        if it.title { SelectObject(dc, G_FONT_BOLD); }
        DrawTextW(dc, it.text.ptr(), -1, &mut t, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        if it.title { SelectObject(dc, G_FONT); }
        if it.kind == PI_DROPDOWN {   // chevron: down when closed, up when open
            SelectObject(dc, G_FONT_ICON);
            SetTextColor(dc, DIM);
            let c = rc(r.right - s(36), r.top, r.right - s(14), r.bottom);
            draw_text(dc, if G_POP_OPEN == i { w!("\u{E70E}") } else { w!("\u{E70D}") }, &c, DT_VCENTER | DT_SINGLELINE | DT_CENTER);
            SelectObject(dc, G_FONT);
        }
    }
    if !fl && G_POP_CONTENT_H > rcl.bottom {   // slim scroll thumb, like the song list's
        let track = rcl.bottom - s(12);
        let th = s(24).max(track * rcl.bottom / G_POP_CONTENT_H);
        let ty = s(6) + (track - th) * G_POP_SCROLL / 1.max(G_POP_CONTENT_H - rcl.bottom);
        box_fill(dc, &rc(rcl.right - s(6), ty, rcl.right - s(3), ty + th), rgb(72, 72, 72), rgb(72, 72, 72));
    }
    BitBlt(wdc, 0, 0, rcl.right, rcl.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, of);
    SelectObject(dc, ob);
    DeleteObject(bmp);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

pub unsafe extern "system" fn popup_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => { pop_paint(h); return 0 }
        WM_MOUSEMOVE => {
            let pt = POINT { x: get_x_lparam(lp), y: get_y_lparam(lp) };
            if G_POP_DRAG >= 0 { pop_drag_to(h, pt); return 0 }
            let mut hot = -1;
            for i in 0..G_POP_RECTS.len() { if pt_in(&G_POP_RECTS[i], pt) && pop_selectable(i as i32) { hot = i as i32; } }
            if hot != G_POP_HOT || (hot >= 0 && G_POP_ITEMS[hot as usize].kind == PI_SWITCH) { G_POP_HOT = hot; InvalidateRect(h, null(), 0); }
            let mut t = TRACKMOUSEEVENT { cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            return 0;
        }
        WM_MOUSEWHEEL => {   // forwarded by show_popup's loop (the popup never has focus)
            if G_POP_DRAG >= 0 || G_POP_CONTENT_H <= G_POP_MAX_H { return 0 }
            let before = G_POP_SCROLL;
            G_POP_SCROLL -= get_wheel_delta(wp) * s(48) * 2 / WHEEL_DELTA;   // two song rows a notch
            G_POP_SCROLL = clampi(G_POP_SCROLL, 0, G_POP_CONTENT_H - G_POP_MAX_H);
            if G_POP_SCROLL == before { return 0 }
            pop_layout();
            pop_hot_from_cursor(h);
            InvalidateRect(h, null(), 0);
            return 0;
        }
        WM_MOUSELEAVE => {
            if G_POP_HOT >= 0 && G_POP_DRAG < 0 { G_POP_HOT = -1; InvalidateRect(h, null(), 0); }
            return 0;
        }
        WM_TIMER => {   // user switched to another app (clicks there never reach our loop)
            if wp == IDT_POP_SLIDE { pop_slide_step(h); return 0 }
            let fg = GetForegroundWindow();
            if fg != G_HWND && fg != h { DestroyWindow(h); }
            return 0;
        }
        WM_MOUSEACTIVATE => return MA_NOACTIVATE,   // clicking a dropdown keeps the popup open; no activation
        WM_DESTROY => {   // the float goes first when the popup closes mid-drag (Esc, app switch, rescan)
            if h == G_POP_FLOAT { G_POP_FLOAT = 0; G_POP_DRAG = -1; }
            return 0;
        }
        WM_LBUTTONDOWN => {   // pressing a drag handle starts a reorder; capture keeps it going outside
            let pt = POINT { x: get_x_lparam(lp), y: get_y_lparam(lp) };
            if pop_in_handle(G_POP_HOT, pt) {
                G_POP_DRAG = G_POP_HOT;
                let d = G_POP_DRAG as usize;
                let r = G_POP_RECTS[d];
                G_POP_DRAG_POS = POINT { x: G_POP_ITEMS[d].slide_x, y: r.top + G_POP_ITEMS[d].slide };
                G_POP_GRAB = POINT { x: pt.x - G_POP_DRAG_POS.x, y: pt.y - G_POP_DRAG_POS.y };
                G_POP_ITEMS[d].slide = 0;
                G_POP_ITEMS[d].slide_x = 0;
                let mut org = G_POP_DRAG_POS;
                ClientToScreen(h, &mut org);
                G_POP_FLOAT = pop_create(org.x, org.y, G_POP_W, r.bottom - r.top, h);
                SetCapture(h);
                InvalidateRect(h, null(), 0);
            }
            return 0;
        }
        WM_CAPTURECHANGED => {   // drop (or capture lost): the row glides from the pointer into its slot
            if G_POP_DRAG >= 0 {
                let d = G_POP_DRAG as usize;
                G_POP_ITEMS[d].slide = G_POP_DRAG_POS.y - G_POP_RECTS[d].top;
                G_POP_ITEMS[d].slide_x = G_POP_DRAG_POS.x;
                G_POP_DRAG = -1;
                let fl = G_POP_FLOAT;
                G_POP_FLOAT = 0;
                DestroyWindow(fl);
                SetTimer(h, IDT_POP_SLIDE, 10, null_mut());
                InvalidateRect(h, null(), 0);
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if G_POP_DRAG >= 0 { ReleaseCapture(); return 0 }   // drop: the order is already in G_POP_ITEMS
            if G_POP_HOT < 0 { return 0 }
            let pt = POINT { x: get_x_lparam(lp), y: get_y_lparam(lp) };
            let xr = pop_remove_rect(&G_POP_RECTS[G_POP_HOT as usize]);
            if G_POP_ITEMS[G_POP_HOT as usize].editable && pt_in(&xr, pt) {   // × : drop the row, keep the popup open
                G_POP_ITEMS.remove(G_POP_HOT as usize);
                G_POP_HOT = -1;
                if !G_POP_ITEMS.iter().any(|it| it.editable) { DestroyWindow(h); return 0 }
                pop_resize(h);
                return 0;
            }
            pop_pick(h, G_POP_HOT);
            return 0;
        }
        WM_KEYDOWN => {
            let k = wp as u32;
            if k == VK_ESCAPE { DestroyWindow(h); }
            else if k == VK_DOWN { pop_move_hot(h, 1); }
            else if k == VK_UP { pop_move_hot(h, -1); }
            else if k == VK_RETURN && G_POP_HOT >= 0 { pop_pick(h, G_POP_HOT); }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

// Shows the popup and returns the picked id (0 = dismissed). Placement: right-aligned below `anchor` (flips
// up if there's no room), right-aligned above it, or at the mouse pointer.
pub unsafe fn show_popup(anchor: HWND, items: Vec<PopupItem>, check_column: bool, place: i32) -> i32 {
    G_POP_ITEMS = items;
    G_POP_CHECK_COL = check_column;
    G_POP_HOT = -1;
    G_POP_DRAG = -1;
    G_POP_RESULT = 0;
    G_POP_OPEN = -1;
    G_POP_SCROLL = 0;
    G_POP_MAX_H = 0;

    // size: widest text + paddings (children are indented, dropdowns have a chevron); song rows get a fixed
    // comfortable width and ellipsize
    let sdc = GetDC(G_HWND);
    let of = SelectObject(sdc, G_FONT);
    let mut text_w = 0;
    let mut songs = false;
    for it in G_POP_ITEMS.iter() {
        let mut sz = SIZE::default();
        GetTextExtentPoint32W(sdc, it.text.ptr(), it.text.len() as i32, &mut sz);
        text_w = text_w.max(sz.cx + if it.child { s(16) } else { 0 } + if it.kind == PI_DROPDOWN { s(24) } else { 0 });
        if it.kind == PI_SWITCH {   // both halves as wide as the wider label, plus padding
            let mut s2 = SIZE::default();
            GetTextExtentPoint32W(sdc, it.sub.ptr(), it.sub.len() as i32, &mut s2);
            text_w = text_w.max(2 * (sz.cx.max(s2.cx) + s(24)) - s(28));
        }
        songs |= it.track >= 0;
    }
    SelectObject(sdc, of);
    ReleaseDC(G_HWND, sdc);
    let w = if songs { s(340) } else { clampi(text_w + if check_column { s(32) } else { s(16) } + s(28), s(170), s(380)) };
    G_POP_W = w;
    let h;
    pop_layout();

    let mut ar = RECT::default();
    if place == POP_AT_CURSOR {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        ar = rc(pt.x, pt.y, pt.x, pt.y);
    } else {
        GetWindowRect(anchor, &mut ar);
    }
    let mut mi = MONITORINFO { cbSize: core::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    GetMonitorInfoW(MonitorFromRect(&ar, MONITOR_DEFAULTTONEAREST), &mut mi);
    // taller than the room it gets (or than s(560)): cap it and let the rest scroll
    let above = ar.top - s(6) - mi.rcWork.top;
    let below = mi.rcWork.bottom - ar.bottom - s(6);
    let room = if place == POP_ABOVE { above } else if place == POP_BELOW { above.max(below) } else { mi.rcWork.bottom - mi.rcWork.top };
    G_POP_MAX_H = room.min(s(560));
    h = pop_layout();   // again, with the cap
    let (x, mut top);
    if place == POP_AT_CURSOR {   // top-left at the pointer, kept on screen
        x = ar.left.min(mi.rcWork.right - w);
        top = if ar.top + h > mi.rcWork.bottom { ar.top - h } else { ar.top };
    } else {
        x = mi.rcWork.left.max(ar.right - w);
        top = if place == POP_ABOVE { ar.top - s(6) - h } else { ar.bottom + s(6) };
        if place == POP_BELOW && top + h > mi.rcWork.bottom { top = ar.top - s(6) - h; }   // no room below
        if top < mi.rcWork.top { top = ar.bottom + s(6); }                                    // no room above
    }
    G_POP_GROW_UP = top < ar.top;

    let p = pop_create(x, top, w, h, G_HWND);
    if p == 0 { return 0 }
    SetTimer(p, IDT_POP_FG, 100, null_mut());
    G_POP_WND = p;

    // modal loop, like TrackPopupMenu: keys go to the popup (it never takes focus), and a button press on
    // any other Bagel window closes it without reaching that window
    let mut msg: MSG = core::mem::zeroed();
    while IsWindow(p) != 0 {
        if GetMessageW(&mut msg, 0, 0, 0) <= 0 { PostQuitMessage(msg.wParam as i32); break }
        match msg.message {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
                if msg.hwnd != p { DestroyWindow(p); continue }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if G_POP_CAPTURE {
                    let vk = msg.wParam as u32;
                    let modifier = vk == VK_SHIFT || vk == VK_CONTROL || vk == VK_MENU || vk == VK_LWIN || vk == VK_RWIN;
                    if !modifier { G_POP_KEY = vk; DestroyWindow(p); }
                    continue;
                }
                SendMessageW(p, WM_KEYDOWN, msg.wParam, msg.lParam);
                continue;
            }
            WM_MOUSEWHEEL => {   // goes to the focus window; the popup scrolls instead
                SendMessageW(p, WM_MOUSEWHEEL, msg.wParam, msg.lParam);
                continue;
            }
            WM_CHAR | WM_SYSCHAR | WM_KEYUP | WM_SYSKEYUP => continue,
            _ => {}
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    G_POP_WND = 0;
    G_POP_RESULT
}
