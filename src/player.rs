// Playback (IMFMediaEngine), the queue and autoplay, the time readout, settings and playlist files,
// and folder scanning.
#![allow(static_mut_refs)]

use crate::draw::*;
use crate::library::*;
use crate::state::*;
use crate::sys::*;
use crate::menus::refresh_queue_panel;
use crate::ui::relayout;
use crate::util::*;
use crate::view::*;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::{null, null_mut};
use core::sync::atomic::Ordering;

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------
// IMFMediaEngineNotify with static lifetime. Callbacks arrive on MF threads and are only forwarded with
// PostMessage, so nothing here touches UI state.
#[repr(C)]
struct NotifyVtbl {
    qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    event_notify: unsafe extern "system" fn(*mut c_void, u32, usize, u32) -> HRESULT,
}
#[repr(C)]
struct Notify { vtbl: *const NotifyVtbl }
unsafe impl Sync for Notify {}
unsafe extern "system" fn notify_qi(this: *mut c_void, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
    if *riid == IID_IUNKNOWN || *riid == IID_IMF_MEDIA_ENGINE_NOTIFY { *ppv = this; return S_OK }
    *ppv = null_mut();
    E_NOINTERFACE
}
unsafe extern "system" fn notify_add_ref(_: *mut c_void) -> u32 { 2 }   // static lifetime
unsafe extern "system" fn notify_release(_: *mut c_void) -> u32 { 1 }
unsafe extern "system" fn notify_event(_: *mut c_void, ev: u32, _: usize, _: u32) -> HRESULT {
    match ev {
        MF_MEDIA_ENGINE_EVENT_ENDED | MF_MEDIA_ENGINE_EVENT_ERROR | MF_MEDIA_ENGINE_EVENT_PLAYING
        | MF_MEDIA_ENGINE_EVENT_PAUSE | MF_MEDIA_ENGINE_EVENT_DURATIONCHANGE => { PostMessageW(G_HWND, WM_APP_MEDIA, ev as usize, 0); }
        _ => {}
    }
    S_OK
}
static NOTIFY_VTBL: NotifyVtbl = NotifyVtbl { qi: notify_qi, add_ref: notify_add_ref, release: notify_release, event_notify: notify_event };
static NOTIFY: Notify = Notify { vtbl: &NOTIFY_VTBL };

pub unsafe fn init_engine() -> bool {
    if !succeeded(MFStartup(MF_VERSION, MFSTARTUP_LITE)) { return false }
    let mut factory: *mut c_void = null_mut();
    if !succeeded(CoCreateInstance(&CLSID_MF_MEDIA_ENGINE_CLASS_FACTORY, null_mut(), CLSCTX_INPROC_SERVER,
                                   &IID_IMF_MEDIA_ENGINE_CLASS_FACTORY, &mut factory)) {
        return false;
    }
    let mut attr: *mut c_void = null_mut();
    if !succeeded(MFCreateAttributes(&mut attr, 2)) { com_release(factory); return false }
    attr_set_unknown(attr, &MF_MEDIA_ENGINE_CALLBACK, &NOTIFY as *const Notify as *mut c_void);
    attr_set_uint32(attr, &MF_MEDIA_ENGINE_AUDIO_CATEGORY, AUDIO_CATEGORY_MEDIA);
    let hr = mecf_create_instance(factory, MF_MEDIA_ENGINE_AUDIOONLY, attr, &raw mut G_ENGINE);
    com_release(attr);
    com_release(factory);
    succeeded(hr)
}

// ---------------------------------------------------------------------------
// Time readout and seeking
// ---------------------------------------------------------------------------
pub fn format_time(s: f64, out: &mut WS) {
    let s = if !(s >= 0.0) || s > 1e7 { 0.0 } else { s };   // NaN / inf guard
    let t = s as i64;
    if t >= 3600 { out.n(t / 3600).a(":").n2((t / 60) % 60).a(":").n2(t % 60); }
    else { out.n(t / 60).a(":").n2(t % 60); }
}

pub unsafe fn show_time(cur: f64, dur: f64) {   // "position / length" readout
    if G_VOL_SHOWING { return }
    let mut buf = WS::new();
    format_time(cur, &mut buf);
    buf.a(" / ");
    format_time(dur, &mut buf);
    let mut shown = [0u16; 80];   // a static repaints on every SetWindowText, even with the same text
    let n = GetWindowTextW(G_TIME, shown.as_mut_ptr(), 80);
    if n < 0 || &shown[..n as usize] != buf.s() { SetWindowTextW(G_TIME, buf.ptr()); }
}

