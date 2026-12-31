// Written for VI OpenWorld Radio by an AI (Claude).

//! Two pieces:
//! - D-pad down (the button that brings up the game's money): a card with the song's title, artist and bars moving with
//!   the music, a twin of the game's vehicle card and stacked on it. It follows that card (cardlink.rs): up and down
//!   with it, at its fade speeds, and higher or lower as the area name or a GPS instruction moves it. Only in a vehicle,
//!   with the radio playing a song; never on foot. With our station that is Spotify's song; with one of the game's
//!   stations, the game's own name for what it plays.
//! - D-pad left held (the radio wheel, which names the song itself): the volume level and the buttons that change it,
//!   bottom left. Triangle / Y steps the station's volume: medium, high, low.
//!
//! The text is drawn with the game's script sprites from our own font picture (font_data.rs), which VISE puts in the game
//! (vise_core_get_gameui_api, picture_rgba). All of it runs on the game's script thread, in a tick VISE calls: the DLL
//! exports vise_plugin_init for that. Without VISE there is no display, and the rest of the mod works as before.
//! VISE's C interface: sdk/include/vise.h and core/include/vise/game_ui.hpp.

use crate::game::{player_emitter, player_station, radio_object, radio_on, rq, O_PLAYER_VEH};
use crate::{font_data, log, viz};
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

// ---- settings and state (any thread) ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level { Low, Medium, High }

impl Level {
    /// The order a press steps through.
    pub fn next(self) -> Level { match self { Level::Low => Level::Medium, Level::Medium => Level::High, Level::High => Level::Low } }
    pub fn name(self) -> &'static str { match self { Level::Low => "low", Level::Medium => "medium", Level::High => "high" } }
    pub fn from_name(s: &str) -> Option<Level> { [Level::Low, Level::Medium, Level::High].into_iter().find(|l| l.name() == s.trim()) }
    fn bars(self) -> usize { match self { Level::Low => 1, Level::Medium => 2, Level::High => 3 } }
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub display: bool,
    pub presets: bool,
    /// Which button symbol to show; None: the kind of controller in use.
    pub icons: Option<Controller>,
    /// The song card's top left, in units of a screen 1080 high.
    pub x: f32,
    pub y: f32,
    pub seconds: f32,
    pub base_db: f32,
    pub low_db: f32,
    pub high_db: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { display: true, presets: true, icons: None, x: 32.0, y: 645.0, seconds: 11.0, base_db: 0.0, low_db: -8.0, high_db: 6.0 }
    }
}

impl Settings {
    /// The station's gain at a level. Never past +10 dB: loud songs would reach full scale from there (link.rs).
    pub fn db(&self, l: Level) -> f32 {
        (self.base_db + self.step_db(l)).clamp(-30.0, 10.0)
    }

    /// The same level on one of the game's stations: the step alone, from how loud the game plays it (volume_db is
    /// about matching our music to the game's, so it has no part here).
    pub fn their_db(&self, l: Level) -> f32 { self.step_db(l).clamp(-30.0, 10.0) }

    fn step_db(&self, l: Level) -> f32 {
        match l { Level::Low => self.low_db, Level::Medium => 0.0, Level::High => self.high_db }
    }
}

struct State {
    settings: Settings,
    level: Level,
    title: String,
    artist: String,
    presses: Vec<Instant>,
    /// When d-pad down went down, while it is not yet known whether it is a tap or a hold.
    down: Option<Instant>,
    controller: Controller,
    /// when d-pad left went down, the count of the game's song text reads then, and whether the wheel has come up since
    held_since: Option<(Instant, u64)>,
    opened: bool,
    /// d-pad down, not yet acted on; and the card's time on screen
    asked: bool,
    card: Option<(Instant, Instant)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static HELD: AtomicBool = AtomicBool::new(false);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut s = STATE.lock().unwrap_or_else(|p| p.into_inner());
    f(s.get_or_insert_with(|| State { settings: Settings::default(), level: Level::Medium, title: String::new(), artist: String::new(),
        presses: Vec::new(), down: None, controller: Controller::Xbox, held_since: None, opened: false, asked: false, card: None }))
}

const LEVEL_FILE: &str = "sfm_radio_volume.txt";

/// link.rs, at start: the settings from sfm_radio.toml; the volume level last chosen is put back.
pub fn configure(settings: Settings) {
    let level = std::fs::read_to_string(crate::our_dir().join(LEVEL_FILE)).ok()
        .and_then(|t| Level::from_name(&t)).filter(|_| settings.presets).unwrap_or(Level::Medium);
    with(|s| { s.settings = settings; s.level = level; });
    let db = settings.db(level);
    crate::inject::set_volume_db(db);
    if db != 0.0 { log(&format!("hud: station volume {} ({db:+.1} dB against the game's own stations)", level.name())); }
}

/// link.rs: the game is playing our station for the player.
pub fn set_active(on: bool) { ACTIVE.store(on, Ordering::Relaxed); }

/// link.rs: the song now playing.
pub fn set_song(title: &str, artist: &str) { with(|s| { s.title = title.to_string(); s.artist = artist.to_string(); }); }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Controller { PlayStation, Xbox }

/// pad.rs, after each reading: whether d-pad left is held on a controller of this kind, with the game on screen.
pub fn wheel(held: bool, controller: Controller) {
    let was = HELD.swap(held, Ordering::Relaxed);
    if !held { return; }
    with(|s| {
        s.controller = controller;
        if !was { s.held_since = Some((Instant::now(), texts_read())); s.opened = false; }
    });
}

/// How often the game has read a radio's song text (songs.rs): it does so when the wheel comes up, not before.
fn texts_read() -> u64 { crate::songs::WHEEL.load(Ordering::Relaxed) >> 2 }

/// Should that read not be seen, the panel still comes up after this long.
const OPEN_ANYWAY: Duration = Duration::from_millis(600);

fn wheel_is_up(held: Duration, text_read: bool) -> bool { text_read || held >= OPEN_ANYWAY }

