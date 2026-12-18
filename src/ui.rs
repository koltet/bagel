// Window: fonts, controls, layout, the subclassed controls, and the main window procedure.
#![allow(static_mut_refs)]

use crate::draw::*;
use crate::library::*;
use crate::menus::*;
use crate::player::*;
use crate::popup::*;
use crate::state::*;
use crate::sys::*;
use crate::util::*;
use crate::view::*;
use alloc::boxed::Box;

use core::ffi::c_void;
use core::ptr::{null, null_mut};
use core::sync::atomic::Ordering;

pub unsafe fn create_fonts() {
    for f in [G_FONT, G_FONT_BOLD, G_FONT_ICON, G_FONT_ICON_BIG, G_FONT_ICON_LARGE, G_FONT_TITLE] { if f != 0 { DeleteObject(f); } }
    let mut ncm: NONCLIENTMETRICSW = core::mem::zeroed();
    ncm.cbSize = core::mem::size_of::<NONCLIENTMETRICSW>() as u32;
    SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, ncm.cbSize, &mut ncm as *mut _ as *mut c_void, 0, G_DPI);
    // Calibri (ships with Windows, so nothing is embedded): the system's text size scaled up by 7/6, since
    // Calibri runs small. It has no semibold, so emphasis is its bold.
    let mut lf = ncm.lfMessageFont;
    wcopy(lf.lfFaceName.as_mut_ptr(), 32, w!("Calibri"));
    lf.lfHeight = MulDiv(lf.lfHeight, 7, 6);
    lf.lfWeight = FW_NORMAL;
    G_FONT = CreateFontIndirectW(&lf);
    lf.lfWeight = FW_BOLD;
    G_FONT_BOLD = CreateFontIndirectW(&lf);
    lf.lfHeight = -s(19);   // album / artist heading
    G_FONT_TITLE = CreateFontIndirectW(&lf);
    lf = ncm.lfMessageFont;
    lf.lfHeight = -s(16);
    wcopy(lf.lfFaceName.as_mut_ptr(), 32, w!("Segoe MDL2 Assets"));   // Windows' icon font (10 and 11)
    G_FONT_ICON = CreateFontIndirectW(&lf);
    lf.lfHeight = -s(20);
    G_FONT_ICON_LARGE = CreateFontIndirectW(&lf);
    lf.lfHeight = -s(44);   // placeholder note on album covers without art
    G_FONT_ICON_BIG = CreateFontIndirectW(&lf);
}

unsafe fn apply_fonts() {
    for h in [G_SEARCH, G_LIST, G_TIME, G_STATUS, G_TAB_SONGS, G_TAB_ALBUMS, G_TAB_ARTISTS, G_TAB_PLAYLISTS] { SendMessageW(h, WM_SETFONT, G_FONT as usize, 1); }
    for h in [G_SETTINGS, G_SORT_BTN, G_BACK, G_PREV, G_PLAY, G_NEXT, G_VOL_ICON, G_MORE, G_PLAY_ALL, G_SHUFFLE_BTN] { SendMessageW(h, WM_SETFONT, G_FONT_ICON as usize, 1); }
    SendMessageW(G_QUEUE_BTN, WM_SETFONT, G_FONT_ICON_LARGE as usize, 1);
    SendMessageW(G_NOW_PLAYING, WM_SETFONT, G_FONT_BOLD as usize, 1);
    SendMessageW(G_DETAIL_TITLE, WM_SETFONT, G_FONT_TITLE as usize, 1);
    SendMessageW(G_RENAME_EDIT, WM_SETFONT, G_FONT_TITLE as usize, 1);
}

// Song rows: height comes from the small image list; the slot it reserves holds the cover.
// Album grid (icon view): the normal image list sizes each icon slot, the spacing sizes each cell.
unsafe fn apply_row_height() {
    let il = ImageList_Create(s(40), s(40), ILC_COLOR32, 0, 1);
    let old = SendMessageW(G_LIST, LVM_SETIMAGELIST, LVSIL_SMALL, il);
    if old != 0 { ImageList_Destroy(old); }
    let slot = cover_size() + s(16);
    let il = ImageList_Create(slot, slot, ILC_COLOR32, 0, 1);
    let old = SendMessageW(G_LIST, LVM_SETIMAGELIST, LVSIL_NORMAL, il);
    if old != 0 { ImageList_Destroy(old); }   // the cell spacing is set in layout (it depends on the width)
}

unsafe fn text_width(font: HFONT, h: HWND) -> i32 {   // width of a window's text in `font`
    let mut buf = [0u16; 260];
    let len = GetWindowTextW(h, buf.as_mut_ptr(), 260);
    let dc = GetDC(G_HWND);
    let of = SelectObject(dc, font);
    let mut sz = SIZE::default();
    GetTextExtentPoint32W(dc, buf.as_ptr(), len, &mut sz);
    SelectObject(dc, of);
    ReleaseDC(G_HWND, dc);
    sz.cx
}

fn show_flag(on: bool) -> u32 { SWP_NOZORDER | if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW } }

