// IDs, colours and the UI thread's state. Everything here except the atomics is touched only by the UI
// thread (worker threads talk to it with PostMessage), as in the C++ version. Win32 re-enters our
// handlers from inside API calls, so code never holds a reference into one of these across a call that
// can send a message: it re-reads the global instead.
#![allow(static_mut_refs)]

use crate::sys::*;
use crate::util::*;
use alloc::vec::Vec;
use core::ffi::c_void;

// ---- control / menu / timer ids ----
// Test scripts drive a running copy with WM_COMMAND by number (see CLAUDE.md): append new IDs, don't insert.
pub const IDC_ADD: i32 = 100;
pub const IDC_SETTINGS: i32 = 101;
pub const IDC_SEARCH: i32 = 102;
pub const IDC_LIST: i32 = 103;
pub const IDC_PREV: i32 = 104;
pub const IDC_PLAY: i32 = 105;
pub const IDC_NEXT: i32 = 106;
pub const IDC_SEEK: i32 = 107;
pub const IDC_VOL: i32 = 108;
pub const IDC_TIME: i32 = 109;
pub const IDC_NOWPLAYING: i32 = 110;
pub const IDC_STATUS: i32 = 111;
pub const IDC_VOLICON: i32 = 112;
pub const IDC_LIBRARY: i32 = 113;
pub const IDC_TAB_ALBUMS: i32 = 114;
pub const IDC_TAB_ARTISTS: i32 = 115;
pub const IDC_BACK: i32 = 116;
pub const IDC_DETAIL_TITLE: i32 = 117;
pub const IDC_SORT: i32 = 118;
pub const IDC_HOME: i32 = 119;
pub const IDC_MORE: i32 = 120;
pub const IDC_TAB_PLAYLISTS: i32 = 121;
pub const IDC_RENAME: i32 = 122;
pub const IDC_QUEUE: i32 = 123;
pub const IDC_TAB_SONGS: i32 = 124;
pub const IDC_PLAY_ALL: i32 = 125;
pub const IDC_SHUFFLE: i32 = 126;
pub const IDC_NPCOVER: i32 = 127;
pub const IDM_RESCAN: i32 = 300;
pub const IDM_SORT_BASE: i32 = 400;
pub const IDM_REMOVE_BASE: i32 = 1000;
pub const IDM_QUEUE_ADD: i32 = 1980;
pub const IDM_QUEUE_CLEAR: i32 = 1981;
pub const IDM_SORT_DIR: i32 = 1982;      // lParam 1 = descending
pub const IDM_KEY_LOCAL: i32 = 1983;     // Keybinds rows in the settings menu
pub const IDM_KEY_GLOBAL: i32 = 1984;
pub const IDM_UPDATE: i32 = 1985;        // settings menu: Check for updates
pub const IDM_TAGS: i32 = 1986;          // Tags window; lParam = track + 1, or 0 for the playing song
pub const IDM_PL_REMOVE: i32 = 1990;
pub const IDM_PL_RENAME: i32 = 1991;
pub const IDM_PL_DELETE: i32 = 1992;
pub const IDM_ADDTO_NEW: i32 = 1993;
pub const IDM_ADDTO_BASE: i32 = 2000;
pub const IDM_QUEUE_BASE: i32 = 3000;    // + queue index (play now / remove)
pub const IDM_AUTO_BASE: i32 = 4000;     // + autoplay pick index (play now)
pub const IDT_POS: usize = 1;
pub const IDT_SEARCH: usize = 2;
pub const IDT_EQ: usize = 3;
pub const IDT_SLEEP: usize = 4;
pub const IDT_VOLPCT: usize = 5;
pub const HK_PLAYPAUSE: i32 = 1;
pub const HK_NEXT: i32 = 2;
pub const HK_PREV: i32 = 3;
pub const HK_STOP: i32 = 4;
pub const HK_GLOBAL: i32 = 5;

