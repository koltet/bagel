// Menus (queue, ⋯, sort, settings, song and tile right-clicks), the full view and its queue panel,
// pages (album / artist / playlist), playlists, and Check for updates.
#![allow(static_mut_refs)]

use crate::draw::*;
use crate::library::*;
use crate::player::*;
use crate::popup::*;
use crate::state::*;
use crate::sys::*;
use crate::ui::relayout;
use crate::util::*;
use crate::view::*;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::{null, null_mut};
use core::sync::atomic::Ordering;

// ---------------------------------------------------------------------------
// Queue popup
// ---------------------------------------------------------------------------
// The queue after the popup: `rows` are the original indices of the shown entries left, in their new order
// (dragged rows moved, × rows gone); entries past the first `shown` keep their place behind them. A song
// ending while the popup was open played (and dropped) entries off the front, leaving `now` of them.
// Returns the new queue and the new position of entry `pick` (-1: none, or it already played).
pub fn reorder_queue(mut before: Vec<WS>, now: usize, rows: &[usize], shown: usize, pick: i32) -> (Vec<WS>, i32) {
    let gone = before.len().saturating_sub(now);
    let mut next = Vec::new();
    let mut play = -1;
    for &i in rows {
        if i < gone || i >= before.len() { continue }
        if i as i32 == pick { play = next.len() as i32; }
        next.push(core::mem::take(&mut before[i]));
    }
    for i in shown.max(gone)..before.len() { next.push(core::mem::take(&mut before[i])); }
    (next, play)
}

// A cover / title / artist row for the queue popup.
unsafe fn song_item(id: i32, t: i32) -> PopupItem {
    let mut it = PopupItem::new(id, cap260(display_title(t as u32)));
    it.sub = cap260(display_sub(t as u32));
    it.track = t;
    it
}

// Queue button: the songs Next plays before the list carries on, as cover / title / artist rows. Clicking
// one plays it now, its handle drags it to a new place, its × takes it off the queue. With autoplay on,
// the songs it will play once the list ends follow (clicking one plays it now).
pub unsafe fn show_queue_menu() {
    const SHOWN: usize = 8;   // queued rows shown (dragging doesn't scroll the popup); the rest are "N more"
    ensure_autoplay();
    let auto_rows = G_AUTOPLAY && G_LOOP != LOOP_LIST && !G_AUTO.is_empty();   // a looping list never ends
    let mut items: Vec<PopupItem> = Vec::new();
    let mut head = PopupItem::header(if G_QUEUE.is_empty() && !auto_rows { "Queue is empty" } else { "Next:" });
    head.title = !G_QUEUE.is_empty() || auto_rows;   // "Next:" heads both sections below
    items.push(head);
    if !G_QUEUE.is_empty() { items.push(PopupItem::header("Queued")); }
    for i in 0..G_QUEUE.len().min(SHOWN) {
        let t = find_track(G_QUEUE[i].ptr());
        if t < 0 { continue }   // file gone since it was queued; Next skips it too
        let mut it = song_item(IDM_QUEUE_BASE + i as i32, t);
        it.editable = true;
        items.push(it);
    }
    if G_QUEUE.len() > SHOWN {
        let mut more = WS::from_str("and ");
        more.n((G_QUEUE.len() - SHOWN) as i64).a(" more");
        items.push(PopupItem { kind: PI_HEADER, ..PopupItem::new(0, more) });
    }
    if !G_QUEUE.is_empty() { items.push(PopupItem::item(IDM_QUEUE_CLEAR, "Clear queue")); }
    if !G_QUEUE.is_empty() && auto_rows { items.push(PopupItem::separator()); }   // queued | autoplay
    let auto_before = G_AUTO.clone();   // the autoplay row ids index this
    if auto_rows {
        items.push(PopupItem::header("Autoplay"));
        for i in 0..G_AUTO.len() {   // all AUTO_COUNT picks; the popup scrolls
            let t = find_track(G_AUTO[i].ptr());
            if t >= 0 { items.push(song_item(IDM_AUTO_BASE + i as i32, t)); }
        }
    }
    let before = G_QUEUE.clone();   // the queue row ids index this
    let pick = show_popup(G_QUEUE_BTN, items, false, POP_ABOVE);

    let rows: Vec<usize> = G_POP_ITEMS.iter().filter(|it| it.editable).map(|it| (it.id - IDM_QUEUE_BASE) as usize).collect();
    let queue_pick = pick >= IDM_QUEUE_BASE && pick < IDM_AUTO_BASE;
    let (q, play) = reorder_queue(before, G_QUEUE.len(), &rows, SHOWN, if queue_pick { pick - IDM_QUEUE_BASE } else { -1 });
    G_QUEUE = q;
    if pick == IDM_QUEUE_CLEAR { G_QUEUE.clear(); }
    else if play >= 0 { play_queued(play as usize); }
    else if pick >= IDM_AUTO_BASE && ((pick - IDM_AUTO_BASE) as usize) < auto_before.len() {
        play_autoplay(Some(&auto_before[(pick - IDM_AUTO_BASE) as usize]));
    }
}

// ---------------------------------------------------------------------------
// Full view
// ---------------------------------------------------------------------------
// The big cover is loaded at full size by the thumbnail thread under its own key (FULL_ART_FLAG | track),
// kept in one slot outside the thumbnail cache and dropped when the track changes or the view closes.
// Until it arrives the grid-sized thumbnail is stretched up.
pub unsafe fn drop_full_art() {
    if G_FULL_ART != 0 { DeleteObject(G_FULL_ART); }
    G_FULL_ART = 0;
    G_FULL_ART_TRACK = -1;
}

unsafe fn request_full_art() {
    let gen = LIB_GEN.load(Ordering::Relaxed);
    if G_CUR < 0 || (G_FULL_ART_TRACK == G_CUR && G_FULL_ART_GEN == gen) { return }
    drop_full_art();
    G_FULL_ART_TRACK = G_CUR;
    G_FULL_ART_GEN = gen;
    let req = ThumbReq { key: FULL_ART_FLAG | G_CUR as u32, gen, size: s(640), path: lib().path_ws(G_CUR as u32) };
    lock_thumbs();
    G_THUMB_QUEUE.push(req);   // last in: served first
    unlock_thumbs();
    SetEvent(G_THUMB_WAKE);
}

