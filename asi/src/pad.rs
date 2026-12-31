// From GTA-VI-Spotify-Radio by c4k3ss (MIT): https://github.com/c4k3ss/GTA-VI-Spotify-Radio
// Modified for VI OpenWorld Radio by an AI (Claude).

//! The controller's buttons, for the song card (d-pad down) and the volume level (d-pad left, the radio wheel, with Y or
//! Triangle). Read straight from the controller, only while the game window is up: through XInput (as larp reads it), or,
//! for a DualSense or DualShock 4, which are not XInput devices and which vodka reads over HID, from their HID reports
//! (hidpad.rs). The game sees the buttons too.

use crate::hud::Controller;
use crate::log;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::WaitForSingleObject;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

// XINPUT_GAMEPAD wButtons (hidpad.rs reports a DualSense or DualShock 4 in the same layout)
pub(crate) const DPAD_DOWN: u16 = 0x0002;
pub(crate) const DPAD_LEFT: u16 = 0x0004;
const DPAD_RIGHT: u16 = 0x0008;
pub(crate) const Y: u16 = 0x8000;
pub(crate) const B: u16 = 0x2000;
pub(crate) const X: u16 = 0x4000;
const POLL: Duration = Duration::from_millis(10);
/// An empty controller slot is slow to ask (XInput); empty ones are looked at this often.
const SCAN: Duration = Duration::from_secs(2);

static STOP: AtomicBool = AtomicBool::new(false);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

/// XINPUT_STATE
#[repr(C)]
#[derive(Default)]
struct State { packet: u32, buttons: u16, lt: u8, rt: u8, lx: i16, ly: i16, rx: i16, ry: i16 }
type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;

pub fn start() {
    let mut t = match THREAD.lock() { Ok(t) => t, Err(_) => return };
    // an unload has begun (vi_link_stop): nothing new starts (checked under the lock stop() takes)
    if t.is_some() || crate::QUIT.load(Ordering::SeqCst) { return; }
    STOP.store(false, Ordering::SeqCst);
    match std::thread::Builder::new().name("sfm_radio pad".into()).spawn(run) {
        Ok(h) => { *t = Some(h); }
        Err(e) => log(&format!("pad: thread spawn failed: {e}")),
    }
}

/// Stop the thread and wait for it (up to 5 s). true = gone.
pub fn stop() -> bool {
    STOP.store(true, Ordering::SeqCst);
    let h = match THREAD.lock() { Ok(mut t) => t.take(), Err(_) => return false };
    let Some(h) = h else { return true };
    use std::os::windows::io::AsRawHandle;
    if unsafe { WaitForSingleObject(h.as_raw_handle() as _, 5000) } != WAIT_OBJECT_0 {
        log("pad: thread did not stop within 5 s");
        if let Ok(mut t) = THREAD.lock() { *t = Some(h); }
        return false;
    }
    let _ = h.join();
    true
}

/// XInput, loaded here (no import of ours, so no load failure where it is missing); run() frees it when it ends.
fn xinput() -> Option<(HMODULE, GetState)> {
    for name in ["xinput1_4.dll", "xinput9_1_0.dll"] {
        let w: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let m = LoadLibraryW(w.as_ptr());
            if m.is_null() { continue; }
            if let Some(f) = GetProcAddress(m, b"XInputGetState\0".as_ptr()) {
                return Some((m, std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(f)));
            }
            FreeLibrary(m);
        }
    }
    None
}

/// The game takes the controller also while another window has the focus, so its window only has to be up, not minimized.
/// No window known: the one in front must be the game's.
fn game_in_front() -> bool {
    if crate::close::game_size().is_some() { return true; }
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() { return false; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        pid == std::process::id()
    }
}

/// Acts on what a new reading says was pressed (only while the game window is up).
fn note(last: u16, now: u16, front: bool) {
    if !front { return; }
    // straight down only; a tap asks for the song card, a hold is the game's compass (hud.rs tells them apart)
    let straight = now & (DPAD_LEFT | DPAD_RIGHT) == 0;
    if now & !last & DPAD_DOWN != 0 && straight { crate::hud::down_pressed(); }
    if last & !now & DPAD_DOWN != 0 && straight { crate::hud::down_released(); }
    // the wheel is held and Triangle / Y pressed: the next volume level (Cross turns the radio off in the game)
    if now & DPAD_LEFT != 0 && now & !last & Y != 0 { crate::hud::volume_button(); }
}

fn run() {
    let xi = xinput();
    match xi { Some(_) => log("pad: reading the controller"),
               None => log("pad: XInput not found (a DualSense or DualShock 4 is still read over HID)") }
    let mut last = [0u16; 4];
    let mut connected = [false; 4];
    // a DualSense or DualShock 4 is not an XInput device and vodka reads it over HID (hidpad.rs); read here only
    // while no XInput pad is connected, or a pad seen both ways would count twice for one press
    let mut hid: Option<crate::hidpad::Hid> = None;
    let mut hid_last: Option<u16> = None; // None: the first reading is the baseline
    let mut hid_err = String::new();
    let mut next_scan = Instant::now();
    let mut hid_held = false;
    while !STOP.load(Ordering::SeqCst) {
        let scan = Instant::now() >= next_scan;
        if scan { next_scan = Instant::now() + SCAN; }
        let front = game_in_front();
        if let Some((_, get)) = xi {
            for i in 0..4 {
                if !connected[i] && !scan { continue; }
                let mut s = State::default();
                let ok = unsafe { get(i as u32, &mut s) } == 0;
                let now = if ok { s.buttons } else { 0 };
                if ok != connected[i] {
                    log(&format!("pad: controller {} {}", i + 1, if ok { "connected" } else { "gone" }));
                    connected[i] = ok;
                    // the first reading is the baseline: buttons already down then (held through a reconnect, or at
                    // start) are not new presses
                    last[i] = now;
                    continue;
                }
                note(last[i], now, front);
                last[i] = now;
            }
        }
        if connected.iter().any(|&c| c) {
            if let Some(h) = hid.take() { log(&format!("pad: an XInput controller is connected; the {} is no longer read over HID", h.name())); }
        } else {
            if hid.is_none() && scan {
                match crate::hidpad::Hid::open() {
                    Ok(Some(h)) => { hid = Some(h); hid_last = None; hid_err.clear(); }
                    Ok(None) => hid_err.clear(),
                    Err(e) => if e != hid_err { log(&format!("pad: controller found but not readable: {e}")); hid_err = e; },
                }
            }
            if let Some(h) = hid.as_mut() {
                match h.poll() {
                    Ok(Some(now)) => {
                        if let Some(prev) = hid_last { note(prev, now, front); }
                        hid_last = Some(now);
                        hid_held = now & DPAD_LEFT != 0;
                    }
                    Ok(None) => {}
                    Err(()) => { log(&format!("pad: the {} is gone", h.name())); hid = None; hid_held = false; }
                }
            }
        }
        // the panel is up for as long as the wheel is held
        let xbox_held = (0..4).any(|i| connected[i] && last[i] & DPAD_LEFT != 0);
        if hid.is_none() { hid_held = false; }
        let kind = if hid.is_some() { Controller::PlayStation } else { Controller::Xbox };
        crate::hud::wheel(front && (xbox_held || hid_held), kind);
        std::thread::sleep(POLL);
    }
    crate::hud::wheel(false, Controller::Xbox);
    drop(hid); // cancels its pending read and closes the device before the DLL can be unloaded
    if let Some((module, _)) = xi { unsafe { FreeLibrary(module); } }
}
