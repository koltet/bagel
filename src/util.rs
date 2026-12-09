// Runtime glue for a no_std program (allocator, panic), wide strings, and the shared algorithms:
// one stable merge sort over u32 ids (SortIds in the C++ version), in-place permutation, and the
// open-addressing HashIndex behind every lookup table.

use crate::sys::*;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::c_void;

// ---- allocator: the CRT heap, as operator new/delete were in the C++ version ----
pub struct CrtAlloc;
unsafe impl GlobalAlloc for CrtAlloc {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.align() > 16 { abort() }   // malloc aligns to 16 on x64; nothing in Bagel asks for more
        malloc(l.size().max(1)) as *mut u8
    }
    #[inline]
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if l.align() > 16 { abort() }
        calloc(1, l.size().max(1)) as *mut u8
    }
    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, _: Layout) { free(p as *mut c_void) }
    #[inline]
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if l.align() > 16 { abort() }
        realloc(p as *mut c_void, n.max(1)) as *mut u8
    }
}

// Out of memory or a broken invariant: end the process, as the C++ build's abort() did.
#[cfg(not(test))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { unsafe { abort() } }

// ---- compile-time UTF-16 literals: w!("text") is a NUL-terminated &'static [u16; N] ----
pub const fn utf8_at(b: &[u8], i: usize) -> (u32, usize) {
    let c = b[i] as u32;
    if c < 0x80 { (c, 1) }
    else if c < 0xE0 { (((c & 0x1F) << 6) | (b[i + 1] as u32 & 0x3F), 2) }
    else if c < 0xF0 { (((c & 0x0F) << 12) | ((b[i + 1] as u32 & 0x3F) << 6) | (b[i + 2] as u32 & 0x3F), 3) }
    else { (((c & 0x07) << 18) | ((b[i + 1] as u32 & 0x3F) << 12) | ((b[i + 2] as u32 & 0x3F) << 6) | (b[i + 3] as u32 & 0x3F), 4) }
}
pub const fn utf16_len(s: &str) -> usize {
    let b = s.as_bytes();
    let (mut i, mut n) = (0, 0);
    while i < b.len() {
        let (cp, len) = utf8_at(b, i);
        n += if cp >= 0x10000 { 2 } else { 1 };
        i += len;
    }
    n
}
pub const fn utf16_arr<const N: usize>(s: &str) -> [u16; N] {
    let b = s.as_bytes();
    let mut out = [0u16; N];
    let (mut i, mut o) = (0, 0);
    while i < b.len() {
        let (cp, len) = utf8_at(b, i);
        if cp >= 0x10000 {
            let v = cp - 0x10000;
            out[o] = 0xD800 + (v >> 10) as u16;
            out[o + 1] = 0xDC00 + (v & 0x3FF) as u16;
            o += 2;
        } else {
            out[o] = cp as u16;
            o += 1;
        }
        i += len;
    }
    out
}
macro_rules! w {
    ($s:expr) => {{
        const S: &str = $s;
        const N: usize = $crate::util::utf16_len(S) + 1;
        static A: [u16; N] = $crate::util::utf16_arr::<N>(S);
        &A
    }};
}
pub(crate) use w;

pub static EMPTY_W: [u16; 1] = [0];

// ---- WS: an owned UTF-16 string, kept NUL-terminated so it can go straight to the API ----
// An empty Vec also means "" (so WS::new() is const and statics need no initializer).
#[derive(Clone, Default)]
pub struct WS(Vec<u16>);

impl PartialEq for WS { fn eq(&self, o: &WS) -> bool { self.s() == o.s() } }
impl Eq for WS {}

