// Drawing: anti-aliased rounded shapes (CornerPass), GDI+ icons, owner-drawn buttons, sliders, covers,
// grid cells and the sound bars; plus the ListView/trackbar message wrappers.
#![allow(static_mut_refs)]

use crate::library::*;
use crate::state::*;
use crate::sys::*;
use crate::util::*;
use core::ffi::c_void;
use core::ptr::null_mut;

// ---- ListView macros (commctrl.h) ----
pub unsafe fn lv_get_item_rect(h: HWND, i: i32, code: i32) -> Option<RECT> {
    let mut r = RECT { left: code, ..Default::default() };
    if SendMessageW(h, LVM_GETITEMRECT, i as usize, &mut r as *mut RECT as isize) != 0 { Some(r) } else { None }
}
pub unsafe fn lv_redraw_items(h: HWND, first: i32, last: i32) { SendMessageW(h, LVM_REDRAWITEMS, first as usize, last as isize); }
pub unsafe fn lv_ensure_visible(h: HWND, i: i32) { SendMessageW(h, LVM_ENSUREVISIBLE, i as usize, 0); }
pub unsafe fn lv_get_next_selected(h: HWND) -> i32 { SendMessageW(h, LVM_GETNEXTITEM, -1isize as usize, LVNI_SELECTED as isize) as i32 }
pub unsafe fn lv_get_item_state(h: HWND, i: i32, mask: u32) -> u32 { SendMessageW(h, LVM_GETITEMSTATE, i as usize, mask as isize) as u32 }
pub unsafe fn lv_set_item_state(h: HWND, i: i32, state: u32, mask: u32) {
    let mut it: LVITEMW = core::mem::zeroed();
    it.state = state;
    it.stateMask = mask;
    SendMessageW(h, LVM_SETITEMSTATE, i as usize, &mut it as *mut LVITEMW as isize);
}
pub unsafe fn lv_set_item_count(h: HWND, n: i32) { SendMessageW(h, LVM_SETITEMCOUNT, n as usize, 0); }
pub unsafe fn lv_get_item_count(h: HWND) -> i32 { SendMessageW(h, LVM_GETITEMCOUNT, 0, 0) as i32 }
pub unsafe fn lv_scroll(h: HWND, dx: i32, dy: i32) { SendMessageW(h, LVM_SCROLL, dx as usize, dy as isize); }
pub unsafe fn lv_set_view(h: HWND, v: usize) { SendMessageW(h, LVM_SETVIEW, v, 0); }
pub unsafe fn lv_hit_test(h: HWND, pt: POINT) -> i32 {
    let mut hi = LVHITTESTINFO { pt, ..Default::default() };
    SendMessageW(h, LVM_HITTEST, 0, &mut hi as *mut LVHITTESTINFO as isize) as i32
}

// ---- GDI helpers ----
pub unsafe fn fill_solid(dc: HDC, r: &RECT, c: COLORREF) {
    SetDCBrushColor(dc, c);
    FillRect(dc, r, GetStockObject(DC_BRUSH));
}
pub fn rc(l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: l, top: t, right: r, bottom: b } }
pub fn offset(r: &mut RECT, dx: i32, dy: i32) { r.left += dx; r.right += dx; r.top += dy; r.bottom += dy; }
pub fn inflate(r: &mut RECT, dx: i32, dy: i32) { r.left -= dx; r.right += dx; r.top -= dy; r.bottom += dy; }
pub fn pt_in(r: &RECT, p: POINT) -> bool { p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom }
pub unsafe fn draw_text(dc: HDC, s: &[u16], r: &RECT, fmt: u32) {   // s may or may not end in NUL
    let mut r = *r;
    let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    DrawTextW(dc, s.as_ptr(), n as i32, &mut r, fmt);
}

fn mix_px(dst: u32, col: COLORREF, a: f32) -> u32 {   // DIB pixel is 0x00RRGGBB
    let (dr, dg, db) = (((dst >> 16) & 255) as f32, ((dst >> 8) & 255) as f32, (dst & 255) as f32);
    let rr = (dr + (get_r(col) as f32 - dr) * a + 0.5) as i32;
    let gg = (dg + (get_g(col) as f32 - dg) * a + 0.5) as i32;
    let bb = (db + (get_b(col) as f32 - db) * a + 0.5) as i32;
    (rr << 16 | gg << 8 | bb) as u32
}

