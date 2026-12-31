// New in VI OpenWorld Radio, written by an AI (Claude).

//! The format of sfm_radio_stations.txt, shared by the plugin and the setup app (gui/).

/// The game's stations by the name hash it gives them (read from a 1.0.2.1 wheel, 2026-12-24).
pub const STATIONS: [(&str, u32); 22] = [
    ("AfroBank FM", 0xf3992334), ("Back Country Radio", 0xf2082835), ("The Chamber", 0x5869fb39),
    ("CircoLoco", 0xe3d4f136), ("Cocoteo FM", 0xa9a65866), ("Dirty South Classics", 0xcbc02b72),
    ("Emotion", 0x6c585bec), ("Flash FM", 0x89290e4e), ("Gloriana Blues", 0xbd3ee99f), ("Honey FM", 0xbd4f1e73),
    ("Kaleidoscope FM", 0xef31c3e4), ("Leonida Jazz", 0x0d1d1def), ("Radio La Ola", 0x1e46dd6f),
    ("Radio On-U", 0x2d31ab60), ("Stockyard FM", 0xcbecb4f9), ("Symphony FM", 0x52d5c2c4), ("The Wipe", 0xcbca9aa8),
    ("VCRR", 0xa7e557a1), ("Vice City FM", 0xf7aa5da0), ("V-Rock", 0xc93a6878), ("WKTT", 0x8aa15692),
    ("Worldwide FM", 0xacbc6409),
];

/// The genres of the game's stations that have adverts, as the game itself sorts them (each station's genre id; its two
/// kinds of hip-hop and of Latin pop as one). Whose adverts a station plays is set in these; each break takes the next
/// station's. Read from a running 1.0.2.1 (2026-12-31): the other five stations have no adverts, or (Symphony FM) keep them
/// in a form the plugin does not read.
#[allow(dead_code)]
pub const AD_GENRES: [(&str, &[&str]); 14] = [
    ("Hip-hop", &["VCRR", "Dirty South Classics"]), ("R&B", &["Honey FM"]), ("African", &["AfroBank FM"]),
    ("Pop", &["Flash FM", "Stockyard FM"]), ("Dance", &["CircoLoco"]), ("Synth pop", &["Kaleidoscope FM"]),
    ("80s", &["Vice City FM"]), ("Ballads", &["Emotion"]), ("Rock", &["V-Rock"]), ("Metal", &["The Chamber"]),
    ("Country", &["Back Country Radio"]), ("Blues", &["Gloriana Blues"]), ("Jazz", &["Leonida Jazz"]),
    ("Latin", &["Cocoteo FM", "Radio La Ola"]),
];
pub const ADS_MIX: &str = "mix";
pub const ADS_OFF: &str = "off";
/// Most songs between adverts that can be set.
pub const ADS_EVERY_MAX: u32 = 20;

/// The game's stations whose adverts a profile stands for: off, mix, or genres and stations with commas between them.
/// None: something in it is neither.
pub fn ad_lenders(profile: &str) -> Option<Vec<u32>> {
    if profile.eq_ignore_ascii_case(ADS_OFF) { return Some(Vec::new()); }
    if profile.eq_ignore_ascii_case(ADS_MIX) {
        // every genre once before one comes again
        let most = AD_GENRES.iter().map(|g| g.1.len()).max().unwrap_or(0);
        return Some((0..most).flat_map(|k| AD_GENRES.iter().filter_map(move |g| g.1.get(k))).filter_map(|n| hash_of(n)).collect());
    }
    let mut all = Vec::new();
    for one in profile.split(',').map(str::trim) {
        let genre = AD_GENRES.iter().find(|g| g.0.eq_ignore_ascii_case(one)).map(|g| g.1.to_vec());
        let names = genre.or_else(|| AD_GENRES.iter().flat_map(|g| g.1).find(|n| n.eq_ignore_ascii_case(one)).map(|n| vec![*n]))?;
        for h in names.iter().filter_map(|n| hash_of(n)) { if !all.contains(&h) { all.push(h); } }
    }
    Some(all)
}