/// Whether the held wheel has come up (the button itself is down a moment before the game shows it).
fn opened(s: &mut State, read: u64) -> bool {
    static TOLD: AtomicU32 = AtomicU32::new(0);
    let Some((since, before)) = s.held_since else { return false };
    if !s.opened && wheel_is_up(since.elapsed(), read != before) {
        s.opened = true;
        if TOLD.fetch_add(1, Ordering::Relaxed) < 12 {
            log(&format!("hud: panel up {} ms after d-pad left ({})", since.elapsed().as_millis(),
                if read != before { "the wheel's song text was read" } else { "no song text read seen" }));
        }
    }
    s.opened
}

/// D-pad down held this long is not a tap: it is the game's compass, which the card stays away from.
const TAP_MAX: Duration = Duration::from_millis(300);

/// pad.rs: d-pad down went down.
pub fn down_pressed() { with(|s| s.down = Some(Instant::now())); }

/// pad.rs: d-pad down came up. A tap asks for the card.
pub fn down_released() {
    with(|s| {
        let Some(since) = s.down.take() else { return };
        if tapped(since.elapsed()) { s.asked = true; }
    });
}

fn tapped(held: Duration) -> bool { held < TAP_MAX }

/// Each tick: a press that has become a hold takes the card down, also one from an earlier tap.
fn held_down(s: &mut State) {
    if s.down.is_some_and(|since| !tapped(since.elapsed())) {
        s.down = None;
        s.asked = false;
        s.card = None;
    }
}

/// Puts the card up, or keeps it up for its full time from `now`.
fn show(s: &mut State, now: Instant) {
    let from = s.card.filter(|&(_, until)| now < until).map_or(now + Duration::from_secs_f32(CARD_DELAY), |(from, _)| from);
    s.card = Some((from, now + Duration::from_secs_f32(CARD_DELAY + s.settings.seconds + CARD_OUT)));
}

// The game's vehicle card, measured frame by frame in a 60 fps recording: it fades in and out this fast (the song card
// follows it at these speeds, cardlink.rs). The timer below is only for when the card cannot be followed (the link not in,
// not seen yet, or a tap it did not answer): the card stays `seconds` (11) from its first frame to the start of its fade.
const CARD_DELAY: f32 = 0.05;
const CARD_IN: f32 = 0.133;
const CARD_OUT: f32 = 0.167;

/// How opaque the card is at `now` (0 = not shown).
fn card_alpha(card: Option<(Instant, Instant)>, now: Instant) -> f32 {
    let Some((from, until)) = card else { return 0.0 };
    if now >= until { return 0.0; }
    (now.saturating_duration_since(from).as_secs_f32() / CARD_IN).min((until - now).as_secs_f32() / CARD_OUT).clamp(0.0, 1.0)
}

/// pad.rs: the volume button, pressed with d-pad left held.
pub fn volume_button() {
    with(|s| { if s.presses.len() < 4 { s.presses.push(Instant::now()); } });
}

/// The next level, if the presets are on (Some: the level it now is).
fn step(s: &mut State) -> Option<Level> {
    if !s.settings.presets { return None; }
    s.level = s.level.next();
    Some(s.level)
}

const FADE_IN: f32 = 0.2;
const FADE_OUT: f32 = 0.18;

/// The panel's opacity after `dt` more seconds of the wheel being held or not.
fn fade(alpha: f32, shown: bool, dt: f32) -> f32 {
    if shown { (alpha + dt / FADE_IN).min(1.0) } else { (alpha - dt / FADE_OUT).max(0.0) }
}

// ---- VISE's C interface ----