pub const WM_APP_SCANDONE: u32 = WM_APP + 1;  // wParam = generation, lParam = *mut Library
pub const WM_APP_SCANPROG: u32 = WM_APP + 2;  // wParam = generation, lParam = count
pub const WM_APP_MEDIA: u32 = WM_APP + 3;     // wParam = MF_MEDIA_ENGINE_EVENT
pub const WM_APP_META: u32 = WM_APP + 4;      // wParam = generation, lParam = number of tracks with tags read
pub const WM_APP_THUMB: u32 = WM_APP + 5;     // lParam = Box<ThumbResult>
pub const WM_APP_UPDATE: u32 = WM_APP + 6;    // lParam = Box<WS> latest tag ("" = check failed)

pub static APP_NAME: &[u16] = w!("Bagel");
pub const VERSION_TAG: &str = "v1.3.3";   // keep in step with app.rc's VERSIONINFO and Cargo.toml (release tags are v<version>)
pub const SEEK_RANGE: i32 = 10000;

// AMOLED palette: pure black background, near-black surfaces
pub const BG: COLORREF = 0x000000;
pub const EDIT_BG: COLORREF = 0x0B0B0B;
pub const BUTTON_HOT: COLORREF = 0x242424;
pub const BUTTON_DOWN: COLORREF = 0x303030;
pub const TEXT: COLORREF = 0xE8E8E8;
pub const DIM: COLORREF = 0x969696;
pub const TRACK: COLORREF = 0x383838;
pub const ROW_HOT: COLORREF = 0x121212;
pub const ROW_SEL: COLORREF = 0x202020;
pub const ACCENT: COLORREF = 0x5053EF;   // RGB(239, 83, 80) as a COLORREF (0x00BBGGRR)

// Song-list order (sort menu, saved). Default = folder order, or track order inside an album / artist.
pub const ORDER_DEFAULT: i32 = 0;
pub const ORDER_TITLE: i32 = 1;
pub const ORDER_ARTIST: i32 = 2;
pub const ORDER_ALBUM: i32 = 3;
pub const ORDER_YEAR: i32 = 4;
pub const ORDER_LENGTH: i32 = 5;
pub const ORDER_ADDED: i32 = 6;
pub const ORDER_COUNT: i32 = 7;

// Tabs: TAB_SONGS (all songs, details view) is shown first, then Playlists, Albums, Artists; it is last
// here so the grid tabs index arrays of three.
pub const TAB_ALBUMS: i32 = 0;
pub const TAB_ARTISTS: i32 = 1;
pub const TAB_PLAYLISTS: i32 = 2;
pub const TAB_SONGS: i32 = 3;

pub const LOOP_OFF: i32 = 0;
pub const LOOP_TRACK: i32 = 1;
pub const LOOP_LIST: i32 = 2;
pub const SLEEP_END_OF_TRACK: i32 = -1;
pub const OPEN_NONE: i32 = 0;
pub const OPEN_ALBUM: i32 = 1;
pub const OPEN_ARTIST: i32 = 2;
pub const OPEN_PLAYLIST: i32 = 3;
pub const NEW_TILE: u32 = 0xFFFF_FFFF;     // grid entry for the "+ New playlist" tile
pub const AUTO_COUNT: usize = 20;          // autoplay picks kept ready (and shown in the queue)
pub const FULL_ART_FLAG: u32 = 0x8000_0000;

// Albums = tracks sharing an album tag inside one folder (no tag: the folder itself).
pub struct Album {
    pub key: WS,                // folder path + lower-cased album name
    pub name: WS,
    pub artist: WS,
    pub tracks: Vec<u32>,       // in track-number order
    pub year: u16,
}
// Artists = albums grouped by their displayed artist (so a featured guest doesn't become an artist).
pub struct Artist {
    pub name: WS,
    pub albums: Vec<u32>,       // indices into G_ALBUMS, oldest first
}
// Playlists: ordered file paths (not track indices, so they survive rescans; missing files aren't shown).
#[derive(Clone, PartialEq, Eq)]
pub struct Playlist {
    pub name: WS,
    pub paths: Vec<WS>,
}

pub static mut G_HWND: HWND = 0;
pub static mut G_DPI: u32 = 96;
#[inline] pub fn s(v: i32) -> i32 { unsafe { MulDiv(v, G_DPI as i32, 96) } }