/// Whether one of the game's own stations has adverts the plugin can play.
pub fn has_ads(station: u32) -> bool { AD_GENRES.iter().flat_map(|g| g.1).any(|n| hash_of(n) == Some(station)) }

/// Whose adverts this station plays. A station of the player's own: its profile, or the mix. One of the game's: its own, or none.
#[allow(dead_code)] // the plugin's; tested from the setup app
pub fn ads_of(ads: &[(u32, String)], station: u32) -> Vec<u32> {
    let profile = ads.iter().find(|a| a.0 == station).map_or(ADS_MIX, |a| a.1.as_str());
    let lenders = ad_lenders(profile).unwrap_or_default();
    if new_slot(station).is_some() || lenders.is_empty() { return lenders; }
    if has_ads(station) { vec![station] } else { Vec::new() }
}

/// Stations the player makes, added to the wheel after the game's: `new1` .. `new20` in the settings.
/// The game knows them by these hashes, so the words in them keep the mod's older name.
pub const MAX_NEW: usize = 20;
pub const NEW_STATIONS: [u32; MAX_NEW] = [
    joaat("ow_radio_new1"), joaat("ow_radio_new2"), joaat("ow_radio_new3"), joaat("ow_radio_new4"),
    joaat("ow_radio_new5"), joaat("ow_radio_new6"), joaat("ow_radio_new7"), joaat("ow_radio_new8"),
    joaat("ow_radio_new9"), joaat("ow_radio_new10"), joaat("ow_radio_new11"), joaat("ow_radio_new12"),
    joaat("ow_radio_new13"), joaat("ow_radio_new14"), joaat("ow_radio_new15"), joaat("ow_radio_new16"),
    joaat("ow_radio_new17"), joaat("ow_radio_new18"), joaat("ow_radio_new19"), joaat("ow_radio_new20"),
];

/// Which made station has this name hash (0 = new1).
pub fn new_slot(hash: u32) -> Option<usize> { NEW_STATIONS.iter().position(|h| *h == hash) }
/// What a made station is called until the player names it.
pub fn new_name(slot: usize) -> String { format!("My Station {}", slot + 1) }

/// What the wheel calls a station: the player's name for it, or the game's.
#[allow(dead_code)] // the plugin's; tested from the setup app
pub fn station_name(custom: &[(u32, String, String)], hash: u32) -> String {
    custom.iter().find(|c| c.0 == hash).map(|c| c.1.clone()).filter(|n| !n.is_empty())
        .or_else(|| new_slot(hash).map(new_name))
        .or_else(|| STATIONS.iter().find(|s| s.1 == hash).map(|s| s.0.to_string())).unwrap_or_else(|| "Radio".into())
}

/// The order key of a station that goes after all the others. The game sorts the wheel by these keys, and gives stations
/// with the same one no fixed order. `wheel`: the keys of the stations on it, in its order; `all`: every station's, also
/// those not on the wheel, which the game can add later. None: they do not look like order keys.
#[allow(dead_code)] // the plugin's; tested from the setup app
pub fn order_after(wheel: &[u32], all: &[u32]) -> Option<u32> {
    const LIMIT: u32 = i32::MAX as u32 - 1000; // off the wheel, one over it can stand for "no place"
    let sorted = wheel.windows(2).all(|w| w[0] <= w[1]) && wheel.first() != wheel.last();
    if !sorted || wheel.last()? >= &LIMIT { return None; }
    wheel.iter().chain(all).copied().filter(|k| *k < LIMIT).max().map(|k| k + 1)
}

