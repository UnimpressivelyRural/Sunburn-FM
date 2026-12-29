// Written for VI OpenWorld Radio by an AI (Claude).

//! The game's vehicle card, followed: the song card shows while it does (hud.rs).
//!
//! The vehicle card is one of the game's UI widgets. A widget's `Visible` byte (+0x154; the field hash is the
//! case-sensitive joaat "Visible", 0xe1a806a2) is set by image+0xb844a0, which then calls image+0xb85100 `(widget, u32
//! field hash)` to tell the UI the field changed. That function makes the field's key with image+0x66a890 `(widget,
//! u64* out, u32* field hash, u8 1)`: {the root widget's id, a hash of the widget's path below it and the field}, and
//! passes it on. The vehicle card's key, found with a research build that logged every UI change around taps
//! (2026-12-27): {0x99deb9c4, 0x8922e6d6}. It changed at every show and hide (a tap, a second tap that takes the card
//! down, the card running out, a hold, the wheel opening) and nothing else changed with it.
//!
//! One detour, on image+0xb85100: for a `Visible` (or `Alpha`, +0x157) change only, the key is made again with the
//! game's own function, as the game is about to do itself, and compared. The widget that has the card's key is
//! followed by its key each time, never by a remembered pointer (a widget the UI rebuilt is found again by its key).
//! Both functions' first bytes are checked before anything is patched; if either differs (another build), there is no
//! link and the song card keeps its own timer.
use crate::{hook, log};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

const FN_CHANGED: usize = 0xb85100;
const PRO_CHANGED: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x38]; // push rsi; push rdi; sub rsp, 0x38
const FN_KEY: usize = 0x66a890;
const PRO_KEY: [u8; 16] = [0x56, 0x57, 0x48, 0x81, 0xec, 0x08, 0x01, 0x00, 0x00, 0x48, 0xc7, 0x02, 0x00, 0x00, 0x00, 0x00];
pub const VISIBLE: u32 = 0xe1a806a2;
pub const ALPHA: u32 = 0xbe14289f;
const O_VISIBLE: usize = 0x154;
const O_ALPHA: usize = 0x157;
/// {root id, path hash} as the game lays it out: the first u32 is the low half
pub const CARD_KEY: u64 = 0x8922_e6d6_99de_b9c4;

static ORIG: AtomicUsize = AtomicUsize::new(0);
static KEY_FN: AtomicUsize = AtomicUsize::new(0);
static PATCHES: Mutex<Vec<(usize, Vec<u8>, Vec<u8>)>> = Mutex::new(Vec::new());
static IN: AtomicBool = AtomicBool::new(false);
/// The card's keys for Visible and Alpha (0: not seen yet). The first comes from CARD_KEY's field, the other is made
/// from the same widget then.
static KEYS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Which field CARD_KEY turned out to be (0: not found yet).
static FIELD: AtomicU32 = AtomicU32::new(0);
/// The card's Visible byte (2: not seen yet) and Alpha byte (u32::MAX: not seen yet), as last set.
static SHOWN: AtomicU32 = AtomicU32::new(2);
static ALPHA_NOW: AtomicU32 = AtomicU32::new(u32::MAX);
/// Changes of the card seen: a tap the card answered changes it (hud.rs).
static CHANGES: AtomicU32 = AtomicU32::new(0);
/// The widget that last had the card's key: where the game puts it is read from its stack (raised()).
static WIDGET: AtomicUsize = AtomicUsize::new(0);

/// lib.rs, at start.
pub unsafe fn install(image: usize) {
    let key_at = image + FN_KEY;
    if !crate::probe::readable(key_at, PRO_KEY.len()) || std::slice::from_raw_parts(key_at as *const u8, PRO_KEY.len()) != PRO_KEY {
        log("card link: the game's widget key function is not as expected (another build?): the song card keeps its own timer");
        return;
    }
    KEY_FN.store(key_at, Relaxed);
    let Some(page) = hook::near_page(image) else { log("card link: no free page near the image: the song card keeps its own timer"); return };
    let mut at = page;
    match hook::detour(&mut at, image + FN_CHANGED, &PRO_CHANGED, changed_hook as *const () as usize, false, &ORIG, &PATCHES) {
        Ok(_) => { IN.store(true, Relaxed); log("card link: following the game's vehicle card (its Visible field)"); }
        Err(e) => log(&format!("card link: not hooked ({e}): the song card keeps its own timer")),
    }
}

/// lib.rs, at unload.
pub unsafe fn teardown() {
    IN.store(false, Relaxed);
    hook::undo_detours(&PATCHES);
}

unsafe fn key_of(widget: usize, field: u32) -> u64 {
    let f: unsafe extern "system" fn(usize, *mut u64, *const u32, u8) = std::mem::transmute(KEY_FN.load(Relaxed));
    let mut out = 0u64;
    f(widget, &mut out, &field, 1);
    out
}

/// image+0xb85100: a widget's field changed (its new value is already in place).
unsafe extern "system" fn changed_hook(widget: usize, field: u32) -> usize {
    let f: unsafe extern "system" fn(usize, u32) -> usize = std::mem::transmute(ORIG.load(Relaxed));
    if (field == VISIBLE || field == ALPHA) && widget != 0 && IN.load(Relaxed) { seen(widget, field); }
    f(widget, field)
}