pub unsafe fn update_play_button() {
    SetWindowTextW(G_PLAY, if engine_playing() { w!("\u{E769}").as_ptr() } else { w!("\u{E768}").as_ptr() });   // MDL2 Pause / Play
    apply_keep_awake(engine_playing());
}

// "Keep PC awake": holds off idle sleep while playing. The screen has to stay on too: laptops with Modern
// Standby go to sleep when it turns off, and on battery they drop a system-only request after a few minutes.
// The request belongs to the calling thread (always the UI thread) and ends with it.
pub unsafe fn apply_keep_awake(playing: bool) {
    SetThreadExecutionState(if playing && G_KEEP_AWAKE { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS });
}

// Seeks are asynchronous: until the engine has landed near the target (or 1.5 s pass), the readout and
// bar show the target instead of the engine's stale or settling time, so they don't flick back and forth.
pub unsafe fn seek_to(t: f64) {
    me_set_current_time(G_ENGINE, t);
    G_SEEK_TARGET = t;
    G_SEEK_AT = GetTickCount64();
}

pub unsafe fn update_position() {
    if G_ENGINE.is_null() || !G_LOADED {
        show_time(0.0, 0.0);
        SendMessageW(G_SEEK, TBM_SETPOS, 1, 0);
        return;
    }
    if G_DRAGGING || RESUME_AT >= 0.0 { return }   // the readout follows the thumb being dragged (WM_HSCROLL)
    let mut cur = me_get_current_time(G_ENGINE);
    let dur = me_get_duration(G_ENGINE);
    if G_SEEK_TARGET >= 0.0 {
        if (!me_is_seeking(G_ENGINE) && absd(cur - G_SEEK_TARGET) < 1.0) || GetTickCount64() - G_SEEK_AT > 1500 { G_SEEK_TARGET = -1.0; }
        else { cur = G_SEEK_TARGET; }
    }
    show_time(cur, dur);
    if !G_DRAGGING && dur > 0.0 && dur < 1e7 {
        // Only when the thumb would move a pixel: with 10000 steps every tick changed the position, and
        // each change repaints the whole custom-drawn slider.
        let pos = (cur / dur * SEEK_RANGE as f64) as isize;
        let old = SendMessageW(G_SEEK, TBM_GETPOS, 0, 0);
        let mut ch = RECT::default();
        SendMessageW(G_SEEK, TBM_GETCHANNELRECT, 0, &mut ch as *mut RECT as isize);
        let w = 1.max(ch.right - ch.left) as isize;
        if pos * w / SEEK_RANGE as isize != old * w / SEEK_RANGE as isize { SendMessageW(G_SEEK, TBM_SETPOS, 1, pos); }
    }
}

// Left / Right: back or forward `by` seconds. Held keys repeat from the pending target, not the engine's
// settling time, so each press counts.
pub unsafe fn seek_by(by: f64) {
    if G_ENGINE.is_null() || !G_LOADED || G_DRAGGING { return }
    let dur = me_get_duration(G_ENGINE);
    if !(dur > 0.0 && dur < 1e7) { return }
    let from = if G_SEEK_TARGET >= 0.0 { G_SEEK_TARGET } else { me_get_current_time(G_ENGINE) };
    seek_to((from + by).clamp(0.0, dur));
    update_position();
}

// ---------------------------------------------------------------------------
// Now playing, media keys, timers
// ---------------------------------------------------------------------------
pub unsafe fn set_now_playing() {
    let (title, sub) = if G_CUR >= 0 {
        (cap260(display_title(G_CUR as u32)), cap260(display_sub(G_CUR as u32)))
    } else if !G_CUR_PATH.is_empty() {
        (cap260(wslice(PathFindFileNameW(G_CUR_PATH.ptr()))), WS::new())
    } else {
        (WS::new(), WS::new())
    };
    G_NP_TITLE = title.clone();
    G_NP_SUB = sub.clone();
    let mut buf = title.clone();
    if !sub.is_empty() { buf.a(" — ").ws(&sub); }
    SetWindowTextW(G_NOW_PLAYING, buf.ptr());   // still the control's text, for screen readers
    InvalidateRect(G_NOW_PLAYING, null(), 0);
    InvalidateRect(G_NP_COVER, null(), 0);
    if G_FULL_VIEW { InvalidateRect(G_HWND, &G_FULL_AREA, 0); refresh_queue_panel(); }
}