unsafe fn layout(w: i32, h: i32) {
    let (m, row_h, btn_h) = (s(6), s(32), s(36));
    // top row: [search box][Songs][Playlists][Albums][Artists][track count][cog]
    // The tabs sit at a fixed place: the count gets a fixed reserve (s(240), right-aligned, ellipsized past
    // it), so a count of another width on another tab doesn't shift them.
    let mut d = BeginDeferWindowPos(32);
    let full = G_FULL_VIEW;   // full view: the library controls are hidden (lib), the queue panel shown
    let lib = show_flag(!full);
    // The player bar (now-playing line + controls) only shows once a song is loaded; before that the list
    // runs to the bottom, and the volume readout (G_TIME) appears left of the track count instead.
    let player = G_LOADED || G_CUR >= 0;
    let vol_top = !player && G_VOL_SHOWING;
    let cog_x = w - m - row_h;
    d = DeferWindowPos(d, G_SETTINGS, 0, cog_x, m, row_h, row_h, lib);
    let tabs = [G_TAB_SONGS, G_TAB_PLAYLISTS, G_TAB_ALBUMS, G_TAB_ARTISTS];
    let tab_gap = s(2);
    let mut tab_w = [0i32; 4];
    let mut tabs_w = 3 * tab_gap;
    for k in 0..4 {   // tabs fit their labels
        tab_w[k] = text_width(G_FONT, tabs[k]) + s(20);
        tabs_w += tab_w[k];
    }
    let tabs_x = (m + s(128)).max(cog_x - s(12) - s(240) - s(8) - tabs_w);
    let mut tx = tabs_x;
    for k in 0..4 {
        d = DeferWindowPos(d, tabs[k], 0, tx, m + s(3), tab_w[k], row_h - s(6), lib);
        tx += tab_w[k] + tab_gap;
    }
    let mut status_x = tx - tab_gap + s(8);
    let status_r = cog_x - s(12);
    let mut vol_top_r = RECT::default();
    if vol_top {   // the count is right-aligned: the readout goes just left of its text
        let cw = text_width(G_FONT, G_STATUS);
        let vol_w = s(100);
        let right = (status_x + vol_w).max(status_r - cw - s(12));
        let y = m + (row_h - s(20)) / 2;
        vol_top_r = rc(right - vol_w, y, right, y + s(20));
        status_x = right;
    }
    d = DeferWindowPos(d, G_STATUS, 0, status_x, m, 0.max(status_r - status_x), row_h, lib);
    G_SEARCH_BOX = if full { RECT::default() } else { rc(m, m, tabs_x - s(8), m + row_h) };
    // inside the box: magnifier (painted) | edit | sort button (every tab; not in a playlist)
    let (edit_h, icon_area, sort_sz) = (s(20), s(34), s(28));
    let sort_shown = G_OPEN_KIND != OPEN_PLAYLIST && !full;   // an open playlist keeps its own order
    let sort_x = tabs_x - s(8) - s(4) - sort_sz;
    d = DeferWindowPos(d, G_SORT_BTN, 0, sort_x, m + (row_h - sort_sz) / 2, sort_sz, sort_sz, show_flag(sort_shown));
    let edit_right = if sort_shown || full { sort_x - s(4) } else { tabs_x - s(8) - s(12) };
    d = DeferWindowPos(d, G_SEARCH, 0, m + icon_area, m + (row_h - edit_h) / 2, s(20).max(edit_right - m - icon_area), edit_h, lib);

    // second row, only inside an album/artist/playlist: [<-] title [play][shuffle]
    // The heading is sized to its text so the buttons follow right after it; a long one ellipsizes,
    // leaving the buttons room at the right (s(12): clear of the scroll gutter).
    // In the full view only the back button shows, at the top left.
    let detail = G_OPEN_KIND != OPEN_NONE;
    let detail_row = detail && !full;
    let (bar_y, bar_h) = (m + row_h + s(8), s(32));
    d = DeferWindowPos(d, G_BACK, 0, m, if full { m } else { bar_y }, bar_h, bar_h, show_flag(detail_row || full));
    let title_x = m + bar_h + s(10);
    let btns_w = 2 * bar_h + s(4);
    let title_max = 0.max(w - m - s(12) - btns_w - s(12) - title_x);
    let rename_w = title_max.min(s(360));
    let text_w = if detail { text_width(G_FONT_TITLE, G_DETAIL_TITLE) + s(4) } else { 0 };
    let title_w = title_max.min(if G_RENAMING { rename_w } else { text_w });
    let play_x = title_x + title_w + s(12);
    let shuf_x = play_x + bar_h + s(4);
    d = DeferWindowPos(d, G_PLAY_ALL, 0, play_x, bar_y, bar_h, bar_h, show_flag(detail_row));
    d = DeferWindowPos(d, G_SHUFFLE_BTN, 0, shuf_x, bar_y, bar_h, bar_h, show_flag(detail_row));
    d = DeferWindowPos(d, G_DETAIL_TITLE, 0, title_x, bar_y, title_max.min(text_w), bar_h, show_flag(detail_row && !G_RENAMING));
    // rename box sits over the heading; start_rename/end_rename handle showing it
    d = DeferWindowPos(d, G_RENAME_EDIT, 0, title_x, bar_y + (bar_h - s(26)) / 2, rename_w, s(26), SWP_NOZORDER);

    let bar = show_flag(player);
    let ctrl_y = h - m - btn_h;
    let np_y = ctrl_y - s(8) - s(20);
    // The list is made wider by the native scroll bar's width and clipped back with a window region, so the
    // native bar is never seen; the slim bar sits in the gutter beside it.
    let list_y = if detail { bar_y + bar_h + s(8) } else { m + row_h + m };
    let list_h = 0.max((if player { np_y - s(8) } else { h - m }) - list_y);
    // The list and its scroll bar run closer to the window's sides than the other controls (side, not m).
    let side = s(2);
    let gutter = s(8);
    let sbw = GetSystemMetricsForDpi(SM_CXVSCROLL, G_DPI);
    let vis_w = s(100).max(w - 2 * side - gutter);
    d = DeferWindowPos(d, G_LIST, 0, side, list_y, vis_w + sbw, list_h, lib);
    d = DeferWindowPos(d, G_SCROLL, 0, side + vis_w, list_y, gutter, list_h, lib);

    // Full view: the queue panel takes the right side, top to bottom; the controls row runs along the
    // bottom of what's left (bar_r), and the cover with title and artist fills the space above it. The
    // controls need about s(470); in a window too narrow for that plus a s(220) panel, the panel goes.
    let mut panel_w = s(400).min(w * 36 / 100);
    panel_w = panel_w.min(w - 2 * m - s(16) - s(470));
    let panel = full && panel_w >= s(220);
    let panel_x = w - m - panel_w;
    d = DeferWindowPos(d, G_QUEUE_PANEL, 0, panel_x, m, 0.max(panel_w), 0.max(h - 2 * m), show_flag(panel));
    let bar_r = if panel { panel_x - s(16) } else { w - m };
    let time_w = s(120);
    let cover_sz = ctrl_y + btn_h - np_y;   // cover: now-playing line + controls
    let left_x = if full { m } else { m + cover_sz + s(12) };
    d = DeferWindowPos(d, G_NP_COVER, 0, m, np_y, cover_sz, cover_sz, show_flag(player && !full));
    d = DeferWindowPos(d, G_NOW_PLAYING, 0, left_x + s(4), np_y, bar_r - time_w - s(4) - left_x - s(4), s(20), show_flag(player && !full));
    if player { d = DeferWindowPos(d, G_TIME, 0, bar_r - time_w, np_y, time_w, s(20), bar); }
    else { d = DeferWindowPos(d, G_TIME, 0, vol_top_r.left, vol_top_r.top, vol_top_r.right - vol_top_r.left, s(20), show_flag(vol_top && !full)); }
    if full {
        let (top, bottom, title_h, sub_h) = (m + bar_h + s(12), np_y - s(16), s(36), s(24));
        let left_w = bar_r - m;
        let text_h = title_h + sub_h + s(10);
        let sz = 0.max(left_w.min(bottom - top - text_h));
        let y = top + 0.max((bottom - top - sz - text_h) / 2);
        let x = m + (left_w - sz) / 2;
        G_FULL_COVER = rc(x, y, x + sz, y + sz);
        G_FULL_TITLE = rc(m, y + sz + s(10), bar_r, y + sz + s(10) + title_h);
        G_FULL_SUB = rc(m, G_FULL_TITLE.bottom, bar_r, G_FULL_TITLE.bottom + sub_h);
        G_FULL_AREA = rc(m, y, bar_r, G_FULL_SUB.bottom);
    } else {
        G_FULL_COVER = RECT::default();
        G_FULL_TITLE = RECT::default();
        G_FULL_SUB = RECT::default();
        G_FULL_AREA = RECT::default();
    }

    let mut x = left_x;
    let tp_h = s(32);   // transport buttons: a bit smaller than the row, centred on it
    for b in [G_PREV, G_PLAY, G_NEXT] { d = DeferWindowPos(d, b, 0, x, ctrl_y + (btn_h - tp_h) / 2, tp_h, tp_h, bar); x += tp_h + s(4); }
    x += s(10);
    // right end: [speaker][volume][queue][...]
    let (vol_w, icon_w, more_w) = (s(110), s(28), s(30));
    let vol_x = bar_r - 2 * more_w - s(6) - vol_w;
    d = DeferWindowPos(d, G_QUEUE_BTN, 0, bar_r - 2 * more_w - s(2), ctrl_y + (btn_h - more_w) / 2 + s(1), more_w, more_w, bar);   // +s(1): its glyph sits 1 px high
    d = DeferWindowPos(d, G_SEEK, 0, x, ctrl_y + s(4), s(40).max(vol_x - icon_w - s(12) - x), btn_h - s(8), bar);
    d = DeferWindowPos(d, G_VOL_ICON, 0, vol_x - icon_w, ctrl_y, icon_w, btn_h, bar);
    d = DeferWindowPos(d, G_VOL, 0, vol_x, ctrl_y + s(4), vol_w, btn_h - s(8), bar);
    d = DeferWindowPos(d, G_MORE, 0, bar_r - more_w, ctrl_y + (btn_h - more_w) / 2, more_w, more_w, bar);
    EndDeferWindowPos(d);
    SetWindowRgn(G_LIST, CreateRectRgn(0, 0, vis_w, list_h), 1);   // the system owns the region afterwards

    // Columns add up to the visible width, so the list never shows its (unthemed, light) horizontal scroll
    // bar; narrow windows drop Year, then Album, then Artist. Title takes the rest.
    let mut col_w = [0, s(180), s(200), s(64), s(72)];
    let mut others = col_w[1] + col_w[2] + col_w[3] + col_w[4];
    for c in [3, 2, 1] { if vis_w - others < s(220) { others -= col_w[c]; col_w[c] = 0; } }
    col_w[0] = 0.max(vis_w - others);
    for c in 0..5 {
        if SendMessageW(G_LIST, LVM_GETCOLUMNWIDTH, c, 0) as i32 != col_w[c] { SendMessageW(G_LIST, LVM_SETCOLUMNWIDTH, c, col_w[c] as isize); }
    }

    // Album grid: as many columns as fit the visible width, spread evenly across it (the list's own layout
    // would use the clipped-away scroll-bar strip too, cutting off or crowding the last column).
    let slot = cover_size() + s(16);
    let cols = 1.max(vis_w / (slot + s(12)));
    let spacing = SendMessageW(G_LIST, LVM_GETITEMSPACING, 0, 0) as u32;
    let pitch = (slot + s(12)).max(vis_w / cols);
    let row_pitch = slot + s(56);
    if loword(spacing as usize) as i32 != pitch || hiword(spacing as usize) as i32 != row_pitch {
        SendMessageW(G_LIST, LVM_SETICONSPACING, 0, makelong(pitch as u32, row_pitch as u32) as isize);
        if G_LIBRARY_MODE { SendMessageW(G_LIST, LVM_ARRANGE, LVA_DEFAULT, 0); }
    }
}