// Size of the square at each corner of a rounded rect where the edge actually curves.
fn corner_size(w: i32, h: i32, radius: i32) -> i32 {
    let rad = (radius as f32 * 0.5).min(w.min(h) as f32 * 0.5);
    (unsafe { ceilf(rad) } as i32).min(w.min(h) / 2)
}

// Visits the pixels of the four corner squares of rounded rect `r` with their signed distance
// to its edge (negative inside). The pixels are copied out of `dc`, changed by `f`, and copied
// back, so any background works. Cost depends on the corner size only. The scratch DIB is kept
// between calls (UI thread only) and grows to the largest corner seen.
static mut G_CORNER_DC: HDC = 0;
static mut G_CORNER_PX: *mut u32 = null_mut();
static mut G_CORNER_CAP: i32 = 0;   // the scratch DIB is cap x cap

unsafe fn corner_pass(dc: HDC, r: &RECT, radius: i32, mut f: impl FnMut(&mut u32, f32)) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let c = corner_size(w, h, radius);
    if c <= 0 { return }
    if c > G_CORNER_CAP {
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: c, biHeight: -c, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..Default::default() };
        let mut px: *mut c_void = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut px, 0, 0);
        if bmp == 0 { return }
        if G_CORNER_DC == 0 { G_CORNER_DC = CreateCompatibleDC(0); }
        GdiFlush();   // a queued copy-back from the old DIB must run before it is freed
        let old = SelectObject(G_CORNER_DC, bmp);
        if G_CORNER_CAP != 0 { DeleteObject(old); }
        G_CORNER_PX = px as *mut u32;
        G_CORNER_CAP = c;
    }
    let rad = (radius as f32 * 0.5).min(w.min(h) as f32 * 0.5);
    let (hx, hy) = (w as f32 * 0.5, h as f32 * 0.5);
    let stride = G_CORNER_CAP as usize;
    let corner_x = [0, w - c, 0, w - c];
    let corner_y = [0, 0, h - c, h - c];
    for k in 0..4 {
        let (ox0, oy0) = (corner_x[k], corner_y[k]);
        BitBlt(G_CORNER_DC, 0, 0, c, c, dc, r.left + ox0, r.top + oy0, SRCCOPY);
        GdiFlush();   // GDI batches calls: the copy must land before we touch the DIB's memory directly
        for y in 0..c {
            let row = G_CORNER_PX.add(y as usize * stride);
            let qy = absf(oy0 as f32 + y as f32 + 0.5 - hy) - (hy - rad);
            let ey = qy.max(0.0);
            for x in 0..c {
                let qx = absf(ox0 as f32 + x as f32 + 0.5 - hx) - (hx - rad);
                let ex = qx.max(0.0);
                f(&mut *row.add(x as usize), sqrtf(ex * ex + ey * ey) + qx.max(qy).min(0.0) - rad);
            }
        }
        BitBlt(dc, r.left + ox0, r.top + oy0, c, c, G_CORNER_DC, 0, 0, SRCCOPY);
    }
    // Flush now: otherwise the last copy-back (and anything drawn after it) can sit in GDI's batch,
    // so a capture or a paint into a short-lived DC misses it (seen as a clipped Play button).
    GdiFlush();
}

// Rounds off the corners of something already drawn in `r` (album art) by blending the part outside
// the curve into `bg`, the colour behind it.
pub unsafe fn round_corners(dc: HDC, r: &RECT, radius: i32, bg: COLORREF) {
    corner_pass(dc, r, radius, |p, d| {
        let cover = clampf(0.5 - d, 0.0, 1.0);
        if cover < 1.0 { *p = mix_px(*p, bg, 1.0 - cover); }
    });
}

// Square-cornered box (every panel, pill, highlight and bar is square, by request). A 1px `border`
// frame is drawn when it differs from `fill`.
pub unsafe fn box_fill(dc: HDC, r: &RECT, fill: COLORREF, border: COLORREF) {
    if r.right <= r.left || r.bottom <= r.top { return }
    fill_solid(dc, r, fill);
    if border != fill {
        fill_solid(dc, &rc(r.left, r.top, r.right, r.top + 1), border);
        fill_solid(dc, &rc(r.left, r.bottom - 1, r.right, r.bottom), border);
        fill_solid(dc, &rc(r.left, r.top, r.left + 1, r.bottom), border);
        fill_solid(dc, &rc(r.right - 1, r.top, r.right, r.bottom), border);
    }
}

