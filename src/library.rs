// The library (one contiguous path pool), the scan thread that builds it and reads tags, the album
// art thread, and the UI-side lookups over them (albums, artists, track text).
#![allow(static_mut_refs)]

use crate::state::*;
use crate::sys::*;
use crate::util::*;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};

#[derive(Clone, Copy)]
pub struct Track {
    pub path: u32,      // offset into pool of the full path (NUL terminated)
    pub dir_off: u16,   // offset (within path) of the parent folder name
    pub name_off: u16,  // offset of the file name
    pub ext_off: u16,   // offset of the '.' before the extension
    pub added: u32,     // file creation time, in minutes since 1601 (for "Recently added")
}

// Tags, read after the scan. The strings live in the library's string blocks (never null; "" when empty).
#[derive(Clone, Copy)]
pub struct Meta {
    pub title: *const u16,
    pub artist: *const u16,
    pub album: *const u16,
    pub album_artist: *const u16,
    pub year: u16,
    pub track_no: u16,
    pub seconds: u32,   // length
}
impl Meta {
    pub const NONE: Meta = Meta {
        title: EMPTY_W.as_ptr(), artist: EMPTY_W.as_ptr(), album: EMPTY_W.as_ptr(), album_artist: EMPTY_W.as_ptr(),
        year: 0, track_no: 0, seconds: 0,
    };
}
#[inline] pub unsafe fn nonempty(p: *const u16) -> bool { *p != 0 }

pub struct Library {
    pub pool: Vec<u16>,
    pub tracks: Vec<Track>,
    pub meta: *mut Meta,           // one per track (null until the scan finishes), written by the scan thread
    pub meta_len: usize,
    pub meta_done: AtomicU32,      // meta[0, meta_done) is complete and safe to read
    pub refs: AtomicI32,           // the UI and the scan thread each hold one
    pub gen: i32,
    // Tag text, written only by the scan thread: fixed blocks, so pointers stay valid as more are added.
    str_blocks: Vec<(*mut u16, usize)>,
    str_next: *mut u16,
    str_left: usize,
    edited: Vec<WS>,               // tag text read again after an edit (UI thread only)
}
unsafe impl Send for Library {}

impl Library {
    pub fn new() -> Library {
        Library { pool: Vec::new(), tracks: Vec::new(), meta: null_mut(), meta_len: 0, meta_done: AtomicU32::new(0),
                  refs: AtomicI32::new(1), gen: 0, str_blocks: Vec::new(), str_next: null_mut(), str_left: 0, edited: Vec::new() }
    }
    unsafe fn alloc_str(&mut self, n: usize) -> *mut u16 {
        if n > self.str_left {
            self.str_left = n.max(16384);
            let block = Box::into_raw(alloc::vec![0u16; self.str_left].into_boxed_slice()) as *mut u16;
            self.str_blocks.push((block, self.str_left));
            self.str_next = block;
        }
        let p = self.str_next;
        self.str_next = self.str_next.add(n);
        self.str_left -= n;
        p
    }
    #[inline] pub fn path(&self, i: u32) -> *const u16 { unsafe { self.pool.as_ptr().add(self.tracks[i as usize].path as usize) } }
    pub fn path_ws(&self, i: u32) -> WS { unsafe { WS::from_ptr(self.path(i)) } }
}
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            if !self.meta.is_null() {
                drop(Box::from_raw(core::ptr::slice_from_raw_parts_mut(self.meta, self.meta_len)));
            }
            for &(p, n) in &self.str_blocks { drop(Box::from_raw(core::ptr::slice_from_raw_parts_mut(p, n))); }
        }
    }
}
pub unsafe fn release_lib(lib: *mut Library) {
    if (*lib).refs.fetch_sub(1, Ordering::AcqRel) == 1 { drop(Box::from_raw(lib)); }
}

pub static mut G_LIB: *mut Library = null_mut();     // set in main before any window exists
pub static LIB_GEN: AtomicI32 = AtomicI32::new(0);   // generation of G_LIB (thumbnail requests carry it)
pub static SCAN_GEN: AtomicI32 = AtomicI32::new(0);

#[inline] pub unsafe fn lib() -> &'static Library { &*G_LIB }
#[inline] pub unsafe fn ntracks() -> usize { lib().tracks.len() }
#[inline] pub unsafe fn track(i: u32) -> Track { lib().tracks[i as usize] }
#[inline] pub unsafe fn path(i: u32) -> *const u16 { lib().path(i) }

