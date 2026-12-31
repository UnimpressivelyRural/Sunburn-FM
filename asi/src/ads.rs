//! PROTOTYPE, off by default (sfm_radio.toml `radio_ads`), not tried in the game yet: the game's own radio adverts
//! between Spotify songs.
//!
//! A custom station is a copy of one of the game's stations and still runs that station's programme, adverts included;
//! inject.rs writes Spotify over it. For a break: the link pauses Spotify as a song ends, the script tick skips the
//! hidden programme forward (muted) until an advert starts, inject.rs then leaves the game's audio alone, and when the
//! advert is over the link starts the next song. Nothing is recorded or shipped: the game plays its own file.
//!
//! Seeking a break with the station-skip native between songs was shown to work in game by kunaiss's GTA-6 Custom Radio
//! Station; this is an independent implementation (no code or data from it).
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::time::Instant;

pub const TRACK_SOUND_NAME: u64 = 0x82C1_2348_BE8E_F532;
pub const TRACK_DURATION: u64 = 0xBD16_1DCE_A282_7A85;
pub const TRACK_REMAINING: u64 = 0xC5B4_8E0F_BDE6_25BF;
pub const MUSIC_ONLY: u64 = 0xFD27_45E8_8448_6216;
pub const SKIP_FORWARD: u64 = 0x26B0_B995_9763_0CA0;

/// How a break is searched for and how much of it is heard.
#[derive(Clone, Copy, Debug)]
pub struct Tune {
    /// An item this long (seconds) is taken for an advert (or the news): songs are longer, station idents and DJ lines shorter.
    pub min: f32, pub max: f32,
    /// Longest search (silence); then on with the music.
    pub search: f64,
    /// At most this much of an advert is heard.
    pub air: f64,
    /// No advert found: this much of whatever the hidden station plays is let through (0: nothing). For testing.
    pub any: f64,
    /// Seconds between two skips, and where a skip lands: this far past the end of what is on (negative: before it, and the
    /// next item starts by itself).
    pub every: f64, pub over: f32,
    /// An advert under way counts, if this much of it (seconds) is left.
    pub join: f32,
}
impl Tune { pub const NORMAL: Tune = Tune { min: 25.0, max: 75.0, search: 8.0, air: f64::INFINITY, any: 0.0, every: 0.15, over: 0.1, join: f32::INFINITY }; }
/// Past an advert's own length by this much with the same item still on: something is wrong, on with the music.
const OVERRUN: f64 = 30.0;
/// Back on the station: this long for the advert that was left to show up.
const BACK_WAIT: f64 = 0.7;

/// What the hidden programme is playing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item { pub id: u32, pub len: f32, pub left: f32, pub kind: Kind }
/// From the station's own lists (catalog.rs); Unknown: told by its length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Advert, Other, Unknown }

#[derive(Debug, PartialEq)]
pub enum Act { Wait, Skip(f32), OnAir, Anything(&'static str), Over(&'static str) }

/// One break: how many adverts are still to come, and what is on.
pub struct Break { tune: Tune, anything: Option<f64>, left: u32, first: Option<u32>, started: f64, skipped: f64, skipped_id: u32, on_air: Option<(u32, f64, f32)>, aired: bool, back: Option<(u32, f32)> }

impl Break {
    pub fn new(adverts: u32, now: f64, tune: Tune) -> Self {
        Break { tune, anything: None, left: adverts.max(1), first: None, started: now, skipped: f64::NEG_INFINITY, skipped_id: 0, on_air: None, aired: false, back: None }
    }
    /// Back on the station while the advert `id` should still be on: the rest of it is heard, if it is.
    pub fn back(now: f64, id: u32, len: f32) -> Self { Break { back: Some((id, len)), ..Break::new(1, now, Tune::NORMAL) } }

    pub fn live(&self) -> bool { self.on_air.is_some() || self.anything.is_some() }

    /// No advert to be had: over, or (testing) whatever is on, for a moment.
    fn none(&mut self, now: f64, why: &'static str) -> Act {
        if self.tune.any <= 0.0 || self.aired { return Act::Over(why); }
        self.anything = Some(now);
        Act::Anything(why)
    }