// Anti-aliased filled circle in square `r` (the Play button; GDI's Ellipse has stair-stepped edges).
// Straight parts are plain fills; only the corner squares are blended.
pub unsafe fn circle_fill(dc: HDC, r: &RECT, fill: COLORREF) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 { return }
    let radius = w.min(h);
    let c = corner_size(w, h, radius);
    if w > 2 * c { fill_solid(dc, &rc(r.left + c, r.top, r.right - c, r.bottom), fill); }
    if h > 2 * c {
        fill_solid(dc, &rc(r.left, r.top + c, r.left + c, r.bottom - c), fill);
        fill_solid(dc, &rc(r.right - c, r.top + c, r.right, r.bottom - c), fill);
    }
    corner_pass(dc, r, radius, |p, d| {
        let outer = clampf(0.5 - d, 0.0, 1.0);
        if outer > 0.0 { *p = mix_px(*p, fill, outer); }
    });
}

// ---- filled icons (GDI+) for previous / play / pause / next, the speaker, search, sort and the cog ----
pub const ICON_PREV: i32 = 0;
pub const ICON_NEXT: i32 = 1;
pub const ICON_PLAY: i32 = 2;
pub const ICON_PAUSE: i32 = 3;
pub const ICON_MUTE: i32 = 4;
pub const ICON_VOL1: i32 = 5;
pub const ICON_VOL2: i32 = 6;
pub const ICON_VOL3: i32 = 7;
pub const ICON_SEARCH: i32 = 8;
pub const ICON_FILTER: i32 = 9;
pub const ICON_COG: i32 = 10;

#[inline] fn argb(c: COLORREF) -> u32 { 0xFF00_0000 | (get_r(c) as u32) << 16 | (get_g(c) as u32) << 8 | get_b(c) as u32 }

/// A GDI+ Graphics on `dc` with anti-aliasing and half-pixel offset; deleted on drop.
pub struct Gfx(pub *mut c_void);
impl Gfx {
    pub unsafe fn new(dc: HDC) -> Gfx {
        let mut g = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SMOOTHING_MODE_ANTIALIAS);
        GdipSetPixelOffsetMode(g, PIXEL_OFFSET_MODE_HALF);
        Gfx(g)
    }
}
impl Drop for Gfx { fn drop(&mut self) { unsafe { if !self.0.is_null() { GdipDeleteGraphics(self.0); } } } }
struct Pen(*mut c_void);
impl Drop for Pen { fn drop(&mut self) { unsafe { GdipDeletePen(self.0); } } }
struct Brush(*mut c_void);
impl Drop for Brush { fn drop(&mut self) { unsafe { GdipDeleteBrush(self.0); } } }
struct Path(*mut c_void);
impl Drop for Path { fn drop(&mut self) { unsafe { GdipDeletePath(self.0); } } }
unsafe fn new_path() -> Path { let mut p = null_mut(); GdipCreatePath(FILL_MODE_ALTERNATE, &mut p); Path(p) }

pub unsafe fn fill_diamond(dc: HDC, cx: f32, cy: f32, rad: f32, col: COLORREF) {
    let g = Gfx::new(dc);
    let mut b = null_mut();
    GdipCreateSolidFill(argb(col), &mut b);
    let b = Brush(b);
    let pts = [PointF { x: cx, y: cy - rad }, PointF { x: cx + rad, y: cy }, PointF { x: cx, y: cy + rad }, PointF { x: cx - rad, y: cy }];
    GdipFillPolygon(g.0, b.0, pts.as_ptr(), 4, FILL_MODE_ALTERNATE);
}

