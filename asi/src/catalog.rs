//! Which of a station's items are adverts, from the game's memory, read only: the station's track table (+0x3B8, category
//! -> shows with their track ids), and the game's id table, which gives each id's name hash: what
//! GET_CURRENT_TRACK_SOUND_NAME answers. Every read is a copy made by the kernel: a bad address is an error, never a fault.
//! No code of the game's is called: that froze the game (test of 2026-12-31).
use crate::ads::Kind;
use std::collections::HashSet;

pub const ADVERT: u32 = 0x949F_37D0; // joaat("radio_track_category_advert")
/// The game's record stores (pointers), by an id's bits 20 to 23. A store has its parts at +0x58 (count: u16 at +0x60, each
/// 0xF8 long, by the id's top byte); a part has its number of ids at +0x94 and at +0x98 their entries: 10 bytes, the name first.
const STORES: usize = 0x764_E3A0;

/// Fills the buffer from an address, or says no.
pub type Read<'a> = &'a dyn Fn(usize, &mut [u8]) -> bool;
pub fn memory(at: usize, to: &mut [u8]) -> bool {
    use windows_sys::Win32::System::{Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess};
    let mut got = 0usize;
    at > 0x10000 && unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, to.as_mut_ptr() as *mut _, to.len(), &mut got) } != 0 && got == to.len()
}
fn word(b: &[u8], at: usize) -> u32 { u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) }
fn long(b: &[u8], at: usize) -> usize { u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) as usize }
fn get<const N: usize>(read: Read, at: usize) -> Option<[u8; N]> { let mut b = [0; N]; read(at, &mut b).then_some(b) }

/// An id's name hash.
fn name(image: usize, id: u32, read: Read) -> Option<u32> {
    if id >= 0xffff_fffe || id & 0x8_0000 != 0 { return None; } // none, or one kept elsewhere
    let (store, part, at) = ((id >> 20 & 15) as usize, (id >> 24) as usize, id & 0x7_ffff);
    if store > 9 { return None; }
    let s = get::<0x62>(read, long(&get::<8>(read, image + STORES + 8 * store)?, 0))?;
    if part >= u16::from_le_bytes([s[0x60], s[0x61]]) as usize { return None; }
    let p = get::<0xf8>(read, long(&s, 0x58) + 0xf8 * part)?;
    if p[0xf1] != 1 || at >= word(&p, 0x94) { return None; }
    get::<4>(read, long(&p, 0x98) + 10 * at as usize).map(|b| word(&b, 0))
}

/// The names of the station's adverts. Empty: not found, or not as expected (another version of the game).
pub fn adverts(station: usize, image: usize, read: Read) -> HashSet<u32> {
    let mut out = HashSet::new();
    let Some(t) = get::<12>(read, station + 0x3b8) else { return out };
    for b in 0..word(&t, 8).min(256) as usize {
        let mut node = get::<8>(read, long(&t, 0) + 8 * b).map_or(0, |p| long(&p, 0));
        for _ in 0..64 {
            let Some(n) = (node != 0).then(|| get::<0x18>(read, node)).flatten() else { break };
            node = long(&n, 0x10);
            if word(&n, 0) != ADVERT { continue; }
            let Some(v) = get::<0x10>(read, long(&n, 8)) else { continue };
            for e in 0..word(&v, 0).min(64) as usize {
                let Some(show) = get::<8>(read, long(&v, 8) + 0x10 * e).map(|p| long(&p, 0)) else { continue };
                let Some(s) = get::<0x4c>(read, show) else { continue };
                // the show holds its ids itself; its category is an id too (+8), which proves the id table right
                if s[0] != 0x11 || word(&s, 0x44) != u32::MAX || name(image, word(&s, 8), read) != Some(ADVERT) { continue; }
                let mut ids = vec![0u8; 4 * word(&s, 0x48).min(1024) as usize];
                if read(show + 0x4c, &mut ids) { out.extend(ids.chunks_exact(4).filter_map(|c| name(image, word(c, 0), read)).filter(|n| *n != 0)); }
            }
        }
    }
    out
}

