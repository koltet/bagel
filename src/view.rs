// What the list shows: the song view (search filter, sort, shuffle) or a grid (albums, artists,
// playlists), and the status text above it.
#![allow(static_mut_refs)]

use crate::draw::*;
use crate::library::*;
use crate::state::*;
use crate::sys::*;
use crate::util::*;
use alloc::vec::Vec;
use core::ptr::null;
use core::sync::atomic::Ordering;

// Sets the track-count text. Its box is fixed by layout (so the tabs never move); longer text ellipsizes.
pub unsafe fn set_status(text: &WS) {
    SetWindowTextW(G_STATUS, text.ptr());
    InvalidateRect(G_STATUS, null(), 1);
}

pub unsafe fn update_status() {
    let total = ntracks();
    let nf = G_FOLDERS.len();
    let mut b = WS::new();
    if G_SCANNING {
        b.a("Scanning ").n(nf as i64).a(" folder").a(plural(nf)).a("…");
    } else if G_FOLDERS.is_empty() {
        b.a("No folders yet — add some in Settings");
    } else if G_LIBRARY_MODE {
        let nouns = ["album", "artist", "playlist"];   // by TAB_*
        let n = G_GRID_VIEW.len() - (!G_GRID_VIEW.is_empty() && G_GRID_VIEW[0] == NEW_TILE) as usize;
        b.n(n as i64).a(" ").a(nouns[G_LIB_TAB as usize]).a(plural(n));
    } else if G_OPEN_KIND != OPEN_NONE {
        b.n(G_VIEW.len() as i64).a(" track").a(plural(G_VIEW.len())).a(if G_SHUFFLED { " · shuffled" } else { "" });
    } else if G_VIEW.len() != total {
        b.n(G_VIEW.len() as i64).a(" of ").n(total as i64).a(" tracks · ").n(nf as i64).a(" folder").a(plural(nf));
    } else {
        b.n(total as i64).a(" track").a(plural(total)).a(" · ").n(nf as i64).a(" folder").a(plural(nf));
    }
    let l = lib();
    let done = l.meta_done.load(Ordering::Acquire);
    if !G_SCANNING && !l.meta.is_null() && (done as usize) < total {
        b.a(" · reading tags ").n(done as i64).a("/").n(total as i64);
    }
    if !G_SCANNING && !G_FOLDERS.is_empty() {   // counts are shown in brackets: "(98 tracks · 1 folder)"
        let mut out = WS::from_str("(");
        out.ws(&b).a(")");
        set_status(&out);
        return;
    }
    set_status(&b);
}

unsafe fn track_matches(i: u32, q: *const u16) -> bool {
    // "folder\file name", then the tags once they are read
    let t = track(i);
    if !StrStrIW(path(i).add(t.dir_off as usize), q).is_null() { return true }
    match meta_of(i) {
        Some(m) => !StrStrIW(m.title, q).is_null() || !StrStrIW(m.artist, q).is_null() || !StrStrIW(m.album, q).is_null(),
        None => false,
    }
}

unsafe fn title_key(i: u32) -> *const u16 {   // tag title, else the file name (no copy)
    if let Some(m) = meta_of(i) { if nonempty(m.title) { return m.title } }
    path(i).add(track(i).name_off as usize)
}
pub unsafe fn cmp_text(a: *const u16, b: *const u16) -> i32 {   // natural order, blanks last
    let (ea, eb) = (*a == 0, *b == 0);
    if ea != eb { return if ea { 1 } else { -1 } }
    StrCmpLogicalW(a, b)
}
pub fn cmp_num(a: u32, b: u32) -> i32 {   // ascending, 0 (unknown) last
    if (a == 0) != (b == 0) { return if a == 0 { 1 } else { -1 } }
    cmp3(a, b)
}

unsafe fn sort_view() {
    if G_SORT_KEY == ORDER_DEFAULT {
        if G_SORT_REVERSE { G_VIEW.reverse(); G_VIEW_SORTED = false; }
        return;
    }
    // shortcut: comparisons read the tags directly; very large libraries (100k+) may take a noticeable
    // moment per re-sort; precomputed sort keys would fix that
    let (key, rev) = (G_SORT_KEY, G_SORT_REVERSE);
    let tracks = &lib().tracks;
    sort_ids(&mut G_VIEW, |a, b| {
        let (ma, mb) = (meta_or_empty(a), meta_or_empty(b));
        let mut c = 0;
        match key {
            ORDER_TITLE => c = cmp_text(title_key(a), title_key(b)),
            ORDER_ARTIST => {
                c = cmp_text(ma.artist, mb.artist);
                if c == 0 { c = cmp_num(ma.year as u32, mb.year as u32); }
                if c == 0 { c = cmp_text(ma.album, mb.album); }
                if c == 0 { c = cmp_num(ma.track_no as u32, mb.track_no as u32); }
            }
            ORDER_ALBUM => {
                c = cmp_text(ma.album, mb.album);
                if c == 0 { c = cmp_num(ma.track_no as u32, mb.track_no as u32); }
            }
            ORDER_YEAR => {
                c = cmp_num(ma.year as u32, mb.year as u32);
                if c == 0 { c = cmp_text(ma.artist, mb.artist); }
                if c == 0 { c = cmp_text(ma.album, mb.album); }
                if c == 0 { c = cmp_num(ma.track_no as u32, mb.track_no as u32); }
            }
            ORDER_LENGTH => c = cmp_num(ma.seconds, mb.seconds),
            ORDER_ADDED => {   // newest first
                let (ta, tb) = (tracks[a as usize].added, tracks[b as usize].added);
                c = cmp3(tb, ta);
            }
            _ => {}
        }
        if c == 0 { c = cmp3(a, b); }   // ties: folder order
        if rev { -c } else { c }
    });
    G_VIEW_SORTED = false;
}