pub unsafe fn meta_of(i: u32) -> Option<&'static Meta> {
    let l = &*G_LIB;
    if !l.meta.is_null() && i < l.meta_done.load(Ordering::Acquire) { Some(&*l.meta.add(i as usize)) } else { None }
}
/// Meta of a track whose tags are known to be read (i < meta_done).
#[inline] pub unsafe fn meta_at(i: u32) -> &'static Meta { &*(*G_LIB).meta.add(i as usize) }
pub unsafe fn meta_or_empty(i: u32) -> &'static Meta {
    static NONE: Meta = Meta::NONE;
    meta_of(i).unwrap_or(&NONE)
}
unsafe impl Sync for Meta {}

fn is_audio_ext(e: &[u16]) -> bool {   // the extension after the '.', compared case-insensitively
    const EXTS: [&str; 12] = ["mp3", "flac", "wav", "m4a", "aac", "wma", "aif", "aiff", "ogg", "opus", "mp2", "ac3"];
    if e.len() < 2 || e.len() > 4 { return false }
    'next: for x in EXTS {
        if x.len() != e.len() { continue }
        for (a, b) in x.bytes().zip(e.iter()) {
            let c = *b;
            let c = if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c };
            if c != a as u16 { continue 'next }
        }
        return true;
    }
    false
}

// Folders a scan never enters (only below a chosen folder, never the folder itself): Windows and
// program files are full of system and game sound effects, not music. Matters most for the
// whole-drive scan on first launch. System names count only on a drive root (C:\Windows), so an
// album folder called "Recovery" still gets scanned; AppData sits under every user folder.
pub unsafe fn is_skipped_dir(name: *const u16, on_drive_root: bool) -> bool {
    if ieq(name, w!("AppData").as_ptr()) { return true }
    if !on_drive_root { return false }
    let skip: [&[u16]; 9] = [w!("Windows"), w!("Windows.old"), w!("Program Files"), w!("Program Files (x86)"),
                             w!("ProgramData"), w!("$Recycle.Bin"), w!("$WinREAgent"), w!("Recovery"), w!("PerfLogs")];
    skip.iter().any(|s| ieq(name, s.as_ptr()))
}

// Tag strings repeat a lot (artist, album on every track): each distinct one is stored once in the
// library's string blocks. Scan thread only; the map is dropped when tag reading ends.
struct Interner {
    lib: *mut Library,
    strs: Vec<(*const u16, usize)>,   // each distinct string, stored once in the library
    index: HashIndex,                 // over strs
}
impl Interner {
    unsafe fn add(&mut self, s: *const u16) -> *const u16 {
        let n = wlen(s);
        if n == 0 { return EMPTY_W.as_ptr() }
        let v = core::slice::from_raw_parts(s, n);
        let strs = &self.strs;
        let slot = self.index.find(hash_text(v), |id| {
            let (p, l) = strs[id as usize];
            core::slice::from_raw_parts(p, l) == v
        });
        let id = self.index.slots[slot];
        if id != EMPTY { return self.strs[id as usize].0 }
        let p = (*self.lib).alloc_str(n + 1);
        core::ptr::copy_nonoverlapping(s, p, n + 1);
        self.index.slots[slot] = self.strs.len() as u32;
        self.strs.push((p, n));
        let strs = &self.strs;
        self.index.added(|id| { let (p, l) = strs[id as usize]; hash_text(core::slice::from_raw_parts(p, l)) });
        p
    }
}