pub unsafe fn relayout() {
    let mut r = RECT::default();
    GetClientRect(G_HWND, &mut r);
    layout(r.right, r.bottom);
}

// Hover highlight for the owner-drawn buttons.
pub unsafe extern "system" fn button_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_MOUSEMOVE && G_HOT_BUTTON != h {
        let old = G_HOT_BUTTON;
        G_HOT_BUTTON = h;
        if old != 0 { InvalidateRect(old, null(), 0); }
        InvalidateRect(h, null(), 0);
        let mut t = TRACKMOUSEEVENT { cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
        TrackMouseEvent(&mut t);
    } else if msg == WM_MOUSELEAVE && G_HOT_BUTTON == h {
        G_HOT_BUTTON = 0;
        InvalidateRect(h, null(), 0);
    } else if msg == WM_ERASEBKGND {
        return 1;   // draw_button paints every pixel; an erase first would flash the background
    }
    DefSubclassProc(h, msg, wp, lp)
}

// Clicking a trackbar's channel jumps straight to that spot (instead of paging).
unsafe extern "system" fn trackbar_proc(h: HWND, msg: u32, mut wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    // the trackbar only repaints around the moving thumb, which would leave stale channel fill behind
    if msg == WM_PAINT && wp == 0 { InvalidateRect(h, null(), 0); }
    // keep the focus rectangle hidden even after keyboard use (Windows would otherwise turn it back on)
    if (msg == WM_UPDATEUISTATE || msg == WM_CHANGEUISTATE) && loword(wp) as u32 == UIS_CLEAR {
        wp = makelong(UIS_CLEAR, hiword(wp) & !UISF_HIDEFOCUS) as usize;
    }
    if msg == WM_LBUTTONDOWN {
        let mut thumb = RECT::default();
        SendMessageW(h, TBM_GETTHUMBRECT, 0, &mut thumb as *mut RECT as isize);
        let pt = POINT { x: get_x_lparam(lp), y: get_y_lparam(lp) };
        if !pt_in(&thumb, pt) {
            let mut ch = RECT::default();
            SendMessageW(h, TBM_GETCHANNELRECT, 0, &mut ch as *mut RECT as isize);
            let mn = SendMessageW(h, TBM_GETRANGEMIN, 0, 0) as i32;
            let mx = SendMessageW(h, TBM_GETRANGEMAX, 0, 0) as i32;
            let half = (thumb.right - thumb.left) / 2;
            let span = 1.max(ch.right - ch.left - 2 * half);
            let pos = clampi(mn + MulDiv(pt.x - ch.left - half, mx - mn, span), mn, mx);
            SendMessageW(h, TBM_SETPOS, 1, pos as isize);
            SendMessageW(GetParent(h), WM_HSCROLL, makelong(TB_THUMBTRACK, pos as u32) as usize, h);
            // default handling now grabs the thumb (it's under the cursor) so dragging continues
        }
    }
    DefSubclassProc(h, msg, wp, lp)
}