#[repr(C)] pub struct Str { data: *const u8, len: usize }
fn str_view(s: &'static str) -> Str { Str { data: s.as_ptr(), len: s.len() } }
#[repr(C)] #[derive(Clone, Copy)] pub struct Handle { id: u32, generation: u32 }

type TickFn = unsafe extern "system" fn(*mut c_void, f64);

/// The start of vise_host_api_v1; only what is used here has its type.
#[repr(C)]
pub struct Host {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    ctx: *mut c_void,
    log: usize,
    register_tick: Option<unsafe extern "system" fn(*mut c_void, TickFn, *mut c_void, *mut Handle) -> i32>,
    unregister_tick: Option<unsafe extern "system" fn(*mut c_void, Handle) -> i32>,
    query_capability: usize,
    register_ui: usize,
    unregister_ui: usize,
    invoke_native: Option<unsafe extern "system" fn(*mut c_void, u64, *mut NativeCtx) -> i32>,
}

#[repr(C)]
pub struct PluginInfo { size: u32, abi_major: u16, abi_minor: u16, name: Str, version: Str, author: Str }

#[repr(C)]
struct NativeCtx { size: u32, arg_count: u32, return_count: u32, flags: u32, args: [u64; 32], returns: [u64; 4] }

/// vise_gameui_api_v1: the header, the calls before picture_rgba (71 of them), and picture_rgba.
#[repr(C)]
struct GameUi {
    size: u32,
    version: u32,
    available: u32,
    reserved: u32,
    ctx: *mut c_void,
    before: [usize; 71],
    picture_rgba: Option<unsafe extern "system" fn(*mut c_void, *const c_char, u32, u32, *const u8, usize, *mut u64) -> i32>,
}

struct Glyph { code: u32, x: u16, y: u16, w: u16, h: u16, xoff: i16, advance: i16 }
struct Font { size: u32, pad: i32, glyphs: Vec<Glyph> }
struct Atlas { key: u64, texture_hash: u32, width: u32, height: u32, fonts: Vec<Font> }

const _: () = {
    assert!(std::mem::offset_of!(Host, invoke_native) == 64);
    assert!(std::mem::offset_of!(GameUi, picture_rgba) == 592);
};

/// The picture's name in the game, lower case; its texture's hash is the joaat of it.
const PICTURE: &str = "ow_radio_font\0";

fn joaat(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() { h = h.wrapping_add(b as u32); h = h.wrapping_add(h << 10); h ^= h >> 6; }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

fn our_fonts() -> Vec<Font> {
    font_data::FONTS.iter().map(|&(size, _, _, glyphs)| Font { size, pad: font_data::PAD,
        glyphs: glyphs.iter().map(|&(code, x, y, w, h, xoff, advance)| Glyph { code, x, y, w, h, xoff, advance }).collect() }).collect()
}

const ABI_MAJOR: u16 = 1;
const ABI_MINOR: u16 = 10;

const DRAW_SPRITE_WITH_UV: u64 = 0x9F47_B86C_D5A2_8148;
const SET_DRAW_ORDER: u64 = 0xE374_C7EB_3033_87C6;

struct Game {
    ctx: usize,
    invoke: unsafe extern "system" fn(*mut c_void, u64, *mut NativeCtx) -> i32,
    unregister: Option<(unsafe extern "system" fn(*mut c_void, Handle) -> i32, Handle)>,
    atlas: Option<&'static Atlas>,
    asked: Option<Instant>,
    tries: u32,
    told: String,
    faults: u32,
    alpha: f32,
    drawn_at: Instant,
    meter: viz::Meter,
    theirs: Option<Theirs>,
    looked: Instant,
    station: usize,
    polled: Instant,
    /// the player is in a vehicle (driver or passenger), looked at with the station
    in_vehicle: bool,
    /// the song card's opacity while it follows the game's vehicle card (cardlink.rs)
    linked: f32,
    /// the game's card was shown at the last tick
    was_shown: bool,
    /// a tap while following the card: when, and how many card changes had been seen then (to notice a tap the card
    /// did not answer; the timer shows the song card then)
    tap: Option<(Instant, u32)>,
    ads: crate::ads::Script,
}

static GAME: Mutex<Option<Game>> = Mutex::new(None);

/// VISE calls this once it has loaded the DLL (the DLL has started by itself, from DllMain, as it always did).
#[no_mangle]
pub unsafe extern "system" fn vise_plugin_init(host: *const Host, info: *mut PluginInfo) -> i32 {
    const INVALID: i32 = 1;
    const MISMATCH: i32 = 2;
    if host.is_null() || info.is_null() { return INVALID; }
    let h = &*host;
    if h.abi_major != ABI_MAJOR || (h.size as usize) < std::mem::size_of::<Host>() { return MISMATCH; }
    let out = &mut *info;
    out.size = std::mem::size_of::<PluginInfo>() as u32;
    out.abi_major = ABI_MAJOR;
    out.abi_minor = h.abi_minor.min(ABI_MINOR);
    out.name = str_view("Sunburn FM");
    out.version = str_view(env!("CARGO_PKG_VERSION"));
    out.author = str_view("Sunburn FM");
    let (Some(register), Some(invoke)) = (h.register_tick, h.invoke_native) else {
        log("hud: this VISE has no script ticks or native calls: no track display");
        return 0;
    };
    let mut handle = Handle { id: 0, generation: 0 };
    let status = register(h.ctx, tick, std::ptr::null_mut(), &mut handle);
    if status != 0 {
        log(&format!("hud: VISE refused the tick ({status}): no track display"));
        return 0;
    }
    if let Ok(mut g) = GAME.lock() {
        *g = Some(Game { ctx: h.ctx as usize, invoke, unregister: h.unregister_tick.map(|u| (u, handle)), atlas: None, asked: None, tries: 0,
            told: String::new(), faults: 0,
            alpha: 0.0, drawn_at: Instant::now(), meter: viz::Meter::new(),
            theirs: None, looked: Instant::now(), station: 0, polled: Instant::now(),
            in_vehicle: false, linked: 0.0, was_shown: false, tap: None, ads: Default::default() });
    }
    0
}

#[no_mangle]
pub unsafe extern "system" fn vise_plugin_shutdown(_host: *const Host) {
    let Ok(mut g) = GAME.lock() else { return };
    if let Some(game) = g.take() {
        if let Some((unregister, handle)) = game.unregister { unregister(game.ctx as *mut c_void, handle); }
    }
}

unsafe extern "system" fn tick(_: *mut c_void, _dt: f64) {
    // a panic here would end the game: it cannot unwind into VISE
    let _ = std::panic::catch_unwind(|| {
        let Ok(mut g) = GAME.try_lock() else { return };
        if let Some(game) = g.as_mut() { unsafe { frame(game); } }
    });
}

impl Game {
    unsafe fn call(&mut self, hash: u64, args: &[u64]) -> Option<u64> { self.cells(hash, args).map(|r| r[0]) }

    unsafe fn cells(&mut self, hash: u64, args: &[u64]) -> Option<[u64; 4]> {
        let mut c = NativeCtx { size: std::mem::size_of::<NativeCtx>() as u32, arg_count: args.len() as u32, return_count: 0, flags: 0,
            args: [0; 32], returns: [0; 4] };
        c.args[..args.len()].copy_from_slice(args);
        let status = (self.invoke)(self.ctx as *mut c_void, hash, &mut c);
        if status == 0 { return Some(c.returns); }
        self.faults += 1;
        if self.faults <= 3 { log(&format!("hud: a game call failed ({status}, {hash:#x})")); }
        None
    }

    fn say(&mut self, what: String) {
        if what != self.told { log(&what); self.told = what; }
    }

    /// Our font picture in the game; tried once a second, a few times.
    unsafe fn atlas(&mut self) -> Option<&'static Atlas> {
        if self.atlas.is_some() { return self.atlas; }
        if self.tries >= 30 || self.asked.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) { return None; }
        self.asked = Some(Instant::now());
        self.tries += 1;
        let core: Vec<u16> = "vise_core.dll\0".encode_utf16().collect();
        let module = GetModuleHandleW(core.as_ptr());
        if module.is_null() { self.say("hud: vise_core.dll is not loaded: no track display".into()); return None; }
        let Some(get) = GetProcAddress(module, b"vise_core_get_gameui_api\0".as_ptr()) else {
            self.say("hud: this VISE has no game UI interface: update VISE for the track display".into());
            return None;
        };
        let get: unsafe extern "system" fn(*mut c_void, u32) -> i32 = std::mem::transmute(get);
        let mut ui: GameUi = std::mem::zeroed();
        let size = std::mem::size_of::<GameUi>() as u32;
        if get((&mut ui as *mut GameUi).cast(), size) != 1 || ui.size < size {
            self.say("hud: VISE's game UI is not ready, or too old: update VISE for the track display".into());
            return None;
        }
        let Some(upload) = ui.picture_rgba else { self.say("hud: this VISE cannot take our picture: update VISE".into()); return None };
        // white, shaped by the alpha
        let mut pixels = vec![255u8; (font_data::WIDTH * font_data::HEIGHT * 4) as usize];
        for (px, a) in pixels.chunks_exact_mut(4).zip(include_bytes!("font.a8")) { px[3] = *a; }
        let mut key = 0u64;
        let status = upload(ui.ctx, PICTURE.as_ptr().cast::<c_char>(), font_data::WIDTH, font_data::HEIGHT, pixels.as_ptr(), pixels.len(), &mut key);
        if status != 0 || key == 0 {
            self.say(format!("hud: the font picture was not taken (status {status})"));
            return None;
        }
        self.atlas = Some(Box::leak(Box::new(Atlas { key, texture_hash: joaat(PICTURE.trim_end_matches('\0')),
            width: font_data::WIDTH, height: font_data::HEIGHT, fonts: our_fonts() })));
        self.say("hud: the font picture is in the game".into());
        self.atlas
    }
}