// Orders G_GRID_VIEW (albums / artists / playlists) by the current grid tab's key; the "+" tile stays first.
unsafe fn album_added(a: u32) -> u32 {   // newest track's creation time
    let tracks = &lib().tracks;
    G_ALBUMS[a as usize].tracks.iter().map(|&i| tracks[i as usize].added).max().unwrap_or(0)
}
unsafe fn sort_grid_view() {
    let tab = G_LIB_TAB;
    let key = G_GRID_SORT[tab as usize];
    let first = (!G_GRID_VIEW.is_empty() && G_GRID_VIEW[0] == NEW_TILE) as usize;
    if key != ORDER_DEFAULT {
        let mut added: Vec<u32> = Vec::new();   // recently added: per album / artist, computed once
        if key == ORDER_ADDED && tab != TAB_PLAYLISTS {
            if tab == TAB_ALBUMS {
                added = (0..G_ALBUMS.len() as u32).map(|a| album_added(a)).collect();
            } else {
                added = G_ARTISTS.iter().map(|ar| ar.albums.iter().map(|&al| album_added(al)).max().unwrap_or(0)).collect();
            }
        }
        let name = |x: u32| -> *const u16 {
            if tab == TAB_ALBUMS { G_ALBUMS[x as usize].name.ptr() } else if tab == TAB_ARTISTS { G_ARTISTS[x as usize].name.ptr() }
            else { G_PLAYLISTS[x as usize].name.ptr() }
        };
        sort_ids(&mut G_GRID_VIEW[first..], |a, b| {
            if key == ORDER_YEAR && tab == TAB_ALBUMS { return cmp_num(G_ALBUMS[a as usize].year as u32, G_ALBUMS[b as usize].year as u32) }
            if key == ORDER_ADDED && !added.is_empty() { return cmp3(added[b as usize], added[a as usize]) }
            cmp_text(name(a), name(b))
        });
    }
    if G_GRID_REV[tab as usize] { G_GRID_VIEW[first..].reverse(); }
}

// Shuffle play: each row's place comes from a hash of its path and the seed, so rebuilds (search, tags
// arriving, a rescan) keep the same order. A playlist's repeated song keeps its entries' order.
unsafe fn shuffle_view() {
    let n = G_VIEW.len();
    let mut hash = Vec::with_capacity(n);
    for i in 0..n {
        let mut h = G_SHUFFLE_SEED;
        for &c in wslice(path(G_VIEW[i])) { h = (h ^ c as u32).wrapping_mul(16777619); }
        h ^= h >> 16;
        h = h.wrapping_mul(0x7feb352d);
        h ^= h >> 15;
        hash.push(h);
    }
    let mut rows = iota(n);   // by hash; equal hashes keep their order
    sort_ids(&mut rows, |a, b| cmp3(hash[a as usize], hash[b as usize]));
    let view: Vec<u32> = rows.iter().map(|&r| G_VIEW[r as usize]).collect();
    let entry: Vec<i32> = if G_VIEW_ENTRY.is_empty() { Vec::new() } else { rows.iter().map(|&r| G_VIEW_ENTRY[r as usize]).collect() };
    G_VIEW = view;
    G_VIEW_ENTRY = entry;
    G_VIEW_SORTED = false;
}

pub unsafe fn view_pos_of(track: i32) -> i32 {
    if track < 0 { return -1 }
    let t = track as u32;
    if !G_VIEW_SORTED {   // album/artist track order or a user sort: linear search
        return G_VIEW.iter().position(|&v| v == t).map_or(-1, |p| p as i32);
    }
    match G_VIEW.binary_search(&t) { Ok(p) => p as i32, Err(_) => -1 }
}