// Global media keys are claimed only while a track is loaded, so an idle Bagel never steals Play/Pause
// from browsers or other players.
static mut MEDIA_KEYS_ON: bool = false;
pub unsafe fn set_media_keys(on: bool) {
    if on == MEDIA_KEYS_ON { return }
    MEDIA_KEYS_ON = on;
    if on {
        RegisterHotKey(G_HWND, HK_PLAYPAUSE, MOD_NOREPEAT, VK_MEDIA_PLAY_PAUSE);
        RegisterHotKey(G_HWND, HK_NEXT, MOD_NOREPEAT, VK_MEDIA_NEXT_TRACK);
        RegisterHotKey(G_HWND, HK_PREV, MOD_NOREPEAT, VK_MEDIA_PREV_TRACK);
        RegisterHotKey(G_HWND, HK_STOP, MOD_NOREPEAT, VK_MEDIA_STOP);
    } else {
        for id in [HK_PLAYPAUSE, HK_NEXT, HK_PREV, HK_STOP] { UnregisterHotKey(G_HWND, id); }
    }
}

// The global play/pause key is claimed for as long as Bagel runs. False if another app holds it.
pub unsafe fn set_global_key(vk: u32) -> bool {
    UnregisterHotKey(G_HWND, HK_GLOBAL);
    G_KEY_GLOBAL = vk;
    vk == 0 || RegisterHotKey(G_HWND, HK_GLOBAL, MOD_NOREPEAT, vk) != 0
}

// Position readout and bar animation run only while playing and not minimized (WM_SIZE restarts them on
// restore); the bars settle when they stop.
pub unsafe fn play_timers(on: bool) {
    if on && IsIconic(G_HWND) == 0 { SetTimer(G_HWND, IDT_POS, 250, null_mut()); SetTimer(G_HWND, IDT_EQ, 80, null_mut()); }
    else { KillTimer(G_HWND, IDT_POS); KillTimer(G_HWND, IDT_EQ); }
    redraw_row(current_row());
}

// Shows or hides the player bar when a song gets loaded or lost (layout decides from G_LOADED / G_CUR).
static mut PLAYER_SHOWN: bool = false;
pub unsafe fn update_player_bar() {
    let player = G_LOADED || G_CUR >= 0;
    if player == PLAYER_SHOWN { return }
    PLAYER_SHOWN = player;
    if !player && G_FULL_VIEW { G_FULL_VIEW = false; SetFocus(G_LIST); InvalidateRect(G_HWND, null(), 1); }
    relayout();
}

// Nothing is playing any more (stopped, list ran out, or too many errors): release the media keys.
pub unsafe fn playback_idle() {
    update_player_bar();
    play_timers(false);
    set_media_keys(false);
    update_position();
    update_play_button();
    apply_keep_awake(false);   // (a track that ran out may not count as paused)
}

// ---------------------------------------------------------------------------
// Playing tracks
// ---------------------------------------------------------------------------
// Starts `track`; `row` is its row in G_VIEW, or -1 (a queued song that isn't in the list shown).
pub unsafe fn start_track(track: i32, row: i32) { start_file(track, row, lib().path_ws(track as u32)) }

// Plays a file opened from Explorer ("Open with"): the library's track if it has it, else the file alone.
pub unsafe fn play_path(p: &WS) {
    if G_ENGINE.is_null() || p.is_empty() { return }
    let t = find_track(p.ptr());
    if t >= 0 { start_track(t, view_pos_of(t)) } else { start_file(-1, -1, p.clone()) }
}

// `track` is -1 for a file outside the library (a scan that finds it later sets G_CUR).
unsafe fn start_file(track: i32, row: i32, path: WS) {
    let old_row = current_row();
    RESUME_AT = -1.0;
    G_CUR = track;
    G_CUR_ROW = row;
    G_CUR_PATH = path;
    G_SEEK_TARGET = -1.0;
    G_RECENT.push(G_CUR_PATH.clone());
    if G_RECENT.len() > 50 { G_RECENT.remove(0); }
    let url = SysAllocString(G_CUR_PATH.ptr());
    me_set_source(G_ENGINE, url);
    SysFreeString(url);
    me_play(G_ENGINE);
    G_LOADED = true;
    update_player_bar();
    set_media_keys(true);
    redraw_row(old_row);
    if !G_LIBRARY_MODE && row >= 0 { lv_ensure_visible(G_LIST, row); }
    set_now_playing();
    play_timers(true);
    update_position();
    update_play_button();
}