// Draws icon `kind` centred in `r`. Shapes are filled and then traced with a miter-joined pen (sharp
// corners, by request); lines get square caps. `scale` 0.8 is a touch smaller than the font icons.
pub unsafe fn draw_shape_icon(dc: HDC, r: &RECT, kind: i32, col: COLORREF, scale: f32) {
    let g = Gfx::new(dc);
    let k = G_DPI as f32 / 96.0 * scale;
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let c = argb(col);
    let mut b = null_mut();
    GdipCreateSolidFill(c, &mut b);
    let brush = Brush(b);
    let pen = |w: f32| -> Pen {   // w in 96-dpi pixels
        let mut p = null_mut();
        GdipCreatePen1(c, w * k, UNIT_WORLD, &mut p);
        GdipSetPenLineJoin(p, LINE_JOIN_MITER);   // sharp corners, by request (they used to be rounded)
        GdipSetPenStartCap(p, LINE_CAP_SQUARE);
        GdipSetPenEndCap(p, LINE_CAP_SQUARE);
        Pen(p)
    };
    // fill a polygon given in 96-dpi units around the centre, traced with a `round`-px pen
    let blob = |pts: &[(f32, f32)], round: f32, dx: f32| {
        let mut v = [PointF { x: 0.0, y: 0.0 }; 8];
        for (i, p) in pts.iter().enumerate() { v[i] = PointF { x: cx + (p.0 + dx) * k, y: cy + p.1 * k }; }
        let path = new_path();
        GdipAddPathPolygon(path.0, v.as_ptr(), pts.len() as i32);
        GdipFillPath(g.0, brush.0, path.0);
        let p = pen(round * 2.0);
        GdipDrawPath(g.0, p.0, path.0);
    };
    let line = |x0: f32, y0: f32, x1: f32, y1: f32, w: f32| {
        let p = pen(w);
        GdipDrawLine(g.0, p.0, cx + x0 * k, cy + y0 * k, cx + x1 * k, cy + y1 * k);
    };
    match kind {
        ICON_NEXT => {   // triangle + bar, about 19 x 15
            blob(&[(-7.5, -5.5), (1.5, 0.0), (-7.5, 5.5)], 2.0, 0.0);
            line(7.5, -5.5, 7.5, 5.5, 4.0);
        }
        ICON_PREV => {
            blob(&[(7.5, -5.5), (-1.5, 0.0), (7.5, 5.5)], 2.0, 0.0);
            line(-7.5, -5.5, -7.5, 5.5, 4.0);
        }
        ICON_PLAY => blob(&[(-4.0, -6.0), (6.0, 0.0), (-4.0, 6.0)], 2.5, 0.5),   // nudged right: optical centre
        ICON_PAUSE => {
            line(-3.5, -5.5, -3.5, 5.5, 4.5);
            line(3.5, -5.5, 3.5, 5.5, 4.5);
        }
        ICON_SEARCH => {   // round lens and a thick handle
            let p = pen(2.25);
            let (rad, lx, ly) = (6.0 * k, cx - 2.0 * k, cy - 2.0 * k);
            GdipDrawEllipse(g.0, p.0, lx - rad, ly - rad, rad * 2.0, rad * 2.0);
            drop(p);
            line(2.75, 2.75, 7.5, 7.5, 3.0);
        }
        ICON_FILTER => {   // sort: three stacked, left-aligned lines, each shorter than the one above
            line(-7.5, -5.5, 7.5, -5.5, 2.75);
            line(-7.5, 0.0, 3.0, 0.0, 2.75);
            line(-7.5, 5.5, -1.5, 5.5, 2.75);
        }
        ICON_COG => {   // filled gear with eight teeth and a hole (alternate fill)
            let mut v = [PointF { x: 0.0, y: 0.0 }; 32];
            let pi = 3.14159265f32;
            let rs = [6.6f32, 9.0, 9.0, 6.6];
            let da = [-0.3f32, -0.17, 0.17, 0.3];
            for t in 0..8 {
                let a = t as f32 * pi / 4.0;
                for j in 0..4 {
                    v[t * 4 + j] = PointF { x: cx + cosf(a + da[j]) * rs[j] * k, y: cy + sinf(a + da[j]) * rs[j] * k };
                }
            }
            let path = new_path();   // alternate fill: the inner circle becomes a hole
            GdipAddPathPolygon(path.0, v.as_ptr(), 32);
            let hole = 3.9 * k;
            GdipAddPathEllipse(path.0, cx - hole, cy - hole, hole * 2.0, hole * 2.0);
            GdipFillPath(g.0, brush.0, path.0);
            let p = pen(1.5);   // softens the teeth (and narrows the hole a little)
            GdipDrawPath(g.0, p.0, path.0);
        }
        _ => {   // speaker: body + cone, then waves for the level or a small x when muted
            let dx = -2.25;   // centres the widest (three-wave) form, so the speaker never shifts
            blob(&[(-7.5, -3.0), (-4.0, -3.0), (0.0, -6.0), (0.0, 6.0), (-4.0, 3.0), (-7.5, 3.0)], 1.5, dx);
            if kind == ICON_MUTE {
                line(5.0 + dx, -3.0, 10.5 + dx, 3.0, 2.0);
                line(5.0 + dx, 3.0, 10.5 + dx, -3.0, 2.0);
            } else {
                let p = pen(2.0);
                for wv in 0..(kind - ICON_MUTE) {
                    let rad = (5.5 + wv as f32 * 3.5) * k;
                    GdipDrawArc(g.0, p.0, cx + dx * k - rad, cy - rad, rad * 2.0, rad * 2.0, -40.0, 80.0);
                }
            }
        }
    }
}