// `store` keeps a copy of a string for the library's lifetime.
unsafe fn read_meta(path: *const u16, m: &mut Meta, store: &mut dyn FnMut(*const u16) -> *const u16) {
    let mut ps: *mut c_void = null_mut();
    if !succeeded(SHGetPropertyStoreFromParsingName(path, null_mut(), GPS_DEFAULT, &IID_IPROPERTY_STORE, &mut ps)) { return }
    let mut v = PROPVARIANT::default();
    let mut str = |key: &PROPERTYKEY, out: &mut *const u16| {
        let mut v = PROPVARIANT::default();
        if succeeded(ps_get_value(ps, key, &mut v)) && v.vt != VT_EMPTY {
            let mut s: *mut u16 = null_mut();   // joins multi-value fields (several artists) with "; "
            if succeeded(PropVariantToStringAlloc(&v, &mut s)) { *out = store(s); CoTaskMemFree(s as *mut c_void); }
        }
        PropVariantClear(&mut v);
    };
    str(&PKEY_TITLE, &mut m.title);
    str(&PKEY_MUSIC_ARTIST, &mut m.artist);
    str(&PKEY_MUSIC_ALBUM_ARTIST, &mut m.album_artist);
    if !nonempty(m.artist) { m.artist = m.album_artist; }
    str(&PKEY_MUSIC_ALBUM_TITLE, &mut m.album);
    let num = |key: &PROPERTYKEY| -> u16 {
        let mut v = PROPVARIANT::default();
        let mut out = 0;
        if succeeded(ps_get_value(ps, key, &mut v)) && v.vt == VT_UI4 && (v.data[0] as u32) < 10000 { out = v.data[0] as u32 as u16; }
        PropVariantClear(&mut v);
        out
    };
    m.year = num(&PKEY_MEDIA_YEAR);
    m.track_no = num(&PKEY_MUSIC_TRACK_NUMBER);
    if succeeded(ps_get_value(ps, &PKEY_MEDIA_DURATION, &mut v)) && v.vt == VT_UI8 {   // 100 ns units
        m.seconds = (v.data[0] / 10_000_000) as u32;
    }
    PropVariantClear(&mut v);
    com_release(ps);
}

// Reads one track's tags again after they were edited (UI thread). Entries below meta_done are the UI
// thread's to change; a later one is still to be read by the scan thread.
pub unsafe fn reread_meta(i: u32) {
    if meta_of(i).is_none() { return }
    let mut m = Meta::NONE;
    read_meta(path(i), &mut m, &mut |s| { (*G_LIB).edited.push(WS::from_ptr(s)); (*G_LIB).edited.last().unwrap().ptr() });
    *(*G_LIB).meta.add(i as usize) = m;
}

pub struct ScanJob {
    pub hwnd: HWND,
    pub gen: i32,
    pub roots: Vec<WS>,
}