// The engine keeps its file open, so it can't be written to. release_file drops the file if it is the
// loaded one (the engine closes it a moment later); resume_file loads it again, and once its length is
// known on_media_event calls resume_at, which carries on from the same place.
pub static mut RESUME_AT: f64 = -1.0;   // >= 0: released or reloading; the engine's other events are stale
static mut RESUME_PLAY: bool = false;
pub unsafe fn release_file(path: &WS) -> bool {
    if G_ENGINE.is_null() || !G_LOADED || !ieq(G_CUR_PATH.ptr(), path.ptr()) { return false }
    if RESUME_AT < 0.0 {
        RESUME_PLAY = engine_playing();
        RESUME_AT = if G_SEEK_TARGET >= 0.0 { G_SEEK_TARGET } else { me_get_current_time(G_ENGINE) };
    }
    me_pause(G_ENGINE);
    me_set_source(G_ENGINE, null_mut());
    me_load(G_ENGINE);
    true
}
pub unsafe fn resume_file() {
    let url = SysAllocString(G_CUR_PATH.ptr());
    me_set_source(G_ENGINE, url);
    SysFreeString(url);
    me_load(G_ENGINE);
}
pub unsafe fn resume_at() {
    let dur = me_get_duration(G_ENGINE);
    if !(dur > 0.0 && dur < 1e7) { return }   // the old file going away
    seek_to(RESUME_AT);
    RESUME_AT = -1.0;
    if RESUME_PLAY { me_play(G_ENGINE); play_timers(true); }
    update_position();
    update_play_button();
}

// Plays row `row` of G_VIEW; the list carries on from there once the queue is empty.
pub unsafe fn play_row(row: i32) {
    if G_ENGINE.is_null() || row < 0 || row as usize >= G_VIEW.len() { return }
    G_LIST_POS = row;
    G_AUTO_ACTIVE = false;   // back in the list; autoplay picks follow its end again
    start_track(G_VIEW[row as usize] as i32, row);
}

// Plays queue entry `i` (dropping it from the queue). False if its file is no longer in the library.
pub unsafe fn play_queued(i: usize) -> bool {
    if G_ENGINE.is_null() || i >= G_QUEUE.len() { return false }
    let t = find_track(G_QUEUE[i].ptr());
    G_QUEUE.remove(i);
    if t < 0 { return false }
    start_track(t, view_pos_of(t));
    true
}

// ---- autoplay: once the list runs out, keep going with songs picked to follow it ----
pub unsafe fn auto_rand() -> u32 {   // xorshift; quality doesn't matter here
    let mut s = G_RAND_STATE;
    s ^= s << 13;
    s ^= s >> 17;
    s ^= s << 5;
    G_RAND_STATE = s;
    s
}

unsafe fn artist_key(t: u32) -> *const u16 {   // album artist, else artist ("" until tags are read)
    match meta_of(t) { None => EMPTY_W.as_ptr(), Some(m) => if nonempty(m.album_artist) { m.album_artist } else { m.artist } }
}

unsafe fn has_path(v: &[WS], p: *const u16) -> bool { v.iter().any(|s| ieq(s.ptr(), p)) }

// Not playing, played lately, already picked or queued, nor (inside an album/artist/playlist) one of the
// songs just heard there.
unsafe fn auto_eligible(t: u32, skip_list: bool) -> bool {
    let p = path(t);
    if t as i32 == G_CUR || has_path(&G_RECENT, p) || has_path(&G_AUTO, p) || has_path(&G_QUEUE, p) { return false }
    !skip_list || view_pos_of(t as i32) < 0
}

// Mostly another song by `artist`, sometimes anything else in the library. -1 if nothing is left.
unsafe fn auto_pick(artist: *const u16) -> i32 {
    let n = ntracks() as u32;
    if n == 0 { return -1 }
    let skip_list = G_OPEN_KIND != OPEN_NONE;
    if *artist != 0 && auto_rand() & 3 != 0 {
        let mut same: Vec<u32> = Vec::new();
        for t in 0..n { if ieq(artist_key(t), artist) && auto_eligible(t, skip_list) { same.push(t); } }
        if !same.is_empty() { return same[(auto_rand() % same.len() as u32) as usize] as i32 }
    }
    for _ in 0..64 {
        let t = auto_rand() % n;
        if auto_eligible(t, skip_list) { return t as i32 }
    }
    -1
}

// Keeps AUTO_COUNT picks ready. Until one plays they follow the last song of the list (and are picked
// again if that changes); once autoplay is playing, each new pick follows the one before it.
pub unsafe fn ensure_autoplay() {
    if !G_AUTOPLAY { G_AUTO.clear(); return }
    if !G_AUTO_ACTIVE {
        let seed = if let Some(&last) = G_VIEW.last() { last as i32 } else { G_CUR };
        let seed_path = if seed >= 0 { path(seed as u32) } else { EMPTY_W.as_ptr() };
        if !ieq(seed_path, G_AUTO_SEED.ptr()) { G_AUTO.clear(); G_AUTO_SEED = WS::from_ptr(seed_path); }
    }
    let base = if G_AUTO_ACTIVE { G_CUR } else { find_track(G_AUTO_SEED.ptr()) };
    while G_AUTO.len() < AUTO_COUNT {
        let from = match G_AUTO.last() { Some(p) => find_track(p.ptr()), None => base };
        let t = auto_pick(if from >= 0 { artist_key(from as u32) } else { EMPTY_W.as_ptr() });
        if t < 0 { break }
        G_AUTO.push(lib().path_ws(t as u32));
    }
}