pub unsafe fn engine_playing() -> bool { !G_ENGINE.is_null() && G_LOADED && !me_is_paused(G_ENGINE) }

pub unsafe fn draw_button(di: &DRAWITEMSTRUCT) {
    let dc = di.hDC;
    let r = di.rcItem;
    let hw = di.hwndItem;
    // Icon buttons: Play is a solid accent circle; the rest are bare icons with a soft round hover.
    let base = if hw == G_SORT_BTN { EDIT_BG } else { BG };   // the sort button sits inside the search box
    fill_solid(dc, &r, base);
    let primary = hw == G_PLAY;
    // No focus rings: a clicked button keeps keyboard focus, and the ring read as a stray white outline.
    let down = di.itemState & ODS_SELECTED != 0;
    let hot = hw == G_HOT_BUTTON;

    let tab = if hw == G_TAB_SONGS { TAB_SONGS } else if hw == G_TAB_PLAYLISTS { TAB_PLAYLISTS }
              else if hw == G_TAB_ALBUMS { TAB_ALBUMS } else if hw == G_TAB_ARTISTS { TAB_ARTISTS } else { -1 };
    if tab >= 0 {   // pill tabs
        let current = tab == G_LIB_TAB;
        let fill = if current { ROW_SEL } else if hot || down { ROW_HOT } else { BG };
        if fill != BG { box_fill(dc, &r, fill, fill); }
        let mut label = [0u16; 32];
        GetWindowTextW(hw, label.as_mut_ptr(), 32);
        let of = SelectObject(dc, G_FONT);   // same weight on every tab; the pill marks the current one
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, if current || hot { TEXT } else { DIM });
        draw_text(dc, &label, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, of);
        return;
    }
    let d = (r.right - r.left).min(r.bottom - r.top);
    let mut c = rc((r.left + r.right - d) / 2, (r.top + r.bottom - d) / 2, 0, 0);
    c.right = c.left + d;
    c.bottom = c.top + d;
    if primary {
        circle_fill(dc, &c, ACCENT);   // same red as the slider fill, hovered or not
    } else if down || hot {
        let fill = if down { BUTTON_DOWN } else { BUTTON_HOT };
        box_fill(dc, &c, fill, fill);
    }
    if hw == G_PREV || hw == G_NEXT || primary || hw == G_SORT_BTN || hw == G_SETTINGS {   // GDI+ shapes
        let kind = if hw == G_PREV { ICON_PREV } else if hw == G_NEXT { ICON_NEXT } else if hw == G_SORT_BTN { ICON_FILTER }
                   else if hw == G_SETTINGS { ICON_COG } else if engine_playing() { ICON_PAUSE } else { ICON_PLAY };
        let transport = hw == G_PREV || hw == G_NEXT || primary;
        draw_shape_icon(dc, &r, kind, if primary || hot || down { TEXT } else { DIM }, if transport { 0.72 } else { 0.8 });
        return;
    }
    let mut text = [0u16; 64];
    GetWindowTextW(hw, text.as_mut_ptr(), 64);
    let of = SelectObject(dc, SendMessageW(hw, WM_GETFONT, 0, 0));
    SetBkMode(dc, TRANSPARENT);
    let lit = hw == G_SHUFFLE_BTN && G_SHUFFLED;   // red = on (shuffled order)
    SetTextColor(dc, if lit { ACCENT } else if primary || hot || down { TEXT } else { DIM });
    draw_text(dc, &text, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, of);
}