/// By the list; without one Unknown (then told by its length: the tests' stations only, see ads.rs).
pub fn kind(adverts: &HashSet<u32>, name: u32) -> Kind {
    if adverts.is_empty() { Kind::Unknown } else if adverts.contains(&name) { Kind::Advert } else { Kind::Other }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Shapes and numbers as peeked in the game on 2026-12-31.
    fn game() -> HashMap<usize, u8> {
        let mut m = HashMap::<usize, u8>::new();
        let mut put = |a: usize, v: u64, n: usize| for k in 0..n { m.insert(a + k, (v >> (8 * k)) as u8); };
        for (a, n) in [(0x2_13b8, 12), (0x5_0000, 8), (0x6_0000, 0x18), (0x7_0000, 0x10), (0x7_1000, 0x10), (0x8_0000, 0x54), (0x9_0000, 0x62), (0xa_0000, 0xf8)] { for k in 0..n { put(a + k, 0, 1); } }
        put(0x2_13b8, 0x5_0000, 8); put(0x2_13c0, 1, 4); put(0x5_0000, 0x6_0000, 8);
        put(0x6_0000, ADVERT as u64, 4); put(0x6_0008, 0x7_0000, 8); put(0x7_0000, 1, 4); put(0x7_0008, 0x7_1000, 8); put(0x7_1000, 0x8_0000, 8);
        put(0x8_0000, 0xaa80_0011, 4); put(0x8_0008, 0x202359, 4); put(0x8_0044, u32::MAX as u64, 4); put(0x8_0048, 2, 4); put(0x8_004c, 0x2023de, 4); put(0x8_0050, 0x202414, 4);
        put(0x100_0000 + STORES + 16, 0x9_0000, 8); put(0x9_0058, 0xa_0000, 8); put(0x9_0060, 1, 2);
        put(0xa_0094, 0x17fa4, 4); put(0xa_0098, 0x200_0000, 8); put(0xa_00f1, 1, 1);
        for (id, n) in [(0x2359usize, ADVERT), (0x23de, 0xaf2b_b5c3), (0x2414, 0x9361_5eb2)] { put(0x200_0000 + 10 * id, n as u64, 4); }
        m
    }
    #[test]
    fn the_adverts_are_listed_by_name() {
        let mut m = game();
        fn reader(m: &HashMap<usize, u8>) -> impl Fn(usize, &mut [u8]) -> bool + '_ { |a, to| to.iter_mut().enumerate().all(|(k, b)| m.get(&(a + k)).map(|v| *b = *v).is_some()) }
        let l = adverts(0x2_1000, 0x100_0000, &reader(&m));
        assert_eq!(l, HashSet::from([0xaf2b_b5c3, 0x9361_5eb2]));
        assert_eq!([0xaf2b_b5c3, 0x743c_2795, 0x786d_dba2].map(|n| kind(&l, n)), [Kind::Advert, Kind::Other, Kind::Other], "an advert, a jingle, a short song");
        assert!(adverts(0x9_9000, 0x100_0000, &reader(&m)).is_empty());
        // another version of the game: the id table is not where it was
        m.insert(0x200_0000 + 10 * 0x2359, 1);
        assert!(adverts(0x2_1000, 0x100_0000, &reader(&m)).is_empty() && kind(&HashSet::new(), 5) == Kind::Unknown);
    }
    #[test]
    fn bad_addresses_are_refused() {
        let mut b = [0u8; 8];
        assert!(!memory(0, &mut b) && !memory(0x7fff_0000_0000_1234, &mut b) && !memory(usize::MAX - 3, &mut b));
        let v = 7u64;
        assert!(memory(&v as *const u64 as usize, &mut b) && b[0] == 7);
        assert!(adverts(0x4141_4141_4141, 0x1000, &memory).is_empty());
    }
}
