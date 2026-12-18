// build.ps1 -test: checks the code that keeps user data. Exit code = number of failed checks.
use crate::library::is_skipped_dir;
use crate::menus::reorder_queue;
use crate::player::*;
use crate::state::Playlist;
use crate::sys::*;
use crate::util::*;
use alloc::vec::Vec;
use core::ptr::{null_mut};

fn ws(s: &str) -> WS { WS::from_str(s) }
fn wsv(v: &[&str]) -> Vec<WS> { v.iter().map(|s| ws(s)).collect() }

pub unsafe fn self_test() -> i32 {
    let mut failed = 0;
    let mut check = |ok: bool| { failed += !ok as i32; };
    // the folder skip list applies on a drive root only (AppData everywhere)
    check(is_skipped_dir(w!("Windows").as_ptr(), true) && is_skipped_dir(w!("recovery").as_ptr(), true));
    check(!is_skipped_dir(w!("Recovery").as_ptr(), false) && !is_skipped_dir(w!("Windows").as_ptr(), false));
    check(is_skipped_dir(w!("AppData").as_ptr(), false) && !is_skipped_dir(w!("Music").as_ptr(), true));
    // playlists survive a save and load through a real file, including a name starting with '#'
    let mut dir = [0u16; 260];
    let n = GetTempPathW(260, dir.as_mut_ptr());
    let mut path = WS::from_wide(&dir[..n as usize]);
    path.a("bagel-selftest.txt");
    let input = alloc::vec![
        Playlist { name: ws("#Rock"), paths: wsv(&["C:\\Music\\a.mp3", "C:\\Music\\é.flac", "C:\\Music\\a.mp3"]) },
        Playlist { name: ws("Empty"), paths: Vec::new() },
    ];
    write_utf8_file(&path, playlists_text(&input).s());
    let out = parse_playlists(&read_utf8_lines(&path));
    check(out.len() == input.len());
    for i in 0..out.len().min(input.len()) { check(out[i] == input[i]); }
    let mut tmp = path.clone();
    tmp.a(".tmp");
    check(GetFileAttributesW(tmp.ptr()) == INVALID_FILE_ATTRIBUTES);   // temp file swapped in
    // a UTF-8 BOM (Notepad) doesn't stick to the first line
    let h = CreateFileW(path.ptr(), GENERIC_WRITE, 0, null_mut(), CREATE_ALWAYS, 0, 0);
    let bom: &[u8] = b"\xEF\xBB\xBFvolume=5\r\nx";
    let mut w = 0u32;
    WriteFile(h, bom.as_ptr() as *const _, bom.len() as u32, &mut w, null_mut());
    CloseHandle(h);
    let lines = read_utf8_lines(&path);
    check(lines.len() == 2 && lines[0] == ws("volume=5") && lines[1] == ws("x"));
    DeleteFileW(path.ptr());
    // queue after the popup: reorder + × keeps the hidden tail; a song ending meanwhile drops the front
    let q = wsv(&["a", "b", "c", "d", "e"]);
    let (r, play) = reorder_queue(q.clone(), 5, &[2, 0], 3, 0);
    check(r == wsv(&["c", "a", "d", "e"]) && play == 1);
    let (r, play) = reorder_queue(q.clone(), 4, &[1, 0, 2], 3, 0);
    check(r == wsv(&["b", "c", "d", "e"]) && play == -1);
    let (r, play) = reorder_queue(q.clone(), 0, &[0, 1, 2], 3, -1);
    check(r.is_empty() && play == -1);   // every entry played
    let (r, play) = reorder_queue(q.clone(), 5, &[4, 3, 2, 1, 0], 8, 4);
    check(r == wsv(&["e", "d", "c", "b", "a"]) && play == 0);
    // format_time and the settings parser's number reader
    let mut t = WS::new();
    format_time(3725.0, &mut t);
    t.a("|");
    format_time(65.9, &mut t);
    t.a("|");
    format_time(f64::NAN, &mut t);
    check(t == ws("1:02:05|1:05|0:00"));
    check(wtoi(&ws("42,7").s()) == 42 && wtoi(&ws("-3").s()) == -3 && wtoi(&ws("x").s()) == 0);

    // Ctrl+Backspace on a real (hidden) edit control: text, selection -> what is left
    let edit = CreateWindowExW(0, w!("EDIT").as_ptr(), w!("").as_ptr(), 0, 0, 0, 100, 20, 0, 0, GetModuleHandleW(core::ptr::null()), null_mut());
    check(edit != 0);
    for (text, a, b, left) in [("daft punk", 9, 9, "daft "), ("daft punk  ", 11, 11, "daft "), ("daft punk", 7, 7, "daft nk"), ("daft", 0, 0, "daft"),
                               ("", 0, 0, ""), ("don't", 5, 5, ""), ("x a.b-c", 7, 7, "x "), ("a (x)", 5, 5, "a "), ("sigur rós", 9, 9, "sigur "), ("daft punk", 1, 7, "dnk")] {
        SetWindowTextW(edit, ws(text).ptr());
        SendMessageW(edit, EM_SETSEL, a, b);
        crate::ui::delete_word(edit);
        let mut got = [0u16; 64];
        let n = GetWindowTextW(edit, got.as_mut_ptr(), 64).max(0) as usize;
        check(WS::from_wide(&got[..n]) == ws(left));
    }
    DestroyWindow(edit);

    let mut rnd: u32 = 7;
    let mut next = || { rnd = rnd.wrapping_mul(1103515245).wrapping_add(12345); rnd };
    // sort_ids: sorted and stable, at every length around the insertion-sort cutoff and well past it
    for n in [0usize, 1, 2, 12, 13, 25, 1000, 5003] {
        let key: Vec<u32> = (0..n).map(|_| (next() >> 16) % 50).collect();   // many ties
        let mut ids = iota(n);
        sort_ids(&mut ids, |a, b| cmp3(key[a as usize], key[b as usize]));
        let mut ok = ids.len() == n;
        for i in 1..ids.len() {
            let (a, b) = (ids[i - 1], ids[i]);
            ok = ok && (key[a as usize] < key[b as usize] || (key[a as usize] == key[b as usize] && a < b));
        }
        check(ok);
    }
    // HashIndex: finds every key through growth; erasing (with probe runs wrapping the table's end)
    // leaves the others findable
    {
        let mut keys: Vec<u32> = Vec::new();
        let mut hi = HashIndex::new();
        fn slot(hi: &mut HashIndex, keys: &[u32], k: u32) -> usize { hi.find(k.wrapping_mul(7), |id| keys[id as usize] == k) }
        for k in 0..3000u32 {
            let sl = slot(&mut hi, &keys, k);
            hi.slots[sl] = keys.len() as u32;
            keys.push(k);
            hi.added(|id| keys[id as usize].wrapping_mul(7));
        }
        let mut ok = hi.slots.len() >= 6000;
        for k in 0..3000u32 { let sl = slot(&mut hi, &keys, k); ok = ok && hi.slots[sl] == k; }
        for k in (0..3000u32).step_by(3) { let sl = slot(&mut hi, &keys, k); hi.erase(sl, |id| keys[id as usize].wrapping_mul(7)); }
        for k in 0..3000u32 { let sl = slot(&mut hi, &keys, k); ok = ok && hi.slots[sl] == if k % 3 != 0 { k } else { EMPTY }; }
        check(ok && hi.used == 2000);
        let mut small = HashIndex::new();   // every key homes to the last slot: its run wraps to the front
        let mut ids: Vec<u32> = Vec::new();
        fn at(h: &mut HashIndex, ids: &[u32], k: u32) -> u32 { let s = h.find(63, |id| ids[id as usize] == k); h.slots[s] }
        for k in 0..5u32 {
            let s = small.find(63, |id| ids[id as usize] == k);
            small.slots[s] = k;
            ids.push(k);
            small.added(|_| 63);
        }
        let s1 = small.find(63, |id| ids[id as usize] == 1);
        small.erase(s1, |_| 63);
        check(at(&mut small, &ids, 0) == 0 && at(&mut small, &ids, 1) == EMPTY && at(&mut small, &ids, 2) == 2
              && at(&mut small, &ids, 3) == 3 && at(&mut small, &ids, 4) == 4);
    }
    // permute: the same result as building a reordered copy
    {
        let mut ok = true;
        for n in [0usize, 1, 2, 7, 100] {
            let mut order = iota(n);
            for i in (2..=n).rev() { let j = ((next() >> 16) as usize) % i; order.swap(i - 1, j); }
            let mut v: Vec<u32> = (0..n as u32).map(|i| i * 10).collect();
            let copy: Vec<u32> = order.iter().map(|&o| v[o as usize]).collect();
            permute(&mut v, &mut order.clone());
            ok = ok && v == copy;
        }
        check(ok);
    }
    // Against obviously correct references, on many random inputs: sort_ids must give exactly what a stable
    // insertion sort gives, and HashIndex must agree with a plain "is it there" array through random adds and
    // erases (keys clustered on few hashes, so probe runs collide and wrap).
    {
        let mut ok = true;
        let mut round = 0;
        while round < 300 && ok {
            let r = next();
            let n = ((r >> 16) % 300) as usize;
            let range = 1 + (r >> 8) % 40;
            let key: Vec<u32> = (0..n).map(|_| (next() >> 16) % range).collect();
            let mut ids = iota(n);
            let mut reference = iota(n);
            sort_ids(&mut ids, |a, b| cmp3(key[a as usize], key[b as usize]));
            for i in 1..n {   // reference: stable insertion sort
                let mut j = i;
                while j > 0 && key[reference[j - 1] as usize] > key[reference[j] as usize] { reference.swap(j - 1, j); j -= 1; }
            }
            ok = ids == reference;
            round += 1;
        }
        check(ok);
        let mut keys: Vec<u32> = Vec::new();   // id -> key
        let mut id_of = alloc::vec![-1i32; 500];  // the reference: key -> id, -1 = absent
        let mut hi = HashIndex::new();
        let mut step = 0;
        while step < 20000 && ok {
            let r = next();
            let k = (r >> 16) % 500;
            let sl = hi.find(k % 37, |id| keys[id as usize] == k);
            let s = hi.slots[sl];
            ok = (s == EMPTY) == (id_of[k as usize] < 0) && (id_of[k as usize] < 0 || s == id_of[k as usize] as u32);
            if s == EMPTY {
                hi.slots[sl] = keys.len() as u32;
                id_of[k as usize] = keys.len() as i32;
                keys.push(k);
                hi.added(|id| keys[id as usize] % 37);
            } else if (r >> 8) & 1 != 0 {
                hi.erase(sl, |id| keys[id as usize] % 37);
                id_of[k as usize] = -1;
            }
            step += 1;
        }
        for k in 0..500u32 {
            if !ok { break }
            let sl = hi.find(k % 37, |id| keys[id as usize] == k);
            ok = hi.slots[sl] == if id_of[k as usize] < 0 { EMPTY } else { id_of[k as usize] as u32 };
        }
        check(ok);
    }
    {   // taking the year out of an ID3v2.4 tag keeps the other frames, their order and the tag's size
        let tag = b"ID3\x04\0\0\0\0\0\x2ETIT2\0\0\0\x02\0\0\x03aTDRC\0\0\0\x05\0\0\x032012TALB\0\0\0\x02\0\0\x03b\0\0\0\0\0\0\0";
        let want = b"ID3\x04\0\0\0\0\0\x2ETIT2\0\0\0\x02\0\0\x03aTALB\0\0\0\x02\0\0\x03b";
        let got = crate::tags::id3_without_year(tag);
        check(got.as_ref().is_some_and(|g| g.len() == tag.len() && g.starts_with(want) && g[want.len()..].iter().all(|&b| b == 0)));
        check(crate::tags::id3_without_year(&got.unwrap_or_default()).is_none());   // no year left to take
        check(crate::tags::id3_without_year(&tag[..36]).is_none());                 // a frame cut short
    }
    failed
}
