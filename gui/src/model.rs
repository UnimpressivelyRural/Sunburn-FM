// New in VI OpenWorld Radio, written by an AI (Claude).

//! What the window edits, and how it is read from and written to sfm_radio_stations.txt.
use crate::config_format::{ad_lenders, ADS_MIX, ADS_OFF, AD_GENRES, new_name, new_slot, parse, MAX_NEW, STATIONS};

/// The game's stations are rows 0..N; the player's own are rows N..ALL.
pub const N: usize = STATIONS.len();
pub const ALL: usize = N + MAX_NEW;

/// The row of the station with this name hash.
fn row_of(hash: u32) -> Option<usize> { STATIONS.iter().position(|s| s.1 == hash).or_else(|| new_slot(hash).map(|k| N + k)) }
/// What the settings file calls a row's station.
fn key_of(i: usize) -> String { if i < N { STATIONS[i].0.to_string() } else { format!("new{}", i - N + 1) } }

const HEADER: &str = "\
# Sunburn FM settings
#
# Lines starting with # are comments and are ignored by the mod.
# Close the game before editing. Changes take effect the next time it starts.
# Sunburn FM Setup rewrites this file when you press Apply: your settings are kept,
# but comments you added yourself are not.

# ---- Spotify app ----
# The Client ID of your app from https://developer.spotify.com/dashboard
# The app's Redirect URI must be http://127.0.0.1:8888/callback
# The Client Secret is not needed.
";
const DISPLAY: &str = "\
# ---- Song display ----
# Longest artist line on the radio wheel, in characters (10 to 200).
# Artists that do not fit are counted instead, for example: Artist A, Artist B +2
";
const PLAYLISTS: &str = "\
# ---- Playlists ----
# One line per playlist:   playlist.NAME = link
# NAME is any short word you choose. The stations below refer to it.
# To get a link in Spotify: right-click a playlist > Share > Copy link to playlist.
";
const STATIONS_HELP: &str = "
# ---- Stations ----
# station.STATION = NAME      that station plays the playlist called NAME
# station.STATION = default   that station keeps the game's own audio
# Keep the station names spelled as they are here.
";
const CUSTOM_HELP: &str = "
# ---- Station names and logos ----
# name.STATION = New name              the name shown on the radio wheel
# logo.STATION = folder\\picture.png    the station's icon: a square picture, path from this folder
# Works for any station, with or without a playlist. Delete a line to get the game's own back.
";
const ADS_HELP: &str = "
# ---- Radio ads ----
# The game's own ads between your songs.
# ads_every = 3          an ad after every 3 songs (1 to 20); 0 = no ads
# ads.new1 = Rock, Metal whose ads your own station plays: mix, or one or more genres with commas between them:
#                        Hip-hop, R&B, African, Pop, Dance, Synth pop, 80s, Ballads, Rock, Metal, Country,
#                        Blues, Jazz, Latin. A game station's name works too, for example Radio La Ola
# ads.STATION = off      no ads on that station
# Your own stations without a line play the mix; the game's stations play their own ads.
";
const OFF_HELP: &str = "
# ---- Remembered links (only used by Sunburn FM Setup) ----
# The mod ignores this section. When you switch a station off in the app, its link
# is kept here so the app can fill it in again. To switch one on by hand, give its
# link a line under Playlists and put that NAME on the station's line. You can
# delete anything in this section.
";

#[derive(Clone, Default)]
pub struct Row {
    pub on: bool,
    pub link: String,
    pub name: String, // own name on the wheel; empty: the game's
    pub logo: String, // own picture, path from the mod folder; empty: the game's
    pub made: bool,   // a station of the player's own that has been created (rows N.. only)
    pub ads: String,  // whose adverts it plays, as in the file; empty: the usual ones
}

/// Longest station name the app lets through.
pub const NAME_MAX_CHARS: usize = 32;
pub const LOGO_DIR: &str = "sfm_radio_logos";

/// Where the app keeps a station's picture (path from the mod folder).
pub fn logo_path(i: usize) -> String {
    let file: String = key_of(i).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("{LOGO_DIR}/{file}.png")
}

pub struct Model {
    pub client_id: String,
    artist_max_chars: usize,
    pub rows: Vec<Row>,
    pub ads_every: u32, // songs between adverts; 0: none
    names: Vec<(String, String)>, // playlist name -> id, as the file had them
    extra: Vec<String>,           // station.0xHASH lines of stations this app does not know
}