    pub fn step(&mut self, now: f64, item: Option<Item>) -> Act {
        if let Some((id, len)) = self.back {
            if item.is_some_and(|i| i.id == id) {
                (self.back, self.on_air) = (None, Some((id, now, len)));
                return Act::OnAir;
            }
            // the game may need a moment to say what is on
            return if now - self.started >= BACK_WAIT { Act::Over("the advert is not on any more") } else { Act::Wait };
        }
        if let Some(since) = self.anything {
            return if now - since >= self.tune.any { Act::Over("done (no advert, only what was on)") } else { Act::Wait };
        }
        if self.on_air.is_some_and(|(_, since, _)| now - since >= self.tune.air) { return Act::Over("done (cut short)"); }
        if let Some((id, since, len)) = self.on_air {
            match item {
                Some(i) if i.id == id => return if now - since > len as f64 + OVERRUN { Act::Over("the advert did not end") } else { Act::Wait },
                None => return if now - since > len as f64 + OVERRUN { Act::Over("the station stopped") } else { Act::Wait },
                Some(_) => {}
            }
            self.on_air = None;
            self.left -= 1;
            if self.left == 0 { return Act::Over("done"); }
            // the next one: from where the programme is now, usually an advert of the same break
            (self.first, self.started, self.skipped) = (None, now, f64::NEG_INFINITY);
            self.aired = true;
        }
        if now - self.started > self.tune.search { return self.none(now, if self.aired { "done (no further advert)" } else { "no advert came up" }); }
        let Some(i) = item else { return Act::Wait };
        // only one heard from its start: what was on when the search began is under way (after an advert, it just began)
        let fresh = self.aired || self.first.is_some_and(|f| f != i.id);
        if self.first.is_none() { self.first = Some(i.id); }
        if fresh && (i.kind == Kind::Advert || (i.kind == Kind::Unknown && (self.tune.min..=self.tune.max).contains(&i.len))) && (i.len - i.left < 3.0 || i.left >= self.tune.join) {
            self.on_air = Some((i.id, now, i.len));
            return Act::OnAir;
        }
        // the same item again so soon: the skip has not worked through yet, a second one would go past what comes next
        if now - self.skipped >= if i.id == self.skipped_id { 0.6 } else { self.tune.every } && i.left > 0.0 && i.left < 3600.0 && i.left + self.tune.over > 0.1 {
            // At times the game starts whatever is skipped to somewhere in its middle (2026-12-31: 29 skips, 26 of them to
            // adverts under way). What follows by itself starts at its start: to just before the end of such an advert.
            let under_way = i.kind == Kind::Advert && self.first != Some(i.id) && i.left > 1.0;
            (self.skipped, self.skipped_id) = (now, i.id);
            return Act::Skip(if under_way { i.left - 0.15 } else { i.left + self.tune.over });
        }
        Act::Wait
    }
}

// ---- between the link thread (Spotify) and VISE's script tick (native calls)

/// 0: none, 1: the link asked for a break, 2: searching or on air, 4: off the adverts, 3: over (the link starts the next song).
static PHASE: AtomicU32 = AtomicU32::new(0);
static STATION: AtomicUsize = AtomicUsize::new(0);
/// Its name hash, what the natives take.
static HASH: AtomicU32 = AtomicU32::new(0);
static ADVERTS: AtomicU32 = AtomicU32::new(1);
/// inject.rs leaves the station's own audio as the game made it.
pub static ON_AIR: AtomicBool = AtomicBool::new(false);
/// Native calls have not been refused.
static WORKS: AtomicBool = AtomicBool::new(true);
/// The script tick's last run (ms, clock_ms; 0: never).
static TICK_MS: AtomicU64 = AtomicU64::new(0);
/// A script tick this long ago: it does not run any more (VISE stops the ticks of a plugin that crashed in one).
const STALLED_MS: u64 = 2000;
fn clock_ms() -> u64 {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}
fn alive(last: u64, now: u64) -> bool { last != 0 && now.saturating_sub(last) < STALLED_MS }
/// The script tick runs. A break must never be left to one that does not: Spotify would stay paused.
pub fn ticking() -> bool { alive(TICK_MS.load(SeqCst), clock_ms()) }
pub fn can() -> bool { ticking() && WORKS.load(SeqCst) }
static TUNE: std::sync::Mutex<Tune> = std::sync::Mutex::new(Tune::NORMAL);
/// `resume`: the song goes on where it was stopped (else the next one starts).
static RESUME: AtomicBool = AtomicBool::new(false);
pub fn resume() -> bool { RESUME.load(SeqCst) }
/// The game's station whose adverts are next on `station` (its name hash): the ones of its profile in turn, from a random
/// one on. None: no adverts there.
pub fn lender(station: u32) -> Option<u32> {
    static TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let all = crate::spotify::ads_of(station);
    let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_millis()) + 1;
    let _ = TURN.compare_exchange(0, start, SeqCst, SeqCst);
    all.get(TURN.fetch_add(1, SeqCst) as usize % all.len().max(1)).copied()
}
/// The game's station whose adverts the break plays.
pub static FROM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The adverts of the break's lender, by name (catalog.rs).
static NAMES: std::sync::Mutex<Option<std::collections::HashSet<u32>>> = std::sync::Mutex::new(None);
/// `lender`: the game's station whose adverts are played (0: the one ours were copied from).
pub fn begin(station: usize, hash: u32, lender: usize, adverts: u32, tune: Tune, resume: bool) {
    *TUNE.lock().unwrap_or_else(|e| e.into_inner()) = tune;
    *BACK.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *AIRING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    RESUME.store(resume, SeqCst);
    HASH.store(hash, SeqCst);
    STATION.store(station, SeqCst);
    ADVERTS.store(adverts, SeqCst);
    let list = |s: usize| crate::catalog::adverts(s, crate::image_base(), &crate::catalog::memory);
    let tpl = crate::setup::TEMPLATE_AT.load(SeqCst);
    // one of the game's own stations, with a playlist: its own programme, so only its own adverts can come up
    let (lender, names) = if !crate::setup::ours(station) { (station, list(station)) }
        else { match list(lender) { l if !l.is_empty() => (lender, l), _ => (tpl, list(tpl)) } };
    if station != 0 {
        FROM.store(if lender == 0 { 0 } else { crate::game::station_hash(lender) }, SeqCst);
        let lent = unsafe { crate::setup::rules(station, Some(lender)) };
        crate::log(&format!("ads: {} adverts of station {:#010x}, its programme lent for the break: {lent}", names.len(), FROM.load(SeqCst)));
    }
    *NAMES.lock().unwrap_or_else(|e| e.into_inner()) = Some(names);
    PHASE.store(1, SeqCst);
}
/// The advert on air: its id and length (s), and when it ends.
static AIRING: std::sync::Mutex<Option<(u32, f32, Instant)>> = std::sync::Mutex::new(None);
/// An advert the player left (out of the car, another station): the game's programme goes on meanwhile, so coming back
/// before it ends finds it further along, as on a real radio.
pub struct Left { pub station: usize, hash: u32, id: u32, len: f32, ends: Instant, resume: bool,
    /// Another of our stations was on since, or the advert has ended: Spotify is on that one's playlist.
    pub elsewhere: bool }