// Fills G_VIEW (the song list: one album/artist/playlist, or all tracks) through the search filter `q`.
// It stays behind the Library grid, where Next/Previous keep using it.
pub unsafe fn fill_song_view(q: *const u16) {
    // the song Next carries on from (differs from G_CUR while a queued song plays)
    let list_track = if G_LIST_POS >= 0 && (G_LIST_POS as usize) < G_VIEW.len() { G_VIEW[G_LIST_POS as usize] as i32 } else { G_CUR };
    G_VIEW.clear();
    G_VIEW_ENTRY.clear();
    let all = *q == 0;
    if G_OPEN_KIND == OPEN_PLAYLIST {   // the playlist's own order; files no longer in the library are skipped
        if G_OPEN_INDEX >= 0 && (G_OPEN_INDEX as usize) < G_PLAYLISTS.len() {
            let paths = &G_PLAYLISTS[G_OPEN_INDEX as usize].paths;
            for (e, p) in paths.iter().enumerate() {
                let t = find_track(p.ptr());
                if t >= 0 && (all || track_matches(t as u32, q)) { G_VIEW.push(t as u32); G_VIEW_ENTRY.push(e as i32); }
            }
        }
        G_VIEW_SORTED = false;
    } else if G_OPEN_KIND != OPEN_NONE {   // empty until found again (e.g. tags re-read after a rescan)
        let add = |a: &Album| {
            for &i in &a.tracks { if all || track_matches(i, q) { G_VIEW.push(i); } }
        };
        if G_OPEN_INDEX >= 0 && G_OPEN_KIND == OPEN_ALBUM { add(&G_ALBUMS[G_OPEN_INDEX as usize]); }
        if G_OPEN_INDEX >= 0 && G_OPEN_KIND == OPEN_ARTIST {
            for &al in &G_ARTISTS[G_OPEN_INDEX as usize].albums { add(&G_ALBUMS[al as usize]); }   // album by album, oldest first
        }
        G_VIEW_SORTED = false;
    } else {
        let n = ntracks() as u32;
        G_VIEW.reserve(n as usize);
        for i in 0..n { if all || track_matches(i, q) { G_VIEW.push(i); } }
        G_VIEW_SORTED = true;
    }
    if G_SHUFFLED { shuffle_view(); }
    else if G_OPEN_KIND != OPEN_PLAYLIST { sort_view(); }   // a playlist keeps the order you built
    G_CUR_ROW = view_pos_of(G_CUR);                         // rows moved; re-find the playing one
    G_LIST_POS = if list_track == G_CUR { G_CUR_ROW } else { view_pos_of(list_track) };
}

// Fills whichever list is showing (Library grid, or the song list) through the search filter.
pub unsafe fn rebuild_view() {
    let mut q = [0u16; 256];
    GetWindowTextW(G_SEARCH, q.as_mut_ptr(), 256);
    let qp = q.as_ptr();
    let all = q[0] == 0;
    let count;
    if G_LIBRARY_MODE {
        G_GRID_VIEW.clear();
        if G_LIB_TAB == TAB_ALBUMS {
            for a in 0..G_ALBUMS.len() {
                let al = &G_ALBUMS[a];
                if all || !StrStrIW(al.name.ptr(), qp).is_null() || !StrStrIW(al.artist.ptr(), qp).is_null() { G_GRID_VIEW.push(a as u32); }
            }
        } else if G_LIB_TAB == TAB_ARTISTS {
            for a in 0..G_ARTISTS.len() {
                if all || !StrStrIW(G_ARTISTS[a].name.ptr(), qp).is_null() { G_GRID_VIEW.push(a as u32); }
            }
        } else {
            if all { G_GRID_VIEW.push(NEW_TILE); }
            for p in 0..G_PLAYLISTS.len() {
                if all || !StrStrIW(G_PLAYLISTS[p].name.ptr(), qp).is_null() { G_GRID_VIEW.push(p as u32); }
            }
        }
        sort_grid_view();
        count = G_GRID_VIEW.len() as i32;
    } else {
        fill_song_view(qp);
        count = G_VIEW.len() as i32;
    }
    // the list remembers selection by row number, which now points at a different item
    lv_set_item_state(G_LIST, -1, 0, LVIS_SELECTED | LVIS_FOCUSED);
    lv_set_item_count(G_LIST, count);
    InvalidateRect(G_LIST, null(), 0);
    update_status();
}

// The playing song's row in G_VIEW, or -1. Kept by play_row and rebuild_view, so it's O(1); it is a row
// rather than a song because a playlist can hold the same song twice.
pub unsafe fn current_row() -> i32 {
    if G_CUR >= 0 && G_CUR_ROW >= 0 && (G_CUR_ROW as usize) < G_VIEW.len() && G_VIEW[G_CUR_ROW as usize] == G_CUR as u32 { G_CUR_ROW } else { -1 }
}

// A G_GRID_VIEW entry still names an item of the current tab's collection. Rust bounds checks abort
// where the C++ version read stale memory, so painting and lookups skip an entry left over from before
// a rebuild instead.
pub unsafe fn grid_item_ok(v: u32) -> bool {
    match G_LIB_TAB {
        TAB_ALBUMS => (v as usize) < G_ALBUMS.len(),
        TAB_ARTISTS => (v as usize) < G_ARTISTS.len() && !G_ARTISTS[v as usize].albums.is_empty(),
        _ => v == NEW_TILE || (v as usize) < G_PLAYLISTS.len(),
    }
}

pub unsafe fn redraw_row(row: i32) {
    if G_LIBRARY_MODE || row < 0 { return }   // the grid shows albums; G_VIEW still holds the song list behind it
    lv_redraw_items(G_LIST, row, row);
}