/// The genres and stations in a station's adverts; none for the mix or for no adverts.
pub fn picked(ads: &str) -> Vec<&str> {
    ads.split(',').map(str::trim).filter(|a| !a.is_empty() && !a.eq_ignore_ascii_case(ADS_MIX) && !a.eq_ignore_ascii_case(ADS_OFF)).collect()
}
fn has(on: &[&str], name: &str) -> bool { on.iter().any(|a| a.eq_ignore_ascii_case(name)) }
/// How much of a genre is picked: each of its stations, in its order.
pub fn genre_state(ads: &str, genre: usize) -> Vec<bool> {
    let (on, (name, stations)) = (picked(ads), AD_GENRES[genre]);
    stations.iter().map(|s| has(&on, name) || has(&on, s)).collect()
}
/// Sets which of a genre's stations are picked: all are written as the genre. The others keep their place.
fn set_genre(ads: &str, genre: usize, now: &[bool]) -> String {
    let (name, stations) = AD_GENRES[genre];
    let mut on = picked(ads);
    on.retain(|a| !a.eq_ignore_ascii_case(name) && !has(stations, a));
    if now.iter().all(|x| *x) { on.push(name); } else { on.extend(stations.iter().zip(now).filter(|s| *s.1).map(|s| *s.0)); }
    on.join(", ")
}
/// A click on a genre: all of it, or none if any of it was picked.
pub fn click_genre(ads: &str, genre: usize) -> String {
    let was = genre_state(ads, genre);
    set_genre(ads, genre, &vec![!was.contains(&true); was.len()])
}
/// A click on one station of a genre: only that one if none or all were picked, else that one on or off.
pub fn click_station(ads: &str, genre: usize, station: usize) -> String {
    let mut now = genre_state(ads, genre);
    if now.iter().all(|x| *x) { now.fill(false); }
    now[station] = !now[station];
    set_genre(ads, genre, &now)
}
/// Takes one genre or station out.
pub fn without(ads: &str, name: &str) -> String { picked(ads).into_iter().filter(|a| !a.eq_ignore_ascii_case(name)).collect::<Vec<_>>().join(", ") }

/// The 22-character id in a playlist link or URI.
pub fn playlist_id(link: &str) -> Option<String> {
    let link = link.trim();
    let rest = link.split_once("playlist/").or_else(|| link.split_once("playlist:")).map(|p| p.1)?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    (id.len() == 22).then_some(id)
}
pub fn link_of(id: &str) -> String { format!("https://open.spotify.com/playlist/{id}") }

impl Model {
    pub fn load(text: &str) -> Model {
        let (c, _) = parse(text);
        let mut rows = vec![Row::default(); ALL];
        // links of stations switched off, remembered in comments
        for line in text.lines() {
            if let Some((name, link)) = line.trim().strip_prefix("# off.").and_then(|l| l.split_once('=')) {
                if let Some(i) = (0..ALL).find(|&i| key_of(i).eq_ignore_ascii_case(name.trim())) {
                    rows[i].link = link.trim().to_string();
                    rows[i].made = i >= N;
                }
            }
        }
        for (hash, p) in &c.stations {
            if let Some(i) = row_of(*hash) { rows[i].on = true; rows[i].made = i >= N; rows[i].link = link_of(&c.playlists[*p].1); }
        }
        for (hash, name, logo) in &c.custom {
            if let Some(i) = row_of(*hash) { rows[i].name = name.clone(); rows[i].logo = logo.clone(); rows[i].made = i >= N; }
        }
        for (hash, profile) in &c.ads { if let Some(i) = row_of(*hash) { rows[i].ads = profile.clone(); } }
        let extra = c.stations.iter().filter(|s| row_of(s.0).is_none())
            .map(|s| format!("station.0x{:08x} = {}", s.0, c.playlists[s.1].0)).collect();
        Model { client_id: c.client_id, artist_max_chars: c.artist_max_chars, rows, ads_every: c.ads_every.unwrap_or(0), names: c.playlists, extra }
    }

    /// Stations switched on without a usable playlist link.
    /// A station of the player's own always needs one.
    pub fn problems(&self) -> Vec<usize> {
        (0..ALL).filter(|&i| { let r = &self.rows[i]; (if i < N { r.on } else { r.made }) && playlist_id(&r.link).is_none() }).collect()
    }