impl Left {
    /// The adverts lined up behind it have ended too by now.
    pub fn long_over(&self) -> bool { self.ends.elapsed() > std::time::Duration::from_secs(120) }
    pub fn seconds(&self) -> f32 { self.ends.saturating_duration_since(Instant::now()).as_secs_f32() }
}
/// Ends a break the player left. Coming back: `rejoin` while the advert is on, else `finish`.
pub fn leave() -> Option<Left> {
    let airing = AIRING.lock().unwrap_or_else(|e| e.into_inner()).take();
    let left = Some(airing.unwrap_or((0, 0.0, Instant::now()))).filter(|_| busy() && !over()).map(|(id, len, ends)| Left { station: station(), hash: HASH.load(SeqCst), id, len, ends,
        resume: resume(), elsewhere: false });
    end();
    left
}
/// Back on the station: the rest of the advert, if it is still on (else the break is over at once).
pub fn rejoin(l: &Left) {
    *BACK.lock().unwrap_or_else(|e| e.into_inner()) = Some((l.id, l.len));
    RESUME.store(l.resume, SeqCst);
    HASH.store(l.hash, SeqCst);
    STATION.store(l.station, SeqCst);
    PHASE.store(1, SeqCst);
}
/// No (more) advert: over as soon as the hidden station is off its adverts. `resume`: as for `begin`.
pub fn finish(station: usize, hash: u32, resume: bool) {
    ON_AIR.store(false, SeqCst);
    unsafe { crate::setup::rules(station, None); }
    RESUME.store(resume, SeqCst);
    HASH.store(hash, SeqCst);
    STATION.store(station, SeqCst);
    PHASE.store(4, SeqCst);
}
pub fn finish_left(l: &Left) { finish(l.station, l.hash, l.resume); }
static BACK: std::sync::Mutex<Option<(u32, f32)>> = std::sync::Mutex::new(None);
pub fn busy() -> bool { PHASE.load(SeqCst) != 0 }
pub fn over() -> bool { PHASE.load(SeqCst) == 3 }
pub fn station() -> usize { STATION.load(SeqCst) }
/// Ends a break (player gone, station changed) or takes note that it is over.
pub fn end() {
    PHASE.store(0, SeqCst);
    ON_AIR.store(false, SeqCst);
    ADVERT.store(false, SeqCst);
    unsafe { crate::setup::rules(STATION.load(SeqCst), None); }
}
/// What is on air was taken for an advert (and is not just what the station had on).
pub static ADVERT: AtomicBool = AtomicBool::new(false);

/// Failed native calls before breaks are off for this session (hud.rs shares the count and stops at 20).
const FAILS: u32 = 3;

/// The station's programme taken off the adverts before the music goes on: Spotify's sound is not heard while the hidden
/// station plays one (2026-12-31: silent for exactly the 43 s of the next advert, twice).
struct Clean { since: f64, skipped: f64, id: u32 }
impl Clean {
    /// Longest wait (silence) for it.
    const MAX: f64 = 2.0;
    /// None: done.
    fn step(&mut self, now: f64, item: Option<Item>) -> Option<Act> {
        if now - self.since > Self::MAX { return None; }
        let Some(i) = item else { return Some(Act::Wait) };
        if i.kind != Kind::Advert { return None; }
        if now - self.skipped >= if i.id == self.id { 0.6 } else { Tune::NORMAL.every } && i.left > 0.0 && i.left < 3600.0 {
            (self.skipped, self.id) = (now, i.id);
            return Some(Act::Skip(i.left + Tune::NORMAL.over));
        }
        Some(Act::Wait)
    }
}

