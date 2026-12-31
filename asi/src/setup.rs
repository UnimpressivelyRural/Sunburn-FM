// From GTA-VI-Spotify-Radio by c4k3ss (MIT): https://github.com/c4k3ss/GTA-VI-Spotify-Radio
// Modified for VI OpenWorld Radio by an AI (Claude): several stations of the player's can be added.

//! Step 2: the v1 recipe in-process. Clone an idle wheel station (VCRR by default) into our own page as the "Spotify"
//! station, and give it a wheel row of its own. What the clone's music streams do is silence.rs's and inject.rs's
//! business.
//! The row: the wheel's UI table (radio object +8, rows {u32 hash, u32 text key, u64 icon key, u32, u32}, u16 count at
//! +0x10) is full (count = capacity) and holds no spare row; its two off-wheel rows belong to unlockable stations. The
//! table has one reader (watched 2026-12-14, wheel and save load): the wheel's script native image+0x4bf49f0 ->
//! 0x4c07e20 -> the scan image+0x2462970 `(rows, u16 count, hash, out)`, which copies the row with that hash into `out`
//! or, with none, only sets the text key to a default. We replace that scan (hook::replace) with the same scan plus our
//! row, kept in a page of ours: {our hash, our name key, our icon key}. Nothing of the game's table is written. Without
//! the row (unloaded) the clone shows no name and no icon on the wheel, nothing worse (tested 2026-12-14).
use crate::game::*;
use crate::{hook, log};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use windows_sys::Win32::System::Memory::{VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE};

pub const RC_HASH: u32 = 0xF60CF1EA;   // joaat("vip_radio_custom")
pub const TEMPLATE: u32 = 0xa7e557a1;  // VCRR
pub const NAME_KEY: u32 = 0xdfa218bd;  // joaat("vi_radio_station_name"): our row's text key, answered by songs.rs
pub const ST_SIZE: usize = 0x670; pub const AS_OFF: usize = 0x700; pub const AS_MAX: usize = 0x400; pub const ST_SLOT: usize = 0x61c;
pub const O_TAB: usize = 0x8; pub const O_TAB_CNT: usize = 0x10;
pub const NAME_MAX: usize = 0x100; pub const NAME_OFF: usize = 0xe00; // label buffer inside the clone page (radio_link.py writes it too)
/// The UI table's row scan: its size and the SHA-256 of all its bytes (hook::replace checks every one).
pub const FN_ROW_SCAN: usize = 0x2462970;
pub(crate) const ROW_SCAN_LEN: usize = 57;
pub(crate) const ROW_SCAN_SHA256: [u8; 32] = [
    0x81, 0x87, 0xfc, 0xb2, 0x7a, 0xb6, 0x36, 0x5e, 0xae, 0xa9, 0x49, 0xd1, 0x4f, 0xff, 0x4b, 0x4c,
    0xb2, 0x1c, 0xac, 0x55, 0x91, 0xd4, 0xe3, 0x3e, 0xa7, 0x4e, 0x57, 0x93, 0x1b, 0xc3, 0xbb, 0x34];
/// The text key the scan gives a hash with no row.
pub(crate) const NO_TEXT: u32 = 0xa4cb4487;
const ROW_SIZE: usize = 0x18;
/// u32 in a station's asset record: its place on the wheel.
const ASSET_ORDER: usize = 0xc;

pub static CLONE: AtomicUsize = AtomicUsize::new(0);
/// The template station (VCRR) the clone was made from.
pub static TEMPLATE_AT: AtomicUsize = AtomicUsize::new(0);
/// Our row (in a page of ours, never freed: the wheel copies from it, it never keeps the address, but nothing dangles
/// either way).
static ROW: AtomicUsize = AtomicUsize::new(0);
static ROW_IN: AtomicBool = AtomicBool::new(false);
static PATCHES: Mutex<Vec<(usize, Vec<u8>, Vec<u8>)>> = Mutex::new(Vec::new());

#[inline] unsafe fn wq(a: usize, v: usize) { core::ptr::write_unaligned(a as *mut usize, v) }
#[inline] unsafe fn wd(a: usize, v: u32) { core::ptr::write_unaligned(a as *mut u32, v) }

fn find_in_list(r: usize, hash: u32) -> Option<(usize, usize)> {
    let n = station_count(r) as usize;
    (0..n).map(|i| (i, station_at(r, i))).find(|&(_, s)| s != 0 && station_hash(s) == hash)
}

// ---- read-only readiness checks (loaded by larp at process start from Larp\mods\: wait until these hold) ----