// Plays the next autoplay pick, or `pick` (clicked in the queue). False if there's nothing to play.
pub unsafe fn play_autoplay(pick: Option<&WS>) -> bool {
    if G_ENGINE.is_null() { return false }   // start_track needs the engine (Media Foundation failed to start)
    if pick.is_none() { ensure_autoplay(); }
    let mut i = 0;
    while i < G_AUTO.len() {
        if let Some(p) = pick { if !ieq(G_AUTO[i].ptr(), p.ptr()) { i += 1; continue } }
        let t = find_track(G_AUTO[i].ptr());
        G_AUTO.remove(i);
        if t < 0 { if pick.is_some() { return false } continue }   // file gone since it was picked
        G_AUTO_ACTIVE = true;
        start_track(t, view_pos_of(t));
        ensure_autoplay();   // top the picks back up, now following this song
        return true;
    }
    false
}

// Next/previous: Next takes the queue first, then the list shown from where you left it; at the end it
// wraps when looping the playlist, otherwise autoplay carries on (if on). False = nothing to play.
pub unsafe fn play_relative(dir: i32) -> bool {
    if G_ENGINE.is_null() { return false }   // (play_queued would otherwise drop queue entries without playing them)
    if dir > 0 {
        while !G_QUEUE.is_empty() { if play_queued(0) { return true } }
    }
    let n = G_VIEW.len() as i32;
    if n == 0 { return dir > 0 && G_AUTOPLAY && play_autoplay(None) }
    let pos = if G_LIST_POS >= 0 && G_LIST_POS < n { G_LIST_POS } else { current_row() };
    let next;
    if pos < 0 {
        next = if dir > 0 { 0 } else { n - 1 };
    } else {
        let mut nx = pos + dir;
        if nx < 0 || nx >= n {
            if G_LOOP != LOOP_LIST { return dir > 0 && G_AUTOPLAY && play_autoplay(None) }
            nx = (nx + n) % n;
        }
        next = nx;
    }
    play_row(next);
    true
}

pub unsafe fn play_prev() {
    if !G_ENGINE.is_null() && G_LOADED && me_get_current_time(G_ENGINE) > 3.0 {
        seek_to(0.0);
        update_position();
    } else {
        play_relative(-1);
    }
}

pub unsafe fn play_selected_or_first() {
    let mut sel = lv_get_next_selected(G_LIST);
    if sel < 0 && !G_VIEW.is_empty() { sel = 0; }
    play_row(sel);
}

pub unsafe fn toggle_play() {
    if G_ENGINE.is_null() { return }
    if !G_LOADED { play_selected_or_first(); return }
    if me_is_paused(G_ENGINE) { me_play(G_ENGINE); play_timers(true); }
    else { me_pause(G_ENGINE); }
    update_play_button();
}

pub unsafe fn stop_playback() {
    if G_ENGINE.is_null() || !G_LOADED { return }
    me_pause(G_ENGINE);
    seek_to(0.0);
    playback_idle();
}

// Track loop is the engine's own (it restarts the track, so ENDED never fires). While the sleep timer
// waits for the end of the track it is suspended, or that end would never come.
pub unsafe fn apply_loop() {
    if !G_ENGINE.is_null() { me_set_loop(G_ENGINE, G_LOOP == LOOP_TRACK && G_SLEEP_MIN != SLEEP_END_OF_TRACK); }
}

// Sends volume/mute to the engine and picks the speaker glyph (Segoe MDL2: Mute, Volume1..3). The slider
// is linear but loudness isn't: a cubic curve keeps the low end quiet (1% is 0.0001 amplitude).
pub unsafe fn apply_volume() {
    let v = G_VOLUME as f64 / 100.0;
    if !G_ENGINE.is_null() { me_set_volume(G_ENGINE, if G_MUTED { 0.0 } else { v * v * v }); }
    let glyph: &[u16] = if G_MUTED || G_VOLUME == 0 { w!("\u{E74F}") } else if G_VOLUME < 34 { w!("\u{E993}") }
                        else if G_VOLUME < 67 { w!("\u{E994}") } else { w!("\u{E995}") };
    SetWindowTextW(G_VOL_ICON, glyph.as_ptr());   // kept for screen readers; drawn by draw_shape_icon (WM_DRAWITEM)
    InvalidateRect(G_VOL_ICON, null(), 0);
    // the slider's fill shows mute too; the trackbar caches its drawing and ignores a plain InvalidateRect,
    // but re-setting its range with redraw makes it custom-draw again
    SendMessageW(G_VOL, TBM_SETRANGEMAX, 1, 100);
}