impl WS {
    pub const fn new() -> WS { WS(Vec::new()) }
    pub fn from_str(s: &str) -> WS { let mut w = WS::new(); w.a(s); w }
    pub fn from_wide(s: &[u16]) -> WS {
        let mut v = Vec::with_capacity(s.len() + 1);
        v.extend_from_slice(s);
        v.push(0);
        WS(v)
    }
    pub fn lit(s: &[u16]) -> WS { WS::from_wide(&s[..s.len().saturating_sub(1)]) }   // from w!()
    pub unsafe fn from_ptr(p: *const u16) -> WS {
        if p.is_null() { return WS::new() }
        WS::from_wide(core::slice::from_raw_parts(p, wcslen(p)))
    }
    #[inline] pub fn s(&self) -> &[u16] { if self.0.is_empty() { &[] } else { &self.0[..self.0.len() - 1] } }
    #[inline] pub fn ptr(&self) -> *const u16 { if self.0.is_empty() { EMPTY_W.as_ptr() } else { self.0.as_ptr() } }
    #[inline] pub fn len(&self) -> usize { self.0.len().saturating_sub(1) }
    #[inline] pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn clear(&mut self) { self.0.clear() }
    fn open(&mut self) { if self.0.is_empty() { self.0.push(0) } self.0.pop(); }
    pub fn w(&mut self, s: &[u16]) -> &mut WS { self.open(); self.0.extend_from_slice(s); self.0.push(0); self }
    pub fn ws(&mut self, s: &WS) -> &mut WS { let t = s.s(); self.open(); self.0.extend_from_slice(t); self.0.push(0); self }
    pub fn ch(&mut self, c: u16) -> &mut WS { self.open(); self.0.push(c); self.0.push(0); self }
    pub fn a(&mut self, s: &str) -> &mut WS { self.open(); self.0.extend(s.encode_utf16()); self.0.push(0); self }
    pub fn n(&mut self, v: i64) -> &mut WS {
        let mut buf = [0u16; 24];
        let k = fmt_i64(v, &mut buf);
        self.w(&buf[..k])
    }
    pub fn n2(&mut self, v: i64) -> &mut WS { if (0..10).contains(&v) { self.ch(b'0' as u16); } self.n(v) }   // %02d
    pub fn truncate(&mut self, n: usize) { if n < self.len() { self.0.truncate(n); self.0.push(0); } }
    pub fn pop(&mut self) { let n = self.len(); if n > 0 { self.truncate(n - 1) } }
    pub fn last(&self) -> u16 { *self.s().last().unwrap_or(&0) }
    pub fn find(&self, needle: &[u16]) -> Option<usize> {
        let s = self.s();
        if needle.is_empty() || needle.len() > s.len() { return None }
        (0..=s.len() - needle.len()).find(|&i| &s[i..i + needle.len()] == needle)
    }
    pub fn starts_with(&self, p: &str) -> bool {
        let s = self.s();
        let mut i = 0;
        for c in p.encode_utf16() {
            if i >= s.len() || s[i] != c { return false }
            i += 1;
        }
        true
    }
}

pub fn fmt_i64(v: i64, buf: &mut [u16; 24]) -> usize {
    let mut tmp = [0u16; 24];
    let (mut n, mut u) = (0, v.unsigned_abs());
    loop {
        tmp[n] = b'0' as u16 + (u % 10) as u16;
        n += 1;
        u /= 10;
        if u == 0 { break }
    }
    let mut k = 0;
    if v < 0 { buf[0] = b'-' as u16; k = 1; }
    for i in (0..n).rev() { buf[k] = tmp[i]; k += 1; }
    k
}

// ---- small wide-string helpers ----
#[inline] pub unsafe fn wlen(p: *const u16) -> usize { wcslen(p) }
#[inline] pub unsafe fn wslice<'a>(p: *const u16) -> &'a [u16] { core::slice::from_raw_parts(p, wcslen(p)) }
#[inline] pub unsafe fn icmp(a: *const u16, b: *const u16) -> i32 { _wcsicmp(a, b) }
#[inline] pub unsafe fn ieq(a: *const u16, b: *const u16) -> bool { _wcsicmp(a, b) == 0 }
/// Copies `src` (NUL-terminated) into a buffer of `cap` u16s, truncating (lstrcpynW).
pub unsafe fn wcopy(dst: *mut u16, cap: i32, src: &[u16]) {
    if cap <= 0 { return }
    let n = src.len().min(cap as usize - 1);
    core::ptr::copy_nonoverlapping(src.as_ptr(), dst, n);
    *dst.add(n) = 0;
}
/// Parses a leading (optionally signed) decimal integer like _wtoi; stops at the first non-digit.
pub fn wtoi(s: &[u16]) -> i32 {
    let mut i = 0;
    while i < s.len() && (s[i] == b' ' as u16 || s[i] == b'\t' as u16) { i += 1 }
    let mut neg = false;
    if i < s.len() && (s[i] == b'-' as u16 || s[i] == b'+' as u16) { neg = s[i] == b'-' as u16; i += 1 }
    let mut v: i64 = 0;
    while i < s.len() && (b'0' as u16..=b'9' as u16).contains(&s[i]) {
        v = (v * 10 + (s[i] - b'0' as u16) as i64).min(i32::MAX as i64 + 1);
        i += 1;
    }
    let v = if neg { -v } else { v };
    v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}
#[inline] pub fn clampi(v: i32, lo: i32, hi: i32) -> i32 { if v < lo { lo } else if v > hi { hi } else { v } }
#[inline] pub fn absf(x: f32) -> f32 { if x < 0.0 { -x } else { x } }
#[inline] pub fn absd(x: f64) -> f64 { if x < 0.0 { -x } else { x } }
#[inline] pub fn clampf(v: f32, lo: f32, hi: f32) -> f32 { if v < lo { lo } else if v > hi { hi } else { v } }