/// The station list is filled and holds our clone, or the template in the layout add_station expects.
pub unsafe fn template_ready(r: usize) -> bool {
    let count = station_count(r) as usize; let wheel = wheel_count(r) as usize;
    if !(100..255).contains(&count) || !(20..=24).contains(&wheel) { return false; }
    if find_in_list(r, RC_HASH).is_some() { return true; }
    match find_in_list(r, TEMPLATE) {
        Some((_, tpl)) => rq(tpl) == tpl && rq(tpl + 0x18) == tpl + 0x20 && rq(tpl + 0x190) == tpl + 0x198
            && rq(tpl + 0x268) == tpl + 0x270 && rq(tpl + ST_ASSET) != 0,
        None => false,
    }
}

/// The wheel's UI table is there, with the template's row (install_row copies its last two fields).
pub unsafe fn ui_ready(r: usize) -> bool {
    let tab = rq(r + O_TAB); let n = (rd(r + O_TAB_CNT) & 0xffff) as usize;
    tab != 0 && (0..n).any(|i| rd(tab + i * ROW_SIZE) == TEMPLATE)
}

/// The stations added to the wheel so far, by name hash.
static ADDED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
pub fn added() -> Vec<u32> { ADDED.lock().map(|a| a.clone()).unwrap_or_default() }

/// Clone the template into a fresh page and insert it at the end of the wheel, as the station with name hash `hash`.
/// Returns the clone address. CLONE (the station our audio goes to) is link.rs's: it follows the player's tuning.
pub unsafe fn add_station(r: usize, hash: u32) -> Result<usize, String> {
    if let Some((_, t)) = find_in_list(r, TEMPLATE) { TEMPLATE_AT.store(t, Ordering::SeqCst); }
    let done = || { if let Ok(mut a) = ADDED.lock() { if !a.contains(&hash) { a.push(hash); } } };
    if let Some((i, s)) = find_in_list(r, hash) { done(); log(&format!("new station {hash:#010x} already in the list at {i} ({s:#x})")); return Ok(s); }
    let (ti, tpl) = find_in_list(r, TEMPLATE).ok_or("template station (VCRR) not in the list")?;
    let ok = rq(tpl) == tpl && rq(tpl + 0x18) == tpl + 0x20 && rq(tpl + 0x190) == tpl + 0x198 && rq(tpl + 0x268) == tpl + 0x270;
    if !ok { return Err("template self pointers do not match the known layout".into()); }
    let count = station_count(r) as usize; let wheel = wheel_count(r) as usize;
    if !(100..255).contains(&count) || !(20..=60).contains(&wheel) { return Err(format!("unexpected count {count} / wheel {wheel}")); }
    let asset = rq(tpl + ST_ASSET);
    let page = VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as usize;
    if page == 0 { return Err("VirtualAlloc failed".into()); }
    let st = std::slice::from_raw_parts_mut(page as *mut u8, ST_SIZE);
    st.copy_from_slice(std::slice::from_raw_parts(tpl as *const u8, ST_SIZE));
    let a = std::slice::from_raw_parts_mut((page + AS_OFF) as *mut u8, AS_MAX);
    a.copy_from_slice(std::slice::from_raw_parts(asset as *const u8, AS_MAX));
    let mut alen = AS_MAX;
    for k in 12..AS_MAX - 5 { if a[k] == 0x10 && a[k + 2] == 0xa0 && a[k + 3] == 0xaa && a[k + 4] == 0xaa { alen = k; break; } }
    for x in &mut a[alen..] { *x = 0; }
    // self pointers, asset pointer
    for (off, d) in [(0usize, 0usize), (0x18, 0x20), (0x190, 0x198), (0x268, 0x270)] { wq(page + off, page + d); }
    wq(page + ST_ASSET, page + AS_OFF);
    // The clone inherits VCRR's audio id. Leave it unassigned so the game gives our station a distinct id when first
    // selected; otherwise inject.rs's sound-id match replaces VCRR's own wave players too.
    core::ptr::write_unaligned((page + crate::inject::ST_SOUND_ID) as *mut u16, u16::MAX);
    // add3 resets: empty stream list, PS5 T3 resets shifted -8 from +0x330, no physical slot
    wd(page + 0x14, 0); st[0x20..0x120].fill(0);
    wq(page + 0x330, 0xffffffff); wd(page + 0x338, 0); wq(page + 0x340, 0x7f); wq(page + 0x348, 0x7f);
    st[0x350..0x360].fill(0); st[0x368..0x3a0].fill(0); wq(page + 0x3a0, 0xbff0000000000000);
    st[0x3e7..0x60a].fill(0); wd(page + ST_SLOT, 0xffffffff);
    // asset: our hash, no tracks, no refs
    wd(page + AS_OFF + 8, hash);
    if alen > 0x48 { wd(page + AS_OFF + 0x3c, 0); a[0x40..alen].fill(0); }
    wd(page + AS_OFF + 0x38, 0); wd(page + AS_OFF + 0x14, 0xffffffff); a[0x18..0x40].fill(0);
    wd(page + AS_OFF + 0x2c, 0xffffffff); // no stereo submix effect (0 is not "none"; matters once the station plays, item 3)
    log(&format!("clone page {page:#x} from template wheel[{ti}] {tpl:#x} (asset {alen:#x} bytes)"));
    // The game sorts the wheel by the asset's order key. With VCRR's own, copied, our stations and VCRR were equal to it,
    // and VCRR could land in between them (seen with 7 stations and more). VISE's docs/ui/radio.md describes the key.
    let keys = |n: usize| (0..n).map(|i| station_at(r, i)).filter(|&s| s != 0).map(|s| rq(s + ST_ASSET)).filter(|&a| a != 0)
        .map(|a| rd(a + ASSET_ORDER)).collect::<Vec<u32>>();
    let on_wheel = keys(wheel);
    match crate::config_format::order_after(&on_wheel, &keys(count)) {
        Some(key) => { wd(page + AS_OFF + ASSET_ORDER, key); log(&format!("order key {key} (VCRR has {})", rd(asset + ASSET_ORDER))); }
        None => log(&format!("the wheel's order keys are not as expected, VCRR's kept: {on_wheel:?}")),
    }
    // list insert: list[count] = list[wheel]; count+1; list[wheel] = clone; wheel+1; changed
    let l = r + O_LIST;
    wq(l + 8 * count, rq(l + 8 * wheel)); wd(r + O_COUNT, (count + 1) as u32);
    wq(l + 8 * wheel, page); wd(r + O_WHEEL, (wheel + 1) as u32); wd(r + O_CHANGE, 1);
    done();
    log(&format!("new station {hash:#010x} inserted at wheel slot {wheel}; count {count}->{}", count + 1));
    Ok(page)
}