// Now-playing line: bold title, then the artist (or folder) in the dim regular font; both ellipsize.
pub unsafe fn draw_now_playing(di: &DRAWITEMSTRUCT) {
    let dc = di.hDC;
    let r = di.rcItem;
    fill_solid(dc, &r, BG);
    SetBkMode(dc, TRANSPARENT);
    let f = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
    if G_NP_TITLE.is_empty() { return }   // nothing loaded (the player bar is hidden then anyway)
    let of = SelectObject(dc, G_FONT_BOLD);
    let mut t = r;
    DrawTextW(dc, G_NP_TITLE.ptr(), -1, &mut t, f | DT_CALCRECT);
    t = rc(r.left, r.top, t.right.min(r.right), r.bottom);
    SetTextColor(dc, TEXT);
    DrawTextW(dc, G_NP_TITLE.ptr(), -1, &mut t, f);
    if !G_NP_SUB.is_empty() && t.right + s(12) < r.right {
        let mut sr = rc(t.right + s(12), r.top, r.right, r.bottom);
        SelectObject(dc, G_FONT);
        SetTextColor(dc, DIM);
        DrawTextW(dc, G_NP_SUB.ptr(), -1, &mut sr, f);
    }
    SelectObject(dc, of);
}

// Trackbars have no dark theme: draw a thin rounded channel (filled up to the thumb) and a small bar thumb.
pub unsafe fn draw_trackbar(cd: &mut NMCUSTOMDRAW) -> LRESULT {
    if cd.dwDrawStage == CDDS_PREPAINT { return CDRF_NOTIFYITEMDRAW }
    if cd.dwDrawStage != CDDS_ITEMPREPAINT { return CDRF_DODEFAULT }
    let dc = cd.hdc;
    let from = cd.hdr.hwndFrom;
    if cd.dwItemSpec == TBCD_CHANNEL {
        let mut thumb = RECT::default();
        SendMessageW(from, TBM_GETTHUMBRECT, 0, &mut thumb as *mut RECT as isize);
        let mut r = cd.rc;
        let mut client = RECT::default();
        GetClientRect(from, &mut client);
        let cy = client.bottom / 2;   // the control's middle: the native channel sits a little high
        r.top = cy - s(2);
        r.bottom = r.top + s(4);
        // the native thumb is wider than our bar: trim the channel so its ends meet the bar at min/max
        let inset = 0.max((thumb.right - thumb.left) / 2 - s(3) / 2);
        r.left += inset;
        r.right -= inset;
        box_fill(dc, &r, TRACK, TRACK);
        r.right = (thumb.left + thumb.right) / 2;
        let fill = if from == G_VOL && G_MUTED { DIM } else { ACCENT };   // muted: grey, not red
        if r.right > r.left + 1 { box_fill(dc, &r, fill, fill); }
        return CDRF_SKIPDEFAULT;
    }
    if cd.dwItemSpec == TBCD_THUMB {
        let r = cd.rc;
        let mut client = RECT::default();
        GetClientRect(from, &mut client);
        // a small upright bar, centred on the native thumb and on the channel
        let (w, h) = (s(3), s(10));
        let (x, y) = ((r.left + r.right - w) / 2, (client.bottom - h) / 2);
        fill_solid(dc, &rc(x, y, x + w, y + h), TEXT);   // a plain rectangle, by request
        return CDRF_SKIPDEFAULT;
    }
    CDRF_DODEFAULT
}

// Cover art (or a note placeholder) in `bx`; `radius` > 0 rounds its corners into `bg` (artist circles).
pub unsafe fn draw_cover(dc: HDC, bx: &RECT, track: u32, big: bool, radius: i32, bg: COLORREF) {
    let key = track * 2 + big as u32;
    let th = find_thumb(key);
    let bmp = match th { Some(i) => G_THUMBS[i].bmp, None => 0 };
    if th.is_none() { request_thumb(key); }

    fill_solid(dc, bx, EDIT_BG);
    let sz = bx.right - bx.left;
    if bmp != 0 {
        let mut bm: BITMAP = core::mem::zeroed();
        GetObjectW(bmp, core::mem::size_of::<BITMAP>() as i32, &mut bm as *mut BITMAP as *mut c_void);
        let (bw, bh) = (bm.bmWidth, bm.bmHeight.abs());
        let big1 = bw.max(bh);
        let (w, h) = if big1 > sz { (bw * sz / big1, bh * sz / big1) } else { (bw, bh) };   // shrink to fit, keep aspect
        let mem = CreateCompatibleDC(dc);
        let old = SelectObject(mem, bmp);
        if w == bw && h == bh {
            BitBlt(dc, bx.left + (sz - w) / 2, bx.top + (sz - h) / 2, w, h, mem, 0, 0, SRCCOPY);
        } else {   // the now-playing cover uses the grid-sized thumbnail
            let om = SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, null_mut());
            StretchBlt(dc, bx.left + (sz - w) / 2, bx.top + (sz - h) / 2, w, h, mem, 0, 0, bw, bh, SRCCOPY);
            SetStretchBltMode(dc, om);
        }
        SelectObject(mem, old);
        DeleteDC(mem);
    } else {
        let of = SelectObject(dc, if big { G_FONT_ICON_BIG } else { G_FONT_ICON });
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, DIM);
        draw_text(dc, w!("\u{E8D6}"), bx, DT_CENTER | DT_VCENTER | DT_SINGLELINE);   // MDL2 Audio (note)
        SelectObject(dc, of);
    }
    round_corners(dc, bx, radius, bg);
}