// Walks the folders, hands the sorted library to the UI, then fills in tags in the background.
pub unsafe extern "system" fn scan_thread(param: *mut c_void) -> u32 {
    let job = Box::from_raw(param as *mut ScanJob);
    let mut lib = Box::new(Library::new());
    lib.pool.reserve(1 << 20);
    lib.tracks.reserve(4096);

    let mut stack: Vec<Vec<u16>> = job.roots.iter().rev().map(|r| r.s().to_vec()).collect();
    let mut fd: WIN32_FIND_DATAW = core::mem::zeroed();
    let mut last_report = 0usize;
    let mut cancelled = false;

    while !stack.is_empty() {
        if job.gen != SCAN_GEN.load(Ordering::Relaxed) { cancelled = true; break }
        let mut pat = stack.pop().unwrap();
        if pat.is_empty() { continue }
        if *pat.last().unwrap() != b'\\' as u16 { pat.push(b'\\' as u16); }
        let base = pat.len();
        pat.push(b'*' as u16);
        pat.push(0);

        let h = FindFirstFileExW(pat.as_ptr(), FIND_EX_INFO_BASIC, &mut fd, FIND_EX_SEARCH_NAME_MATCH, null_mut(), FIND_FIRST_EX_LARGE_FETCH);
        if h == INVALID_HANDLE_VALUE { continue }

        // locate the parent folder name once per directory
        let mut dir_off = 0usize;
        if base >= 2 {
            let mut i = base - 1;
            while i > 0 {
                i -= 1;
                if pat[i] == b'\\' as u16 { dir_off = i + 1; break }
            }
        }

        let on_drive_root = base == 3 && pat[1] == b':' as u16;   // pat is "X:\*"
        let first_sub = stack.len();
        loop {
            let n = &fd.cFileName;
            let nlen = n.iter().position(|&c| c == 0).unwrap_or(n.len());
            let name = &n[..nlen];
            if fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
                let dots = name == [b'.' as u16] || name == [b'.' as u16, b'.' as u16];
                if !dots && fd.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_SYSTEM) == 0
                    && !is_skipped_dir(n.as_ptr(), on_drive_root) {
                    let mut sub = Vec::with_capacity(base + nlen + 2);
                    sub.extend_from_slice(&pat[..base]);
                    sub.extend_from_slice(name);
                    stack.push(sub);
                }
            } else if let Some(dot) = name.iter().rposition(|&c| c == b'.' as u16) {
                if dot != 0 && is_audio_ext(&name[dot + 1..]) && base + nlen < 0xFFFF {
                    let ft = (fd.ftCreationTime.dwHighDateTime as u64) << 32 | fd.ftCreationTime.dwLowDateTime as u64;
                    lib.tracks.push(Track {
                        path: lib.pool.len() as u32,
                        dir_off: dir_off as u16,
                        name_off: base as u16,
                        ext_off: (base + dot) as u16,
                        added: (ft / (10_000_000 * 60)) as u32,
                    });
                    lib.pool.extend_from_slice(&pat[..base]);
                    lib.pool.extend_from_slice(name);
                    lib.pool.push(0);
                }
            }
            if FindNextFileW(h, &mut fd) == 0 { break }
        }
        FindClose(h);

        // visit sub-directories in alphabetical order (stack is LIFO)
        stack[first_sub..].reverse();

        if lib.tracks.len() - last_report >= 1000 {
            last_report = lib.tracks.len();
            PostMessageW(job.hwnd, WM_APP_SCANPROG, job.gen as u32 as usize, last_report as isize);
        }
    }
    if cancelled { return 0 }

    {
        let pool = lib.pool.as_ptr();
        let tracks = &lib.tracks;
        let mut order = iota(tracks.len());
        sort_ids(&mut order, |a, b| StrCmpLogicalW(pool.add(tracks[a as usize].path as usize), pool.add(tracks[b as usize].path as usize)));
        let l = &mut *lib;
        permute(&mut l.tracks, &mut order);   // in place: no second copy of a big library's track list
    }
    {   // drop duplicates (overlapping folders): keep the first of each run of equal paths
        let pool = lib.pool.as_ptr();
        let l = &mut *lib;
        let mut w = 0usize;
        for r in 0..l.tracks.len() {
            if w == 0 || _wcsicmp(pool.add(l.tracks[w - 1].path as usize), pool.add(l.tracks[r].path as usize)) != 0 {
                l.tracks[w] = l.tracks[r];
                w += 1;
            }
        }
        l.tracks.truncate(w);
    }
    // the 2 MB pool reserve (and vector growth slack) would otherwise stay allocated for the library's life
    lib.pool.shrink_to_fit();
    lib.tracks.shrink_to_fit();

    let n = lib.tracks.len();
    lib.meta = Box::into_raw(alloc::vec![Meta::NONE; n].into_boxed_slice()) as *mut Meta;
    lib.meta_len = n;
    lib.gen = job.gen;
    lib.refs.store(2, Ordering::Relaxed);
    let lib = Box::into_raw(lib);
    if PostMessageW(job.hwnd, WM_APP_SCANDONE, job.gen as u32 as usize, lib as isize) == 0 {
        drop(Box::from_raw(lib));
        return 0;
    }

    // The list is already usable; tags arrive in order and the UI repaints as batches land.
    CoInitializeEx(null_mut(), COINIT_MULTITHREADED);
    let mut ip = Interner { lib, strs: Vec::new(), index: HashIndex::new() };
    let mut i = 0usize;
    while i < n && job.gen == SCAN_GEN.load(Ordering::Relaxed) {
        let mut m = Meta::NONE;
        read_meta((*lib).path(i as u32), &mut m, &mut |s| ip.add(s));
        *(*lib).meta.add(i) = m;
        (*lib).meta_done.store(i as u32 + 1, Ordering::Release);
        if (i + 1) % 64 == 0 || i + 1 == n { PostMessageW(job.hwnd, WM_APP_META, job.gen as u32 as usize, (i + 1) as isize); }
        i += 1;
    }
    drop(ip);
    CoUninitialize();
    release_lib(lib);
    0
}