const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
/// AUDIO::_FIND_ENTITY_RADIO_SONG_TEXT / _ARTIST_TEXT: what the radio wheel asks for the playing song's text keys.
const SONG_KEY: u64 = 0x2698_153D_BC2B_0B9A;
const ARTIST_KEY: u64 = 0x4561_E0BA_4D1C_E9CA;
/// VISE::_GET_TEXT_LABEL (key, buffer, size) -> length: the game's words for a text key, read under the game's lock.
const GET_TEXT_LABEL: u64 = 0x5649_5345_5458_4C47;

/// What one of the game's stations is playing for the player, and that station.
struct Theirs { title: String, artist: String, station: usize }

/// The station the player's car radio plays, if it is one of the game's (0: none, ours, or not in a vehicle).
unsafe fn game_station() -> usize {
    let image = crate::image_base();
    if image == 0 { return 0; }
    let r = radio_object(image);
    if r == 0 || !radio_on(r) || player_emitter(image, r) == 0 { return 0; }
    let st = player_station(image, r);
    if st == crate::setup::CLONE.load(Ordering::Relaxed) { 0 } else { st }
}

/// The player is in a vehicle, driver or passenger (the radio object's player vehicle, R+0xF90).
unsafe fn in_vehicle() -> bool {
    let image = crate::image_base();
    if image == 0 { return false; }
    let r = radio_object(image);
    r != 0 && rq(r + O_PLAYER_VEH) != 0
}

/// How fast the song card follows the game's card in and out: the vehicle card's own fades.
fn follow(alpha: f32, shown: bool, dt: f32) -> f32 {
    if shown { (alpha + dt / CARD_IN).min(1.0) } else { (alpha - dt / CARD_OUT).max(0.0) }
}

/// What the song card does at a tick while it follows the game's vehicle card.
#[derive(Debug, PartialEq)]
struct Follow { shown: bool, use_timer: bool }

/// `game_shown`: the vehicle card now; `can`: the song card may show (in a vehicle, the radio playing a song, the wheel
/// down); `tap`: a tap is waiting for the card's answer: (how long ago, changes then, now).
fn follow_step(game_shown: bool, can: bool, tap: Option<(Duration, u32, u32)>) -> Follow {
    let unanswered = tap.is_some_and(|(ago, then, now)| ago >= TAP_ANSWER && now == then);
    Follow { shown: game_shown && can, use_timer: unanswered && can }
}

/// A tap the game's card should answer within this long (it showed ~0.12 s after the button came up, 2026-12-27).
const TAP_ANSWER: Duration = Duration::from_millis(600);