/// One of the player's stations (add_station's copy), not one of the game's.
pub fn ours(station: usize) -> bool { station == 0 || unsafe { rq(station + ST_ASSET) } == station + AS_OFF }

/// The two tables a station has besides its asset: what it can play, by category (+0x3B8), and its shuffle of that
/// (+0x3D0). Each: pointer, buckets, entries.
const TABLES: [usize; 2] = [0x3b8, 0x3d0];
type Tables = [(usize, u32, u32); 2];
/// Our station with a lender's tables, and what it had before.
static LENT: Mutex<Option<(usize, Tables)>> = Mutex::new(None);
unsafe fn tables(station: usize) -> Tables { TABLES.map(|o| (rq(station + o), rd(station + o + 8), rd(station + o + 0x10))) }
/// The game reads them at any moment: the pointer never stands with more buckets than it has.
unsafe fn set_tables(station: usize, to: &Tables) {
    for (o, t) in TABLES.iter().zip(to) {
        let at = station + o;
        if t.1 <= rd(at + 8) { wd(at + 8, t.1); std::sync::atomic::fence(Ordering::SeqCst); wq(at, t.0); }
        else { wq(at, t.0); std::sync::atomic::fence(Ordering::SeqCst); wd(at + 8, t.1); }
        wd(at + 0x10, t.2);
    }
}

/// A copy of a station's table of what it can play in which every category leads to its adverts: whatever the game looks for
/// next, it finds an advert. All categories hold the same kind of list (peeked 2026-12-31: value {count, room, entries},
/// each entry a show of type 0x11, for music, idents and adverts alike). The copy's buckets and nodes are our own memory,
/// never freed (the game can be reading them; half a kilobyte a break); the adverts' list is the lender's.
/// None: not as expected.
fn only_adverts(t: (usize, u32, u32), read: crate::catalog::Read) -> Option<(usize, u32, u32)> {
    let long = |at: usize| { let mut b = [0u8; 8]; read(at, &mut b).then(|| u64::from_le_bytes(b) as usize) };
    if !(1..=256).contains(&t.1) { return None; }
    let (mut heads, mut nodes, mut adverts) = (vec![], vec![], None);
    for b in 0..t.1 as usize {
        let (mut node, first) = (long(t.0 + 8 * b)?, nodes.len());
        while node != 0 {
            if nodes.len() >= 64 { return None; }
            let key = long(node)?;
            if key as u32 == crate::catalog::ADVERT { adverts = Some(long(node + 8)?); }
            nodes.push(key);
            node = long(node + 0x10)?;
        }
        heads.push((first, nodes.len()));
    }
    let adverts = adverts?;
    let mut count = [0u8; 4];
    if nodes.len() != t.2 as usize || !read(adverts, &mut count) || !(1..=64).contains(&u32::from_le_bytes(count)) { return None; }
    // the buckets, then the nodes: category, list, next, unused
    let at_node = |base: usize, k: usize| base + 8 * (heads.len() + 4 * k);
    let copy = Vec::leak(vec![0usize; heads.len() + 4 * nodes.len()]);
    let base = copy.as_ptr() as usize;
    for (b, &(from, to)) in heads.iter().enumerate() {
        if from < to { copy[b] = at_node(base, from); }
        for k in from..to {
            let n = heads.len() + 4 * k;
            (copy[n], copy[n + 1], copy[n + 2]) = (nodes[k], adverts, if k + 1 < to { at_node(base, k + 1) } else { 0 });
        }
    }
    Some((base, t.1, t.2))
}