// Every scroll (wheel, keys, smooth-scroll animation, item count change) repaints the list, so its
// WM_PAINT is where the slim scroll bar learns it must follow.
static mut LAST_SI: SCROLLINFO = SCROLLINFO { cbSize: 0, fMask: 0, nMin: 0, nMax: 0, nPage: 0, nPos: 0, nTrackPos: 0 };
unsafe extern "system" fn list_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let pt = POINT { x: get_x_lparam(lp), y: get_y_lparam(lp) };
    if msg == WM_MOUSEMOVE || msg == WM_MOUSELEAVE {   // hover highlight
        let mut row = -1;
        if msg == WM_MOUSEMOVE {
            row = if G_LIBRARY_MODE { grid_at(pt) } else { lv_hit_test(h, pt) };
            // re-armed on every move: a click runs the list's drag-detect loop, which ends our leave
            // tracking, and the clicked row then stayed highlighted after the pointer left the list
            let mut t = TRACKMOUSEEVENT { cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
        if row != G_HOT_ROW {
            let old = G_HOT_ROW;
            G_HOT_ROW = row;
            if G_LIBRARY_MODE {
                InvalidateRect(h, null(), 0);   // our album cells overflow the list's own item rects
            } else {
                if old >= 0 { lv_redraw_items(h, old, old); }
                if row >= 0 { lv_redraw_items(h, row, row); }
            }
        }
    }
    // Album grid: one click on a cell opens the album (the list's own hit areas are smaller than our cells).
    if G_LIBRARY_MODE && (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK) {
        SetFocus(h);
        open_grid_item(grid_at(pt), false);
        return 0;
    }
    if G_LIBRARY_MODE && msg == WM_RBUTTONDOWN {   // tiles: play / shuffle (playlists: rename / delete too)
        show_tile_menu(grid_at(pt));
        return 0;
    }
    let r = DefSubclassProc(h, msg, wp, lp);
    if msg == WM_PAINT {
        let mut si = SCROLLINFO { cbSize: core::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..LAST_SI };
        GetScrollInfo(h, SB_VERT, &mut si);
        if si.nPos != LAST_SI.nPos || si.nPage != LAST_SI.nPage || si.nMax != LAST_SI.nMax {
            LAST_SI = si;
            InvalidateRect(G_SCROLL, null(), 0);
        }
    }
    r
}

// ---- slim scroll bar ----
#[derive(Default)]
struct ScrollGeo { show: bool, y: i32, h: i32, track: i32, pad: i32, range: i32, pos: i32 }

unsafe fn get_scroll_geo() -> ScrollGeo {
    let mut g = ScrollGeo::default();
    let mut si = SCROLLINFO { cbSize: core::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..LAST_SI };
    if GetScrollInfo(G_LIST, SB_VERT, &mut si) == 0 { return g }
    let total = si.nMax - si.nMin + 1;
    let page = si.nPage as i32;
    if page <= 0 || total <= page { return g }   // everything fits: no bar
    let mut r = RECT::default();
    GetClientRect(G_SCROLL, &mut r);
    g.pad = s(4);
    g.track = r.bottom - 2 * g.pad;
    g.h = s(32).max(MulDiv(g.track, page, total));
    g.range = total - page;
    g.pos = si.nPos;
    g.y = g.pad + MulDiv(g.track - g.h, g.pos, g.range);
    g.show = true;
    g
}

unsafe fn scroll_list_to(pos: i32) {   // scroll units: rows in the song list, pixels in the album grid
    let g = get_scroll_geo();
    if !g.show || lv_get_item_count(G_LIST) == 0 { return }
    let pos = clampi(pos, 0, g.range);
    if G_LIBRARY_MODE {
        lv_scroll(G_LIST, 0, pos - g.pos);
    } else {
        let r = lv_get_item_rect(G_LIST, 0, LVIR_BOUNDS).unwrap_or_default();
        lv_scroll(G_LIST, 0, (pos - g.pos) * (r.bottom - r.top));
    }
}

static mut SB_DRAGGING: bool = false;
static mut SB_GRAB: i32 = 0;   // where on the thumb the mouse grabbed it
pub unsafe extern "system" fn scroll_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = core::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            fill_solid(dc, &r, BG);
            let g = get_scroll_geo();
            if g.show {
                let w = s(3);   // same look while hovered or dragged (by request)
                let x = r.right - s(2) - w;   // hugs the window's edge
                box_fill(dc, &rc(x, g.y, x + w, g.y + g.h), TRACK, TRACK);
            }
            EndPaint(h, &ps);
            return 0;
        }
        WM_LBUTTONDOWN | WM_MOUSEMOVE => {
            if msg == WM_LBUTTONDOWN {
                let g = get_scroll_geo();
                if !g.show { return 0 }
                let y = get_y_lparam(lp);
                SB_GRAB = if y >= g.y && y < g.y + g.h { y - g.y } else { g.h / 2 };   // off the thumb: jump there
                SB_DRAGGING = true;
                SetCapture(h);
            }   // and apply the position straight away
            if SB_DRAGGING {
                let g = get_scroll_geo();
                if g.show && g.track > g.h { scroll_list_to(MulDiv(get_y_lparam(lp) - SB_GRAB - g.pad, g.range, g.track - g.h)); }
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if SB_DRAGGING { SB_DRAGGING = false; ReleaseCapture(); }
            return 0;
        }
        WM_CAPTURECHANGED => { SB_DRAGGING = false; return 0 }
        WM_MOUSEWHEEL => return SendMessageW(G_LIST, msg, wp, lp),
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

unsafe fn make_child(cls: &[u16], text: &[u16], style: u32, id: i32) -> HWND {
    CreateWindowExW(0, cls.as_ptr(), text.as_ptr(), WS_CHILD | WS_VISIBLE | style, 0, 0, 0, 0, G_HWND, id as isize,
                    GetModuleHandleW(null()), null_mut())
}

unsafe fn insert_column(i: usize, text: &[u16], cx: i32, fmt: i32) {
    let mut col: LVCOLUMNW = core::mem::zeroed();
    col.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT;
    col.fmt = fmt;
    col.cx = cx;
    col.pszText = text.as_ptr() as *mut u16;
    SendMessageW(G_LIST, LVM_INSERTCOLUMNW, i, &col as *const LVCOLUMNW as isize);
}

unsafe fn create_controls() {
    let edit = w!("Edit");
    let stat = w!("Static");
    let btn = w!("Button");
    let owner = WS_TABSTOP | BS_OWNERDRAW;
    G_SEARCH = make_child(edit, w!(""), WS_TABSTOP | ES_AUTOHSCROLL, IDC_SEARCH);
    G_STATUS = make_child(stat, w!(""), SS_RIGHT | SS_CENTERIMAGE | SS_ENDELLIPSIS | SS_NOPREFIX, IDC_STATUS);
    G_TAB_SONGS = make_child(btn, w!("Songs"), owner, IDC_TAB_SONGS);
    G_TAB_ALBUMS = make_child(btn, w!("Albums"), owner, IDC_TAB_ALBUMS);
    G_TAB_ARTISTS = make_child(btn, w!("Artists"), owner, IDC_TAB_ARTISTS);
    G_TAB_PLAYLISTS = make_child(btn, w!("Playlists"), owner, IDC_TAB_PLAYLISTS);
    G_RENAME_EDIT = CreateWindowExW(0, edit.as_ptr(), w!("").as_ptr(), WS_CHILD | ES_AUTOHSCROLL, 0, 0, 0, 0, G_HWND,
                                    IDC_RENAME as isize, GetModuleHandleW(null()), null_mut());   // hidden until renaming
    SendMessageW(G_RENAME_EDIT, EM_LIMITTEXT, 120, 0);
    G_BACK = make_child(btn, w!("\u{E76B}"), owner, IDC_BACK);              // MDL2 ChevronLeft
    G_DETAIL_TITLE = make_child(stat, w!(""), SS_LEFT | SS_CENTERIMAGE | SS_ENDELLIPSIS | SS_NOPREFIX, IDC_DETAIL_TITLE);
    G_PLAY_ALL = make_child(btn, w!("\u{E768}"), owner, IDC_PLAY_ALL);      // MDL2 Play
    G_SHUFFLE_BTN = make_child(btn, w!("\u{E8B1}"), owner, IDC_SHUFFLE);    // MDL2 Shuffle
    G_SORT_BTN = make_child(btn, w!("\u{E71C}"), owner, IDC_SORT);          // drawn as ICON_FILTER (three stacked lines)
    G_SETTINGS = make_child(btn, w!("\u{E713}"), owner, IDC_SETTINGS);      // cog

    G_LIST = make_child(w!("SysListView32"), w!(""), WS_TABSTOP | LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOCOLUMNHEADER, IDC_LIST);
    let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
    SendMessageW(G_LIST, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as isize);
    insert_column(0, w!("Title"), s(320), LVCFMT_LEFT);
    insert_column(1, w!("Artist"), s(180), LVCFMT_LEFT);
    insert_column(2, w!("Album"), s(200), LVCFMT_LEFT);
    insert_column(3, w!("Year"), s(64), LVCFMT_RIGHT);
    insert_column(4, w!("Length"), s(72), LVCFMT_RIGHT);
    apply_row_height();

    G_NOW_PLAYING = make_child(stat, w!(""), SS_OWNERDRAW | SS_NOPREFIX | SS_NOTIFY, IDC_NOWPLAYING);   // draw_now_playing; click: full view
    G_TIME = make_child(stat, w!("0:00 / 0:00"), SS_RIGHT, IDC_TIME);
    G_NP_COVER = make_child(stat, w!(""), SS_OWNERDRAW | SS_NOTIFY, IDC_NPCOVER);   // drawn in WM_DRAWITEM; click: album

    G_PREV = make_child(btn, w!("\u{E892}"), owner, IDC_PREV);
    G_PLAY = make_child(btn, w!("\u{E768}"), owner, IDC_PLAY);
    G_NEXT = make_child(btn, w!("\u{E893}"), owner, IDC_NEXT);
    G_MORE = make_child(btn, w!("\u{E712}"), owner, IDC_MORE);        // MDL2 More (three dots)
    G_QUEUE_BTN = make_child(btn, w!("\u{E8FD}"), owner, IDC_QUEUE);  // MDL2 BulletedList
    for b in [G_SETTINGS, G_SORT_BTN, G_TAB_SONGS, G_TAB_ALBUMS, G_TAB_ARTISTS, G_TAB_PLAYLISTS, G_BACK, G_PLAY_ALL, G_SHUFFLE_BTN,
              G_PREV, G_PLAY, G_NEXT, G_MORE, G_QUEUE_BTN] {
        SetWindowSubclass(b, button_proc, 1, 0);
    }

    let tb = w!("msctls_trackbar32");
    G_SEEK = make_child(tb, w!(""), WS_TABSTOP | TBS_HORZ | TBS_NOTICKS | TBS_BOTH, IDC_SEEK);
    SendMessageW(G_SEEK, TBM_SETRANGEMAX, 0, SEEK_RANGE as isize);
    SendMessageW(G_SEEK, TBM_SETPAGESIZE, 0, (SEEK_RANGE / 20) as isize);
    G_VOL = make_child(tb, w!(""), WS_TABSTOP | TBS_HORZ | TBS_NOTICKS | TBS_BOTH, IDC_VOL);
    SendMessageW(G_VOL, TBM_SETRANGEMAX, 0, 100);
    SendMessageW(G_VOL, TBM_SETPAGESIZE, 0, 10);
    SendMessageW(G_VOL, TBM_SETPOS, 1, G_VOLUME as isize);
    G_VOL_ICON = make_child(stat, w!(""), SS_OWNERDRAW | SS_NOTIFY, IDC_VOLICON);   // speaker, drawn in WM_DRAWITEM
    apply_volume();
    for t in [G_SEEK, G_VOL] {
        SetWindowSubclass(t, trackbar_proc, 1, 0);
        // no focus rectangle until the keyboard is used (Tab brings it back)
        SendMessageW(t, WM_UPDATEUISTATE, makelong(UIS_SET, UISF_HIDEFOCUS) as usize, 0);
    }

    // Unthemed: every list theme draws column divider lines. Selection/hover are painted in custom draw.
    SetWindowTheme(G_LIST, w!("").as_ptr(), w!("").as_ptr());
    SendMessageW(G_LIST, LVM_SETBKCOLOR, 0, BG as isize);
    SendMessageW(G_LIST, LVM_SETTEXTBKCOLOR, 0, CLR_NONE as isize);
    SendMessageW(G_LIST, LVM_SETTEXTCOLOR, 0, TEXT as isize);
    SetWindowSubclass(G_LIST, list_proc, 1, 0);
    G_SCROLL = make_child(w!("BagelScroll"), w!(""), 0, 0);
    G_QUEUE_PANEL = make_child(w!("BagelQueue"), w!(""), 0, 0);
    ShowWindow(G_QUEUE_PANEL, SW_HIDE);

    // tooltips for the symbol buttons
    let tip = CreateWindowExW(WS_EX_TOPMOST, w!("tooltips_class32").as_ptr(), null(), WS_POPUP | TTS_ALWAYSTIP,
                              0, 0, 0, 0, G_HWND, 0, GetModuleHandleW(null()), null_mut());
    SetWindowTheme(tip, w!("DarkMode_Explorer").as_ptr(), null());
    let tips: [(HWND, &[u16]); 13] = [
        (G_PREV, w!("Previous")), (G_PLAY, w!("Play / Pause  (Space)")), (G_NEXT, w!("Next")), (G_SEEK, w!("Seek")),
        (G_VOL, w!("Volume")), (G_VOL_ICON, w!("Mute / unmute")), (G_SETTINGS, w!("Settings")), (G_BACK, w!("Back  (Esc)")),
        (G_PLAY_ALL, w!("Play")), (G_SHUFFLE_BTN, w!("Shuffle play")), (G_SORT_BTN, w!("Sort by")), (G_MORE, w!("More")),
        (G_QUEUE_BTN, w!("Queue")),
    ];
    for (h, t) in tips {
        let mut ti: TTTOOLINFOW = core::mem::zeroed();
        ti.cbSize = core::mem::size_of::<TTTOOLINFOW>() as u32;
        ti.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        ti.hwnd = G_HWND;
        ti.uId = h as usize;
        ti.lpszText = t.as_ptr() as *mut u16;
        SendMessageW(tip, TTM_ADDTOOLW, 0, &ti as *const TTTOOLINFOW as isize);
    }
}

// ---------------------------------------------------------------------------
// Window procedure
// ---------------------------------------------------------------------------
unsafe fn copy_out(dst: *mut u16, cap: i32, src: &[u16]) {   // lstrcpyn into a list's text buffer
    if dst.is_null() || cap <= 0 { return }
    wcopy(dst, cap, src);
}

unsafe fn on_notify(nm: *mut NMHDR) -> LRESULT {
    let id = (*nm).idFrom as i32;
    let code = (*nm).code;
    if (id == IDC_SEEK || id == IDC_VOL) && code == NM_CUSTOMDRAW { return draw_trackbar(&mut *(nm as *mut NMCUSTOMDRAW)) }
    if id != IDC_LIST { return 0 }
    match code {
        LVN_GETDISPINFOW => {
            let it = &mut (*(nm as *mut NMLVDISPINFOW)).item;
            if it.mask & LVIF_IMAGE != 0 { it.iImage = 0; }   // empty slot; covers are painted into it
            if G_LIBRARY_MODE {   // only used for the list's own label/hit metrics; we draw the cells
                if it.mask & LVIF_TEXT != 0 && it.iItem >= 0 && (it.iItem as usize) < G_GRID_VIEW.len() {
                    let v = G_GRID_VIEW[it.iItem as usize];
                    if !grid_item_ok(v) { return 0 }
                    let name: &[u16] = if G_LIB_TAB == TAB_ALBUMS { G_ALBUMS[v as usize].name.s() }
                                       else if G_LIB_TAB == TAB_ARTISTS { G_ARTISTS[v as usize].name.s() }
                                       else if v == NEW_TILE { &w!("New playlist")[..12] } else { G_PLAYLISTS[v as usize].name.s() };
                    copy_out(it.pszText, it.cchTextMax, name);
                }
                return 0;
            }
            if it.mask & LVIF_TEXT == 0 || it.iItem < 0 || it.iItem as usize >= G_VIEW.len() { return 0 }
            let t = G_VIEW[it.iItem as usize];
            let m = meta_of(t);
            match it.iSubItem {
                0 => copy_out(it.pszText, it.cchTextMax, display_title(t)),
                1 => copy_out(it.pszText, it.cchTextMax, m.map_or(&[][..], |m| wslice(m.artist))),
                2 => copy_out(it.pszText, it.cchTextMax, m.map_or(&[][..], |m| wslice(m.album))),
                3 | 4 => {
                    let mut b = WS::new();
                    if let Some(m) = m {
                        if it.iSubItem == 3 && m.year != 0 { b.n(m.year as i64); }
                        if it.iSubItem == 4 && m.seconds != 0 { format_time(m.seconds as f64, &mut b); }
                    }
                    copy_out(it.pszText, it.cchTextMax, b.s());
                }
                _ => {}
            }
            0
        }
        NM_RCLICK => {   // song rows (grid right-clicks are handled in list_proc)
            if !G_LIBRARY_MODE { show_song_menu((*(nm as *mut NMITEMACTIVATE)).iItem); }
            0
        }
        NM_CLICK => {   // one click plays a song; on the playing song it starts it over (grid: see list_proc)
            let row = (*(nm as *mut NMITEMACTIVATE)).iItem;
            if G_LIBRARY_MODE || row < 0 { return 0 }
            if row == current_row() && G_LOADED {
                seek_to(0.0);
                if me_is_paused(G_ENGINE) { me_play(G_ENGINE); play_timers(true); }
                update_position();
                update_play_button();
            } else {
                play_row(row);
            }
            0
        }
        LVN_ITEMACTIVATE => {   // Enter or double-click; the click before a double-click already started it
            if G_LIBRARY_MODE { open_grid_item(lv_get_next_selected(G_LIST), true); }   // grid clicks never get here
            else if lv_get_next_selected(G_LIST) != current_row() { play_selected_or_first(); }
            0
        }
        NM_CUSTOMDRAW => {
            let cd = &mut *(nm as *mut NMLVCUSTOMDRAW);
            let i = cd.nmcd.dwItemSpec as i32;
            let stage = cd.nmcd.dwDrawStage;
            if stage == CDDS_PREPAINT { return CDRF_NOTIFYITEMDRAW }
            if stage == CDDS_ITEMPREPAINT {
                let selected = lv_get_item_state(G_LIST, i, LVIS_SELECTED) != 0;
                if G_LIBRARY_MODE {
                    draw_grid_cell(cd.nmcd.hdc, i, selected, i == G_HOT_ROW);
                    return CDRF_SKIPDEFAULT;
                }
                // rounded selection / hover pill instead of the classic square highlight and focus box
                cd.nmcd.uItemState &= !(CDIS_SELECTED | CDIS_FOCUS | CDIS_HOT);
                let current = i == current_row();
                // only the hovered row is filled: the clicked row keeps no highlight after the pointer leaves
                if i == G_HOT_ROW || current {   // the playing row gets a red outline
                    if let Some(r) = row_box(i) {
                        let fill = if i == G_HOT_ROW { ROW_HOT } else { BG };
                        box_fill(cd.nmcd.hdc, &r, fill, if current { ACCENT } else { fill });
                    }
                }
                cd.clrText = TEXT;
                cd.clrTextBk = CLR_NONE;
                return CDRF_NOTIFYSUBITEMDRAW | CDRF_NOTIFYPOSTPAINT;
            }
            if stage == (CDDS_SUBITEM | CDDS_ITEMPREPAINT) && i >= 0 && (i as usize) < G_VIEW.len() {
                // playing track: bold title with sound bars before it (outline drawn in item pre-paint)
                let current = i == current_row();
                let dc = cd.nmcd.hdc;
                cd.nmcd.uItemState &= !(CDIS_SELECTED | CDIS_FOCUS | CDIS_HOT);
                cd.clrText = TEXT;
                cd.clrTextBk = CLR_NONE;
                SelectObject(dc, if current { G_FONT_BOLD } else { G_FONT });
                if cd.iSubItem != 0 { return CDRF_NEWFONT }
                // Title column drawn by us: with tall rows the list would word-wrap long titles onto two lines
                let mut r = lv_get_item_rect(G_LIST, i, LVIR_LABEL).unwrap_or_default();
                r.left += s(4);
                r.right -= s(6);
                if current {
                    draw_eq(dc, &eq_rect(i), engine_playing(), CLR_NONE);
                    r.left += s(22);
                }
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, cd.clrText);
                draw_text(dc, &cap260(display_title(G_VIEW[i as usize])).s(), &r, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                return CDRF_SKIPDEFAULT;
            }
            if stage == CDDS_ITEMPOSTPAINT && i >= 0 && (i as usize) < G_VIEW.len() {
                draw_thumb(cd.nmcd.hdc, i, if i == G_HOT_ROW { ROW_HOT } else { BG });
            }
            CDRF_DODEFAULT
        }
        _ => 0,
    }
}

// Ctrl+Backspace in a text box (an edit control would type U+007F, a box): deletes the selection, or the
// word before the caret with the spaces after it; a run of punctuation counts as a word.
pub fn word_start(t: &[u16], mut i: usize) -> usize {
    let word = |c: u16| c >= 0x80 || c == b'_' as u16 || c == b'\'' as u16 || (c as u8).is_ascii_alphanumeric();
    while i > 0 && t[i - 1] == b' ' as u16 { i -= 1; }
    if i == 0 { return 0 }
    let kind = word(t[i - 1]);
    while i > 0 && t[i - 1] != b' ' as u16 && word(t[i - 1]) == kind { i -= 1; }
    i
}
pub unsafe fn delete_word(edit: HWND) {
    let (mut a, mut b) = (0u32, 0u32);
    SendMessageW(edit, EM_GETSEL, &mut a as *mut u32 as usize, &mut b as *mut u32 as isize);
    if a == b {
        let mut buf = alloc::vec![0u16; GetWindowTextLengthW(edit).max(0) as usize + 1];
        let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        a = word_start(&buf[..n], (b as usize).min(n)) as u32;
        if a == b { return }
        SendMessageW(edit, EM_SETSEL, a as usize, b as isize);
    }
    SendMessageW(edit, EM_REPLACESEL, 1, w!("").as_ptr() as isize);   // 1: can be undone
}

unsafe fn on_media_event(ev: u32) {
    if RESUME_AT >= 0.0 {   // reloading after its tags were saved
        if ev == MF_MEDIA_ENGINE_EVENT_DURATIONCHANGE { resume_at(); }
        return;
    }
    match ev {
        MF_MEDIA_ENGINE_EVENT_ENDED => {
            G_ERROR_STREAK = 0;   // (looping a single track never ends: the engine's own loop restarts it)
            if G_SLEEP_MIN == SLEEP_END_OF_TRACK { G_SLEEP_MIN = 0; apply_loop(); playback_idle(); }   // sleep timer: stop here
            else if !play_relative(1) { playback_idle(); }
        }
        MF_MEDIA_ENGINE_EVENT_ERROR => {
            let mut buf = WS::from_str("Can't play “");
            if G_CUR >= 0 { buf.ws(&cap260(display_title(G_CUR as u32))); }
            buf.a("” — skipped");
            set_status(&buf);
            G_ERROR_STREAK += 1;
            if G_ERROR_STREAK >= 5 || !play_relative(1) { G_LOADED = false; playback_idle(); }
        }
        MF_MEDIA_ENGINE_EVENT_PLAYING | MF_MEDIA_ENGINE_EVENT_PAUSE => {
            if ev == MF_MEDIA_ENGINE_EVENT_PLAYING { G_ERROR_STREAK = 0; }
            update_play_button();
            if ev == MF_MEDIA_ENGINE_EVENT_PAUSE { play_timers(false); }
            update_position();
        }
        MF_MEDIA_ENGINE_EVENT_DURATIONCHANGE => update_position(),
        _ => {}
    }
}

unsafe fn on_command(hwnd: HWND, wp: WPARAM, lp: LPARAM) {
    let id = loword(wp) as i32;
    let notify = hiword(wp) as u32;
    if id >= IDM_SORT_BASE && id < IDM_SORT_BASE + ORDER_COUNT {
        // a sort keeps the direction chosen with the switch below the keys
        let key = id - IDM_SORT_BASE;
        let cur_key = if G_LIBRARY_MODE { G_GRID_SORT[G_LIB_TAB as usize] } else { G_SORT_KEY };
        let rev = if G_LIBRARY_MODE { G_GRID_REV[G_LIB_TAB as usize] } else { G_SORT_REVERSE };
        if key != cur_key { set_sort(key, rev); }
        return;
    }
    if id == IDM_SORT_DIR { set_sort(if G_LIBRARY_MODE { G_GRID_SORT[G_LIB_TAB as usize] } else { G_SORT_KEY }, lp != 0); return }
    if id >= IDM_ADDTO_BASE && id < IDM_ADDTO_BASE + G_PLAYLISTS.len() as i32 && G_CTX_TRACK >= 0 {
        let p = (id - IDM_ADDTO_BASE) as usize;
        G_PLAYLISTS[p].paths.push(lib().path_ws(G_CTX_TRACK as u32));
        save_playlists();
        if G_OPEN_KIND == OPEN_PLAYLIST && G_OPEN_INDEX == p as i32 { rebuild_view(); }
        return;
    }
    if id == IDM_ADDTO_NEW && G_CTX_TRACK >= 0 { new_playlist(G_CTX_TRACK); return }
    if id == IDM_QUEUE_ADD && G_CTX_TRACK >= 0 { G_QUEUE.push(lib().path_ws(G_CTX_TRACK as u32)); return }
    if id == IDM_PL_REMOVE && G_OPEN_KIND == OPEN_PLAYLIST && G_CTX_ENTRY >= 0 {
        let paths = &mut G_PLAYLISTS[G_OPEN_INDEX as usize].paths;
        if (G_CTX_ENTRY as usize) < paths.len() { paths.remove(G_CTX_ENTRY as usize); }
        save_playlists();
        rebuild_view();
        return;
    }
    if id >= IDM_REMOVE_BASE && id < IDM_REMOVE_BASE + G_FOLDERS.len() as i32 {
        // the folder rows look like any other item, and removing one rescans: ask first
        let mut q = WS::from_str("Remove “");
        q.ws(&G_FOLDERS[(id - IDM_REMOVE_BASE) as usize]).a("” from the library?");
        let confirm = alloc::vec![PopupItem { kind: PI_HEADER, ..PopupItem::new(0, q) }, PopupItem::item(id, "Remove"), PopupItem::item(0, "Cancel")];
        if show_popup(G_SETTINGS, confirm, false, POP_BELOW) != id { return }
        let f = (id - IDM_REMOVE_BASE) as usize;
        if f >= G_FOLDERS.len() { return }
        G_FOLDERS.remove(f);
        save_settings();
        start_scan();
        return;
    }
    match id {
        IDC_ADD => add_folders(),
        IDC_SETTINGS => show_settings_menu(),
        IDC_SORT => show_sort_menu(),
        // IDC_HOME / IDC_LIBRARY have no buttons any more; kept for test scripts (Songs tab / a grid tab)
        IDC_HOME | IDC_TAB_SONGS => set_lib_tab(TAB_SONGS),
        IDC_LIBRARY => set_lib_tab(if G_LIB_TAB == TAB_SONGS { TAB_ALBUMS } else { G_LIB_TAB }),
        IDC_PLAY_ALL => play_open_list(false),
        IDC_SHUFFLE => play_open_list(true),
        IDC_TAB_ALBUMS => set_lib_tab(TAB_ALBUMS),
        IDC_TAB_ARTISTS => set_lib_tab(TAB_ARTISTS),
        IDC_TAB_PLAYLISTS => set_lib_tab(TAB_PLAYLISTS),
        IDC_MORE => { show_more_menu(); refresh_queue_panel(); }   // autoplay / loop change the panel
        IDC_QUEUE => { show_queue_menu(); refresh_queue_panel(); }
        IDC_RENAME => { if notify == EN_KILLFOCUS { end_rename(true); } }   // clicking away keeps the new name
        IDC_BACK => {   // out of the full view, else back to the tab the page was opened from
            if G_FULL_VIEW { set_full_view(false); } else { set_lib_tab(G_LIB_TAB); }
        }
        IDC_NOWPLAYING => { if notify == STN_CLICKED { set_full_view(true); } }
        IDC_NPCOVER => { if notify == STN_CLICKED { open_current_album(); } }
        IDC_VOLICON => {   // a quick second click arrives as STN_DBLCLK
            if notify == STN_CLICKED || notify == STN_DBLCLK { G_MUTED = !G_MUTED; apply_volume(); show_volume(); }
        }
        IDM_RESCAN => start_scan(),
        IDM_UPDATE => check_for_updates(),
        IDM_TAGS => {
            if lp == 0 { crate::tags::show_tags(G_CUR_PATH.clone()); }
            else if lp > 0 && lp as usize <= ntracks() { crate::tags::show_tags(lib().path_ws(lp as u32 - 1)); }
        }
        IDC_PLAY => toggle_play(),
        IDC_PREV => play_prev(),
        IDC_NEXT => { play_relative(1); }
        IDC_SEARCH => {
            if notify == EN_CHANGE { SetTimer(hwnd, IDT_SEARCH, 120, null_mut()); }   // debounce
            else if notify == EN_SETFOCUS || notify == EN_KILLFOCUS { InvalidateRect(hwnd, &G_SEARCH_BOX, 1); }
        }
        IDOK => {   // Enter (via IsDialogMessage)
            let focus = GetFocus();
            if focus == G_RENAME_EDIT {
                end_rename(true);
            } else if focus == G_SEARCH {
                KillTimer(hwnd, IDT_SEARCH);
                rebuild_view();
                if G_LIBRARY_MODE { open_grid_item(if !G_GRID_VIEW.is_empty() && G_GRID_VIEW[0] == NEW_TILE { 1 } else { 0 }, true); }
                else { play_row(0); }
            } else if focus == G_LIST {
                if G_LIBRARY_MODE { open_grid_item(lv_get_next_selected(G_LIST), true); }
                else { play_selected_or_first(); }
            }
        }
        IDCANCEL => {   // Esc clears the search, then steps back from an open album to the grid
            if GetFocus() == G_RENAME_EDIT { end_rename(false); }
            else if G_FULL_VIEW { set_full_view(false); }
            else if GetWindowTextLengthW(G_SEARCH) > 0 { SetWindowTextW(G_SEARCH, w!("").as_ptr()); }
            else if G_OPEN_KIND != OPEN_NONE { set_lib_tab(G_LIB_TAB); }
        }
        _ => {}
    }
}

static mut MINIMIZED: bool = false;

pub unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            G_HWND = hwnd;
            G_DPI = GetDpiForWindow(hwnd);
            create_fonts();
            create_controls();
            apply_fonts();
            set_global_key(G_KEY_GLOBAL);   // held by another app: it just does nothing until changed in Keybinds
            return 0;
        }
        WM_SIZE => {   // minimized: no layout, and the display timers stop (play_timers skips them meanwhile)
            if wp == SIZE_MINIMIZED {
                MINIMIZED = true;
                KillTimer(hwnd, IDT_POS);
                KillTimer(hwnd, IDT_EQ);
                return 0;
            }
            layout(loword(lp as usize) as i32, hiword(lp as usize) as i32);
            if MINIMIZED {
                MINIMIZED = false;
                if engine_playing() { play_timers(true); }
                update_position();
            }
            return 0;
        }
        WM_PAINT => {   // square frame around the search edit, with a magnifier glyph
            let mut ps: PAINTSTRUCT = core::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            if G_FULL_VIEW { paint_full_view(dc); }   // or, in the full view, the big cover, title and artist
            else {
                box_fill(dc, &G_SEARCH_BOX, EDIT_BG, if GetFocus() == G_SEARCH { ACCENT } else { EDIT_BG });
                let icon = rc(G_SEARCH_BOX.left, G_SEARCH_BOX.top, G_SEARCH_BOX.left + s(34), G_SEARCH_BOX.bottom);
                draw_shape_icon(dc, &icon, ICON_SEARCH, DIM, 0.8);
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_LBUTTONDOWN => {   // clicks on the search frame's padding focus the edit
            let pt = POINT { x: get_x_lparam(lp), y: get_y_lparam(lp) };
            if pt_in(&G_SEARCH_BOX, pt) { SetFocus(G_SEARCH); }
            return 0;
        }
        WM_MOUSEWHEEL => {   // reaches the main window (the focus in the full view): scroll the queue panel
            if G_FULL_VIEW && IsWindowVisible(G_QUEUE_PANEL) != 0 { SendMessageW(G_QUEUE_PANEL, WM_MOUSEWHEEL, wp, lp); }
            return 0;
        }
        WM_GETMINMAXINFO => {
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: s(560), y: s(340) };
            return 0;
        }
        WM_DPICHANGED => {
            G_DPI = hiword(wp) as u32;
            create_fonts();
            apply_fonts();
            apply_row_height();
            clear_thumbs();
            let r = &*(lp as *const RECT);
            SetWindowPos(hwnd, 0, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            update_status();   // the count's width was measured at the old DPI
            return 0;
        }
        WM_SETCURSOR => {
            let h = wp as HWND;
            if h == G_VOL_ICON || ((h == G_NP_COVER || h == G_NOW_PLAYING) && G_CUR >= 0) { SetCursor(LoadCursorW(0, IDC_HAND as *const u16)); return 1 }
        }
        WM_DRAWITEM => {
            let di = &*(lp as *const DRAWITEMSTRUCT);
            if di.CtlType == ODT_BUTTON {
                // Drawn off-screen and copied in one blit: drawn straight to the screen, the background fill
                // showed for a frame before the Play circle (circle_fill flushes GDI), so buttons flickered.
                let r = di.rcItem;
                let (bw, bh) = (r.right - r.left, r.bottom - r.top);
                let mem = CreateCompatibleDC(di.hDC);
                let bmp = CreateCompatibleBitmap(di.hDC, bw, bh);
                let old = SelectObject(mem, bmp);
                let mut d2 = *di;
                d2.hDC = mem;
                d2.rcItem = rc(0, 0, bw, bh);
                draw_button(&d2);
                BitBlt(di.hDC, r.left, r.top, bw, bh, mem, 0, 0, SRCCOPY);
                SelectObject(mem, old);
                DeleteObject(bmp);
                DeleteDC(mem);
                return 1;
            }
            if di.hwndItem == G_NOW_PLAYING { draw_now_playing(di); return 1 }
            if di.hwndItem == G_NP_COVER {   // playing song's cover
                if G_CUR >= 0 { draw_cover(di.hDC, &di.rcItem, G_CUR as u32, true, 0, BG); }
                else { fill_solid(di.hDC, &di.rcItem, BG); }   // file gone since it started
                return 1;
            }
            if di.hwndItem == G_VOL_ICON {
                fill_solid(di.hDC, &di.rcItem, BG);
                let icon = if G_MUTED || G_VOLUME == 0 { ICON_MUTE } else if G_VOLUME < 34 { ICON_VOL1 } else if G_VOLUME < 67 { ICON_VOL2 } else { ICON_VOL3 };
                draw_shape_icon(di.hDC, &di.rcItem, icon, DIM, 0.8);
                return 1;
            }
        }
        WM_COMMAND => { on_command(hwnd, wp, lp); return 0 }
        WM_NOTIFY => return on_notify(lp as *mut NMHDR),
        WM_CTLCOLORSTATIC => {   // labels and trackbar backgrounds
            let dc = wp as HDC;
            let c = lp as HWND;
            SetTextColor(dc, if c == G_STATUS || c == G_TIME || c == G_VOL_ICON { DIM } else { TEXT });
            SetBkColor(dc, BG);
            return G_BG_BRUSH;
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(wp as HDC, TEXT);
            SetBkColor(wp as HDC, EDIT_BG);
            return G_EDIT_BRUSH;
        }
        WM_HSCROLL => {
            let src = lp as HWND;
            let code = loword(wp) as u32;
            if src == G_VOL {
                G_VOLUME = SendMessageW(G_VOL, TBM_GETPOS, 0, 0) as i32;
                G_MUTED = false;   // moving the slider unmutes
                apply_volume();
                show_volume();
            } else if src == G_SEEK && !G_ENGINE.is_null() && G_LOADED {
                let pos = SendMessageW(G_SEEK, TBM_GETPOS, 0, 0) as f64;
                let dur = me_get_duration(G_ENGINE);
                if code == TB_THUMBTRACK {
                    G_DRAGGING = true;
                    show_time(dur * pos / SEEK_RANGE as f64, dur);
                } else if code == TB_ENDTRACK {
                    G_DRAGGING = false;
                    if dur > 0.0 && dur < 1e7 { seek_to(dur * pos / SEEK_RANGE as f64); }
                    update_position();
                    if GetFocus() == G_SEEK { SetFocus(if G_FULL_VIEW { hwnd } else { G_LIST }); }   // keys never land on the bar
                }
            }
            return 0;
        }
        WM_TIMER => {
            match wp {
                IDT_POS => {
                    if IsIconic(hwnd) == 0 { update_position(); }
                    // next tick just after the next whole second (at most 250 ms away), so the seconds change evenly
                    if !G_ENGINE.is_null() && G_LOADED {
                        let cur = if G_SEEK_TARGET >= 0.0 { G_SEEK_TARGET } else { me_get_current_time(G_ENGINE) };
                        let ms = 1000 - (fmod(cur.max(0.0), 1.0) * 1000.0) as i32 + 15;
                        let next = if ms % 250 != 0 { ms % 250 } else { 250 };
                        SetTimer(hwnd, IDT_POS, 250.min(15.max(next)) as u32, null_mut());
                    }
                }
                IDT_EQ => {   // repaint just the bars, and only when they're on screen
                    G_EQ_TICK += 1;
                    let row = current_row();
                    if row >= 0 && !G_LIBRARY_MODE && IsIconic(hwnd) == 0 {
                        // Paint the bars straight onto the list: invalidating them made the list redraw the whole
                        // row (pill, cover corners, outline) 12 times a second, about half of Bagel's CPU.
                        let r = eq_rect(row);
                        let mut client = RECT::default();
                        GetClientRect(G_LIST, &mut client);
                        if r.bottom > client.top && r.top < client.bottom {   // row on screen
                            let dc = GetDC(G_LIST);
                            draw_eq(dc, &r, true, if row == G_HOT_ROW { ROW_HOT } else { BG });
                            ReleaseDC(G_LIST, dc);
                        }
                    }
                }
                IDT_SEARCH => { KillTimer(hwnd, IDT_SEARCH); rebuild_view(); }
                IDT_VOLPCT => {
                    KillTimer(hwnd, IDT_VOLPCT);
                    G_VOL_SHOWING = false;
                    update_position();
                    if !G_LOADED && G_CUR < 0 { relayout(); }   // hide it from beside the track count
                }
                IDT_SLEEP => {   // sleep timer ran out: pause
                    KillTimer(hwnd, IDT_SLEEP);
                    G_SLEEP_MIN = 0;
                    if engine_playing() { me_pause(G_ENGINE); update_play_button(); }
                }
                _ => {}
            }
            return 0;
        }
        WM_HOTKEY => {
            match wp as i32 {
                HK_PLAYPAUSE | HK_GLOBAL => toggle_play(),
                HK_NEXT => { play_relative(1); }
                HK_PREV => play_prev(),
                HK_STOP => stop_playback(),
                _ => {}
            }
            return 0;
        }
        WM_APPCOMMAND => {
            match hiword(lp as usize) & !FAPPCOMMAND_MASK {
                APPCOMMAND_MEDIA_PLAY_PAUSE => { toggle_play(); return 1 }
                APPCOMMAND_MEDIA_NEXTTRACK => { play_relative(1); return 1 }
                APPCOMMAND_MEDIA_PREVIOUSTRACK => { play_prev(); return 1 }
                APPCOMMAND_MEDIA_STOP => { stop_playback(); return 1 }
                _ => {}
            }
        }
        WM_APP_MEDIA => { on_media_event(wp as u32); return 0 }
        WM_COPYDATA => {   // another bagel.exe started by "Open with" passes its file here
            let cds = &*(lp as *const COPYDATASTRUCT);
            if cds.dwData != COPY_OPEN || cds.lpData.is_null() { return 0 }
            let p = WS::from_wide(core::slice::from_raw_parts(cds.lpData as *const u16, cds.cbData as usize / 2));
            if IsIconic(hwnd) != 0 { ShowWindow(hwnd, SW_RESTORE); }
            play_path(&p);
            return 1;
        }
        WM_APP_SCANPROG => {
            if wp as i32 == SCAN_GEN.load(Ordering::SeqCst) {
                let mut b = WS::from_str("Scanning… ");
                b.n(lp as i64).a(" tracks found");
                set_status(&b);
            }
            return 0;
        }
        WM_APP_SCANDONE => {
            let new = lp as *mut Library;
            if wp as i32 != SCAN_GEN.load(Ordering::SeqCst) { release_lib(new); return 0 }
            if G_POP_WND != 0 { DestroyWindow(G_POP_WND); }   // its rows / G_CTX_TRACK hold track indices of the old library
            let old = G_LIB;
            G_LIB = new;
            LIB_GEN.store((*new).gen, Ordering::Relaxed);
            clear_thumbs();
            G_SCANNING = false;
            G_CUR = if G_CUR_PATH.is_empty() { -1 } else { find_track(G_CUR_PATH.ptr()) };   // re-locate the playing track
            G_LIST_POS = -1;   // G_VIEW still holds old-library indices; fill_song_view falls back to G_CUR
            build_albums();    // album track indices belonged to the old library
            if G_LIBRARY_MODE { fill_song_view(w!("").as_ptr()); }   // the song list behind the grid, which Next keeps using
            rebuild_view();
            release_lib(old);
            set_now_playing();
            update_player_bar();   // the playing file may be gone
            return 0;
        }
        WM_APP_META => {
            if wp as i32 == LIB_GEN.load(Ordering::Relaxed) {
                InvalidateRect(G_LIST, null(), 0);
                if G_FULL_VIEW { InvalidateRect(G_QUEUE_PANEL, null(), 0); }   // titles in the queue panel
                let done = lp as u32;
                if G_CUR >= 0 && (G_CUR as u32) < done && G_CUR as u32 + 64 >= done { set_now_playing(); }   // its batch
                let finished = done as usize == ntracks();
                // albums fill in as tags arrive; grouping walks every track, so the step grows with progress
                if (G_LIBRARY_MODE || G_OPEN_KIND != OPEN_NONE) && (finished || done >= G_ALBUMS_AT + 1024u32.max(G_ALBUMS_AT / 4)) {
                    build_albums();
                    rebuild_view();
                } else if finished && (GetWindowTextLengthW(G_SEARCH) > 0 || G_SORT_KEY != ORDER_DEFAULT) {
                    rebuild_view();
                } else {
                    update_status();
                }
            }
            return 0;
        }
        WM_APP_UPDATE => {
            let tag = Box::from_raw(lp as *mut WS);
            on_update_checked(*tag);
            return 0;
        }
        WM_APP_THUMB => {
            let mut r = Box::from_raw(lp as *mut ThumbResult);
            let gen = LIB_GEN.load(Ordering::Relaxed);
            if r.key & FULL_ART_FLAG != 0 {   // the full view's big cover
                if r.gen == gen && G_FULL_VIEW && (r.key & !FULL_ART_FLAG) as i32 == G_FULL_ART_TRACK && G_FULL_ART == 0 {
                    G_FULL_ART = r.bmp;
                    r.bmp = 0;
                    InvalidateRect(hwnd, &G_FULL_COVER, 0);
                }
                if r.bmp != 0 { DeleteObject(r.bmp); }
                return 0;
            }
            if let Some(ti) = find_thumb(r.key) {
                if r.gen == gen && G_THUMBS[ti].bmp == 0 && r.bmp != 0 {
                    G_THUMBS[ti].bmp = r.bmp;
                    let mut bm: BITMAP = core::mem::zeroed();
                    if GetObjectW(r.bmp, core::mem::size_of::<BITMAP>() as i32, &mut bm as *mut BITMAP as *mut c_void) != 0 {
                        G_THUMB_BYTES += bm.bmWidthBytes as usize * bm.bmHeight.unsigned_abs() as usize;
                    }
                    r.bmp = 0;
                    let track = (r.key >> 1) as i32;
                    if r.key & 1 != 0 { if G_LIBRARY_MODE { InvalidateRect(G_LIST, null(), 0); } }
                    else { redraw_row(view_pos_of(track)); }
                    if r.key & 1 != 0 && track == G_CUR {
                        InvalidateRect(G_NP_COVER, null(), 0);
                        if G_FULL_VIEW && G_FULL_ART == 0 { InvalidateRect(hwnd, &G_FULL_COVER, 0); }   // stand-in until the big one comes
                    }
                    if G_FULL_VIEW { InvalidateRect(G_QUEUE_PANEL, null(), 0); }
                    if G_POP_WND != 0 { InvalidateRect(G_POP_WND, null(), 0); }   // queue popup covers
                }
            }
            if r.bmp != 0 { DeleteObject(r.bmp); }
            return 0;
        }
        WM_CLOSE => {
            save_settings();
            DestroyWindow(hwnd);
            return 0;
        }
        WM_ENDSESSION => {   // logoff / shutdown ends the process without WM_CLOSE
            if wp != 0 { save_settings(); }
            return 0;
        }
        WM_DESTROY => {
            SCAN_GEN.fetch_add(1, Ordering::SeqCst);   // cancel any running scan / tag reading
            clear_thumbs();   // empty the thumbnail queue now
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