/// The game's name hash (Jenkins one-at-a-time, lower case).
const fn joaat(s: &str) -> u32 {
    let (b, mut h, mut i) = (s.as_bytes(), 0u32, 0);
    while i < b.len() {
        h = h.wrapping_add(b[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

pub struct Config { pub client_id: String, pub playlists: Vec<(String, String)>, pub stations: Vec<(u32, usize)>, pub artist_max_chars: usize,
    /// (station hash, own name or empty, own logo's path or empty)
    pub custom: Vec<(u32, String, String)>,
    /// Songs between adverts (0: no adverts); None: the file does not say.
    pub ads_every: Option<u32>,
    /// (station hash, advert profile)
    pub ads: Vec<(u32, String)> }

/// Longest artist line on the wheel, when the file does not say.
pub const ARTIST_MAX_CHARS: usize = 40;

/// "A, B & C" if that fits in `max` characters; else as many whole names as fit, and how many more: "A, B +2".
#[allow(dead_code)] // the plugin's; tested from the setup app, whose tests run on any system
pub fn fit_artists(artists: &[String], max: usize) -> String {
    let full = match artists {
        [] => return String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} & {last}", rest.join(", ")),
    };
    if full.chars().count() <= max { return full; }
    let n = artists.len();
    for k in (1..n).rev() {
        let s = format!("{} +{}", artists[..k].join(", "), n - k);
        if s.chars().count() <= max { return s; }
    }
    // not even the first name fits: cut it
    let tail = if n > 1 { format!("... +{}", n - 1) } else { "...".to_string() };
    let head: String = artists[0].chars().take(max.saturating_sub(tail.len())).collect();
    format!("{}{tail}", head.trim_end())
}

fn hash_of(station: &str) -> Option<u32> {
    STATIONS.iter().find(|s| s.0.eq_ignore_ascii_case(station)).map(|s| s.1)
        .or_else(|| (0..MAX_NEW).find(|i| station.eq_ignore_ascii_case(&format!("new{}", i + 1))).map(|i| NEW_STATIONS[i]))
        .or_else(|| station.strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok()))
}

pub fn parse(text: &str) -> (Config, Vec<String>) {
    let (mut client_id, mut playlists, mut wanted, mut bad) = (String::new(), Vec::new(), Vec::new(), Vec::new());
    let mut artist_max_chars = ARTIST_MAX_CHARS;
    let mut custom: Vec<(u32, String, String)> = Vec::new();
    let (mut ads_every, mut ads) = (None, Vec::<(u32, String)>::new());
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let Some((k, v)) = line.split_once('=') else { bad.push(format!("no '=' in: {line}")); continue; };
        let (k, v) = (k.trim(), v.trim().trim_matches('"'));
        if k.eq_ignore_ascii_case("client_id") { client_id = v.to_string(); }
        else if k.eq_ignore_ascii_case("artist_max_chars") {
            match v.parse::<usize>() { Ok(n) => artist_max_chars = n.clamp(10, 200), Err(_) => bad.push(format!("not a number: {line}")) }
        }
        else if k.eq_ignore_ascii_case("ads_every") {
            match v.parse::<u32>() { Ok(n) => ads_every = Some(n.min(ADS_EVERY_MAX)), Err(_) => bad.push(format!("not a number: {line}")) }
        }
        else if let Some(station) = k.strip_prefix("ads.") {
            let Some(hash) = hash_of(station.trim()) else { bad.push(format!("unknown station: {}", station.trim())); continue; };
            if ad_lenders(v).is_none() { bad.push(format!("no such ads: {line}")); continue; }
            ads.retain(|a| a.0 != hash);
            ads.push((hash, v.to_string()));
        }
        else if let Some(name) = k.strip_prefix("playlist.") {
            let id = v.split("playlist/").last().unwrap_or(v).split("playlist:").last().unwrap_or(v);
            let id: String = id.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            if id.len() == 22 { playlists.push((name.trim().to_string(), id)); } else { bad.push(format!("not a playlist link: {line}")); }
        } else if let Some((station, is_name)) = k.strip_prefix("name.").map(|s| (s, true)).or_else(|| k.strip_prefix("logo.").map(|s| (s, false))) {
            let Some(hash) = hash_of(station.trim()) else { bad.push(format!("unknown station: {}", station.trim())); continue; };
            if v.is_empty() { continue; }
            let i = custom.iter().position(|c| c.0 == hash).unwrap_or_else(|| { custom.push((hash, String::new(), String::new())); custom.len() - 1 });
            if is_name { custom[i].1 = v.to_string(); } else { custom[i].2 = v.to_string(); }
        } else if let Some(name) = k.strip_prefix("station.") { wanted.push((name.trim().to_string(), v.to_string())); }
        else { bad.push(format!("unknown line: {line}")); }
    }
    let mut stations = Vec::new();
    for (name, list) in wanted {
        if list.eq_ignore_ascii_case("default") { continue; }
        let hash = hash_of(&name);
        match (hash, playlists.iter().position(|p: &(String, String)| p.0.eq_ignore_ascii_case(&list))) {
            (Some(h), Some(i)) => stations.push((h, i)),
            (None, _) => bad.push(format!("unknown station: {name}")),
            (_, None) => bad.push(format!("{name}: no playlist called {list}")),
        }
    }
    (Config { client_id, playlists, stations, artist_max_chars, custom, ads_every, ads }, bad)
}


/// Where a song left at `pos` ms is after `away` ms more, as on a live station; None once it is over (or all but).
#[allow(dead_code)] // the plugin's; tested from the setup app
pub fn live_position(pos: u64, away: u64, length: u64) -> Option<u64> {
    let now = pos.saturating_add(away);
    (now.saturating_add(3000) < length).then_some(now)
}

/// The files were called `ow_radio...` up to version 1.0.1, and `vi_radio...` in beta 1 and 2. Copies the player's settings,
/// sign-in and logos to the names used now, once. The old files stay where they are, for the player to delete.
pub fn adopt_old_files(dir: &std::path::Path) {
    let new = |suffix: &str| dir.join(format!("sfm_radio{suffix}"));
    if new("_stations.txt").exists() { return; }
    // GTA-VI-Spotify-Radio shares the oldest names, but never writes a stations file
    let Some(before) = ["ow_radio", "vi_radio"].into_iter().find(|b| dir.join(format!("{b}_stations.txt")).exists()) else { return };
    let old = |suffix: &str| dir.join(format!("{before}{suffix}"));
    let ours: &[&str] = if before == "ow_radio" { &[".toml", "_history.txt", "_volume.txt"] } else { &[] };
    for suffix in ["_spotify_token.txt", "_spotify_volume.txt", "_spotify_devices.txt", "_loudness.txt"].iter().chain(ours) {
        let (from, to) = (old(suffix), new(suffix));
        if from.exists() && !to.exists() && std::fs::copy(from, to).is_err() { return; }
    }
    let logos = old("_logos");
    if logos.is_dir() {
        let to = new("_logos");
        if std::fs::create_dir_all(&to).is_err() { return; }
        let Ok(pictures) = std::fs::read_dir(&logos) else { return };
        for from in pictures.flatten().map(|p| p.path()).filter(|p| p.is_file()) {
            let Some(name) = from.file_name() else { continue };
            if !to.join(name).exists() && std::fs::copy(&from, to.join(name)).is_err() { return; }
        }
    }
    // the settings last, under a passing name first: if anything fails, the next start tries again
    let Ok(text) = std::fs::read_to_string(old("_stations.txt")) else { return };
    let text: String = text.split_inclusive('\n').map(|line| {
        if line.trim_start().starts_with("logo.") { line.replacen("ow_radio_logos", "sfm_radio_logos", 1) } else { line.to_string() }
    }).collect();
    let passing = new("_stations.txt.tmp");
    if std::fs::write(&passing, text).is_ok() { let _ = std::fs::rename(&passing, new("_stations.txt")); }
}