/// For an advert break one of our stations runs the programme of `lender` (one of the game's stations; ours: None, after
/// the break). Its asset's scheduling rules: add_station clears them in our copy, and without its "what comes next" table
/// the game plays nothing but music (2026-12-31 log: 35 items, 35 songs). They hold the DJ's rules too, and he must not talk
/// into Spotify: only during a break. +0x2c (the stereo submix effect) stays as add_station set it. And its tables, the
/// game's own, lent as our copies have the template's all the time. Only our own page is written (one of the game's stations: its_own).
pub unsafe fn rules(station: usize, lender: Option<usize>) -> bool {
    let tpl = TEMPLATE_AT.load(Ordering::SeqCst);
    if station == 0 || tpl == 0 { return false; }
    if rq(station + ST_ASSET) != station + AS_OFF { return its_own(station, lender.is_some()); }
    let mut lent = LENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((st, own)) = lent.take() { if rq(st + ST_ASSET) == st + AS_OFF { set_tables(st, &own); } }
    let to = station + AS_OFF;
    let from = match lender { Some(l) if l != 0 && crate::probe::readable(rq(l + ST_ASSET), 0x40) => rq(l + ST_ASSET), _ => 0 };
    let (own, mut theirs) = (tables(station), if from != 0 { tables(lender.unwrap_or(0)) } else { Default::default() });
    let adverts = if from != 0 { only_adverts(theirs[0], &crate::catalog::memory) } else { None };
    // The game looks for a song, as ever, and finds an advert: heard as loud as a song. As an advert (the lender's rules lent
    // too) it was muted altogether at times, and hardly heard beside the car (measured 2026-12-31).
    let lend = if adverts.is_some() { 0 } else { from };
    wd(to + 0x14, if lend != 0 { rd(lend + 0x14) } else { 0xffffffff });
    for o in [0x18, 0x1c, 0x20, 0x24, 0x28, 0x30, 0x34] { wd(to + o, if lend != 0 { rd(lend + o) } else { 0 }); }
    if from == 0 { return lender.is_none(); }
    match adverts {
        Some(t) => theirs[0] = t,
        None => log("ads: the station's table is not as expected: its whole programme is searched"),
    }
    if own != theirs && theirs.iter().all(|t| t.0 != 0 && (1..=256).contains(&t.1)) {
        *lent = Some((station, own));
        set_tables(station, &theirs);
    }
    true
}
/// The asset's scheduling rules, and what "music only" is.
const RULES: [(usize, u32); 8] = [(0x14, u32::MAX), (0x18, 0), (0x1c, 0), (0x20, 0), (0x24, 0), (0x28, 0), (0x30, 0), (0x34, 0)];
/// One of the game's own stations (with a playlist) during a break: its table of what it can play and its rules as it had
/// them. This is the game's memory: always given back.
static KEPT: Mutex<Option<(usize, usize, Tables, [u32; 8])>> = Mutex::new(None);
/// The same for one of the game's own stations with its own adverts. false: left as it is (its own programme is searched).
unsafe fn its_own(station: usize, on: bool) -> bool {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((st, asset, own, words)) = kept.take() {
        set_tables(st, &own);
        for ((o, _), w) in RULES.iter().zip(words) { wd(asset + o, w); }
    }
    if !on { return false; }
    let (asset, own) = (rq(station + ST_ASSET), tables(station));
    if !crate::probe::writable(asset, 0x40) || !crate::probe::writable(station + TABLES[0], 0x30) { return false; }
    let Some(adverts) = only_adverts(own[0], &crate::catalog::memory) else { return false };
    *kept = Some((station, asset, own, RULES.map(|(o, _)| rd(asset + o))));
    set_tables(station, &[adverts, own[1]]);
    for (o, v) in RULES { wd(asset + o, v); }
    true
}
/// The game's station with this name hash.
pub fn station_of(hash: u32) -> Option<usize> {
    match crate::game::radio_object(crate::image_base()) { 0 => None, r => find_in_list(r, hash).map(|f| f.1) }
}