// While the volume changes, the time readout (just above the slider) shows it for a moment.
pub unsafe fn show_volume() {
    let mut buf = WS::new();
    if G_MUTED { buf.a("Muted"); } else { buf.a("Volume ").n(G_VOLUME as i64).a("%"); }
    G_VOL_SHOWING = false;
    SetWindowTextW(G_TIME, buf.ptr());
    G_VOL_SHOWING = true;
    SetTimer(G_HWND, IDT_VOLPCT, 1500, null_mut());   // restarted by every change
    if !G_LOADED && G_CUR < 0 { relayout(); }   // no player bar: shown left of the track count
}

// Up / Down: volume ±5%, from the level rounded to the nearest 5 (47 goes to 50 up, 40 down). Unmutes,
// as moving the slider does.
pub unsafe fn step_volume(by: i32) {
    G_VOLUME = clampi((G_VOLUME + 2) / 5 * 5 + by, 0, 100);
    G_MUTED = false;
    SendMessageW(G_VOL, TBM_SETPOS, 1, G_VOLUME as isize);
    apply_volume();
    show_volume();
}

// ---------------------------------------------------------------------------
// Settings and playlists (UTF-8 text files in %APPDATA%\Bagel)
// ---------------------------------------------------------------------------
pub unsafe fn init_settings_path() {
    let mut appdata: *mut u16 = null_mut();
    if succeeded(SHGetKnownFolderPath(&FOLDERID_ROAMING_APP_DATA, 0, 0, &mut appdata)) {
        let mut dir = WS::from_ptr(appdata);
        dir.a("\\Bagel");
        CreateDirectoryW(dir.ptr(), null_mut());
        G_SETTINGS_PATH = dir.clone();
        G_SETTINGS_PATH.a("\\settings.txt");
        G_PLAYLISTS_PATH = dir;
        G_PLAYLISTS_PATH.a("\\playlists.txt");
    }
    if !appdata.is_null() { CoTaskMemFree(appdata as *mut c_void); }
}

pub unsafe fn write_utf8_file(path: &WS, s: &[u16]) {
    if path.is_empty() { return }
    let n = if s.is_empty() { 0 } else { WideCharToMultiByte(CP_UTF8, 0, s.as_ptr(), s.len() as i32, null_mut(), 0, null(), null_mut()) };
    let mut u: Vec<u8> = alloc::vec![0u8; n.max(0) as usize];
    if n > 0 { WideCharToMultiByte(CP_UTF8, 0, s.as_ptr(), s.len() as i32, u.as_mut_ptr(), n, null(), null_mut()); }
    // write a temp file and swap it in, so a crash mid-save never leaves an empty file behind
    let mut tmp = path.clone();
    tmp.a(".tmp");
    let h = CreateFileW(tmp.ptr(), GENERIC_WRITE, 0, null_mut(), CREATE_ALWAYS, 0, 0);
    if h == INVALID_HANDLE_VALUE { return }
    let mut w = 0u32;
    let ok = WriteFile(h, u.as_ptr() as *const c_void, u.len() as u32, &mut w, null_mut()) != 0 && w as usize == u.len() && FlushFileBuffers(h) != 0;
    CloseHandle(h);
    if ok { MoveFileExW(tmp.ptr(), path.ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH); }
    else { DeleteFileW(tmp.ptr()); }
}

pub unsafe fn read_utf8_lines(path: &WS) -> Vec<WS> {
    let mut lines = Vec::new();
    if path.is_empty() { return lines }
    let h = CreateFileW(path.ptr(), GENERIC_READ, FILE_SHARE_READ, null_mut(), OPEN_EXISTING, 0, 0);
    if h == INVALID_HANDLE_VALUE { return lines }
    let size = GetFileSize(h, null_mut());
    if size == INVALID_FILE_SIZE || size > (64 << 20) { CloseHandle(h); return lines }   // not ours
    let mut u: Vec<u8> = alloc::vec![0u8; size as usize];
    let mut r = 0u32;
    if ReadFile(h, u.as_mut_ptr() as *mut c_void, size, &mut r, null_mut()) == 0 { r = 0; }
    CloseHandle(h);
    let bom = if r >= 3 && u[..3] == [0xEF, 0xBB, 0xBF] { 3 } else { 0 };   // Notepad may add one
    let len = r as i32 - bom;
    let n = if len > 0 { MultiByteToWideChar(CP_UTF8, 0, u.as_ptr().add(bom as usize), len, null_mut(), 0) } else { 0 };
    let mut s: Vec<u16> = alloc::vec![0u16; n.max(0) as usize];
    if n > 0 { MultiByteToWideChar(CP_UTF8, 0, u.as_ptr().add(bom as usize), len, s.as_mut_ptr(), n); }
    let mut i = 0;
    while i < s.len() {
        let e = s[i..].iter().position(|&c| c == b'\n' as u16).map_or(s.len(), |p| i + p);
        let mut line = &s[i..e];
        if let [rest @ .., 13] = line { line = rest; }
        lines.push(WS::from_wide(line));
        i = e + 1;
    }
    lines
}