    /// A row's station, as the window names it.
    pub fn label(&self, i: usize) -> String {
        if i < N { return STATIONS[i].0.to_string(); }
        let name = self.rows[i].name.trim();
        if name.is_empty() { new_name(i - N) } else { name.to_string() }
    }

    /// Start a station of the player's own in the first free row. None: all are taken.
    pub fn create(&mut self) -> Option<usize> {
        let i = (N..ALL).find(|&i| !self.rows[i].made)?;
        self.rows[i] = Row { made: true, ..Default::default() };
        Some(i)
    }

    pub fn to_text(&self) -> String {
        let mut used: Vec<(String, String)> = Vec::new(); // name, id
        let mut name_for = |id: &str| -> String {
            if let Some(u) = used.iter().find(|u| u.1 == id) { return u.0.clone(); }
            let mut name = self.names.iter().find(|n| n.1 == id).map(|n| n.0.clone()).unwrap_or_default();
            let mut k = 1;
            while name.is_empty() || used.iter().any(|u| u.0.eq_ignore_ascii_case(&name)) { name = format!("list{k}"); k += 1; }
            used.push((name.clone(), id.to_string()));
            name
        };
        let mut stations = String::new();
        let mut off = String::new();
        for (i, r) in self.rows.iter().enumerate() {
            if i >= N && !r.made { continue; }
            if i >= N && !stations.contains("# Your own") { stations += "# Your own stations, added to the wheel\n"; }
            let station = key_of(i);
            match (r.on || r.made, playlist_id(&r.link)) {
                (true, Some(id)) => stations += &format!("station.{station} = {}\n", name_for(&id)),
                (_, id) => {
                    stations += &format!("station.{station} = default\n");
                    if let Some(id) = id { off += &format!("# off.{station} = {}\n", link_of(&id)); }
                }
            }
        }
        for line in &self.extra {
            // keep its playlist too
            let list = line.split('=').nth(1).unwrap_or("").trim();
            if let Some((n, id)) = self.names.iter().find(|n| n.0 == list) {
                if !used.iter().any(|u| u.0 == *n) { used.push((n.clone(), id.clone())); }
            }
            stations += line; stations.push('\n');
        }
        let playlists: String = used.iter().map(|(n, id)| format!("playlist.{n} = {}\n", link_of(id))).collect();
        let mut custom = String::new();
        for (i, r) in self.rows.iter().enumerate() {
            if i >= N && !r.made { continue; }
            let station = key_of(i);
            let name = if i < N { r.name.trim().to_string() } else { self.label(i) };
            if !name.is_empty() { custom += &format!("name.{station} = {name}\n"); }
            if !r.logo.is_empty() { custom += &format!("logo.{station} = {}\n", r.logo); }
        }
        let mut ads = format!("ads_every = {}\n", self.ads_every);
        for (i, r) in self.rows.iter().enumerate() {
            if (i < N || r.made) && !r.ads.is_empty() && ad_lenders(&r.ads).is_some() { ads += &format!("ads.{} = {}\n", key_of(i), r.ads); }
        }
        format!("{HEADER}{}\n{DISPLAY}{}\n{PLAYLISTS}{playlists}{STATIONS_HELP}{stations}{CUSTOM_HELP}{custom}{ADS_HELP}{ads}{OFF_HELP}{off}",
            format_args!("client_id = {}\n", self.client_id.trim()), format_args!("artist_max_chars = {}\n", self.artist_max_chars))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = include_str!("test_sample.txt");
    const DEFAULT: &str = include_str!("../../asi/sfm_radio_stations.txt");

    #[test]
    fn what_is_written_is_what_the_plugin_reads() {
        let a = parse(SAMPLE).0;
        let text = Model::load(SAMPLE).to_text();
        let (b, bad) = parse(&text);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(a.client_id, b.client_id);
        let pairs = |c: &crate::config_format::Config| {
            let mut v: Vec<(u32, String)> = c.stations.iter().map(|s| (s.0, c.playlists[s.1].1.clone())).collect();
            v.sort(); v
        };
        assert_eq!(pairs(&a), pairs(&b));
        assert_eq!(pairs(&b).len(), 10);
        assert!(text.contains("playlist.rap = "));
    }

    #[test]
    fn switching_off_keeps_the_link_and_new_links_get_names() {
        let mut m = Model::load(SAMPLE);
        let i = STATIONS.iter().position(|s| s.0 == "VCRR").unwrap();
        m.rows[i].on = false;
        let j = STATIONS.iter().position(|s| s.0 == "Honey FM").unwrap();
        m.rows[j] = Row { on: true, link: "spotify:playlist:1234567890123456789012".into(), ..Default::default() };
        let text = m.to_text();
        let m2 = Model::load(&text);
        assert!(!m2.rows[i].on && playlist_id(&m2.rows[i].link).is_some());
        assert!(m2.rows[j].on);
        assert_eq!(parse(&text).0.stations.len(), 10);
        assert!(parse(&text).1.is_empty());
    }

    /// The file the plugin creates on a first run is exactly what the app writes.
    #[test]
    fn the_default_file_has_the_apps_layout() {
        for text in [SAMPLE, DEFAULT] { assert_eq!(Model::load(text).to_text(), text.replace("\r\n", "\n")); }
        // the file that ships carries nobody's account or playlists
        let c = parse(DEFAULT).0;
        assert!(c.client_id.is_empty() && c.stations.is_empty() && !DEFAULT.contains("/playlist/"));
    }

    #[test]
    fn artists_fit_the_line() {
        use crate::config_format::fit_artists;
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(fit_artists(&v(&["DJ Khaled", "Rihanna", "Bryson Tiller"]), 40), "DJ Khaled, Rihanna & Bryson Tiller");
        let many = v(&["DJ Khaled", "Justin Bieber", "Quavo", "Chance the Rapper", "Lil Wayne"]);
        assert_eq!(fit_artists(&many, 40), "DJ Khaled, Justin Bieber, Quavo +2");
        assert!(fit_artists(&many, 10).chars().count() <= 10);
        assert_eq!(fit_artists(&v(&["One"]), 40), "One");
        assert_eq!(fit_artists(&[], 40), "");
    }

    #[test]
    fn a_left_song_plays_on_until_it_ends() {
        use crate::config_format::live_position;
        assert_eq!(live_position(30_000, 20_000, 60_000), Some(50_000));
        assert_eq!(live_position(30_000, 30_000, 60_000), None);
        assert_eq!(live_position(30_000, 28_000, 60_000), None); // all but over
        assert_eq!(live_position(30_000, u64::MAX, 60_000), None);
    }

    #[test]
    fn made_stations_go_after_the_games_in_their_own_order() {
        use crate::config_format::order_after;
        let (mut wheel, hidden) = (vec![10, 20, 30, 40], vec![35, 90, u32::MAX]);
        for _ in 0..MAX_NEW {
            let all: Vec<u32> = wheel.iter().chain(&hidden).copied().collect();
            let key = order_after(&wheel, &all).unwrap();
            assert!(all.iter().all(|k| *k < key || *k == u32::MAX)); // no other station has it, so nothing lands in between
            wheel.push(key);
        }
        // anything else than keys in order: left alone
        for odd in [vec![], vec![5], vec![7, 7, 7], vec![3, 1, 2], vec![1, u32::MAX]] { assert_eq!(order_after(&odd, &odd), None, "{odd:?}"); }
    }

    #[test]
    fn names_and_logos_reach_the_plugin() {
        let mut m = Model::load(SAMPLE);
        m.rows[3].name = "  Night = Drive  ".into();
        m.rows[3].logo = logo_path(3);
        m.rows[9].name = "Smooth".into(); // a station with no playlist
        let text = m.to_text();
        let (c, bad) = parse(&text);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(c.custom, vec![(STATIONS[3].1, "Night = Drive".to_string(), "sfm_radio_logos/CircoLoco.png".to_string()),
                                  (STATIONS[9].1, "Smooth".to_string(), String::new())]);
        assert_eq!(c.stations.len(), 10);
        let again = Model::load(&text);
        assert_eq!(again.to_text(), text);
    }

    #[test]
    fn old_file_names_are_copied_once_and_only_ours() {
        use crate::config_format::adopt_old_files;
        let dir = std::env::temp_dir().join(format!("sfm_radio_adopt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let has = |n: &str| dir.join(n).exists();
        // only the other mod's files: nothing is touched
        std::fs::write(dir.join("vi_radio_loudness.txt"), "theirs").unwrap();
        adopt_old_files(&dir);
        assert!(!has("sfm_radio_loudness.txt"));
        std::fs::write(dir.join("vi_radio_stations.txt"), "old").unwrap();
        std::fs::write(dir.join("vi_radio_spotify_token.txt"), "sign-in").unwrap();
        adopt_old_files(&dir);
        assert!(has("sfm_radio_spotify_token.txt") && has("vi_radio_stations.txt"));
        // a second start keeps what was changed since
        std::fs::write(dir.join("sfm_radio_stations.txt"), "new").unwrap();
        adopt_old_files(&dir);
        assert_eq!(std::fs::read_to_string(dir.join("sfm_radio_stations.txt")).unwrap(), "new");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// What someone who used version 1.0.1 has: all of it is there under the new names, and the old files are untouched.
    #[test]
    fn an_update_from_1_0_1_keeps_everything() {
        let dir = std::env::temp_dir().join(format!("sfm_radio_update_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ow_radio_logos")).unwrap();
        let read = |n: &str| std::fs::read(dir.join(n)).unwrap();
        let mut before = Model::load(SAMPLE);
        let i = before.create().unwrap();
        before.rows[i].on = true; // as a made station is once it has been saved
        before.rows[i].name = "ow_radio_logos FM".into(); // a name is never changed
        before.rows[i].link = link_of("1234567890123456789012");
        before.rows[i].logo = "ow_radio_logos/new1.png".into();
        before.rows[3].logo = "my pictures/CircoLoco.png".into(); // a picture of their own, elsewhere
        let text = before.to_text();
        let files = ["_spotify_token.txt", "_history.txt", "_volume.txt", "_loudness.txt", "_spotify_volume.txt", "_spotify_devices.txt", ".toml"];
        for f in files { std::fs::write(dir.join(format!("ow_radio{f}")), format!("this is {f}")).unwrap(); }
        std::fs::write(dir.join("ow_radio_logos/new1.png"), [1, 2, 3]).unwrap();
        std::fs::write(dir.join("ow_radio_stations.txt"), &text).unwrap();
        std::fs::write(dir.join("vi_radio_stations.txt"), "from a beta").unwrap(); // the newer one counts

        crate::config_format::adopt_old_files(&dir);
        for f in files { assert_eq!(read(&format!("sfm_radio{f}")), format!("this is {f}").as_bytes()); }
        assert_eq!(read("sfm_radio_logos/new1.png"), [1, 2, 3]);
        let after = Model::load(&String::from_utf8(read("sfm_radio_stations.txt")).unwrap());
        assert_eq!(after.client_id, before.client_id);
        for (a, b) in after.rows.iter().zip(&before.rows) { assert_eq!((a.on, a.made, &a.link, &a.name), (b.on, b.made, &b.link, &b.name)); }
        assert_eq!(after.rows[i].logo, "sfm_radio_logos/new1.png");
        assert_eq!(after.rows[i].logo, logo_path(i));
        assert_eq!(after.rows[3].logo, "my pictures/CircoLoco.png");
        assert_eq!(read("ow_radio_stations.txt"), text.as_bytes());
        assert_eq!(read("ow_radio_spotify_token.txt"), b"this is _spotify_token.txt");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn made_stations_are_written_read_back_and_removed() {
        let mut m = Model::load(SAMPLE);
        let (a, b) = (m.create().unwrap(), m.create().unwrap());
        assert_eq!((a, b), (N, N + 1));
        assert_eq!(m.problems(), vec![a, b]); // no playlist yet
        m.rows[a].link = "spotify:playlist:1234567890123456789012".into();
        m.rows[a].name = "Night Drive".into();
        m.rows[b].link = "spotify:playlist:2234567890123456789012".into();
        let text = m.to_text();
        let (c, bad) = parse(&text);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(c.stations.len(), 12);
        assert!(c.stations.iter().any(|s| s.0 == crate::config_format::NEW_STATIONS[0]));
        assert!(c.custom.iter().any(|s| s.0 == crate::config_format::NEW_STATIONS[1] && s.1 == "My Station 2"));
        use crate::config_format::{station_name, NEW_STATIONS as NEW};
        let names = |c: &[(u32, String, String)], h| station_name(c, h);
        assert_eq!((names(&c.custom, NEW[0]), names(&[], NEW[1])), ("Night Drive".into(), "My Station 2".into()));
        assert_eq!((names(&c.custom, 0xa7e557a1), names(&[], 1)), ("VCRR".into(), "Radio".into()));
        let mut again = Model::load(&text);
        assert!(again.rows[a].made && again.rows[b].made && again.rows[a].name == "Night Drive");
        again.rows[a] = Row::default(); // removed: the other keeps its place
        let c = parse(&again.to_text()).0;
        assert_eq!(c.stations.len(), 11);
        assert!(!c.custom.iter().any(|s| s.0 == crate::config_format::NEW_STATIONS[0]));
        for _ in 0..crate::config_format::MAX_NEW - 1 { assert!(again.create().is_some()); }
        assert!(again.create().is_none());
    }

    #[test]
    fn ads_are_kept_and_reach_the_plugin() {
        use crate::config_format::{ads_of, NEW_STATIONS as NEW};
        let mut m = Model::load(SAMPLE);
        assert_eq!(m.ads_every, 0); // a file from before there were ads
        m.ads_every = 4;
        for (k, p) in ["Latin", "Rock, country,Radio La Ola , V-Rock", "off", ""].into_iter().enumerate() {
            let i = m.create().unwrap();
            assert_eq!(i, N + k);
            m.rows[i].link = link_of("1234567890123456789012");
            m.rows[i].ads = p.into();
        }
        let hash = |n: &str| STATIONS.iter().find(|s| s.0 == n).unwrap().1;
        m.rows[row_of(hash("V-Rock")).unwrap()].ads = "off".into();
        let text = m.to_text();
        assert_eq!(Model::load(&text).to_text(), text);
        let (c, bad) = parse(&text);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(c.ads_every, Some(4));
        let of = |h| ads_of(&c.ads, h);
        assert_eq!(of(NEW[0]), [hash("Cocoteo FM"), hash("Radio La Ola")]);
        assert_eq!(of(NEW[1]), [hash("V-Rock"), hash("Back Country Radio"), hash("Radio La Ola")]);
        assert!(of(NEW[2]).is_empty());
        let mut mix = of(NEW[3]);
        assert_eq!(mix.len(), 17);
        mix.sort(); mix.dedup();
        assert_eq!(mix.len(), 17);
        // the game's own stations: their own adverts or none, never another's
        assert_eq!(of(hash("Emotion")), [hash("Emotion")]);
        assert!(of(hash("V-Rock")).is_empty() && of(hash("WKTT")).is_empty());
        let (c, bad) = parse("ads_every = 99\nads.new1 = Rock, Polka\nads.nowhere = mix\nads.new2 = latin");
        assert_eq!((c.ads_every, bad.len(), c.ads.len()), (Some(20), 2, 1));
        assert_eq!(ads_of(&c.ads, NEW[1]).len(), 2);
    }

    #[test]
    fn clicks_on_genres_and_their_stations() {
        let g = |n: &str| AD_GENRES.iter().position(|x| x.0 == n).unwrap();
        let a = click_genre("", g("Rock"));
        assert_eq!(a, "Rock");
        let a = click_genre(&a, g("Hip-hop"));
        assert_eq!(a, "Rock, Hip-hop");
        let one = click_station(&a, g("Hip-hop"), 1); // of a whole genre: only that one
        assert_eq!(one, "Rock, Dirty South Classics");
        assert_eq!(genre_state(&one, g("Hip-hop")), [false, true]);
        assert_eq!(click_station(&one, g("Hip-hop"), 0), "Rock, Hip-hop"); // both: the genre
        assert_eq!(click_station(&one, g("Hip-hop"), 1), "Rock");
        assert_eq!(click_genre(&one, g("Hip-hop")), "Rock");
        assert_eq!(click_genre("off", g("Latin")), "Latin");
        assert_eq!(click_station("mix", g("Latin"), 0), "Cocoteo FM");
        assert_eq!(without("rock, Latin", "Rock"), "Latin");
        for k in 0..AD_GENRES.len() { assert!(ad_lenders(&click_genre("off", k)).is_some_and(|l| !l.is_empty())); }
    }

    #[test]
    fn a_bad_link_is_reported_and_never_written() {
        let mut m = Model::load("");
        m.rows[0] = Row { on: true, link: "https://open.spotify.com/album/x".into(), ..Default::default() };
        assert_eq!(m.problems(), vec![0]);
        assert!(parse(&m.to_text()).0.stations.is_empty());
    }
}