// ---------------------------------------------------------------------------
// Album art: a worker thread asks Windows' thumbnail providers for the embedded cover of rows that
// are on screen. Newest requests first, so fast scrolling stays snappy.
// Cache key = track * 2 + (1 for the large album-grid size, 0 for the small row size).
// ---------------------------------------------------------------------------
pub struct ThumbReq { pub key: u32, pub gen: i32, pub size: i32, pub path: WS }
pub struct ThumbResult { pub key: u32, pub gen: i32, pub bmp: HBITMAP }
#[derive(Clone, Copy)]
pub struct Thumb { pub key: u32, pub bmp: HBITMAP }   // bmp 0 = pending or no art

pub static mut G_THUMB_LOCK: SRWLOCK = SRWLOCK { ptr: null_mut() };
pub static mut G_THUMB_QUEUE: Vec<ThumbReq> = Vec::new();   // guarded by G_THUMB_LOCK
pub static mut G_THUMB_WAKE: HANDLE = 0;
pub static mut G_THUMBS: Vec<Thumb> = Vec::new();           // UI thread only, any order
pub static mut G_THUMB_INDEX: HashIndex = HashIndex::new(); // key -> index in G_THUMBS
pub static mut G_THUMB_BYTES: usize = 0;                    // pixel memory held by G_THUMBS

unsafe fn thumb_slot(key: u32) -> usize { G_THUMB_INDEX.find(hash_id(key), |id| G_THUMBS[id as usize].key == key) }
pub unsafe fn find_thumb(key: u32) -> Option<usize> {
    let id = G_THUMB_INDEX.slots.get(thumb_slot(key)).copied().unwrap_or(EMPTY);
    if id == EMPTY { None } else { Some(id as usize) }
}
unsafe fn erase_thumb(key: u32) {
    let slot = thumb_slot(key);
    let id = G_THUMB_INDEX.slots[slot];
    if id == EMPTY { return }
    G_THUMB_INDEX.erase(slot, |i| hash_id(G_THUMBS[i as usize].key));
    if id as usize + 1 != G_THUMBS.len() {   // the last entry fills the hole
        G_THUMBS[id as usize] = *G_THUMBS.last().unwrap();
        let s = thumb_slot(G_THUMBS[id as usize].key);
        G_THUMB_INDEX.slots[s] = id;
    }
    G_THUMBS.pop();
}

pub unsafe fn lock_thumbs() { AcquireSRWLockExclusive(&raw mut G_THUMB_LOCK) }
pub unsafe fn unlock_thumbs() { ReleaseSRWLockExclusive(&raw mut G_THUMB_LOCK) }

pub unsafe extern "system" fn thumb_thread(_: *mut c_void) -> u32 {
    CoInitializeEx(null_mut(), COINIT_MULTITHREADED);
    loop {
        WaitForSingleObject(G_THUMB_WAKE, INFINITE);
        loop {
            lock_thumbs();
            let req = G_THUMB_QUEUE.pop();
            unlock_thumbs();
            let Some(req) = req else { break };
            if req.gen != LIB_GEN.load(Ordering::Relaxed) { continue }

            let mut bmp: HBITMAP = 0;
            let mut f: *mut c_void = null_mut();
            if succeeded(SHCreateItemFromParsingName(req.path.ptr(), null_mut(), &IID_ISHELL_ITEM_IMAGE_FACTORY, &mut f)) {
                if !succeeded(sif_get_image(f, SIZE { cx: req.size, cy: req.size }, SIIGBF_THUMBNAILONLY, &mut bmp)) { bmp = 0; }
                com_release(f);
            }
            let r = Box::into_raw(Box::new(ThumbResult { key: req.key, gen: req.gen, bmp }));
            if PostMessageW(G_HWND, WM_APP_THUMB, 0, r as isize) == 0 {
                if bmp != 0 { DeleteObject(bmp); }
                drop(Box::from_raw(r));
            }
        }
    }
}

pub fn thumb_size() -> i32 { s(32) }
pub fn cover_size() -> i32 { s(150) }   // album grid

pub unsafe fn clear_thumbs() {
    lock_thumbs();
    G_THUMB_QUEUE.clear();
    unlock_thumbs();
    for t in G_THUMBS.iter() { if t.bmp != 0 { DeleteObject(t.bmp); } }
    G_THUMBS.clear();
    G_THUMB_INDEX.clear();
    G_THUMB_BYTES = 0;
}