// Row cover in the song list's icon slot.
unsafe fn thumb_rect(item: i32) -> Option<RECT> {
    let icon = lv_get_item_rect(G_LIST, item, LVIR_ICON)?;
    let sz = thumb_size();
    let (x, y) = (icon.left + s(4), (icon.top + icon.bottom - sz) / 2);
    Some(rc(x, y, x + sz, y + sz))
}
pub unsafe fn draw_thumb(dc: HDC, item: i32, bg: COLORREF) {
    if let Some(bx) = thumb_rect(item) { draw_cover(dc, &bx, G_VIEW[item as usize], false, 0, bg); }
}

// Hover pill / playing outline of a song row: the same distance from the cover (left, top, bottom) and
// from the length text (right).
pub unsafe fn row_box(item: i32) -> Option<RECT> {
    let mut r = thumb_rect(item)?;
    let pad = s(2);   // includes the 1px outline
    inflate(&mut r, pad, pad);
    r.right = lv_get_item_rect(G_LIST, item, LVIR_BOUNDS)?.right - 6 + pad;   // the list ends column text 6 px (unscaled) early
    Some(r)
}

// Library grid cell: cover with two lines of text underneath. `cell` is the hover/selection pill area
// and also what clicks are tested against.
pub unsafe fn grid_cell(item: i32) -> Option<(RECT, RECT)> {
    let icon = lv_get_item_rect(G_LIST, item, LVIR_ICON)?;
    let (sz, cx) = (cover_size(), (icon.left + icon.right) / 2);
    let cover = rc(cx - sz / 2, icon.top + s(8), cx - sz / 2 + sz, icon.top + s(8) + sz);
    let cell = rc(cover.left - s(8), cover.top - s(8), cover.right + s(8), cover.bottom + s(52));
    Some((cell, cover))
}

// Our cells are bigger than the list's own hit areas. Icon view lays items out row by row on a fixed
// pitch, so only the cells around the slot under the pointer can hold it (runs on every mouse move).
pub unsafe fn grid_at(pt: POINT) -> i32 {
    let n = G_GRID_VIEW.len() as i32;
    if n == 0 { return -1 }
    let Some(first) = lv_get_item_rect(G_LIST, 0, LVIR_ICON) else { return -1 };
    let (mut cols, mut dx, mut dy) = (1, 1 << 20, 1 << 20);   // pitch measured from the layout itself
    while cols < n {
        let Some(r) = lv_get_item_rect(G_LIST, cols, LVIR_ICON) else { break };
        if r.top != first.top { break }
        if cols == 1 { dx = 1.max(r.left - first.left); }
        cols += 1;
    }
    if cols < n {
        if let Some(r) = lv_get_item_rect(G_LIST, cols, LVIR_ICON) { dy = 1.max(r.top - first.top); }
    }
    let col = floorf((pt.x - first.left) as f32 / dx as f32) as i32;
    let row = floorf((pt.y - first.top) as f32 / dy as f32) as i32;
    for y in 0.max(row - 1)..=row + 1 {
        for x in 0.max(col - 1)..=(cols - 1).min(col + 1) {
            let i = y * cols + x;
            if i < n {
                if let Some((cell, _)) = grid_cell(i) { if pt_in(&cell, pt) { return i } }
            }
        }
    }
    -1
}