// Lists Bagel under "Open with" for the audio types it scans (per user, no admin): a ProgID whose command
// is this exe, named in each extension's OpenWithProgids. Rewritten only when the command differs (first
// run, or the exe moved), so Explorer is told about it once.
const PROGID_CMD: &str = "Software\\Classes\\Bagel.Audio\\shell\\open\\command";
unsafe fn reg_set(key: &WS, name: *const u16, val: &WS) {
    SHSetValueW(HKEY_CURRENT_USER, key.ptr(), name, REG_SZ, val.ptr() as *const c_void, (val.len() as u32 + 1) * 2);
}
pub unsafe fn register_open_with() {
    let exe = crate::menus::exe_path();
    if exe.is_empty() { return }
    let mut cmd = WS::from_str("\"");
    cmd.ws(&exe).a("\" \"%1\"");
    let key = WS::from_str(PROGID_CMD);
    let mut cur = [0u16; 300];
    let mut cb = (cur.len() * 2) as u32;
    let mut ty = 0u32;
    if SHGetValueW(HKEY_CURRENT_USER, key.ptr(), null(), &mut ty, cur.as_mut_ptr() as *mut c_void, &mut cb) == 0
        && ieq(cur.as_ptr(), cmd.ptr()) { return }
    reg_set(&WS::from_str("Software\\Classes\\Bagel.Audio"), null(), &WS::from_str("Audio file"));
    let mut icon = exe.clone();
    icon.a(",0");
    reg_set(&WS::from_str("Software\\Classes\\Bagel.Audio\\DefaultIcon"), null(), &icon);
    for x in EXTS {
        let mut k = WS::from_str("Software\\Classes\\.");
        k.a(x).a("\\OpenWithProgids");
        reg_set(&k, w!("Bagel.Audio").as_ptr(), &WS::new());
    }
    reg_set(&key, null(), &cmd);   // last: it marks the rest as done
    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, null(), null());
}

pub unsafe fn save_settings() {
    let mut s = WS::new();
    s.a("volume=").n(G_VOLUME as i64).a("\n");
    s.a("sort=").n(G_SORT_KEY as i64).a("\nreverse=").a(if G_SORT_REVERSE { "1" } else { "0" }).a("\n");
    s.a("gridsort=");
    for t in 0..3 { s.n((G_GRID_SORT[t] * 2 + G_GRID_REV[t] as i32) as i64).a(if t < 2 { "," } else { "\n" }); }
    s.a("autoplay=").a(if G_AUTOPLAY { "1" } else { "0" }).a("\n");
    s.a("awake=").a(if G_KEEP_AWAKE { "1" } else { "0" }).a("\n");
    s.a("key=").n(G_KEY_LOCAL as i64).a("\nglobalkey=").n(G_KEY_GLOBAL as i64).a("\n");
    for f in G_FOLDERS.iter() { s.a("folder=").ws(f).a("\n"); }
    write_utf8_file(&G_SETTINGS_PATH, s.s());
}

pub unsafe fn load_settings() {
    for line in read_utf8_lines(&G_SETTINGS_PATH) {
        let l = line.s();
        let after = |p: &str| &l[p.len()..];
        if line.starts_with("volume=") { G_VOLUME = clampi(wtoi(after("volume=")), 0, 100); }
        else if line.starts_with("sort=") { G_SORT_KEY = clampi(wtoi(after("sort=")), 0, ORDER_COUNT - 1); }
        else if line.starts_with("reverse=") { G_SORT_REVERSE = wtoi(after("reverse=")) != 0; }
        else if line.starts_with("gridsort=") {
            let mut p = after("gridsort=");
            let mut t = 0;
            while t < 3 && !p.is_empty() {
                let v = wtoi(p);
                G_GRID_SORT[t] = clampi(v / 2, 0, ORDER_COUNT - 1);
                G_GRID_REV[t] = v & 1 != 0;
                let comma = p.iter().position(|&c| c == b',' as u16);
                p = match comma { Some(c) => &p[c + 1..], None => &p[p.len()..] };
                t += 1;
            }
        }
        else if line.starts_with("key=") { G_KEY_LOCAL = clampi(wtoi(after("key=")), 0, 254) as u32; }
        else if line.starts_with("globalkey=") { G_KEY_GLOBAL = clampi(wtoi(after("globalkey=")), 0, 254) as u32; }
        else if line.starts_with("autoplay=") { G_AUTOPLAY = wtoi(after("autoplay=")) != 0; }
        else if line.starts_with("awake=") { G_KEEP_AWAKE = wtoi(after("awake=")) != 0; }
        else if line.starts_with("folder=") && l.len() > 7 { G_FOLDERS.push(WS::from_wide(after("folder="))); }
    }
}