// `bmp` scaled (up or down) to fit `bx`, centred, aspect kept.
unsafe fn stretch_fit(dc: HDC, bx: &RECT, bmp: HBITMAP) {
    let mut bm: BITMAP = core::mem::zeroed();
    if GetObjectW(bmp, core::mem::size_of::<BITMAP>() as i32, &mut bm as *mut BITMAP as *mut c_void) == 0 { return }
    let (bw, bh) = (bm.bmWidth, bm.bmHeight.abs());
    let (bxw, byh) = (bx.right - bx.left, bx.bottom - bx.top);
    if bw <= 0 || bh <= 0 { return }
    let (mut w, mut h) = (bxw, MulDiv(bh, bxw, bw));
    if h > byh { h = byh; w = MulDiv(bw, byh, bh); }
    let mem = CreateCompatibleDC(dc);
    let old = SelectObject(mem, bmp);
    let om = SetStretchBltMode(dc, HALFTONE);
    SetBrushOrgEx(dc, 0, 0, null_mut());
    StretchBlt(dc, bx.left + (bxw - w) / 2, bx.top + (byh - h) / 2, w, h, mem, 0, 0, bw, bh, SRCCOPY);
    SetStretchBltMode(dc, om);
    SelectObject(mem, old);
    DeleteDC(mem);
}

// The main window's part of the full view: cover, then the title and a dim artist line under it.
pub unsafe fn paint_full_view(wdc: HDC) {
    let a = G_FULL_AREA;
    let (aw, ah) = (a.right - a.left, a.bottom - a.top);
    if aw <= 0 || ah <= 0 { return }
    let dc = CreateCompatibleDC(wdc);   // drawn off-screen: the cover would flash through the background fill
    let bmp = CreateCompatibleBitmap(wdc, aw, ah);
    let old_bmp = SelectObject(dc, bmp);
    SetViewportOrgEx(dc, -a.left, -a.top, null_mut());
    fill_solid(dc, &a, BG);
    let mut art: HBITMAP = 0;
    if G_CUR >= 0 {
        request_full_art();
        if G_FULL_ART != 0 && G_FULL_ART_TRACK == G_CUR { art = G_FULL_ART; }
        else {
            let key = G_CUR as u32 * 2 + 1;
            match find_thumb(key) { None => request_thumb(key), Some(i) => art = G_THUMBS[i].bmp }
        }
    }
    if art != 0 { stretch_fit(dc, &G_FULL_COVER, art); }
    else {   // no art (or nothing playing): a note on a dark square
        fill_solid(dc, &G_FULL_COVER, EDIT_BG);
        let of = SelectObject(dc, G_FONT_ICON_BIG);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, DIM);
        draw_text(dc, w!("\u{E8D6}"), &G_FULL_COVER, DT_CENTER | DT_VCENTER | DT_SINGLELINE);   // MDL2 Audio (note)
        SelectObject(dc, of);
    }
    SetBkMode(dc, TRANSPARENT);
    let f = DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | DT_VCENTER;
    let of = SelectObject(dc, G_FONT_TITLE);
    SetTextColor(dc, TEXT);
    let mut t = G_FULL_TITLE;
    DrawTextW(dc, G_NP_TITLE.ptr(), -1, &mut t, f);
    SelectObject(dc, G_FONT);
    SetTextColor(dc, DIM);
    t = G_FULL_SUB;
    DrawTextW(dc, G_NP_SUB.ptr(), -1, &mut t, f);
    SelectObject(dc, of);
    SetViewportOrgEx(dc, 0, 0, null_mut());
    BitBlt(wdc, a.left, a.top, aw, ah, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(dc);
}

// Queue panel: "Next:" with the queued rows (click plays it now, × while hot removes it), then the
// autoplay picks (click plays it now), as in the queue popup but without dragging. Scrolls with the wheel.
const QP_HEADER: i32 = 0;
const QP_QUEUED: i32 = 1;
const QP_AUTO: i32 = 2;
const QP_SEP: i32 = 3;
#[derive(Clone, Copy)]
struct QpRow { kind: i32, index: usize, track: i32, top: i32, h: i32 }   // header index: 0 "Next:", 1 queued, 2 autoplay
static mut G_QP_ROWS: Vec<QpRow> = Vec::new();
static mut G_QP_TOTAL: i32 = 0;
pub static mut G_QP_SCROLL: i32 = 0;
pub static mut G_QP_HOT: i32 = -1;

unsafe fn qp_build() {
    G_QP_ROWS.clear();
    let mut y = s(10);
    let mut add = |kind: i32, i: usize, t: i32| {
        let h = if kind == QP_SEP { s(17) } else if kind != QP_HEADER { s(52) } else if i == 0 { s(34) } else { s(28) };
        G_QP_ROWS.push(QpRow { kind, index: i, track: t, top: y, h });
        y += h;
    };
    let auto_rows = G_AUTOPLAY && G_LOOP != LOOP_LIST && !G_AUTO.is_empty();   // a looping list never ends
    add(QP_HEADER, 0, -1);
    if !G_QUEUE.is_empty() { add(QP_HEADER, 1, -1); }
    for i in 0..G_QUEUE.len() {
        let t = find_track(G_QUEUE[i].ptr());
        if t >= 0 { add(QP_QUEUED, i, t); }
    }
    if auto_rows {
        if !G_QUEUE.is_empty() { add(QP_SEP, 0, -1); }
        add(QP_HEADER, 2, -1);
        for i in 0..G_AUTO.len() {
            let t = find_track(G_AUTO[i].ptr());
            if t >= 0 { add(QP_AUTO, i, t); }
        }
    }
    G_QP_TOTAL = y + s(10);
    let mut rcl = RECT::default();
    GetClientRect(G_QUEUE_PANEL, &mut rcl);
    G_QP_SCROLL = clampi(G_QP_SCROLL, 0, 0.max(G_QP_TOTAL - rcl.bottom));
}