impl Game {
    unsafe fn label(&mut self, key: u64) -> Option<String> {
        // the key is the low half: a hash with its top bit set comes back sign-extended (0xffffffff8ca0d6d5)
        let key = key as u32 as u64;
        if key == 0 { return None; }
        let mut buf = [0u8; 256];
        self.cells(GET_TEXT_LABEL, &[key, buf.as_mut_ptr() as u64, buf.len() as u64])?;
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let text = String::from_utf8_lossy(&buf[..end]).trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    /// The song on the game's station the player hears (None: no such station, or it names no song: talk, adverts).
    unsafe fn their_song(&mut self) -> Option<Theirs> {
        let station = game_station();
        if station == 0 { return None; }
        let ped = self.cells(PLAYER_PED_ID, &[])?;
        // the song of the player's ped, and if the game has none for it, of the vehicle they are in
        let mut who = [ped[0], ped[1]];
        let mut asked = "ped";
        crate::songs::ASKING.store(true, Ordering::Relaxed);
        let mut key = self.call(SONG_KEY, &who).unwrap_or(0);
        if key == 0 {
            if let Some(v) = self.cells(VEHICLE_PED_IS_USING, &who) {
                who = [v[0], v[1]];
                asked = "vehicle";
                key = self.call(SONG_KEY, &who).unwrap_or(0);
            }
        }
        let artist_key = if key == 0 { 0 } else { self.call(ARTIST_KEY, &who).unwrap_or(0) };
        crate::songs::ASKING.store(false, Ordering::Relaxed);
        let title = self.label(key).unwrap_or_default();
        let artist = self.label(artist_key).unwrap_or_default();
        static TOLD: Mutex<(u32, String)> = Mutex::new((0, String::new()));
        if let Ok(mut t) = TOLD.lock() {
            let line = format!("hud: game station song from the {asked}: {:#010x} {title:?} / {:#010x} {artist:?}",
                key as u32, artist_key as u32);
            if t.0 < 80 && t.1 != line { log(&line); *t = (t.0 + 1, line); }
        }
        (!title.is_empty() || !artist.is_empty()).then_some(Theirs { title, artist, station })
    }
}

/// One script tick: act on presses, then draw while the panel is up.
unsafe fn frame(game: &mut Game) {
    let now = Instant::now();
    let dt = now.duration_since(game.drawn_at).as_secs_f32().min(0.1);
    game.drawn_at = now;
    let presses = with(|s| std::mem::take(&mut s.presses));
    if game.faults >= 20 { viz::set_on(false); return; }
    let mut ads = std::mem::take(&mut game.ads);
    ads.tick(&mut |n, a| game.call(n, a));
    game.ads = ads;
    // the game station the player's car radio plays (0: none): looked at ten times a second
    if game.polled.elapsed() >= Duration::from_millis(100) {
        game.polled = now;
        game.station = game_station();
        game.in_vehicle = in_vehicle();
    }
    let ours = game.station == 0 && ACTIVE.load(Ordering::Relaxed);
    let tuned = ours || game.station != 0;
    let their_db = with(|s| if s.settings.presets { s.settings.their_db(s.level) } else { 0.0 });
    // an advert among our songs keeps to volume_db as they do
    let their_db = if crate::ads::ON_AIR.load(Ordering::Relaxed) { with(|s| if s.settings.presets { s.settings.db(s.level) } else { s.settings.base_db }) } else { their_db };
    crate::inject::set_theirs(game.station, their_db);
    let held = HELD.load(Ordering::Relaxed);
    for at in presses {
        if at.elapsed() > Duration::from_secs(1) { continue; }
        if !tuned { log("hud: volume button ignored: no station is playing for the player"); continue; }
        if let Some((level, db)) = with(|s| step(s).map(|l| (l, s.settings.db(l)))) {
            crate::inject::set_volume_db(db);
            if let Err(e) = std::fs::write(crate::our_dir().join(LEVEL_FILE), level.name()) { log(&format!("hud: volume level not saved: {e}")); }
            if game.station != 0 {
                log(&format!("hud: volume {} (the game's station)", level.name()));
            } else {
                log(&format!("hud: volume {} ({db:+.1} dB)", level.name()));
            }
        }
    }
    let up = held && tuned && with(|s| opened(s, texts_read()));
    game.alpha = fade(game.alpha, up, dt);
    // d-pad down, or the card is up on one of the game's stations: what that station plays (looked at twice a second)
    with(held_down);
    let (tapped_now, showing, display) = with(|s| (std::mem::take(&mut s.asked), s.card.is_some_and(|(_, until)| now < until), s.settings.display));
    // never on foot: the station can go on playing after the player gets out
    let tapped_now = tapped_now && display && game.in_vehicle;
    // the game's vehicle card, once the link has seen it (cardlink.rs); before that, and if it stops answering taps, the
    // song card's own timer
    let game_shown = crate::cardlink::shown();
    let changes = crate::cardlink::changes();
    if game_shown.is_some() && tapped_now { game.tap = Some((now, changes)); }
    let pending = game.tap.map(|(at, then)| (now.duration_since(at), then, changes));
    if game.tap.is_some_and(|(at, then)| changes != then || now.duration_since(at) >= TAP_ANSWER) { game.tap = None; }
    let rose = game_shown == Some(true) && !game.was_shown;
    let asked = if game_shown.is_some() { rose || pending.is_some_and(|(ago, then, now)| ago >= TAP_ANSWER && now == then) } else { tapped_now };
    if !ours && (asked || tapped_now || ((showing || game_shown == Some(true)) && game.looked.elapsed() >= Duration::from_millis(500))) {
        game.looked = now;
        game.theirs = game.their_song();
    }
    if ours { game.theirs = None; }
    let has_song = ours || game.theirs.is_some();
    let can = display && game.in_vehicle && tuned && has_song && !up;
    let step = game_shown.map(|g| follow_step(g, can, pending));
    let fell = game_shown == Some(false) && game.was_shown;
    if let Some(g) = game_shown {
        if g && !game.was_shown {
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Ordering::Relaxed) { log("hud: the game's vehicle card came up: the song card follows it from now on"); }
        }
        game.was_shown = g;
    }
    if let Some(st) = &step { game.linked = follow(game.linked, st.shown, dt); } else { game.linked = 0.0; }
    let timer_asked = match &step { Some(st) => st.use_timer, None => tapped_now };
    if step.as_ref().is_some_and(|st| st.use_timer) {
        static TOLD: AtomicU32 = AtomicU32::new(0);
        if TOLD.fetch_add(1, Ordering::Relaxed) < 10 { log("hud: the game's vehicle card did not answer a tap: the song card's own timer this time"); }
        game.tap = None;
    }
    let (card, settings) = with(|s| {
        if timer_asked && has_song && game.in_vehicle {
            log("hud: d-pad down tapped: showing the track");
            show(s, now);
        }
        // the wheel names the song itself and takes the game's HUD away: the card goes with it; never on foot
        if !has_song || up || !game.in_vehicle { s.card = None; }
        // the game's card went down: a timer card shown for a tap it did not answer goes with it
        if fell { s.card = None; }
        // the bars' samples are taken from the press on, so they are moving when the card appears
        let on = s.card.is_some_and(|(_, until)| now < until) || game.linked > 0.0 || step.as_ref().is_some_and(|st| st.shown);
        viz::set_on(on);
        // our audio is tapped where we feed it in; a game station's where the game mixes it (inject.rs)
        viz::set_station(match &game.theirs { Some(t) if on => t.station, _ => 0 });
        (card_alpha(s.card, now).max(game.linked), s.settings)
    });
    let row = if settings.presets { game.alpha } else { 0.0 };
    // asked for ahead, so the first press finds the picture there
    if !ours && card <= 0.0 && row <= 0.0 { return; }
    let Some(atlas) = game.atlas() else { return };
    if card <= 0.0 && row <= 0.0 { return; }
    if card > 0.0 { game.meter.frame(dt); }
    let (mut title, mut artist, level, controller) = with(|s| (s.title.clone(), s.artist.clone(), s.level, s.controller));
    if let Some(t) = &game.theirs { title = t.title.clone(); artist = t.artist.clone(); }
    let view = View { title: &title, artist: &artist, level, controller: settings.icons.unwrap_or(controller), heights: game.meter.heights };
    // the song card stands on the game's card: when the area name or a GPS instruction pushes that up, it goes up too
    let mut placed = settings;
    if card > 0.0 {
        if let Some(up) = crate::cardlink::raised() { placed.y -= up; }
    }
    draw(game, atlas, &placed, &view, card, row);
}