pub unsafe fn request_thumb(key: u32) {
    // shortcut: whole cache is dropped past 400 covers or 32 MB of pixels (grid covers are ~90 KB each
    // at 100% scaling, ~200 KB at 150%; a screenful stays far below the budget, so this can't thrash);
    // an LRU would be needed for huge visible churn
    if G_THUMBS.len() > 400 || G_THUMB_BYTES > (32 << 20) { clear_thumbs(); }
    let slot = thumb_slot(key);   // only asked for keys it doesn't have
    G_THUMB_INDEX.slots[slot] = G_THUMBS.len() as u32;
    G_THUMBS.push(Thumb { key, bmp: 0 });
    G_THUMB_INDEX.added(|i| hash_id(G_THUMBS[i as usize].key));
    let req = ThumbReq { key, gen: LIB_GEN.load(Ordering::Relaxed), size: if key & 1 != 0 { cover_size() } else { thumb_size() },
                         path: lib().path_ws(key >> 1) };
    lock_thumbs();
    G_THUMB_QUEUE.push(req);
    if G_THUMB_QUEUE.len() > 48 {   // rows scrolled away: forget them so they are asked for again later
        let drop_n = G_THUMB_QUEUE.len() - 48;
        for k in 0..drop_n { erase_thumb(G_THUMB_QUEUE[k].key); }
        G_THUMB_QUEUE.drain(..drop_n);
    }
    unlock_thumbs();
    SetEvent(G_THUMB_WAKE);
}

// ---------------------------------------------------------------------------
// Track text
// ---------------------------------------------------------------------------
pub unsafe fn track_title(i: u32) -> &'static [u16] {   // file name without extension
    let t = track(i);
    let p = path(i);
    core::slice::from_raw_parts(p.add(t.name_off as usize), (t.ext_off - t.name_off) as usize)
}
pub unsafe fn track_folder(i: u32) -> &'static [u16] {   // parent folder name
    let t = track(i);
    let p = path(i);
    let mut n = t.name_off as usize - t.dir_off as usize;
    if n > 0 && *p.add(t.dir_off as usize + n - 1) == b'\\' as u16 { n -= 1; }
    core::slice::from_raw_parts(p.add(t.dir_off as usize), n)
}
pub unsafe fn display_title(i: u32) -> &'static [u16] {   // tag title, else file name
    match meta_of(i) { Some(m) if nonempty(m.title) => wslice(m.title), _ => track_title(i) }
}
pub unsafe fn display_sub(i: u32) -> &'static [u16] {     // artist tag, else the folder name
    match meta_of(i) { Some(m) if nonempty(m.artist) => wslice(m.artist), _ => track_folder(i) }
}
/// The same into a fixed buffer (as the C++ version's 260-char buffers did), NUL-terminated.
pub fn cap260(s: &[u16]) -> WS { WS::from_wide(&s[..s.len().min(259)]) }
pub fn plural(n: usize) -> &'static str { if n == 1 { "" } else { "s" } }

// Index of the track with this path in the current library, or -1 (tracks are sorted by path).
pub unsafe fn find_track(p: *const u16) -> i32 {
    let l = lib();
    let pool = l.pool.as_ptr();
    let (mut lo, mut hi) = (0usize, l.tracks.len());
    while lo < hi {   // lower_bound by StrCmpLogicalW
        let mid = (lo + hi) / 2;
        if StrCmpLogicalW(pool.add(l.tracks[mid].path as usize), p) < 0 { lo = mid + 1 } else { hi = mid }
    }
    if lo < l.tracks.len() && ieq(pool.add(l.tracks[lo].path as usize), p) { lo as i32 } else { -1 }
}

// Index of the album (by key) or artist (by name, case-insensitively) in G_ALBUMS / G_ARTISTS, or -1.
pub unsafe fn find_open_index(kind: i32, key: &WS) -> i32 {
    if kind == OPEN_ALBUM {
        if let Some(i) = G_ALBUMS.iter().position(|a| a.key == *key) { return i as i32 }
    } else if kind == OPEN_ARTIST {
        if let Some(i) = G_ARTISTS.iter().position(|a| ieq(a.name.ptr(), key.ptr())) { return i as i32 }
    }
    -1
}