/// The script side of a break. `call`: a native call's first result; `None` = it failed.
#[derive(Default)]
pub struct Script { clock: f64, real: f64, clean: Option<Clean>, ids: std::collections::HashSet<u32>, noted: u32, since: f64, skips: u32, failed: u32, now: Option<Break>, t0: Option<Instant> }

/// The adverts heard last, newest at the end.
static LATELY: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
/// A search this long (seconds) takes any advert, also one heard lately.
const AGAIN_AFTER: f64 = 2.0;
fn heard(id: u32) {
    let mut l = LATELY.lock().unwrap_or_else(|e| e.into_inner());
    l.retain(|x| *x != id);
    l.push(id);
    if l.len() > 60 { l.remove(0); }
}
/// `id` is among the last half of a station's `of` adverts (up to 30) heard.
fn lately(id: u32, of: usize) -> bool { LATELY.lock().unwrap_or_else(|e| e.into_inner()).iter().rev().take((of / 2).min(30)).any(|x| *x == id) }
fn airing(i: Item) {
    *AIRING.lock().unwrap_or_else(|e| e.into_inner()) = Some((i.id, i.len, Instant::now() + std::time::Duration::from_secs_f32(i.left.clamp(0.0, 600.0))));
}
/// What the hidden station plays.
fn look(hash: u32, ids: &std::collections::HashSet<u32>, failed: &mut u32, call: &mut dyn FnMut(u64, &[u64]) -> Option<u64>) -> Option<Item> {
    let mut f = |n: u64| { let r = call(n, &[hash as u64]); if r.is_none() { *failed += 1; } r };
    let id = f(TRACK_SOUND_NAME).map(|v| v as u32).filter(|id| *id != 0 && *id != u32::MAX)?;
    let len = f32::from_bits(f(TRACK_DURATION)? as u32);
    let left = f32::from_bits(f(TRACK_REMAINING)? as u32);
    (len.is_finite() && len > 0.0).then_some(Item { id, len, left, kind: crate::catalog::kind(ids, id) })
}

impl Script {
    pub fn tick(&mut self, call: &mut dyn FnMut(u64, &[u64]) -> Option<u64>) {
        let t0 = *self.t0.get_or_insert_with(Instant::now);
        // the game's own time: while it is paused no script runs and its radio stands still
        let real = t0.elapsed().as_secs_f64();
        self.clock += (real - self.real).clamp(0.0, 0.5);
        self.real = real;
        self.tick_at(self.clock, call);
    }