/// The game window's (width, height), for sizes and the font size to pick; the last known one while there is none.
fn screen() -> (f32, f32) {
    static LAST: Mutex<(f32, f32)> = Mutex::new((1920.0, 1080.0));
    let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(now) = crate::close::game_size() { *last = now; }
    *last
}

/// The size whose glyphs were drawn nearest to `px` pixels.
fn pick(atlas: &Atlas, px: f32) -> Option<&Font> {
    atlas.fonts.iter().min_by(|a, b| (a.size as f32 - px).abs().total_cmp(&(b.size as f32 - px).abs()))
}

/// A text's glyphs and their x offsets (atlas pixels), cut with "..." past `max` pixels. A character the font does not
/// have shows as "?".
fn layout<'a>(glyphs: &'a [Glyph], text: &str, max: f32) -> Vec<(&'a Glyph, f32)> {
    let find = |c: char| glyphs.iter().find(|g| g.code == c as u32);
    let mut out = Vec::new();
    let mut pen = 0.0;
    for c in text.chars() {
        let Some(g) = find(c).or_else(|| find('?')) else { continue };
        out.push((g, pen));
        pen += g.advance as f32;
    }
    if pen > max {
        if let Some(dot) = find('.') {
            let room = max - 3.0 * dot.advance as f32;
            while out.last().is_some_and(|(g, at)| at + g.advance as f32 > room || g.code == ' ' as u32) { out.pop(); }
            let mut pen = out.last().map_or(0.0, |(g, at)| at + g.advance as f32);
            for _ in 0..3 { out.push((dot, pen)); pen += dot.advance as f32; }
        }
    }
    out
}

struct Canvas<'a> { game: &'a mut Game, atlas: &'static Atlas, width: f32, px: f32 }

impl Canvas<'_> {
    /// One piece of the atlas at (x, y, w, h) in units of a screen 1080 high.
    unsafe fn sprite(&mut self, (x, y, w, h): (f32, f32, f32, f32), (ax, ay, aw, ah): (u16, u16, u16, u16), [r, g, b]: Rgb, alpha: f32) {
        let f = |v: f32| v.to_bits() as u64;
        let (tw, th) = (self.atlas.width as f32, self.atlas.height as f32);
        let (nw, nh) = (w / self.width, h / 1080.0);
        let (key, hash) = (self.atlas.key, self.atlas.texture_hash as u64);
        self.game.call(DRAW_SPRITE_WITH_UV, &[key, hash, f(x / self.width + nw / 2.0), f(y / 1080.0 + nh / 2.0), f(nw), f(nh), f(0.0),
            r as u64, g as u64, b as u64, (alpha * 255.0).round() as u64,
            f(ax as f32 / tw), f(ay as f32 / th), f((ax + aw) as f32 / tw), f((ay + ah) as f32 / th)]);
    }

    /// A plain block of one color.
    unsafe fn block(&mut self, at: (f32, f32, f32, f32), color: Rgb, alpha: f32) {
        // the middle of the plain square: its edges would blend with what lies next to it in the picture
        let (x, y, w, h) = font_data::WHITE;
        self.sprite(at, (x + w / 4, y + h / 4, w / 2, h / 2), color, alpha);
    }

    /// A symbol or a block over the same soft shadow as the text.
    unsafe fn shadowed(&mut self, (x, y, w, h): (f32, f32, f32, f32), uv: (u16, u16, u16, u16), alpha: f32) {
        self.sprite((x + 1.6, y + 1.6, w, h), uv, BLACK, alpha * 0.55);
        self.sprite((x, y, w, h), uv, WHITE, alpha);
    }

    /// A line of text centred on `middle`, made smaller (down to `least`) to fit `max` before it is cut.
    unsafe fn centred(&mut self, text: &str, (middle, y): (f32, f32), size: f32, least: f32, max: f32, alpha: f32, px: f32, color: Rgb) {
        let Some(font) = pick(self.atlas, size * px) else { return };
        let full = width_of(&font.glyphs, text) * size / font.size as f32;
        let size = fitted(size, least, full, max);
        let Some(font) = pick(self.atlas, size * px) else { return };
        let width = width_of(&font.glyphs, text) * size / font.size as f32;
        self.line(font, text, (middle - width.min(max) / 2.0, y), size, max, alpha, color, false);
    }

    /// A line of text with its top left at (x, y), `size` units high, over a soft shadow as the game's own HUD text has.
    unsafe fn text(&mut self, font: &Font, text: &str, at: (f32, f32), size: f32, max: f32, alpha: f32) {
        self.line(font, text, at, size, max, alpha, WHITE, true);
    }

    unsafe fn line(&mut self, font: &Font, text: &str, (x, y): (f32, f32), size: f32, max: f32, alpha: f32, ink: Rgb, shadow: bool) {
        let scale = size / font.size as f32;
        let line = layout(&font.glyphs, text, max / scale);
        let px = self.px;
        // where the font was drawn for this size, one of its pixels is one of the screen's: nothing to blur
        let dots = if (scale * px - 1.0).abs() < 0.02 { 1.0 } else { scale * px };
        let left = (x * px).round();
        let top = (y * px - font.pad as f32 * dots).round();
        for (color, offset, a) in [(BLACK, 1.6, alpha * 0.55), (ink, 0.0, alpha)] {
            if offset > 0.0 && !shadow { continue; }
            for (g, at) in &line {
                if g.code == ' ' as u32 || g.code == 0xa0 { continue; }
                let gx = (left + (at + g.xoff as f32) * dots).round();
                // without its last column, always empty: the box of "U" ends at the picture's own edge, where the game
                // blends in the other side of the picture, the white square (a thin line right of the letter)
                let w = g.w - 1;
                self.sprite(((gx / px) + offset, (top / px) + offset, w as f32 * dots / px, g.h as f32 * dots / px), (g.x, g.y, w, g.h), color, a);
            }
        }
    }
}

type Rgb = [u8; 3];
const BLACK: Rgb = [0, 0, 0];
const WHITE: Rgb = [255, 255, 255];
/// The card's two grounds and its second line, as the game's vehicle card has them.
const HEAD: Rgb = [28, 28, 37];
const FOOT: Rgb = [37, 36, 35];
const GREY: Rgb = [165, 165, 165];