// Album: square cover, name, artist. Artist: round picture (their first album's cover), name, album
// count; text centred under the circle. Playlist: first song's cover, name, song count.
pub unsafe fn draw_grid_cell(dc: HDC, item: i32, selected: bool, hot: bool) {
    if item < 0 || item as usize >= G_GRID_VIEW.len() { return }
    let Some((cell, cover)) = grid_cell(item) else { return };
    let artist = G_LIB_TAB == TAB_ARTISTS;
    let v = G_GRID_VIEW[item as usize];
    if !crate::view::grid_item_ok(v) { return }
    let mut glyph: &[u16] = w!("\u{E8D6}");   // MDL2 Audio note: cover when there is no track to show
    let mut cover_track: i32 = -1;
    let line1: WS;
    let mut line2 = WS::new();
    if artist {
        let ar = &G_ARTISTS[v as usize];
        line1 = ar.name.clone();
        line2.n(ar.albums.len() as i64).a(" album").a(plural(ar.albums.len()));
        cover_track = G_ALBUMS[ar.albums[0] as usize].tracks[0] as i32;
    } else if G_LIB_TAB == TAB_PLAYLISTS && v == NEW_TILE {
        line1 = WS::from_str("New playlist");
        glyph = w!("\u{E710}");   // MDL2 Add
    } else if G_LIB_TAB == TAB_PLAYLISTS {
        let pl = &G_PLAYLISTS[v as usize];
        line1 = pl.name.clone();
        line2.n(pl.paths.len() as i64).a(" song").a(plural(pl.paths.len()));
        for p in pl.paths.iter() {
            cover_track = find_track(p.ptr());
            if cover_track >= 0 { break }
        }
    } else {
        let a = &G_ALBUMS[v as usize];
        line1 = a.name.clone();
        line2 = a.artist.clone();
        cover_track = a.tracks[0] as i32;
    }
    let bg = if selected { ROW_SEL } else if hot { ROW_HOT } else { BG };
    if bg != BG { box_fill(dc, &cell, bg, bg); }
    let sz = cover.right - cover.left;
    if cover_track >= 0 {
        draw_cover(dc, &cover, cover_track as u32, true, if artist { sz } else { 0 }, bg);
    } else {
        fill_solid(dc, &cover, EDIT_BG);
        let og = SelectObject(dc, G_FONT_ICON_BIG);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, DIM);
        draw_text(dc, glyph, &cover, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, og);
    }
    SetBkMode(dc, TRANSPARENT);
    let align = (if artist { DT_CENTER } else { DT_LEFT }) | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
    let mut t = rc(cover.left, cover.bottom + s(8), cover.right, cover.bottom + s(28));
    let of = SelectObject(dc, G_FONT_BOLD);
    SetTextColor(dc, TEXT);
    DrawTextW(dc, line1.ptr(), -1, &mut t, align);
    offset(&mut t, 0, s(20));
    SelectObject(dc, G_FONT);
    SetTextColor(dc, DIM);
    DrawTextW(dc, line2.ptr(), -1, &mut t, align);
    SelectObject(dc, of);
}

// Sound-bar animation beside the playing title: three bars, bottom-aligned, in the title column.
pub unsafe fn eq_rect(row: i32) -> RECT {
    let mut r = lv_get_item_rect(G_LIST, row, LVIR_LABEL).unwrap_or_default();
    r.left += s(4);
    r.right = r.left + s(14);
    r
}
pub unsafe fn draw_eq(dc: HDC, r: &RECT, moving: bool, bg: COLORREF) {
    let (bw, gap, max_h) = (s(3), s(2), s(14));
    let base = (r.top + r.bottom) / 2 + max_h / 2;
    if bg != CLR_NONE {   // animation frame: clear just the bars' box (the row's flat fill is behind it)
        let bx = rc(r.left, base - max_h, r.left + 3 * bw + 2 * gap, base);
        fill_solid(dc, &bx, bg);
    }
    SetDCBrushColor(dc, ACCENT);
    for k in 0..3 {
        let f = if moving { 0.25 + 0.75 * absf(sinf(G_EQ_TICK as f32 * (0.33 + 0.16 * k as f32) + k as f32 * 1.7)) } else { 0.25 };
        let h = s(2).max((max_h as f32 * f) as i32);
        let x = r.left + k * (bw + gap);
        FillRect(dc, &rc(x, base - h, x + bw, base), GetStockObject(DC_BRUSH));
    }
}