fn qp_row_rect(row: &QpRow, rcl: &RECT) -> RECT {
    let sc = unsafe { G_QP_SCROLL };
    rc(s(8), row.top - sc, rcl.right - s(8), row.top - sc + row.h)
}
fn qp_remove_rect(r: &RECT) -> RECT { rc(r.right - s(40), r.top, r.right - s(8), r.bottom) }

unsafe fn qp_hit(pt: POINT) -> i32 {
    let mut rcl = RECT::default();
    GetClientRect(G_QUEUE_PANEL, &mut rcl);
    for (i, row) in G_QP_ROWS.iter().enumerate() {
        if (row.kind == QP_QUEUED || row.kind == QP_AUTO) && pt_in(&qp_row_rect(row, &rcl), pt) { return i as i32 }
    }
    -1
}

pub unsafe fn refresh_queue_panel() {
    if !G_FULL_VIEW { return }
    ensure_autoplay();
    G_QP_HOT = -1;
    InvalidateRect(G_QUEUE_PANEL, null(), 0);
}

unsafe fn qp_paint(h: HWND) {
    let mut ps: PAINTSTRUCT = core::mem::zeroed();
    let wdc = BeginPaint(h, &mut ps);
    let mut rcl = RECT::default();
    GetClientRect(h, &mut rcl);
    let dc = CreateCompatibleDC(wdc);
    let bmp = CreateCompatibleBitmap(wdc, rcl.right, rcl.bottom);
    let old_bmp = SelectObject(dc, bmp);
    fill_solid(dc, &rcl, BG);
    box_fill(dc, &rcl, EDIT_BG, EDIT_BG);
    qp_build();
    IntersectClipRect(dc, 0, s(6), rcl.right, rcl.bottom - s(6));   // rows scroll under the rounded ends
    SetBkMode(dc, TRANSPARENT);
    let of = SelectObject(dc, G_FONT);
    let f = DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
    let nrows = G_QP_ROWS.len();
    for i in 0..nrows {
        let row = G_QP_ROWS[i];
        let r = qp_row_rect(&row, &rcl);
        if r.bottom <= 0 || r.top >= rcl.bottom { continue }
        if row.kind == QP_SEP {   // queued | autoplay
            let y = (r.top + r.bottom) / 2;
            fill_solid(dc, &rc(r.left + s(8), y, r.right - s(8), y + 1.max(s(1))), rgb(52, 52, 52));
            continue;
        }
        if row.kind == QP_HEADER {
            let empty = row.index == 0 && nrows == 1;   // nothing queued or coming
            SelectObject(dc, if row.index == 0 { G_FONT_BOLD } else { G_FONT });
            SetTextColor(dc, if row.index == 0 && !empty { TEXT } else { DIM });
            let text: &[u16] = if row.index == 1 { w!("Queued") } else if row.index == 2 { w!("Autoplay") }
                               else if empty { w!("Queue is empty") } else { w!("Next:") };
            let t = rc(r.left + s(8), r.top, r.right - s(8), r.bottom);
            draw_text(dc, text, &t, f | DT_VCENTER);
            continue;
        }
        let hot = i as i32 == G_QP_HOT;
        let bg = if hot { BUTTON_HOT } else { EDIT_BG };
        if hot { box_fill(dc, &r, bg, bg); }
        // The cover fills the row's height, less a small gap, by request. It is bigger than the small
        // thumbnail, so it uses the album-grid one (shrunk with HALFTONE, like the now-playing cover).
        let (sz, x) = (s(48), r.left + s(4));
        let y = (r.top + r.bottom - sz) / 2;
        draw_cover(dc, &rc(x, y, x + sz, y + sz), row.track as u32, true, 0, bg);
        let removable = hot && row.kind == QP_QUEUED;
        let right = r.right - if removable { s(44) } else { s(10) };
        let mid = (r.top + r.bottom) / 2;
        let t1 = rc(x + sz + s(12), r.top + s(5), right, mid + s(1));
        let t2 = rc(t1.left, mid + s(1), right, r.bottom - s(5));
        SelectObject(dc, G_FONT);
        SetTextColor(dc, TEXT);
        draw_text(dc, &cap260(display_title(row.track as u32)).s(), &t1, f | DT_BOTTOM);
        SetTextColor(dc, DIM);
        draw_text(dc, &cap260(display_sub(row.track as u32)).s(), &t2, f | DT_TOP);
        if removable {
            let xr = qp_remove_rect(&r);
            SelectObject(dc, G_FONT_ICON);
            draw_text(dc, w!("\u{E711}"), &xr, DT_VCENTER | DT_SINGLELINE | DT_CENTER);   // MDL2 Cancel
        }
    }
    SelectClipRgn(dc, 0);
    if G_QP_TOTAL > rcl.bottom {   // slim scroll thumb
        let track = rcl.bottom - 2 * s(10);
        let th = s(32).max(MulDiv(track, rcl.bottom, G_QP_TOTAL));
        let ty = s(10) + MulDiv(track - th, G_QP_SCROLL, G_QP_TOTAL - rcl.bottom);
        let w = s(3);
        box_fill(dc, &rc(rcl.right - s(4) - w, ty, rcl.right - s(4), ty + th), TRACK, TRACK);
    }
    SelectObject(dc, of);
    BitBlt(wdc, 0, 0, rcl.right, rcl.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

pub unsafe extern "system" fn queue_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => { qp_paint(h); return 0 }
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            let hit = qp_hit(POINT { x: get_x_lparam(lp), y: get_y_lparam(lp) });
            if hit != G_QP_HOT { G_QP_HOT = hit; InvalidateRect(h, null(), 0); }
            return 0;
        }
        WM_MOUSELEAVE => {
            if G_QP_HOT >= 0 { G_QP_HOT = -1; InvalidateRect(h, null(), 0); }
            return 0;
        }
        WM_LBUTTONDOWN => {
            let pt = POINT { x: get_x_lparam(lp), y: get_y_lparam(lp) };
            let hit = qp_hit(pt);
            if hit < 0 { return 0 }
            let row = G_QP_ROWS[hit as usize];
            let mut rcl = RECT::default();
            GetClientRect(h, &mut rcl);
            let xr = qp_remove_rect(&qp_row_rect(&row, &rcl));
            if row.kind == QP_QUEUED && pt_in(&xr, pt) {
                if row.index < G_QUEUE.len() { G_QUEUE.remove(row.index); }
                refresh_queue_panel();
            } else if row.kind == QP_QUEUED {
                play_queued(row.index);
            } else if row.index < G_AUTO.len() {
                let p = G_AUTO[row.index].clone();
                play_autoplay(Some(&p));
            }
            return 0;
        }
        WM_MOUSEWHEEL => {
            G_QP_SCROLL -= MulDiv(get_wheel_delta(wp), s(52) * 3, WHEEL_DELTA);
            qp_build();   // clamps
            InvalidateRect(h, null(), 0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

pub unsafe fn set_full_view(on: bool) {
    if on == G_FULL_VIEW || (on && G_CUR < 0) { return }
    G_FULL_VIEW = on;
    G_QP_SCROLL = 0;
    G_QP_HOT = -1;
    if on { ensure_autoplay(); } else { drop_full_art(); }
    SetFocus(if on { G_HWND } else { G_LIST });   // the list is hidden in the full view
    relayout();
    InvalidateRect(G_HWND, null(), 1);
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------
// Library grid <-> song list. The same list control switches between icon and details view.
pub unsafe fn set_library_mode(on: bool) {
    G_LIBRARY_MODE = on;
    G_HOT_ROW = -1;
    G_OPEN_KIND = OPEN_NONE;
    G_OPEN_KEY.clear();
    G_OPEN_INDEX = -1;
    G_SHUFFLED = false;
    if on { build_albums(); }
    SetWindowTextW(G_SEARCH, w!("").as_ptr());   // the search means something different in each view
    KillTimer(G_HWND, IDT_SEARCH);
    lv_set_view(G_LIST, if on { LV_VIEW_ICON } else { LV_VIEW_DETAILS });
    rebuild_view();
    lv_ensure_visible(G_LIST, 0);
    for b in [G_TAB_SONGS, G_TAB_ALBUMS, G_TAB_ARTISTS, G_TAB_PLAYLISTS] { InvalidateRect(b, null(), 0); }
    relayout();   // tab bar, or back button + heading
}

// Songs / Playlists / Albums / Artists. Also leaves an open album/artist/playlist (Back, Esc).
pub unsafe fn set_lib_tab(tab: i32) {
    let grid = tab != TAB_SONGS;
    if tab == G_LIB_TAB && grid == G_LIBRARY_MODE && G_OPEN_KIND == OPEN_NONE { return }
    G_LIB_TAB = tab;
    G_GRID_VIEW.clear();   // it holds the old tab's indices; the list may ask for items before rebuild_view
    if grid != G_LIBRARY_MODE || G_OPEN_KIND != OPEN_NONE { set_library_mode(grid); return }
    G_HOT_ROW = -1;
    SetWindowTextW(G_SEARCH, w!("").as_ptr());
    KillTimer(G_HWND, IDT_SEARCH);
    rebuild_view();
    lv_ensure_visible(G_LIST, 0);
    for b in [G_TAB_SONGS, G_TAB_ALBUMS, G_TAB_ARTISTS, G_TAB_PLAYLISTS] { InvalidateRect(b, null(), 0); }
}

// Shows one album / artist / playlist's tracks, with the back button and its name as the heading.
pub unsafe fn open_detail(kind: i32, index: i32) {
    set_full_view(false);   // Artist / Album from the ⋯ menu
    set_library_mode(false);
    G_OPEN_KIND = kind;
    G_OPEN_INDEX = index;
    let i = index as usize;
    let name = if kind == OPEN_ALBUM { G_ALBUMS[i].name.clone() } else if kind == OPEN_ARTIST { G_ARTISTS[i].name.clone() } else { G_PLAYLISTS[i].name.clone() };
    G_OPEN_KEY = if kind == OPEN_ALBUM { G_ALBUMS[i].key.clone() } else { name.clone() };
    SetWindowTextW(G_DETAIL_TITLE, name.ptr());
    rebuild_view();
    InvalidateRect(G_SHUFFLE_BTN, null(), 0);
    relayout();   // swap the tab bar for the back button
}

// Plays the open album/artist/playlist from the top, in its own order or shuffled (a new shuffle each time).
pub unsafe fn play_open_list(shuffle: bool) {
    if G_OPEN_KIND == OPEN_NONE { return }
    G_SHUFFLED = shuffle;
    if shuffle { G_SHUFFLE_SEED = auto_rand() | 1; }
    rebuild_view();
    lv_ensure_visible(G_LIST, 0);
    InvalidateRect(G_SHUFFLE_BTN, null(), 0);
    play_row(0);
}

// Index in G_ALBUMS of the playing song's album (rebuilt first), or -1 when its tags aren't read yet.
unsafe fn current_album() -> i32 {
    if G_CUR < 0 || meta_of(G_CUR as u32).is_none() { return -1 }
    build_albums();
    let cur = G_CUR as u32;
    G_ALBUMS.iter().position(|a| a.tracks.contains(&cur)).map_or(-1, |i| i as i32)
}

// Clicking the now-playing cover, or the ⋯ menu's "Album": the playing song's album page; Back then
// returns to the Albums tab.
pub unsafe fn open_current_album() {
    let al = current_album();
    if al < 0 { return }
    G_LIB_TAB = TAB_ALBUMS;
    G_GRID_VIEW.clear();
    open_detail(OPEN_ALBUM, al);
}

// Opens the playing song's artist page (the artist its album is listed under, as on the Artists tab).
// Back then returns to the Artists tab. False when its tags aren't read yet.
unsafe fn open_current_artist() -> bool {
    let al = current_album();
    if al >= 0 {
        let artist = G_ALBUMS[al as usize].artist.clone();
        if let Some(i) = G_ARTISTS.iter().position(|ar| ieq(ar.name.ptr(), artist.ptr())) {
            G_LIB_TAB = TAB_ARTISTS;
            G_GRID_VIEW.clear();
            open_detail(OPEN_ARTIST, i as i32);
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Menus
// ---------------------------------------------------------------------------
// ⋯ menu: "Artist" / "Album" (the playing song's pages), "Tags" (see tags.rs), "Loop" (opens to Current track / Current
// playlist; picking the active one turns it off), "Sleep timer" (minutes or end of the current track, then
// pauses; same toggle rule, its header shows the time left), "Autoplay" and "Keep PC awake" (while a song plays). Each shows the accent diamond
// while it's on.
pub unsafe fn show_more_menu() {
    const MORE_AUTOPLAY: i32 = 10;
    const MORE_ARTIST: i32 = 11;
    const MORE_ALBUM: i32 = 12;
    const MORE_AWAKE: i32 = 13;
    const MORE_SLEEP: i32 = 20;
    const MORE_SLEEP_END: i32 = 99;
    let mut sleep_label = WS::from_str("Sleep timer");
    if G_SLEEP_MIN == SLEEP_END_OF_TRACK { sleep_label.a(" · end of track"); }
    else if G_SLEEP_MIN != 0 {
        let now = GetTickCount64();
        let left = if G_SLEEP_AT > now { ((G_SLEEP_AT - now + 59999) / 60000) as i64 } else { 0 };
        sleep_label.a(" · ").n(left).a(" min left");
    }
    let tags = G_CUR >= 0 && meta_of(G_CUR as u32).is_some();
    let mut items = alloc::vec![
        PopupItem::item(MORE_ARTIST, "Artist").enabled(tags),
        PopupItem::item(MORE_ALBUM, "Album").enabled(tags),
        PopupItem::item(IDM_TAGS, "Tags").enabled(G_CUR >= 0),
        PopupItem::item(0, "Loop").kind(PI_DROPDOWN).checked(G_LOOP != LOOP_OFF),
        PopupItem::item(LOOP_TRACK, "Current track").checked(G_LOOP == LOOP_TRACK).child(),
        PopupItem::item(LOOP_LIST, "Current playlist").checked(G_LOOP == LOOP_LIST).child(),
        PopupItem::new(0, sleep_label).kind(PI_DROPDOWN).checked(G_SLEEP_MIN != 0),
    ];
    for m in [5, 15, 30, 45, 60] {
        let mut label = WS::new();
        if m < 60 { label.n(m as i64).a(" minutes"); } else { label.a("1 hour"); }
        items.push(PopupItem::new(MORE_SLEEP + m, label).checked(G_SLEEP_MIN == m).child());
    }
    items.push(PopupItem::item(MORE_SLEEP_END, "End of current track").checked(G_SLEEP_MIN == SLEEP_END_OF_TRACK).child());
    items.push(PopupItem::item(MORE_AUTOPLAY, "Autoplay").checked(G_AUTOPLAY));
    items.push(PopupItem::item(MORE_AWAKE, "Keep PC awake").checked(G_KEEP_AWAKE));
    let pick = show_popup(G_MORE, items, true, POP_ABOVE);
    if pick == IDM_TAGS {
        SendMessageW(G_HWND, WM_COMMAND, IDM_TAGS as usize, 0);
    } else if pick > MORE_SLEEP {
        let m = if pick == MORE_SLEEP_END { SLEEP_END_OF_TRACK } else { pick - MORE_SLEEP };
        G_SLEEP_MIN = if m == G_SLEEP_MIN { 0 } else { m };
        KillTimer(G_HWND, IDT_SLEEP);
        if G_SLEEP_MIN > 0 {
            G_SLEEP_AT = GetTickCount64() + G_SLEEP_MIN as u64 * 60000;
            SetTimer(G_HWND, IDT_SLEEP, G_SLEEP_MIN as u32 * 60000, null_mut());
        }
        apply_loop();
    } else if pick == MORE_ARTIST {
        open_current_artist();
    } else if pick == MORE_ALBUM {
        open_current_album();
    } else if pick == MORE_AUTOPLAY {
        G_AUTOPLAY = !G_AUTOPLAY;
        G_AUTO_ACTIVE = false;
        G_AUTO.clear();
        save_settings();
    } else if pick == MORE_AWAKE {
        G_KEEP_AWAKE = !G_KEEP_AWAKE;
        apply_keep_awake(engine_playing());
        save_settings();
    } else if pick != 0 {
        G_LOOP = if pick == G_LOOP { LOOP_OFF } else { pick };
        apply_loop();
    }
}

pub unsafe fn show_sort_menu() {   // sort keys, then the Ascending | Descending switch (applies at once)
    let names = ["Default", "Title", "Artist", "Album", "Year", "Length", "Recently added"];
    let mut items = alloc::vec![PopupItem::header("Sort by")];
    let grid = G_LIBRARY_MODE;
    let cur = if grid { G_GRID_SORT[G_LIB_TAB as usize] } else { G_SORT_KEY };
    for k in 0..ORDER_COUNT {
        if grid {   // grids: Default, Name, Year (albums), Recently added (albums / artists)
            let ok = k == ORDER_DEFAULT || k == ORDER_TITLE || (k == ORDER_YEAR && G_LIB_TAB == TAB_ALBUMS)
                     || (k == ORDER_ADDED && G_LIB_TAB != TAB_PLAYLISTS);
            if !ok { continue }
        }
        items.push(PopupItem::item(IDM_SORT_BASE + k, if grid && k == ORDER_TITLE { "Name" } else { names[k as usize] }).checked(k == cur));
    }
    items.push(PopupItem::separator());
    let mut dir = PopupItem::item(IDM_SORT_DIR, "Ascending").kind(PI_SWITCH)
        .checked(if grid { G_GRID_REV[G_LIB_TAB as usize] } else { G_SORT_REVERSE });
    dir.sub = WS::from_str("Descending");
    items.push(dir);
    let id = show_popup(G_SORT_BTN, items, true, POP_BELOW);
    if id != 0 { SendMessageW(G_HWND, WM_COMMAND, id as usize, 0); }
}

unsafe fn key_name(vk: u32) -> WS {
    if vk == 0 { return WS::from_str("None") }
    let sc = MapVirtualKeyW(vk, MAPVK_VK_TO_VSC);
    let ext = (VK_PRIOR..=VK_DELETE).contains(&vk) || vk == VK_DIVIDE || vk == VK_NUMLOCK;
    let mut buf = [0u16; 64];
    if sc != 0 {
        let n = GetKeyNameTextW(((sc << 16) | if ext { 1 << 24 } else { 0 }) as i32, buf.as_mut_ptr(), 64);
        if n > 0 { return WS::from_wide(&buf[..n as usize]) }
    }
    let mut w = WS::from_str("Key ");
    w.n(vk as i64);
    w
}

// A popup that waits for one key: returns its virtual key, 0 for Backspace (no key), VK_ESCAPE to cancel
// (also when it is clicked away).
unsafe fn capture_key(prompt: &str) -> u32 {
    G_POP_CAPTURE = true;
    G_POP_KEY = VK_ESCAPE;
    show_popup(G_SETTINGS, alloc::vec![PopupItem::header(prompt), PopupItem::header("Esc cancels · Backspace clears")], false, POP_BELOW);
    G_POP_CAPTURE = false;
    if G_POP_KEY == VK_BACK { 0 } else { G_POP_KEY }
}

pub unsafe fn show_settings_menu() {
    let mut items = alloc::vec![
        PopupItem::item(IDC_ADD, "Add folders…"),
        PopupItem::item(IDM_RESCAN, "Rescan library").enabled(!G_FOLDERS.is_empty()),
    ];
    if !G_FOLDERS.is_empty() {   // one line per folder; clicking one asks to remove it
        for (i, f) in G_FOLDERS.iter().enumerate() { items.push(PopupItem::new(IDM_REMOVE_BASE + i as i32, f.clone())); }
    }
    items.push(PopupItem::item(0, "Keybinds").kind(PI_DROPDOWN));
    let mut l = WS::from_str("Play / pause:  ");
    l.ws(&key_name(G_KEY_LOCAL));
    items.push(PopupItem::new(IDM_KEY_LOCAL, l).child());
    let mut g = WS::from_str("Play / pause anywhere:  ");
    g.ws(&key_name(G_KEY_GLOBAL));
    items.push(PopupItem::new(IDM_KEY_GLOBAL, g).child());
    items.push(PopupItem::item(IDM_UPDATE, if G_UPDATING { "Checking for updates…" } else { "Check for updates" }).enabled(!G_UPDATING));
    let id = show_popup(G_SETTINGS, items, false, POP_BELOW);
    if id == IDM_KEY_LOCAL || id == IDM_KEY_GLOBAL {
        let global = id == IDM_KEY_GLOBAL;
        let vk = capture_key(if global { "Press a key to play / pause from anywhere" } else { "Press a key to play / pause" });
        if vk == VK_ESCAPE { return }
        if global {
            let old = G_KEY_GLOBAL;
            if !set_global_key(vk) {
                let mut m = key_name(vk);
                m.a(" is already used by another app.");
                MessageBoxW(G_HWND, m.ptr(), APP_NAME.as_ptr(), MB_ICONWARNING);
                set_global_key(old);
                return;
            }
        } else {
            G_KEY_LOCAL = vk;
        }
        save_settings();
    } else if id != 0 {
        SendMessageW(G_HWND, WM_COMMAND, id as usize, 0);
    }
}

// ---------------------------------------------------------------------------
// Playlists
// ---------------------------------------------------------------------------
pub unsafe fn start_rename() {   // edit box over the heading; Enter or clicking away saves, Esc cancels
    if G_OPEN_KIND != OPEN_PLAYLIST { return }
    G_RENAMING = true;
    SetWindowTextW(G_RENAME_EDIT, G_PLAYLISTS[G_OPEN_INDEX as usize].name.ptr());
    ShowWindow(G_DETAIL_TITLE, SW_HIDE);
    ShowWindow(G_RENAME_EDIT, SW_SHOW);
    SetFocus(G_RENAME_EDIT);
    SendMessageW(G_RENAME_EDIT, EM_SETSEL, 0, -1);
    relayout();   // the buttons move past the edit box
}

pub unsafe fn end_rename(save: bool) {
    if !G_RENAMING { return }
    G_RENAMING = false;   // first: hiding the edit moves focus, which would end the rename again
    let had_focus = GetFocus() == G_RENAME_EDIT;   // Enter/Esc; a click elsewhere already moved focus
    let mut name = [0u16; 128];
    let n = GetWindowTextW(G_RENAME_EDIT, name.as_mut_ptr(), 128).max(0) as usize;
    if save && n > 0 && G_OPEN_KIND == OPEN_PLAYLIST {
        let nm = WS::from_wide(&name[..n]);
        G_PLAYLISTS[G_OPEN_INDEX as usize].name = nm.clone();
        G_OPEN_KEY = nm.clone();
        SetWindowTextW(G_DETAIL_TITLE, nm.ptr());
        save_playlists();
    }
    ShowWindow(G_RENAME_EDIT, SW_HIDE);
    ShowWindow(G_DETAIL_TITLE, if G_OPEN_KIND != OPEN_NONE { SW_SHOW } else { SW_HIDE });
    relayout();   // the buttons follow the (new) heading again
    if had_focus { SetFocus(G_LIST); }
}

// New playlist (optionally starting with one song), opened with its name ready to type.
pub unsafe fn new_playlist(first_track: i32) {
    let mut name = WS::from_str("New playlist");
    let mut n = 2;
    while G_PLAYLISTS.iter().any(|p| ieq(p.name.ptr(), name.ptr())) {   // keep names distinct so the grid stays readable
        name = WS::from_str("New playlist ");
        name.n(n);
        n += 1;
    }
    let mut pl = Playlist { name, paths: Vec::new() };
    if first_track >= 0 { pl.paths.push(lib().path_ws(first_track as u32)); }
    G_PLAYLISTS.push(pl);
    save_playlists();
    G_LIB_TAB = TAB_PLAYLISTS;   // so Back lands on the Playlists tab
    G_GRID_VIEW.clear();
    open_detail(OPEN_PLAYLIST, G_PLAYLISTS.len() as i32 - 1);
    start_rename();
}

// Opens a grid item (index into G_GRID_VIEW). Clicking the "+" tile creates a playlist; Enter (`by_key`) never does.
pub unsafe fn open_grid_item(view_index: i32, by_key: bool) {
    if view_index < 0 || view_index as usize >= G_GRID_VIEW.len() { return }
    let v = G_GRID_VIEW[view_index as usize];
    if !grid_item_ok(v) { return }
    if G_LIB_TAB == TAB_PLAYLISTS && v == NEW_TILE { if !by_key { new_playlist(-1); } }
    else { open_detail(if G_LIB_TAB == TAB_ALBUMS { OPEN_ALBUM } else if G_LIB_TAB == TAB_ARTISTS { OPEN_ARTIST } else { OPEN_PLAYLIST }, v as i32); }
}

// Right-click on a song row: queue it, edit its tags, add it to a playlist (or a new one); inside a playlist, also remove it.
pub unsafe fn show_song_menu(row: i32) {
    if row < 0 || row as usize >= G_VIEW.len() { return }
    G_CTX_TRACK = G_VIEW[row as usize] as i32;
    G_CTX_ENTRY = if G_OPEN_KIND == OPEN_PLAYLIST { G_VIEW_ENTRY[row as usize] } else { -1 };
    let mut items = alloc::vec![PopupItem::item(IDM_QUEUE_ADD, "Add to queue"), PopupItem::item(IDM_TAGS, "Tags")];
    if G_CTX_ENTRY >= 0 { items.push(PopupItem::item(IDM_PL_REMOVE, "Remove from playlist")); }
    items.push(PopupItem::header("Add to playlist"));
    for (p, pl) in G_PLAYLISTS.iter().enumerate() { items.push(PopupItem::new(IDM_ADDTO_BASE + p as i32, pl.name.clone())); }
    items.push(PopupItem::item(IDM_ADDTO_NEW, "New playlist…"));
    let id = show_popup(G_LIST, items, false, POP_AT_CURSOR);
    if id != 0 { SendMessageW(G_HWND, WM_COMMAND, id as usize, if id == IDM_TAGS { G_CTX_TRACK as isize + 1 } else { 0 }); }
}

// Right-click on a grid tile: play or shuffle it (opens it); playlists can also be renamed or deleted
// (delete asks once more).
pub unsafe fn show_tile_menu(view_index: i32) {
    if view_index < 0 || view_index as usize >= G_GRID_VIEW.len() || G_GRID_VIEW[view_index as usize] == NEW_TILE { return }
    if !grid_item_ok(G_GRID_VIEW[view_index as usize]) { return }
    let mut pl = G_GRID_VIEW[view_index as usize] as i32;
    let kind = if G_LIB_TAB == TAB_ALBUMS { OPEN_ALBUM } else if G_LIB_TAB == TAB_ARTISTS { OPEN_ARTIST } else { OPEN_PLAYLIST };
    let mut items = alloc::vec![PopupItem::item(IDC_PLAY_ALL, "Play"), PopupItem::item(IDC_SHUFFLE, "Shuffle play")];
    if kind == OPEN_PLAYLIST {
        items.push(PopupItem::item(IDM_PL_RENAME, "Rename"));
        items.push(PopupItem::item(IDM_PL_DELETE, "Delete"));
    }
    // tags arriving while the menu is open rebuild albums/artists (WM_APP_META), moving the indices:
    // remember what was clicked and find it again afterwards
    let key = if kind == OPEN_ALBUM { G_ALBUMS[pl as usize].key.clone() } else if kind == OPEN_ARTIST { G_ARTISTS[pl as usize].name.clone() } else { WS::new() };
    let id = show_popup(G_LIST, items, false, POP_AT_CURSOR);
    if kind != OPEN_PLAYLIST && id != 0 {
        pl = find_open_index(kind, &key);
        if pl < 0 { return }
    }
    if kind == OPEN_PLAYLIST && pl as usize >= G_PLAYLISTS.len() { return }
    if id == IDC_PLAY_ALL || id == IDC_SHUFFLE {
        open_detail(kind, pl);
        play_open_list(id == IDC_SHUFFLE);
    } else if id == IDM_PL_RENAME {
        open_detail(OPEN_PLAYLIST, pl);
        start_rename();
    } else if id == IDM_PL_DELETE {
        let mut q = WS::from_str("Delete “");
        q.ws(&G_PLAYLISTS[pl as usize].name).a("”?");
        let confirm = alloc::vec![PopupItem { kind: PI_HEADER, ..PopupItem::new(0, q) }, PopupItem::item(IDM_PL_DELETE, "Delete"), PopupItem::item(0, "Cancel")];
        if show_popup(G_LIST, confirm, false, POP_AT_CURSOR) != IDM_PL_DELETE { return }
        if pl as usize >= G_PLAYLISTS.len() { return }
        G_PLAYLISTS.remove(pl as usize);
        save_playlists();
        rebuild_view();
    }
}

// ---------------------------------------------------------------------------
// Update from GitHub releases: the only network access Bagel makes, and only when asked.
// ---------------------------------------------------------------------------
pub unsafe fn exe_path() -> WS {
    let mut buf = [0u16; 260];
    let n = GetModuleFileNameW(0, buf.as_mut_ptr(), 260);
    WS::from_wide(&buf[..if n < 260 { n as usize } else { 0 }])
}

// GET https://github.com<path>. With `location`, doesn't follow a redirect but returns its target; with
// `file`, writes a 200 body there. Returns the HTTP status, 0 on any failure.
unsafe fn github_get(conn: HINTERNET, path: &WS, location: Option<&mut WS>, file: HANDLE) -> u32 {
    let req = WinHttpOpenRequest(conn, w!("GET").as_ptr(), path.ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE);
    if req == 0 { return 0 }
    let mut status = 0u32;
    let mut size = 4u32;
    if location.is_some() {
        let off = WINHTTP_DISABLE_REDIRECTS;
        WinHttpSetOption(req, WINHTTP_OPTION_DISABLE_FEATURE, &off as *const u32 as *const c_void, 4);
    }
    if WinHttpSendRequest(req, null(), 0, null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(req, null_mut()) != 0
        && WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut status as *mut u32 as *mut c_void, &mut size, null_mut()) != 0 {
        if let Some(loc) = location {
            let mut buf = [0u16; 1024];
            let mut len = (buf.len() * 2) as u32;
            if WinHttpQueryHeaders(req, WINHTTP_QUERY_LOCATION, null(), buf.as_mut_ptr() as *mut c_void, &mut len, null_mut()) != 0 {
                *loc = WS::from_wide(&buf[..(len as usize / 2).min(buf.len())]);
            }
        }
        if file != 0 && status == 200 {
            let mut chunk = alloc::vec![0u8; 16384];
            loop {
                let (mut got, mut wrote) = (0u32, 0u32);
                if WinHttpReadData(req, chunk.as_mut_ptr() as *mut c_void, chunk.len() as u32, &mut got) == 0 { status = 0; break }   // cut off: don't keep half an exe
                if got == 0 { break }
                if WriteFile(file, chunk.as_ptr() as *const c_void, got, &mut wrote, null_mut()) == 0 || wrote != got { status = 0; break }
            }
        }
    }
    WinHttpCloseHandle(req);
    status
}

// Worker: reads the latest tag from where /releases/latest redirects, and if it isn't ours, downloads
// that release's bagel.exe beside ours as bagel.exe.new (WM_APP_UPDATE swaps it in).
unsafe extern "system" fn update_thread(hwnd: *mut c_void) -> u32 {
    let mut tag = WS::new();
    let s = WinHttpOpen(w!("Bagel").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
    let c = if s != 0 { WinHttpConnect(s, w!("github.com").as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0) } else { 0 };
    let mut loc = WS::new();
    if c != 0 && github_get(c, &WS::from_str("/koltet/bagel/releases/latest"), Some(&mut loc), 0) / 100 == 3 {
        let marker: Vec<u16> = "/releases/tag/".encode_utf16().collect();
        if let Some(at) = loc.find(&marker) { tag = WS::from_wide(&loc.s()[at + marker.len()..]); }
    }
    if !tag.is_empty() && tag != WS::from_str(VERSION_TAG) {
        let mut part = exe_path();
        part.a(".new");
        let f = CreateFileW(part.ptr(), GENERIC_WRITE, 0, null_mut(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
        let mut url = WS::from_str("/koltet/bagel/releases/download/");
        url.ws(&tag).a("/bagel.exe");
        let ok = f != INVALID_HANDLE_VALUE && github_get(c, &url, None, f) == 200;
        if f != INVALID_HANDLE_VALUE { CloseHandle(f); }
        if !ok { DeleteFileW(part.ptr()); tag.clear(); }
    }
    if c != 0 { WinHttpCloseHandle(c); }
    if s != 0 { WinHttpCloseHandle(s); }
    let b = Box::into_raw(Box::new(tag));
    if PostMessageW(hwnd as HWND, WM_APP_UPDATE, 0, b as isize) == 0 { drop(Box::from_raw(b)); }
    0
}

pub unsafe fn check_for_updates() {
    if G_UPDATING { return }
    let th = CreateThread(null_mut(), 0, update_thread, G_HWND as *mut c_void, 0, null_mut());
    if th != 0 { G_UPDATING = true; CloseHandle(th); }
}

pub unsafe fn on_update_checked(tag: WS) {
    G_UPDATING = false;
    let exe = exe_path();
    let mut fresh = exe.clone();
    fresh.a(".new");
    let mut old = exe.clone();
    old.a(".old");
    let ours = WS::from_str(VERSION_TAG);
    if tag.is_empty() {
        MessageBoxW(G_HWND, w!("Couldn't check for updates. Check your internet connection and try again.").as_ptr(), APP_NAME.as_ptr(), MB_ICONWARNING);
        return;
    }
    if tag == ours {
        let mut m = WS::from_str("Bagel is up to date (");
        m.a(VERSION_TAG).a(").");
        MessageBoxW(G_HWND, m.ptr(), APP_NAME.as_ptr(), MB_ICONINFORMATION);
        return;
    }
    let mut q = WS::from_str("Bagel ");
    q.ws(&tag).a(" is ready (you have ").a(VERSION_TAG).a(").\nRestart Bagel now to update?");
    if MessageBoxW(G_HWND, q.ptr(), APP_NAME.as_ptr(), MB_YESNO | MB_ICONQUESTION) != IDYES {
        DeleteFileW(fresh.ptr());
        return;
    }
    DeleteFileW(old.ptr());
    if MoveFileExW(exe.ptr(), old.ptr(), 0) == 0 {   // a running exe can be renamed, not overwritten
        DeleteFileW(fresh.ptr());
        MessageBoxW(G_HWND, w!("Couldn't update: Bagel's folder isn't writable.").as_ptr(), APP_NAME.as_ptr(), MB_ICONWARNING);
    } else if MoveFileExW(fresh.ptr(), exe.ptr(), 0) == 0 {
        MoveFileExW(old.ptr(), exe.ptr(), 0);
        DeleteFileW(fresh.ptr());
        MessageBoxW(G_HWND, w!("Couldn't update: the new version couldn't be put in place.").as_ptr(), APP_NAME.as_ptr(), MB_ICONWARNING);
    } else {
        G_RELAUNCH = true;   // started after the message loop, once this window has let go of its hotkeys
        DestroyWindow(G_HWND);
    }
}