pub static mut G_BG_BRUSH: HBRUSH = 0;
pub static mut G_EDIT_BRUSH: HBRUSH = 0;

pub static mut G_VIEW: Vec<u32> = Vec::new();       // indices into the library's tracks after filtering
pub static mut G_VIEW_SORTED: bool = true;          // G_VIEW ascending (false inside an album or user-sorted)
pub static mut G_VIEW_ENTRY: Vec<i32> = Vec::new(); // in a playlist view: playlist entry behind each row
pub static mut G_SORT_KEY: i32 = ORDER_DEFAULT;
pub static mut G_SORT_REVERSE: bool = false;
pub static mut G_SHUFFLED: bool = false;            // the open album/artist/playlist shows (and plays) shuffled
pub static mut G_SHUFFLE_SEED: u32 = 1;
pub static mut G_ALBUMS: Vec<Album> = Vec::new();
pub static mut G_ALBUMS_AT: u32 = 0;                // tracks with tags that the last build_albums saw
pub static mut G_ARTISTS: Vec<Artist> = Vec::new();
pub static mut G_PLAYLISTS: Vec<Playlist> = Vec::new();
pub static mut G_PLAYLISTS_PATH: WS = WS::new();
pub static mut G_SETTINGS_PATH: WS = WS::new();
pub static mut G_LOOP: i32 = LOOP_OFF;
pub static mut G_KEY_LOCAL: u32 = b'K' as u32;      // play/pause while Bagel is focused (virtual key, 0 = none; saved)
pub static mut G_KEY_GLOBAL: u32 = VK_F9;           // play/pause from anywhere, via RegisterHotKey (saved)
pub static mut G_AUTOPLAY: bool = false;            // keep playing similar songs once the list runs out (saved)
pub static mut G_KEEP_AWAKE: bool = false;          // no sleep or screen-off while a song plays (saved)
pub static mut G_SLEEP_MIN: i32 = 0;                // sleep timer: minutes, SLEEP_END_OF_TRACK, or 0 = off (not saved)
pub static mut G_SLEEP_AT: u64 = 0;                 // when it pauses (GetTickCount64), for a minutes timer
pub static mut G_GRID_VIEW: Vec<u32> = Vec::new();  // indices into albums / artists / playlists after the search filter
pub static mut G_LIBRARY_MODE: bool = false;        // the list is showing a grid (a tab other than Songs)
pub static mut G_LIB_TAB: i32 = TAB_SONGS;
pub static mut G_OPEN_KIND: i32 = OPEN_NONE;        // what the song list is limited to
pub static mut G_OPEN_KEY: WS = WS::new();          // album key, artist or playlist name (test G_OPEN_KIND, not this:
                                                    // a playlist can be named "")
pub static mut G_OPEN_INDEX: i32 = -1;              // its index in albums / artists / playlists (-1 until found)
// Grid order per grid tab (by TAB_*): an ORDER_* key and a direction; saved as "gridsort=a,b,c" (key * 2 + reverse).
pub static mut G_GRID_SORT: [i32; 3] = [0; 3];
pub static mut G_GRID_REV: [bool; 3] = [false; 3];
pub static mut G_FOLDERS: Vec<WS> = Vec::new();
pub static mut G_SCANNING: bool = false;

// playback
pub static mut G_ENGINE: *mut c_void = core::ptr::null_mut();   // IMFMediaEngine
pub static mut G_CUR: i32 = -1;            // current track index in the library (or -1)
pub static mut G_CUR_ROW: i32 = -1;        // the G_VIEW row it was played from (may be stale; see current_row)
pub static mut G_LIST_POS: i32 = -1;       // the G_VIEW row Next continues from (unchanged while queued songs play)
pub static mut G_QUEUE: Vec<WS> = Vec::new();   // paths, so a rescan doesn't scramble it; not saved
pub static mut G_AUTO: Vec<WS> = Vec::new();    // autoplay picks (paths), played in order once the list ends
pub static mut G_AUTO_SEED: WS = WS::new();     // the song (end of the list) they were picked to follow
pub static mut G_AUTO_ACTIVE: bool = false;     // an autoplay pick is playing; new picks then follow it
pub static mut G_RECENT: Vec<WS> = Vec::new();  // songs played lately, which autoplay avoids
pub static mut G_CUR_PATH: WS = WS::new();      // survives rescans
pub static mut G_LOADED: bool = false;
pub static mut G_DRAGGING: bool = false;
pub static mut G_VOLUME: i32 = 80;
pub static mut G_MUTED: bool = false;           // speaker click; the slider keeps its position
pub static mut G_ERROR_STREAK: i32 = 0;
pub static mut G_SEEK_TARGET: f64 = -1.0;
pub static mut G_SEEK_AT: u64 = 0;
pub static mut G_VOL_SHOWING: bool = false;     // the time readout shows the volume for a moment
pub static mut G_EQ_TICK: i32 = 0;
pub static mut G_RAND_STATE: u32 = 1;