    pub fn tick_at(&mut self, now: f64, call: &mut dyn FnMut(u64, &[u64]) -> Option<u64>) {
        TICK_MS.store(clock_ms(), SeqCst);
        WORKS.store(self.failed < FAILS, SeqCst);
        let hash = HASH.load(SeqCst);
        let phase = PHASE.load(SeqCst);
        if phase != 1 && phase != 2 && phase != 4 { (self.now, self.clean) = (None, None); return; }
        if phase == 4 { // off the adverts, then over
            self.now = None;
            let new = self.clean.is_none();
            let c = self.clean.get_or_insert(Clean { since: now, skipped: f64::NEG_INFINITY, id: 0 });
            let item = if self.failed >= FAILS { None } else { look(hash, &self.ids, &mut self.failed, call) };
            match if self.failed >= FAILS { None } else { c.step(now, item) } {
                Some(Act::Skip(s)) => { call(SKIP_FORWARD, &[hash as u64, s.to_bits() as u64]); }
                Some(_) => {}
                None => {
                    crate::log(&format!("ads: the hidden station is on {} after {:.0} ms", item.map_or("nothing known".into(), |i| format!("{:#010x}, {:?}", i.id, i.kind)), (now - c.since) * 1000.0));
                    self.clean = None;
                    let _ = PHASE.compare_exchange(4, 3, SeqCst, SeqCst);
                }
            }
            if new { ON_AIR.store(false, SeqCst); }
            return;
        }
        self.clean = None;
        if phase == 1 {
            if PHASE.compare_exchange(1, 2, SeqCst, SeqCst).is_err() { return; }
            let back = BACK.lock().unwrap_or_else(|e| e.into_inner()).take();
            crate::log(if back.is_some() { "ads: back on the station: is the advert still on?" } else { "ads: a break: looking for an advert on the hidden station" });
            call(MUSIC_ONLY, &[hash as u64, 0]); // a mission can have set it
            self.now = Some(match back {
                Some((id, len)) => Break::back(now, id, len),
                None => Break::new(ADVERTS.load(SeqCst), now, *TUNE.lock().unwrap_or_else(|e| e.into_inner())),
            });
            self.noted = 0;
            (self.since, self.skips) = (now, 0);
            // back: still the ones of the advert left
            if back.is_none() { self.ids = NAMES.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default(); }
            if STATION.load(SeqCst) != 0 && self.ids.is_empty() { self.failed = FAILS; } // never a jingle or a song for an advert
        }
        let ids = &self.ids;
        let Some(b) = self.now.as_mut() else { return };
        let item = if b.anything.is_some() { None } else { look(hash, ids, &mut self.failed, call) };
        // one of the last ones heard: passed over like a song, but only for so long
        let item = item.map(|i| if i.kind == Kind::Advert && b.on_air.is_none() && b.back.is_none() && now - self.since < AGAIN_AFTER && lately(i.id, ids.len()) { Item { kind: Kind::Other, ..i } } else { i });
        if let Some(i) = item.filter(|i| i.id != self.noted) {
            self.noted = i.id;
            crate::log(&format!("ads: hidden item {:#010x}, {:.0} s long, {:.0} s left: {:?} (after {:.0} ms)", i.id, i.len, i.left, i.kind, (now - self.since) * 1000.0));
        }
        let act = if self.failed >= FAILS && b.anything.is_none() { b.none(now, "no advert list, or the game refused the calls: no more breaks this session") } else { b.step(now, item) };
        if let Some(i) = item.filter(|i| b.on_air.is_some_and(|a| a.0 == i.id)) { airing(i); }
        // on air only while a next advert is not being searched for
        let live = b.live();
        match act {
            Act::Wait => {}
            Act::Skip(s) => { self.skips += 1; call(SKIP_FORWARD, &[hash as u64, s.to_bits() as u64]); }
            Act::OnAir => {
                if let Some(i) = item { heard(i.id); }
                crate::log(&format!("ads: on air, found in {:.0} ms with {} skips", (now - self.since) * 1000.0, self.skips));
                // the lent rules stay for as long as it is on: given back at its start, it was not heard (2026-12-31)
            }
            Act::Anything(why) => crate::log(&format!("ads: {why}; letting through what is on instead")),
            Act::Over(why) => {
                crate::log(&format!("ads: over: {why}"));
                self.now = None;
                ON_AIR.store(false, SeqCst);
                unsafe { crate::setup::rules(STATION.load(SeqCst), None); }
                let _ = PHASE.compare_exchange(2, 4, SeqCst, SeqCst); // not if the link ended it meanwhile
                return;
            }
        }
        ADVERT.store(b.on_air.is_some(), SeqCst);
        ON_AIR.store(live, SeqCst);
        if PHASE.load(SeqCst) != 2 { ON_AIR.store(false, SeqCst); } // ended by the link between the two
    }
}

/// When to break: after every `every` songs heard, as the last of them ends.
pub struct Plan { pub every: u32, songs: u32, last: String, heard: std::time::Duration, seen: Option<Instant> }
/// A song heard for this long counts (tuned in for its last seconds only: not).
const HEARD: std::time::Duration = std::time::Duration::from_secs(30);
impl Plan {
    pub fn new(every: u32) -> Self { Plan { every, songs: 0, last: String::new(), heard: std::time::Duration::ZERO, seen: None } }
    /// Called every moment `title` is heard; a longer gap was away from it.
    pub fn playing(&mut self, title: &str, now: Instant) {
        if self.last != title { (self.last, self.heard, self.seen) = (title.to_string(), std::time::Duration::ZERO, None); }
        let gap = self.seen.replace(now).map_or(std::time::Duration::ZERO, |t| now.saturating_duration_since(t));
        let was = self.heard;
        if gap < std::time::Duration::from_secs(3) { self.heard += gap; }
        if was < HEARD && self.heard >= HEARD { self.songs += 1; }
    }
    pub fn due(&self, left_ms: i64, length_ms: i64) -> bool {
        // just after a song change Windows can still show the last one's time
        self.every > 0 && self.songs >= self.every && self.heard >= std::time::Duration::from_secs(3) && length_ms > 20_000 && left_ms <= 900
    }
    pub fn songs(&self) -> u32 { self.songs }
    pub fn begun(&mut self) { self.songs = 0; }
}

/// One test at a time with this module's state (inject.rs has one too).
#[cfg(test)]
pub static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[cfg(test)]
mod tests {
    use super::*;