// Groups every track whose tags are read into albums, sorted by artist, year, then name.
// Runs on the UI thread: when the grid opens, and as tag reading progresses.
pub unsafe fn build_albums() {
    G_ALBUMS.clear();
    let mut by_key = HashIndex::new();   // over G_ALBUMS
    let l = lib();
    let done = if l.meta.is_null() { 0 } else { l.meta_done.load(Ordering::Acquire) };
    G_ALBUMS_AT = done;
    let mut key: Vec<u16> = Vec::new();
    for i in 0..done {
        let m = meta_at(i);
        let t = l.tracks[i as usize];
        let name: &[u16] = if nonempty(m.album) { wslice(m.album) } else { let f = track_folder(i); &f[..f.len().min(259)] };
        key.clear();
        key.extend_from_slice(core::slice::from_raw_parts(l.path(i), t.name_off as usize));   // folder path incl. '\'
        let key_len = key.len();
        key.extend_from_slice(name);
        CharLowerBuffW(key.as_mut_ptr().add(key_len), (key.len() - key_len) as u32);
        let slot = by_key.find(hash_text(&key), |id| G_ALBUMS[id as usize].key.s() == &key[..]);
        let mut index = by_key.slots[slot];
        if index == EMPTY {
            index = G_ALBUMS.len() as u32;
            by_key.slots[slot] = index;
            G_ALBUMS.push(Album {
                key: WS::from_wide(&key),
                name: WS::from_wide(name),
                artist: WS::from_ptr(if nonempty(m.album_artist) { m.album_artist } else { m.artist }),
                tracks: Vec::new(),
                year: 0,
            });
            by_key.added(|id| hash_text(G_ALBUMS[id as usize].key.s()));
        }
        let a = &mut G_ALBUMS[index as usize];
        a.year = a.year.max(m.year);
        a.tracks.push(i);
    }
    for a in G_ALBUMS.iter_mut() {
        // No album-artist tag: use the artist on most of its tracks (featured artists on a few tracks
        // don't count); only when no artist has at least half is it shown as a compilation.
        if !nonempty(meta_at(a.tracks[0]).album_artist) {
            let mut counts: Vec<(*const u16, i32)> = Vec::new();
            for &t in &a.tracks {
                let ar = meta_at(t).artist;
                match counts.iter_mut().find(|p| ieq(p.0, ar)) {
                    Some(c) => c.1 += 1,
                    None => counts.push((ar, 1)),
                }
            }
            // max_element: the first of the largest counts
            let mut best = 0;
            for k in 1..counts.len() { if counts[best].1 < counts[k].1 { best = k; } }
            a.artist = if counts[best].1 * 2 >= a.tracks.len() as i32 { WS::from_ptr(counts[best].0) } else { WS::from_str("Various Artists") };
        }
        // track-number order; untagged numbers go last, in file order
        sort_ids(&mut a.tracks, |x, y| {
            let (nx, ny) = (meta_at(x).track_no, meta_at(y).track_no);
            cmp3(if nx != 0 { nx as u32 } else { 0xFFFF }, if ny != 0 { ny as u32 } else { 0xFFFF })
        });
    }
    {   // by artist, year, name
        let mut order = iota(G_ALBUMS.len());
        let albums = &G_ALBUMS;
        sort_ids(&mut order, |x, y| {
            let (a, b) = (&albums[x as usize], &albums[y as usize]);
            let mut c = StrCmpLogicalW(a.artist.ptr(), b.artist.ptr());
            if c == 0 { c = cmp3(a.year as u32, b.year as u32); }
            if c == 0 { c = StrCmpLogicalW(a.name.ptr(), b.name.ptr()); }
            c
        });
        permute(&mut G_ALBUMS, &mut order);
    }
    // albums are sorted by artist, so each artist is one consecutive run (names compared case-insensitively)
    G_ARTISTS.clear();
    for i in 0..G_ALBUMS.len() {
        let same = match G_ARTISTS.last() { Some(ar) => ieq(ar.name.ptr(), G_ALBUMS[i].artist.ptr()), None => false };
        if !same { G_ARTISTS.push(Artist { name: G_ALBUMS[i].artist.clone(), albums: Vec::new() }); }
        G_ARTISTS.last_mut().unwrap().albums.push(i as u32);
    }
    // find the open album / artist again (indices change on every rebuild; playlists don't)
    if G_OPEN_KIND == OPEN_ALBUM || G_OPEN_KIND == OPEN_ARTIST { G_OPEN_INDEX = find_open_index(G_OPEN_KIND, &G_OPEN_KEY); }
}