// ---- sorting: every list is sorted as u32 ids by sort_ids ----
// One stable merge sort, called through a trait object so there is a single copy of it. It also makes
// fewer comparisons than an introsort, which is what counts with StrCmpLogicalW. `cmp` returns <0 / 0 / >0;
// equal ids keep their order.
fn merge_sort_ids(v: &mut [u32], tmp: &mut [u32], cmp: &mut dyn FnMut(u32, u32) -> i32) {
    let n = v.len();
    if n <= 12 {   // short runs: insertion sort
        for i in 1..n {
            let x = v[i];
            let mut j = i;
            while j > 0 && cmp(v[j - 1], x) > 0 { v[j] = v[j - 1]; j -= 1; }
            v[j] = x;
        }
        return;
    }
    let h = n / 2;
    merge_sort_ids(&mut v[..h], tmp, cmp);
    merge_sort_ids(&mut v[h..], tmp, cmp);
    if cmp(v[h - 1], v[h]) <= 0 { return }   // halves already in order (common for re-sorts)
    tmp[..h].copy_from_slice(&v[..h]);
    let (mut i, mut j, mut k) = (0, h, 0);
    while i < h && j < n {
        if cmp(v[j], tmp[i]) < 0 { v[k] = v[j]; j += 1; } else { v[k] = tmp[i]; i += 1; }
        k += 1;
    }
    while i < h { v[k] = tmp[i]; i += 1; k += 1; }
}
pub fn sort_ids(v: &mut [u32], mut cmp: impl FnMut(u32, u32) -> i32) {
    let mut tmp = alloc::vec![0u32; v.len() / 2 + 1];
    merge_sort_ids(v, &mut tmp, &mut cmp);
}
pub fn iota(n: usize) -> Vec<u32> { (0..n as u32).collect() }
#[inline] pub fn cmp3(a: u32, b: u32) -> i32 { if a < b { -1 } else if a > b { 1 } else { 0 } }

/// Reorders v in place so that v[i] becomes the old v[order[i]] (order from sort_ids; it is used up).
pub fn permute<T>(v: &mut [T], order: &mut [u32]) {
    for i in 0..order.len() {
        if order[i] as usize == i { continue }
        let mut j = i;   // walk the cycle through i; the element carried along ends where the cycle closes
        loop {
            let next = order[j] as usize;
            order[j] = j as u32;
            if next == i { break }
            v.swap(j, next);
            j = next;
        }
    }
}

// ---- HashIndex: open addressing over u32 ids (linear probing, at most half full); the caller hashes,
// compares and keeps the items. find() returns a slot index: slots[slot] is the id, or EMPTY (to add it,
// store its id there, then call added()).
pub const EMPTY: u32 = u32::MAX;
#[derive(Default)]
pub struct HashIndex { pub slots: Vec<u32>, pub used: u32 }

impl HashIndex {
    pub const fn new() -> HashIndex { HashIndex { slots: Vec::new(), used: 0 } }
    pub fn find(&mut self, h: u32, mut is: impl FnMut(u32) -> bool) -> usize {
        if self.slots.is_empty() { self.slots = alloc::vec![EMPTY; 64]; }
        let mask = self.slots.len() as u32 - 1;
        let mut i = h & mask;
        while self.slots[i as usize] != EMPTY && !is(self.slots[i as usize]) { i = (i + 1) & mask; }
        i as usize
    }
    pub fn added(&mut self, mut hash_of: impl FnMut(u32) -> u32) {
        self.used += 1;
        if self.used as usize * 2 <= self.slots.len() { return }
        let old = core::mem::take(&mut self.slots);
        self.slots = alloc::vec![EMPTY; old.len() * 2];
        let mask = self.slots.len() as u32 - 1;
        for id in old {
            if id == EMPTY { continue }
            let mut i = hash_of(id) & mask;
            while self.slots[i as usize] != EMPTY { i = (i + 1) & mask; }
            self.slots[i as usize] = id;
        }
    }
    pub fn erase(&mut self, slot: usize, mut hash_of: impl FnMut(u32) -> u32) {
        let mask = self.slots.len() as u32 - 1;
        let (mut i, mut j) = (slot as u32, slot as u32);
        loop {   // pull later entries of the probe run back over the gap
            j = (j + 1) & mask;
            if self.slots[j as usize] == EMPTY { break }
            let k = hash_of(self.slots[j as usize]) & mask;   // its home slot; it may move back only past it
            if if i <= j { i < k && k <= j } else { i < k || k <= j } { continue }
            self.slots[i as usize] = self.slots[j as usize];
            i = j;
        }
        self.slots[i as usize] = EMPTY;
        self.used -= 1;
    }
    pub fn clear(&mut self) { self.slots = Vec::new(); self.used = 0; }
}
pub fn hash_text(s: &[u16]) -> u32 {   // FNV-1a
    let mut h: u32 = 2166136261;
    for &c in s { h = (h ^ c as u32).wrapping_mul(16777619); }
    h
}
#[inline] pub fn hash_id(x: u32) -> u32 { let x = x.wrapping_mul(0x9E37_79B1); x ^ (x >> 15) }