    /// The hidden programme: items played in real time, skipped forward as the game's native does.
    struct Radio { items: Vec<(u32, f32)>, at: usize, pos: f32, skips: u32, dead: bool, deaf_to_skips: bool, asked: u32, mid: bool }
    impl Radio {
        fn new(items: &[(u32, f32)], pos: f32) -> Self { Radio { items: items.to_vec(), at: 0, pos, skips: 0, dead: false, deaf_to_skips: false, asked: 0, mid: false } }
        fn run(&mut self, mut s: f32) {
            while self.pos + s >= self.items[self.at].1 {
                s -= self.items[self.at].1 - self.pos;
                self.pos = 0.0;
                self.at = (self.at + 1) % self.items.len();
            }
            self.pos += s;
        }
        fn call(&mut self, n: u64, a: &[u64]) -> Option<u64> {
            assert_eq!(a[0], 0x426b_5104, "asked about our station");
            self.asked += 1;
            if self.dead { return None; }
            let (id, len) = self.items[self.at];
            let f = |v: f32| v.to_bits() as u64;
            Some(match n {
                TRACK_SOUND_NAME => id as u64,
                TRACK_DURATION => f(len),
                TRACK_REMAINING => f(len - self.pos),
                MUSIC_ONLY => 0,
                SKIP_FORWARD => { self.skips += 1; if !self.deaf_to_skips { let was = self.at; self.run(f32::from_bits(a[1] as u32)); if self.mid && self.at != was { self.pos = self.items[self.at].1 / 2.0; } } 1 }
                _ => panic!("unknown native {n:#x}"),
            })
        }
    }
    const SONG: f32 = 200.0;
    /// 60 ticks a second until the break is over; returns (what was let through to the player, seconds of silence, whole time).
    fn play(r: &mut Radio, adverts: u32) -> (Vec<(u32, f32)>, f32, f32) { play_as(r, adverts, Tune::NORMAL) }
    fn play_as(r: &mut Radio, adverts: u32, tune: Tune) -> (Vec<(u32, f32)>, f32, f32) {
        let mut s = Script::default();
        let (mut heard, mut quiet, mut t) = (Vec::<(u32, f32)>::new(), 0.0, 0.0f32);
        begin(0, 0x426b_5104, 0, adverts, tune, false);
        while !over() {
            s.tick_at(t as f64, &mut |n, a| r.call(n, a));
            let dt = 1.0 / 60.0;
            if ON_AIR.load(SeqCst) {
                let id = r.items[r.at].0;
                match heard.last_mut() { Some(h) if h.0 == id => h.1 += dt, _ => heard.push((id, dt)) }
            } else { quiet += dt; }
            r.run(dt);
            t += dt;
            assert!(t < 1000.0, "a break always ends");
        }
        assert!(!ON_AIR.load(SeqCst));
        end();
        (heard, quiet, t)
    }