#[inline] pub(crate) unsafe fn copy_row(e: usize, out: usize) { wd(out, rd(e)); wd(out + 4, rd(e + 4)); wq(out + 8, rq(e + 8)); wd(out + 0x10, rd(e + 0x10)); }

/// The game's row scan, as the game does it, with our row after the game's rows. Runs on the game's script thread,
/// under its native's lock: no locks, no allocation, no logging here.
unsafe extern "system" fn row_scan(rows: usize, count: u16, hash: u32, out: usize) {
    let mut e = rows;
    for _ in 0..count {
        if rd(e) == hash { copy_row(e, out); return; }
        e += ROW_SIZE;
    }
    let ours = ROW.load(Ordering::Acquire);
    if hash == RC_HASH && ours != 0 {
        #[cfg(feature = "dev")] ROW_ASKS.fetch_add(1, Ordering::Relaxed);
        copy_row(ours, out); return;
    }
    wd(out + 4, NO_TEXT);
}

/// Research builds: how often the wheel asked for our row (logged by dev_tick when it changes).
#[cfg(feature = "dev")] static ROW_ASKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[cfg(feature = "dev")] static ROW_ASKS_LOGGED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[cfg(feature = "dev")]
pub fn dev_tick() {
    let n = ROW_ASKS.load(Ordering::Relaxed);
    if n != ROW_ASKS_LOGGED.swap(n, Ordering::Relaxed) { log(&format!("UI row: the wheel asked for our row {n} times so far")); }
}

/// Our row is answered (install_row has run).
pub fn row_in() -> bool { ROW_IN.load(Ordering::SeqCst) }

/// Our wheel row: {RC_HASH, NAME_KEY, icon::OWN_KEY, the template row's last two fields}, answered by our scan.
/// Ok(true): in. Err: not yet (lib.rs retries). Ok(false): never (logged).
pub unsafe fn install_row(image: usize, r: usize) -> Result<bool, String> {
    if row_in() { return Ok(true); }
    let tab = rq(r + O_TAB); let n = (rd(r + O_TAB_CNT) & 0xffff) as usize;
    if tab == 0 || n == 0 { return Err("the wheel's UI table is not there".into()); }
    let rows = || (0..n).map(|i| tab + i * ROW_SIZE);
    // a build before 0.3.3 gave our hash to a game row (Thrillbilly's) in this process: its own values are gone
    if let Some(e) = rows().find(|&e| rd(e) == RC_HASH) {
        log(&format!("UI row: the game's table already has a row with our hash ({e:#x}, text key {:#x}): an older build changed it in this game session; restart the game", rd(e + 4)));
        return Ok(false);
    }
    let tpl = rows().find(|&e| rd(e) == TEMPLATE).ok_or("the template's row (VCRR) is not in the UI table")?;
    let mut row = ROW.load(Ordering::SeqCst);
    if row == 0 {
        row = VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as usize;
        if row == 0 { log("UI row: VirtualAlloc failed"); return Ok(false); }
        wd(row, RC_HASH); wd(row + 4, NAME_KEY); wq(row + 8, crate::icon::OWN_KEY as usize);
        wd(row + 0x10, rd(tpl + 0x10)); wd(row + 0x14, rd(tpl + 0x14));
        // complete before the scan can hand it out
        ROW.store(row, Ordering::Release);
    }
    // our name's text block: the template's name's (songs.rs resolve_hook)
    crate::songs::MODEL_NAME_KEY.store(rd(tpl + 4), Ordering::SeqCst);
    let Some(mut at) = hook::near_page(image) else { log("UI row: no free page near the image"); return Ok(false) };
    if let Err(e) = hook::replace(&mut at, image + FN_ROW_SCAN, ROW_SCAN_LEN, &ROW_SCAN_SHA256, row_scan as *const () as usize, &PATCHES) {
        log(&format!("UI row: {e}; no row of ours (no station name or icon on the wheel)"));
        return Ok(false);
    }
    ROW_IN.store(true, Ordering::SeqCst);
    set_changed(r);
    log(&format!("UI row: ours at {row:#x} (hash {RC_HASH:#x}, text key {NAME_KEY:#x}, icon key {:#x}, last fields {:#x} {:#x} as VCRR's) through the row scan; the game's {n} rows untouched; name block from VCRR's name key {:#x}",
        crate::icon::OWN_KEY, rd(row + 0x10), rd(row + 0x14), rd(tpl + 4)));
    Ok(true)
}