unsafe fn seen(widget: usize, field: u32) {
    let i = if field == VISIBLE { 0 } else { 1 };
    let key = key_of(widget, field);
    let known = KEYS[i].load(Relaxed);
    if known == 0 {
        if key != CARD_KEY { return; }
        // the card, first seen: its other field's key from the same widget
        let other = [VISIBLE, ALPHA][1 - i];
        KEYS[1 - i].store(key_of(widget, other), Relaxed);
        KEYS[i].store(key, Relaxed);
        FIELD.store(field, Relaxed);
    } else if key != known {
        return;
    }
    WIDGET.store(widget, Relaxed);
    let v = std::ptr::read_volatile((widget + if i == 0 { O_VISIBLE } else { O_ALPHA }) as *const u8) as u32;
    if i == 0 { SHOWN.store(v, Relaxed); } else { ALPHA_NOW.store(v, Relaxed); }
    CHANGES.fetch_add(1, Relaxed);
}

/// The hook is in (the link can work).
pub fn hooked() -> bool { IN.load(Relaxed) }

/// The card has been seen: from then on the song card follows it.
pub fn found() -> bool { FIELD.load(Relaxed) != 0 }

/// Whether the game's vehicle card is shown, if that is known. Visible when its field is the one found; when the card's
/// key turned out to be its Alpha, shown means not fully transparent.
pub fn shown() -> Option<bool> {
    match FIELD.load(Relaxed) {
        VISIBLE => match SHOWN.load(Relaxed) { 2 => None, v => Some(v != 0) },
        ALPHA => match ALPHA_NOW.load(Relaxed) { u32::MAX => None, v => Some(v != 0) },
        _ => None,
    }
}

/// How many changes of the card have been seen (a tap the card answered moves it on).
pub fn changes() -> u32 { CHANGES.load(Relaxed) }

// ---- where the game puts the card ----
//
// The vehicle card's grandparent widget (+0x70 twice; vtable image+0x631ad00) is the stack the card shares with the area
// name and the GPS instruction, standing on a fixed bottom: +0x124 is its top and +0x09c its height, in units of a screen
// 2160 high (seen in game, 2026-12-28: top 1525.7 with the card alone, 1429.7 with a line below it, 1389 with a taller
// one; top + height 2104 throughout). The game moves its card at once, with no slide. The song card stands on the card,
// so it moves by the same amount.

const O_PARENT: usize = 0x70;
const VT_STACK: usize = 0x631ad00;
const O_TOP: usize = 0x124;
const O_HEIGHT: usize = 0x09c;
/// The stack's top with the vehicle card alone in it: where the song card's own position (sfm_radio.toml) belongs.
pub const TOP_ALONE: f32 = 1525.7;
const UI_HIGH: f32 = 2160.0;

/// `n` bytes at `at`, copied by the kernel: a bad address is an error, not a fault in the game's thread.
unsafe fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut b = [0u8; N];
    let mut got = 0usize;
    (at > 0x10000 && ReadProcessMemory(GetCurrentProcess(), at as *const _, b.as_mut_ptr() as *mut _, N, &mut got) != 0 && got == N)
        .then_some(b)
}
unsafe fn ptr_at(at: usize) -> Option<usize> { read::<8>(at).map(|b| u64::from_le_bytes(b) as usize).filter(|&p| p > 0x10000) }
unsafe fn f32_at(at: usize) -> Option<f32> { read::<4>(at).map(f32::from_le_bytes) }

/// How far the game has moved its card up (+) or down (-) from where it stands alone, in units of a screen 1080 high,
/// while it is shown. None: not known (the card not seen yet, or its stack not as expected: the song card stays put).
pub unsafe fn raised() -> Option<f32> {
    if shown() != Some(true) { return None; }
    let w = WIDGET.load(Relaxed);
    let image = crate::image_base();
    if w == 0 || image == 0 { return None; }
    let stack = ptr_at(ptr_at(w + O_PARENT)? + O_PARENT)?;
    if ptr_at(stack)? != image + VT_STACK {
        static TOLD: AtomicBool = AtomicBool::new(false);
        if !TOLD.swap(true, Relaxed) { log("card link: the vehicle card's stack is not the expected widget: the song card keeps its own height"); }
        return None;
    }
    let (top, height) = (f32_at(stack + O_TOP)?, f32_at(stack + O_HEIGHT)?);
    // a stack that stands where the game's does (about 2104 at its bottom), on the screen
    if !(top.is_finite() && height.is_finite() && top > 0.0 && top < UI_HIGH && (top + height - 2104.0).abs() < 40.0) { return None; }
    Some(raised_by(top))
}

/// The pure part of raised(): the stack's top (2160 units) to how far the song card moves up (1080 units).
pub fn raised_by(top: f32) -> f32 { (TOP_ALONE - top) * 1080.0 / UI_HIGH }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_with_the_stack_seen_in_game() {
        assert_eq!(raised_by(TOP_ALONE), 0.0);
        assert!((raised_by(1429.7) - 48.0).abs() < 0.01); // one line below the card
        assert!((raised_by(1389.0) - 68.35).abs() < 0.01); // a taller one
    }
}