// playlists.txt: "#Name" starts a playlist, the lines after it are its file paths (paths never start with '#').
pub fn playlists_text(lists: &[Playlist]) -> WS {
    let mut s = WS::new();
    for p in lists {
        s.a("#").ws(&p.name).a("\n");
        for path in &p.paths { s.ws(path).a("\n"); }
    }
    s
}

pub fn parse_playlists(lines: &[WS]) -> Vec<Playlist> {
    let mut lists: Vec<Playlist> = Vec::new();
    for line in lines {
        let l = line.s();
        if l.is_empty() { continue }
        if l[0] == b'#' as u16 { lists.push(Playlist { name: WS::from_wide(&l[1..]), paths: Vec::new() }); }
        else if let Some(last) = lists.last_mut() { last.paths.push(line.clone()); }
    }
    lists
}

pub unsafe fn save_playlists() { write_utf8_file(&G_PLAYLISTS_PATH, playlists_text(&G_PLAYLISTS).s()); }
pub unsafe fn load_playlists() { G_PLAYLISTS = parse_playlists(&read_utf8_lines(&G_PLAYLISTS_PATH)); }

// ---------------------------------------------------------------------------
// Folders
// ---------------------------------------------------------------------------
pub unsafe fn start_scan() {
    let gen = SCAN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let job = Box::into_raw(Box::new(ScanJob { hwnd: G_HWND, gen, roots: G_FOLDERS.clone() }));
    G_SCANNING = true;
    update_status();
    let th = CreateThread(null_mut(), 0, scan_thread, job as *mut c_void, 0, null_mut());
    if th != 0 {
        SetThreadPriority(th, THREAD_PRIORITY_BELOW_NORMAL);
        CloseHandle(th);
    } else {
        drop(Box::from_raw(job));
        G_SCANNING = false;
    }
}

pub unsafe fn add_folders() {
    let mut dlg: *mut c_void = null_mut();
    if !succeeded(CoCreateInstance(&CLSID_FILE_OPEN_DIALOG, null_mut(), CLSCTX_INPROC_SERVER, &IID_IFILE_OPEN_DIALOG, &mut dlg)) { return }
    let mut opt = 0u32;
    fd_get_options(dlg, &mut opt);
    fd_set_options(dlg, opt | FOS_PICKFOLDERS | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
    fd_set_title(dlg, w!("Choose music folders (Ctrl+click to select several)").as_ptr());
    let mut changed = false;
    if succeeded(fd_show(dlg, G_HWND)) {
        let mut items: *mut c_void = null_mut();
        if succeeded(fod_get_results(dlg, &mut items)) {
            let mut count = 0u32;
            sia_get_count(items, &mut count);
            for i in 0..count {
                let mut it: *mut c_void = null_mut();
                if !succeeded(sia_get_item_at(items, i, &mut it)) { continue }
                let mut p: *mut u16 = null_mut();
                if succeeded(si_get_display_name(it, SIGDN_FILESYSPATH, &mut p)) {
                    if !G_FOLDERS.iter().any(|f| ieq(f.ptr(), p)) { G_FOLDERS.push(WS::from_ptr(p)); changed = true; }
                    CoTaskMemFree(p as *mut c_void);
                }
                com_release(it);
            }
            com_release(items);
        }
    }
    com_release(dlg);
    if changed { save_settings(); start_scan(); }
}

pub unsafe fn set_sort(key: i32, reverse: bool) {
    if G_LIBRARY_MODE {   // the open grid tab's own order
        G_GRID_SORT[G_LIB_TAB as usize] = key;
        G_GRID_REV[G_LIB_TAB as usize] = reverse;
        save_settings();
        rebuild_view();
        lv_ensure_visible(G_LIST, 0);
        return;
    }
    G_SORT_KEY = key;
    G_SORT_REVERSE = reverse;
    G_SHUFFLED = false;   // a chosen order replaces the shuffle
    InvalidateRect(G_SHUFFLE_BTN, null(), 0);
    save_settings();
    rebuild_view();
    lv_ensure_visible(G_LIST, 0);
}