/// The game's scan back (live unloads only: see DllMain). The clone then has no row: no name, no icon.
pub unsafe fn teardown_row() {
    if !row_in() { return; }
    let n = hook::undo_detours(&PATCHES);
    ROW_IN.store(false, Ordering::SeqCst);
    log(&format!("UI row: the game's scan back ({n} patch)"));
}

/// Our station's name into the clone page's label buffer (songs.rs's name object points at it; tools/radio_link.py
/// writes it too).
pub unsafe fn write_name(buf: usize, text: &str) {
    let b = text.as_bytes(); let n = b.len().min(NAME_MAX - 1);
    std::ptr::copy_nonoverlapping(b.as_ptr(), buf as *mut u8, n); std::ptr::write_bytes((buf + n) as *mut u8, 0, NAME_MAX - n);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped as the station's table was in the game: 11 buckets, 7 categories, two of them sharing a bucket with another.
    #[test]
    fn every_category_leads_to_the_adverts() {
        let list = |n: u32| Box::leak(Box::new([n as u64 | 16 << 32, 0x5000, 0, 0])).as_ptr() as usize;
        let (adverts, other) = (list(3), list(6));
        let node = |key: u32, value: usize, next: usize| Box::leak(Box::new([key as usize, value, next, 0])).as_ptr() as usize;
        let build = |ad: u32| {
            let mut heads = vec![0usize; 11];
            heads[4] = node(0xaca2_a0c4, other, 0);
            heads[5] = node(ad, adverts, node(0x2be4_2a81, other, 0));
            heads[6] = node(0xe6c6_ca55, other, node(0x2bcb_ae7c, other, 0));
            heads[8] = node(0xf2e0_deb8, other, 0);
            heads[9] = node(0x68dc_f72c, other, 0);
            (Vec::leak(heads).as_ptr() as usize, 11u32, 7u32)
        };
        let read = crate::catalog::memory;
        let was = build(crate::catalog::ADVERT);
        let now = only_adverts(was, &read).unwrap();
        assert!(now.0 != was.0 && (now.1, now.2) == (11, 7));
        for b in 0..11 {
            let (mut x, mut y) = unsafe { (rq(was.0 + 8 * b), rq(now.0 + 8 * b)) };
            while x != 0 {
                unsafe {
                    assert_eq!(rd(x), rd(y), "the same categories in the same order");
                    assert_eq!(rq(y + 8), adverts);
                    (x, y) = (rq(x + 0x10), rq(y + 0x10));
                }
            }
            assert_eq!(y, 0);
        }
        assert!(only_adverts(build(0x1234), &read).is_none(), "no adverts category");
        assert!(only_adverts((was.0, 11, 6), &read).is_none(), "another count than the game's");
        assert!(only_adverts((8, 11, 7), &read).is_none(), "not readable");
    }

    static ONE: Mutex<()> = Mutex::new(());
    #[test]
    fn the_rules_come_from_the_template_and_go_again() {
        let _g = ONE.lock();
        let mut mem = vec![0u64; 0x400];
        let (tpl, ours) = (mem.as_mut_ptr() as usize, mem.as_mut_ptr() as usize + 0xc00);
        unsafe {
            let theirs = tpl + 0x800; // not where one of our copies keeps its own
            wq(tpl + ST_ASSET, theirs); wq(ours + ST_ASSET, ours + AS_OFF);
            for k in 0..16 { wd(theirs + 4 * k, 100 + k as u32); wd(ours + AS_OFF + 4 * k, 7); }
            let was = TEMPLATE_AT.swap(tpl, Ordering::SeqCst);
            let words = || (0..16).map(|k| rd(ours + AS_OFF + 4 * k)).collect::<Vec<u32>>();
            assert!(rules(ours, Some(tpl)));
            assert_eq!(words(), [7, 7, 7, 7, 7, 105, 106, 107, 108, 109, 110, 7, 112, 113, 7, 7]);
            assert!(rules(ours, None));
            assert_eq!(words(), [7, 7, 7, 7, 7, u32::MAX, 0, 0, 0, 0, 0, 7, 0, 0, 7, 7]);
            assert!(!rules(tpl, None) && rd(theirs + 0x18) == 106, "nothing lent: the game's own station is left alone");
            TEMPLATE_AT.store(was, Ordering::SeqCst);
        }
    }

    #[test]
    fn a_lenders_tables_are_given_back() {
        let _g = ONE.lock();
        let mut mem = vec![0u64; 0x800];
        let a = mem.as_mut_ptr() as usize;
        let (tpl, ours, lender) = (a, a + 0x1000, a + 0x2000);
        unsafe {
            wq(tpl + ST_ASSET, tpl + 0x800); wq(lender + ST_ASSET, lender + 0x800); wq(ours + ST_ASSET, ours + AS_OFF);
            wd(lender + 0x800 + 0x1c, 77);
            let put = |s: usize, t: Tables| for (o, t) in TABLES.iter().zip(t) { wq(s + o, t.0); wd(s + o + 8, t.1); wd(s + o + 0x10, t.2); };
            let (own, theirs): (Tables, Tables) = ([(0x5000, 11, 9), (0x6000, 29, 21)], [(0x7000, 29, 7), (0x8000, 11, 19)]);
            put(tpl, own); put(ours, own); put(lender, theirs);
            let was = TEMPLATE_AT.swap(tpl, Ordering::SeqCst);
            assert!(rules(ours, Some(lender)) && tables(ours) == theirs && rd(ours + AS_OFF + 0x1c) == 77);
            assert!(rules(ours, Some(tpl)) && tables(ours) == own, "another lender straight after");
            assert!(rules(ours, Some(lender)) && rules(ours, None) && tables(ours) == own && rd(ours + AS_OFF + 0x1c) == 0);
            assert!(tables(lender) == theirs);
            put(lender, [(0, 0, 0), (0x8000, 11, 19)]);
            assert!(rules(ours, Some(lender)) && tables(ours) == own, "a lender without tables");
            assert!(rules(ours, None));
            TEMPLATE_AT.store(was, Ordering::SeqCst);
        }
    }

    #[test]
    fn a_game_station_gets_everything_back() {
        let _g = ONE.lock();
        let mut mem = vec![0u64; 0x800];
        let a = mem.as_mut_ptr() as usize;
        let (st, asset, heads, node, list) = (a, a + 0x800, a + 0x1000, a + 0x1100, a + 0x1200);
        unsafe {
            wq(st + ST_ASSET, asset);
            for k in 0..16 { wd(asset + 4 * k, 100 + k as u32); }
            wq(heads, node); wq(node, crate::catalog::ADVERT as usize); wq(node + 8, list); wq(node + 0x10, node + 0x20);
            wq(node + 0x20, 0x2be42a81); wq(node + 0x28, a + 0x1300);
            wd(list, 5);
            for (o, t) in TABLES.iter().zip([(heads, 1u32, 2u32), (a + 0x1400, 1, 3)]) { wq(st + o, t.0); wd(st + o + 8, t.1); wd(st + o + 0x10, t.2); }
            let was = TEMPLATE_AT.swap(a + 0x2000, Ordering::SeqCst);
            let look = || ((0..16).map(|k| rd(asset + 4 * k)).collect::<Vec<u32>>(), tables(st));
            let before = look();
            assert!(rules(st, Some(st)));
            let (words, t) = look();
            assert_eq!(words, [100, 101, 102, 103, 104, u32::MAX, 0, 0, 0, 0, 0, 111, 0, 0, 114, 115]);
            assert!(t[0] != before.1[0] && t[1] == before.1[1]);
            let music = rq(rq(t[0].0) + 0x10);
            assert!(rd(music) == 0x2be42a81 && rq(music + 8) == list, "looking for a song finds an advert");
            assert!(!rules(st, None) && look() == before);
            assert!(rules(st, Some(st)) && rules(st, Some(st)) && !rules(st, None) && look() == before, "twice");
            TEMPLATE_AT.store(was, Ordering::SeqCst);
        }
    }

    type Scan = unsafe extern "system" fn(usize, u16, u32, usize);

    fn rows() -> [u8; 3 * ROW_SIZE] {
        let mut rows = [0u8; 3 * ROW_SIZE];
        for i in 0..3 {
            let e = rows.as_mut_ptr() as usize + i * ROW_SIZE;
            unsafe { wd(e, 0x1000 + i as u32); wd(e + 4, 0x2000 + i as u32); wq(e + 8, 0x3000_0000_0000 + i); wd(e + 0x10, 0x40 + i as u32); wd(e + 0x14, 0xeeee); }
        }
        rows
    }
    fn run(f: Scan, tab: usize, count: u16, hash: u32) -> [u8; 0x18] { let mut out = [0x5au8; 0x18]; unsafe { f(tab, count, hash, out.as_mut_ptr() as usize) }; out }

    /// Our scan: a hit copies the row's first 0x14 bytes; a miss sets only the text key; the count is the low 16 bits of
    /// rdx; our row comes after the table's, for our hash only, and only while it is set.
    #[test]
    fn our_row_scan() {
        unsafe {
            let rows = rows(); let tab = rows.as_ptr() as usize;
            let hit = run(row_scan, tab, 3, 0x1001);
            assert_eq!(&hit[..0x14], &rows[ROW_SIZE..ROW_SIZE + 0x14]);
            assert_eq!(&hit[0x14..], &[0x5a; 4]);
            let miss = run(row_scan, tab, 2, 0x1002); // past the count
            assert_eq!(rd(miss.as_ptr() as usize + 4), NO_TEXT);
            assert_eq!(miss[..4], [0x5a; 4]); assert_eq!(miss[8..], [0x5a; 0x10]);
            let mut out = [0x5au8; 0x18];
            let wide: unsafe extern "system" fn(usize, u64, u32, usize) = std::mem::transmute(row_scan as *const ());
            wide(tab, 0xdead_beef_0000_0001, 0x1002, out.as_mut_ptr() as usize); // count 1 in dx: a miss
            assert_eq!(rd(out.as_ptr() as usize + 4), NO_TEXT);
            let mut mine = [0u8; ROW_SIZE];
            let m = mine.as_mut_ptr() as usize;
            wd(m, RC_HASH); wd(m + 4, NAME_KEY); wq(m + 8, 0x77); wd(m + 0x10, 0x99);
            ROW.store(m, Ordering::SeqCst);
            let got = run(row_scan, tab, 3, RC_HASH);
            let other = run(row_scan, tab, 3, 0x9999);
            ROW.store(0, Ordering::SeqCst);
            assert_eq!(&got[..0x14], &mine[..0x14]);
            assert_eq!(rd(other.as_ptr() as usize + 4), NO_TEXT);
            assert_eq!(rd(run(row_scan, tab, 3, RC_HASH).as_ptr() as usize + 4), NO_TEXT, "no row of ours: a miss");
        }
    }

    /// Against the game's own scan, from a game file (the exe or a runtime's image file, mapped read-only as an image
    /// resource; its bytes are copied to an executable page and run on test rows):
    /// VI_EXE="D:\GTA VI Xbox\game_scarlett_master.exe" cargo test --release --lib row_scan_is_the_games -- --ignored --nocapture
    #[test]
    #[ignore]
    fn row_scan_is_the_games() {
        use sha2::{Digest, Sha256};
        use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE};
        let Ok(p) = std::env::var("VI_EXE") else { println!("VI_EXE not set"); return };
        let w: Vec<u16> = p.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let h = LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_IMAGE_RESOURCE | LOAD_LIBRARY_AS_DATAFILE);
            assert!(!h.is_null(), "{p}: not mapped");
            let src = (h as usize & !3) + FN_ROW_SCAN;
            let body = std::slice::from_raw_parts(src as *const u8, ROW_SCAN_LEN).to_vec();
            assert_eq!(Sha256::digest(&body)[..], ROW_SCAN_SHA256[..], "{p}: not this build's scan");
            let code = VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, windows_sys::Win32::System::Memory::PAGE_EXECUTE_READWRITE) as usize;
            assert_ne!(code, 0);
            std::ptr::copy_nonoverlapping(body.as_ptr(), code as *mut u8, body.len());
            let game: Scan = std::mem::transmute(code);
            let rows = rows(); let tab = rows.as_ptr() as usize;
            for (count, hash) in [(3u16, 0x1002u32), (3, 0x1000), (3, 0x9999), (0, 0x1000), (2, 0x1002), (3, RC_HASH)] {
                assert_eq!(run(game, tab, count, hash), run(row_scan, tab, count, hash), "count {count} hash {hash:#x}");
            }
            let wide_game: unsafe extern "system" fn(usize, u64, u32, usize) = std::mem::transmute(code);
            let wide_ours: unsafe extern "system" fn(usize, u64, u32, usize) = std::mem::transmute(row_scan as *const ());
            let (mut a, mut b) = ([0x5au8; 0x18], [0x5au8; 0x18]);
            wide_game(tab, 0xdead_beef_0000_0002, 0x1001, a.as_mut_ptr() as usize);
            wide_ours(tab, 0xdead_beef_0000_0002, 0x1001, b.as_mut_ptr() as usize);
            assert_eq!(a, b);
            println!("{p}: the game's scan and ours agree");
        }
    }
}