// controls
pub static mut G_SETTINGS: HWND = 0;
pub static mut G_SEARCH: HWND = 0;
pub static mut G_LIST: HWND = 0;
pub static mut G_PREV: HWND = 0;
pub static mut G_PLAY: HWND = 0;
pub static mut G_NEXT: HWND = 0;
pub static mut G_TAB_ALBUMS: HWND = 0;
pub static mut G_TAB_ARTISTS: HWND = 0;
pub static mut G_TAB_PLAYLISTS: HWND = 0;
pub static mut G_TAB_SONGS: HWND = 0;
pub static mut G_BACK: HWND = 0;
pub static mut G_DETAIL_TITLE: HWND = 0;
pub static mut G_SORT_BTN: HWND = 0;      // inside the right end of the search box
pub static mut G_MORE: HWND = 0;          // three dots right of the volume slider
pub static mut G_QUEUE_BTN: HWND = 0;     // queue list, left of G_MORE
pub static mut G_PLAY_ALL: HWND = 0;      // right of an album/artist/playlist heading
pub static mut G_SHUFFLE_BTN: HWND = 0;
pub static mut G_RENAME_EDIT: HWND = 0;   // shown over the heading while renaming a playlist
pub static mut G_RENAMING: bool = false;
pub static mut G_SEEK: HWND = 0;
pub static mut G_VOL: HWND = 0;
pub static mut G_VOL_ICON: HWND = 0;
pub static mut G_TIME: HWND = 0;
pub static mut G_NOW_PLAYING: HWND = 0;
pub static mut G_NP_COVER: HWND = 0;
pub static mut G_STATUS: HWND = 0;
pub static mut G_SCROLL: HWND = 0;        // slim scroll bar over the list's clipped-away native one
pub static mut G_HOT_BUTTON: HWND = 0;    // owner-drawn button under the mouse
pub static mut G_HOT_ROW: i32 = -1;       // list row under the mouse
pub static mut G_SEARCH_BOX: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
pub static mut G_FULL_VIEW: bool = false;
pub static mut G_QUEUE_PANEL: HWND = 0;
pub static mut G_FULL_COVER: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
pub static mut G_FULL_TITLE: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
pub static mut G_FULL_SUB: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
pub static mut G_FULL_AREA: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };   // the three together
pub static mut G_FONT: HFONT = 0;
pub static mut G_FONT_BOLD: HFONT = 0;
pub static mut G_FONT_TITLE: HFONT = 0;
pub static mut G_FONT_ICON: HFONT = 0;
pub static mut G_FONT_ICON_LARGE: HFONT = 0;
pub static mut G_FONT_ICON_BIG: HFONT = 0;
pub static mut G_NP_TITLE: WS = WS::new();
pub static mut G_NP_SUB: WS = WS::new();
pub static mut G_CTX_TRACK: i32 = -1;     // what the song menu acts on (read back in WM_COMMAND)
pub static mut G_CTX_ENTRY: i32 = -1;
pub static mut G_UPDATING: bool = false;
pub static mut G_RELAUNCH: bool = false;
pub static mut G_FULL_ART: HBITMAP = 0;
pub static mut G_FULL_ART_TRACK: i32 = -1;
pub static mut G_FULL_ART_GEN: i32 = -1;