    #[test]
    fn an_advert_is_found_heard_whole_and_nothing_else_is() {
        let _g = ONE.lock();
        // songs, idents and DJ lines on the way to it
        let mut r = Radio::new(&[(1, SONG), (2, 6.0), (3, SONG), (4, 12.0), (5, SONG), (50, 62.0), (51, 59.0), (52, 69.0), (6, SONG)], 70.0);
        let (heard, quiet, _) = play(&mut r, 1);
        assert_eq!(heard.iter().map(|h| h.0).collect::<Vec<_>>(), [50]);
        assert!((heard[0].1 - 62.0).abs() < 0.5, "all of it: {heard:?}");
        assert!(quiet < 3.5, "{quiet} s of silence");
    }
    #[test]
    fn a_whole_break_of_three() {
        let _g = ONE.lock();
        let mut r = Radio::new(&[(1, SONG), (50, 62.0), (51, 59.0), (52, 69.0), (6, SONG)], 10.0);
        let (heard, quiet, _) = play(&mut r, 3);
        assert_eq!(heard.iter().map(|h| h.0).collect::<Vec<_>>(), [50, 51, 52]);
        assert!(quiet < 1.0, "{quiet}");
    }
    #[test]
    fn an_advert_under_way_is_not_joined_in_the_middle() {
        let _g = ONE.lock();
        let mut r = Radio::new(&[(50, 62.0), (51, 59.0), (6, SONG)], 30.0);
        assert_eq!(play(&mut r, 1).0.iter().map(|h| h.0).collect::<Vec<_>>(), [51]);
    }
    #[test]
    fn no_advert_costs_a_short_silence_only() {
        let _g = ONE.lock();
        for case in 0..3 {
            let mut r = Radio::new(&[(1, SONG), (2, 6.0), (3, SONG)], 5.0);
            (r.dead, r.deaf_to_skips) = (case == 1, case == 2);
            let (heard, _, t) = play(&mut r, 1);
            assert!(heard.is_empty() && t < 9.0, "case {case}: {heard:?} {t}");
            if case == 1 { assert!(r.asked <= FAILS + 1, "a refusing game is not asked on and on"); }
        }
    }
    #[test]
    fn a_test_run_is_short_and_always_lets_something_through() {
        let _g = ONE.lock();
        let tune = Tune { air: 12.0, any: 4.0, search: 12.0, join: 13.0, ..Tune::NORMAL };
        let mut r = Radio::new(&[(1, SONG), (2, 6.0), (50, 62.0), (6, SONG)], 70.0);
        let (heard, _, t) = play_as(&mut r, 1, tune);
        assert!(heard.len() == 1 && heard[0].0 == 50 && (heard[0].1 as f64 - tune.air).abs() < 0.1 && t < 30.0, "{heard:?} {t}");
        // the other way of skipping: past the end
        let mut r = Radio::new(&[(1, SONG), (2, 6.0), (50, 62.0), (6, SONG)], 70.0);
        let heard = play_as(&mut r, 1, Tune { over: 0.2, ..tune }).0;
        assert!(heard.len() == 1 && heard[0].0 == 50, "{heard:?}");
        for case in 0..3 {
            let mut r = Radio::new(&[(1, SONG), (2, 6.0), (3, SONG)], 5.0);
            (r.dead, r.deaf_to_skips) = (case == 1, case == 2);
            let (heard, _, t) = play_as(&mut r, 1, tune);
            let sum: f32 = heard.iter().map(|h| h.1).sum();
            assert!((sum as f64 - tune.any).abs() < 0.1 && t < 30.0, "case {case}: {heard:?} {t}");
        }
    }
    #[test]
    fn the_link_can_end_it_at_any_moment() {
        let _g = ONE.lock();
        let mut r = Radio::new(&[(1, SONG), (50, 62.0), (6, SONG)], 5.0);
        let mut s = Script::default();
        begin(0, 0x426b_5104, 0, 1, Tune::NORMAL, false);
        for k in 0..600 { s.tick_at(k as f64 / 60.0, &mut |n, a| r.call(n, a)); r.run(1.0 / 60.0); }
        assert!(ON_AIR.load(SeqCst));
        end();
        let skips = r.skips;
        for k in 600..700 { s.tick_at(k as f64 / 60.0, &mut |n, a| r.call(n, a)); }
        assert!(!ON_AIR.load(SeqCst) && !busy() && r.skips == skips);
    }
    #[test]
    fn an_advert_left_goes_on_for_who_comes_back() {
        let _g = ONE.lock();
        for away in [10.0f32, 80.0] {
            let mut r = Radio::new(&[(1, SONG), (50, 62.0), (51, 59.0), (6, SONG)], 5.0);
            let mut s = Script::default();
            let mut t = 0.0f64;
            let mut run = |s: &mut Script, r: &mut Radio, n: u32| for _ in 0..n { s.tick_at(t, &mut |n, a| r.call(n, a)); r.run(1.0 / 60.0); t += 1.0 / 60.0; };
            begin(0, 0x426b_5104, 0, 1, Tune::NORMAL, true);
            run(&mut s, &mut r, 600);
            assert!(ON_AIR.load(SeqCst));
            let left = leave().expect("an advert was on");
            assert!(!ON_AIR.load(SeqCst) && !busy() && (left.seconds() - (62.0 - r.pos)).abs() < 1.0, "{}", left.seconds());
            run(&mut s, &mut r, 60);
            r.run(away);
            let skips = r.skips;
            rejoin(&left);
            run(&mut s, &mut r, 60);
            assert!(resume());
            if away < 50.0 {
                assert!(ON_AIR.load(SeqCst) && !over() && r.at == 1, "the rest of it");
                run(&mut s, &mut r, 60 * 60);
            }
            assert!(over() && !ON_AIR.load(SeqCst) && r.skips == skips, "away {away}: nothing else is heard, nothing skipped");
            end();
        }
        assert!(leave().is_none(), "nothing was on");
    }
    #[test]
    fn the_music_never_starts_on_an_advert() {
        let _g = ONE.lock();
        for by_link in [false, true] {
            let mut r = Radio::new(&[(1, SONG), (50, 62.0), (51, 59.0), (52, 40.0), (6, SONG)], 5.0);
            let mut s = Script::default();
            let mut t = 0.0f64;
            begin(0, 0x426b_5104, 0, 1, Tune::NORMAL, true);
            let mut after = 0.0;
            while !over() {
                s.tick_at(t, &mut |n, a| r.call(n, a));
                if ON_AIR.load(SeqCst) {
                    s.ids = [50, 51, 52].into();
                    if by_link && r.pos > 20.0 { finish(0, 0x426b_5104, false); }
                } else if r.at > 0 { after += 1.0 / 60.0; }
                r.run(1.0 / 60.0);
                t += 1.0 / 60.0;
                assert!(t < 100.0);
            }
            assert_eq!(r.at, 4, "on the song after the adverts lined up");
            assert!(after < 1.0 && !ON_AIR.load(SeqCst) && resume() != by_link, "{after} s of silence");
            end();
        }
    }
    #[test]
    fn adverts_joined_in_the_middle_lead_to_a_whole_one() {
        let _g = ONE.lock();
        LATELY.lock().unwrap().clear();
        let mut r = Radio::new(&[(1, SONG), (2, SONG), (50, 40.0), (51, 40.0), (52, 40.0), (53, 40.0)], 5.0);
        r.mid = true;
        let mut s = Script::default();
        begin(0, 0x426b_5104, 0, 1, Tune::NORMAL, true);
        let mut t = 0.0;
        while !ON_AIR.load(SeqCst) {
            s.tick_at(t, &mut |n, a| r.call(n, a));
            s.ids = [50, 51, 52, 53].into();
            r.run(1.0 / 60.0);
            t += 1.0 / 60.0;
            assert!(t < 1.0, "found at once");
        }
        assert!(r.items[r.at].0 == 51 && r.pos < 0.1, "from its start: {} at {}", r.items[r.at].0, r.pos);
        end();
        LATELY.lock().unwrap().clear();
    }
    #[test]
    fn no_advert_twice_in_a_row() {
        let _g = ONE.lock();
        LATELY.lock().unwrap().clear();
        for id in [7, 8, 9, 7] { heard(id); }
        assert!(lately(7, 4) && lately(9, 4) && !lately(8, 4) && !lately(7, 0) && lately(8, 40));
        for (tune, at) in [(true, 3), (false, 1)] {
            LATELY.lock().unwrap().clear();
            if tune { heard(50); }
            let mut r = Radio::new(&[(1, SONG), (50, 62.0), (6, SONG), (51, 59.0), (6, SONG)], 5.0);
            let mut s = Script::default();
            begin(0, 0x426b_5104, 0, 1, Tune::NORMAL, true);
            let mut t = 0.0;
            while !ON_AIR.load(SeqCst) {
                s.tick_at(t, &mut |n, a| r.call(n, a));
                s.ids = [50, 51].into();
                r.run(1.0 / 60.0);
                t += 1.0 / 60.0;
                assert!(t < 5.0);
            }
            assert_eq!(r.at, at);
            end();
        }
        LATELY.lock().unwrap().clear();
    }
    #[test]
    fn a_thousand_random_programmes() {
        let _g = ONE.lock();
        let mut x = 12345u64;
        let mut rnd = move |lo: f32, hi: f32| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); lo + (hi - lo) * ((x >> 33) as f32 / 2f32.powi(31)) };
        let (mut found, mut worst, mut sum) = (0, 0f32, 0f32);
        for _ in 0..1000 {
            // 3 adverts after 480 to 780 s of songs with talk between them (extractor docs), entered anywhere
            let (mut items, mut id) = (vec![], 1000);
            for _ in 0..3 {
                let (mut t, until) = (0.0, rnd(480.0, 780.0));
                while t < until { let l = rnd(150.0, 260.0); items.push((id, l)); id += 1; t += l; if rnd(0.0, 1.0) < 0.6 { items.push((id, rnd(3.0, 20.0))); id += 1; } }
                for _ in 0..3 { items.push((id + 500_000, rnd(26.0, 70.0))); id += 1; }
            }
            let mut r = Radio::new(&items, 0.0);
            r.run(rnd(0.0, 2000.0));
            let (heard, quiet, _) = play(&mut r, 1);
            assert!(heard.iter().all(|h| h.0 > 500_000), "only adverts are ever let through");
            if heard.len() == 1 { found += 1; worst = worst.max(quiet); sum += quiet; }
        }
        println!("advert found in {found} of 1000 breaks; silence before it: mean {:.2} s, worst {worst:.2} s", sum / found as f32);
        assert!(found >= 990);
    }
    #[test]
    fn the_stations_lists_beat_the_length() {
        let run = |kind, len| {
            let mut b = Break::new(1, 0.0, Tune::NORMAL);
            b.step(0.0, Some(Item { id: 1, len: 200.0, left: 100.0, kind: Kind::Other }));
            b.step(1.0, Some(Item { id: 2, len, left: len, kind }))
        };
        assert_eq!(run(Kind::Advert, 28.0), Act::OnAir, "a short advert");
        assert_ne!(run(Kind::Other, 60.0), Act::OnAir, "a short song (2026-12-31: one of 105 s was taken for an advert)");
        assert_eq!(run(Kind::Unknown, 60.0), Act::OnAir);
        assert_ne!(run(Kind::Unknown, 200.0), Act::OnAir);
    }
    #[test]
    fn a_dead_script_tick_is_noticed() {
        assert!(!alive(0, 5000) && alive(4000, 5000) && !alive(3000, 5000));
    }
    #[test]
    fn breaks_come_after_the_chosen_number_of_songs() {
        let mut p = Plan::new(2);
        let mut t = Instant::now();
        let mut hear = |p: &mut Plan, title: &str, s: u64| for _ in 0..s * 2 + 1 { p.playing(title, t); t += std::time::Duration::from_millis(500); };
        hear(&mut p, "a", 100);
        assert!(!p.due(500, 200_000));
        hear(&mut p, "skipped", 3);
        assert!(!p.due(500, 200_000), "a few seconds of a song do not count");
        hear(&mut p, "b", 100);
        assert!(!p.due(5000, 200_000) && p.due(800, 200_000));
        p.begun();
        assert!(!p.due(500, 200_000));
        assert!(!{ let mut off = Plan::new(0); off.playing("a", Instant::now()); off.due(0, 200_000) }, "off by default");
    }
}