fn width_of(glyphs: &[Glyph], text: &str) -> f32 {
    text.chars().filter_map(|c| glyphs.iter().find(|g| g.code == c as u32).or_else(|| glyphs.iter().find(|g| g.code == '?' as u32)))
        .map(|g| g.advance as f32).sum()
}

/// The size for a line that is `full` wide at `size`: smaller to fit `max`, never under `least`.
fn fitted(size: f32, least: f32, full: f32, max: f32) -> f32 { if full <= max { size } else { (size * max / full).max(least) } }

struct View<'a> { title: &'a str, artist: &'a str, level: Level, controller: Controller, heights: [f32; viz::BARS] }

// the vehicle card on a 1080 screen: 302 wide, its top at 765; ours ends 7 above that
const CARD_WIDTH: f32 = 302.0;
const HEAD_HEIGHT: f32 = 72.0;
const FOOT_HEIGHT: f32 = 41.0;
const TITLE_SIZE: f32 = 28.0; // the font has this size drawn: sharp on a 1080 screen
const ARTIST_SIZE: f32 = 28.0;
const BAR_WIDTH: f32 = 4.0;
const BAR_STEP: f32 = 8.0;
const BAR_HEIGHT: f32 = 34.0;
/// The volume row: left edge, top, and the size of its text and symbols.
const ROW: (f32, f32) = (32.0, 984.0);
const LABEL_SIZE: f32 = 28.0;
const ICON: f32 = 40.0;
/// SET_SCRIPT_GFX_DRAW_ORDER: over the HUD and screen fades, to stay clear of the radio wheel's blur.
const ORDER: u64 = 7;

/// `card`, `row`: how opaque the song card and the volume row are (0: not drawn).
unsafe fn draw(game: &mut Game, atlas: &'static Atlas, s: &Settings, v: &View, card: f32, row: f32) {
    let (sw, sh) = screen();
    let width = 1080.0 * sw / sh;
    game.call(SET_DRAW_ORDER, &[ORDER]);
    static TOLD: AtomicU32 = AtomicU32::new(0);
    if TOLD.load(Ordering::Relaxed) == 0 {
        TOLD.store(1, Ordering::Relaxed);
        log(&format!("hud: drawing on a {sw:.0}x{sh:.0} window, {:?} symbols", v.controller));
    }
    let px = sh / 1080.0;
    let mut c = Canvas { game, atlas, width, px };
    if card > 0.0 {
        let a = card;
        let middle = s.x + CARD_WIDTH / 2.0;
        c.block((s.x, s.y, CARD_WIDTH, HEAD_HEIGHT), HEAD, a * 0.92);
        c.block((s.x, s.y + HEAD_HEIGHT, CARD_WIDTH, FOOT_HEIGHT), FOOT, a * 0.92);
        // the middle of the record, faint behind the names
        let (rx, ry, rw, rh) = font_data::RECORD;
        let cut = HEAD_HEIGHT as u16;
        c.sprite((middle - rw as f32 / 2.0, s.y, rw as f32, HEAD_HEIGHT), (rx, ry + (rh - cut) / 2, rw, cut), WHITE, a * 0.075);
        let max = CARD_WIDTH - 20.0;
        // a song of the game's can lack one of the two: the other then sits in the middle
        let (title_y, artist_y) = match (v.title.is_empty(), v.artist.is_empty()) { (false, false) => (6.0, 34.0), _ => (20.0, 20.0) };
        c.centred(&v.title.to_uppercase(), (middle, s.y + title_y), TITLE_SIZE, 22.0, max, a, px, WHITE);
        c.centred(&v.artist.to_uppercase(), (middle, s.y + artist_y), ARTIST_SIZE, 21.0, max, a, px, GREY);
        let left = middle - (viz::BARS as f32 * BAR_STEP - (BAR_STEP - BAR_WIDTH)) / 2.0;
        let mid = s.y + HEAD_HEIGHT + 20.0;
        for (i, h) in v.heights.iter().enumerate() {
            let h = 3.0 + h * (BAR_HEIGHT - 3.0);
            c.block((left + i as f32 * BAR_STEP, mid - h / 2.0, BAR_WIDTH, h), WHITE, a * 0.92);
        }
    }
    if row <= 0.0 { return; }
    let a = row;
    let (x, y) = ROW;
    let (wx, wy, ww, wh) = font_data::WHITE;
    let plain = (wx + ww / 4, wy + wh / 4, ww / 2, wh / 2);
    // three rising bars, as many lit as the level
    for (i, h) in [12.0f32, 21.0, 30.0].into_iter().enumerate() {
        c.shadowed((x + 20.0 + i as f32 * 14.0, y + 49.0 - h, 9.0, h), plain, if i < v.level.bars() { a } else { a * 0.3 });
    }
    let Some(label) = pick(atlas, LABEL_SIZE * px) else { return };
    let name = match v.level { Level::Low => "LOW", Level::Medium => "MEDIUM", Level::High => "HIGH" };
    c.text(label, name, (x + 72.0, y + 17.0), LABEL_SIZE, 120.0, a);
    // the buttons follow the level's name, however long it is
    let hint = x + 72.0 + width_of(&label.glyphs, name) * LABEL_SIZE / label.size as f32 + 38.0;
    let button = match v.controller { Controller::PlayStation => font_data::TRIANGLE, Controller::Xbox => font_data::XBOX_Y };
    c.shadowed((hint, y + 14.0, ICON, ICON), font_data::DPAD_LEFT, a);
    c.text(label, "+", (hint + 49.0, y + 17.0), LABEL_SIZE, 40.0, a * 0.75);
    c.shadowed((hint + 72.0, y + 14.0, ICON, ICON), button, a);
}

#[cfg(test)]
mod follow_tests {
    use super::*;

    /// line() leaves each glyph's last column out: nothing is lost, and no glyph reaches the picture's edge.
    #[test]
    fn a_glyphs_last_column_is_empty() {
        let picture = include_bytes!("font.a8");
        for (size, _, _, glyphs) in font_data::FONTS {
            for &(code, x, y, w, h, _, _) in *glyphs {
                if w == 0 { continue; }
                let last = x as usize + w as usize - 1;
                for row in y..y + h { assert_eq!(picture[row as usize * font_data::WIDTH as usize + last], 0, "size {size}, {code}"); }
                assert!(last < font_data::WIDTH as usize);
            }
        }
    }

    #[test]
    fn follows_the_game_card_only_when_it_may_show() {
        assert_eq!(follow_step(true, true, None), Follow { shown: true, use_timer: false });
        // radio off, on foot or the wheel up: not shown, even with the game's card up
        assert_eq!(follow_step(true, false, None), Follow { shown: false, use_timer: false });
        assert_eq!(follow_step(false, true, None), Follow { shown: false, use_timer: false });
    }

    #[test]
    fn a_tap_the_card_does_not_answer_falls_back_to_the_timer() {
        let late = TAP_ANSWER + Duration::from_millis(1);
        assert!(follow_step(false, true, Some((late, 7, 7))).use_timer);
        // answered (a change came), still waiting, or the song card may not show: no timer
        assert!(!follow_step(false, true, Some((late, 7, 8))).use_timer);
        assert!(!follow_step(false, true, Some((Duration::from_millis(100), 7, 7))).use_timer);
        assert!(!follow_step(false, false, Some((late, 7, 7))).use_timer);
    }

    #[test]
    fn fades_at_the_vehicle_cards_own_speed() {
        let a = follow(0.0, true, CARD_IN / 2.0);
        assert!((a - 0.5).abs() < 1e-4);
        assert_eq!(follow(a, true, 1.0), 1.0);
        let b = follow(1.0, false, CARD_OUT / 2.0);
        assert!((b - 0.5).abs() < 1e-4);
        assert_eq!(follow(b, false, 1.0), 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_shows_the_card_and_a_hold_does_not() {
        assert!(tapped(Duration::from_millis(120)));
        assert!(!tapped(Duration::from_millis(450)));
    }

    #[test]
    fn the_games_stations_take_the_step_alone() {
        let s = Settings { base_db: -3.0, low_db: -8.0, high_db: 6.0, ..Settings::default() };
        assert_eq!([Level::Low, Level::Medium, Level::High].map(|l| s.their_db(l)), [-8.0, 0.0, 6.0]);
        assert_eq!(s.db(Level::Medium), -3.0);
    }

    fn state() -> State {
        State { settings: Settings::default(), level: Level::Medium, title: String::new(), artist: String::new(), presses: Vec::new(), down: None,
            controller: Controller::Xbox, held_since: None, opened: false, asked: false, card: None }
    }

    #[test]
    fn the_button_steps_the_volume_and_the_panel_fades() {
        let mut s = state();
        assert_eq!(step(&mut s), Some(Level::High));
        assert_eq!(step(&mut s), Some(Level::Low));
        assert_eq!(step(&mut s), Some(Level::Medium));
        s.settings.presets = false;
        assert_eq!(step(&mut s), None);
        assert_eq!(fade(0.0, true, 1.0), 1.0);
        assert_eq!(fade(1.0, false, 1.0), 0.0);
        assert!(fade(0.0, true, 0.05) > 0.0 && fade(0.0, true, 0.05) < 1.0);
    }

    #[test]
    fn the_panel_waits_for_the_wheel() {
        let ms = Duration::from_millis;
        assert!(!wheel_is_up(ms(100), false));
        assert!(wheel_is_up(ms(100), true));
        assert!(wheel_is_up(ms(600), false));
        assert_eq!(fitted(46.0, 32.0, 200.0, 391.0), 46.0);
        assert_eq!(fitted(46.0, 32.0, 2000.0, 391.0), 32.0);
    }

    #[test]
    fn the_card_stays_as_long_as_the_money() {
        let (mut s, t) = (state(), Instant::now());
        let at = |n: f32| t + Duration::from_secs_f32(n);
        assert_eq!(card_alpha(s.card, t), 0.0);
        show(&mut s, t);
        assert_eq!(card_alpha(s.card, at(0.03)), 0.0); // the vehicle card is not up yet either
        assert_eq!(card_alpha(s.card, at(5.0)), 1.0);
        assert_eq!(card_alpha(s.card, at(11.0)), 1.0);
        assert_eq!(card_alpha(s.card, at(11.4)), 0.0);
        show(&mut s, at(8.0)); // pressed again: the full time from here, with no new fade in
        assert_eq!(card_alpha(s.card, at(8.01)), 1.0);
        assert_eq!(card_alpha(s.card, at(19.0)), 1.0);
    }

    #[test]
    fn levels_keep_under_the_ceiling() {
        let s = Settings { base_db: 8.0, ..Settings::default() };
        assert_eq!(s.db(Level::High), 10.0);
        assert_eq!(s.db(Level::Medium), 8.0);
        assert_eq!(Level::from_name(" high\n"), Some(Level::High));
    }
}

#[cfg(test)]
mod tick_tests {
    use super::*;
    unsafe extern "system" fn native(_: *mut c_void, _: u64, _: *mut NativeCtx) -> i32 { 1 }

    /// The first script ticks come before the stations are set up: nothing of the game's to read yet (2026-12-31: the
    /// adverts test read station 0 there, and the whole display was dead from then on).
    #[test]
    fn ticks_before_any_station_do_no_harm() {
        crate::setup::CLONE.store(0, Ordering::SeqCst);
        *GAME.lock().unwrap() = Some(Game { ctx: 0, invoke: native, unregister: None, atlas: None, asked: None, tries: 0,
            told: String::new(), faults: 0, alpha: 0.0, drawn_at: Instant::now(), meter: viz::Meter::new(),
            theirs: None, looked: Instant::now(), station: 0, polled: Instant::now(),
            in_vehicle: false, linked: 0.0, was_shown: false, tap: None, ads: Default::default() });
        for _ in 0..5 { unsafe { tick(std::ptr::null_mut(), 0.016); } }
        assert!(GAME.try_lock().is_ok(), "still ticking");
        *GAME.lock().unwrap() = None;
    }
}
