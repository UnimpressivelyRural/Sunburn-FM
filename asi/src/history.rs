// New in VI OpenWorld Radio, written by an AI (Claude).

//! The songs each playlist played last, so a station never starts the same one twice running and does not come back to
//! one it played a moment ago. Kept in sfm_radio_history.txt, so a new game does not start over either.
//! Only the rules are here (the setup app's tests run them on any system); spotify.rs asks Spotify and keeps the file.
use std::collections::VecDeque;

/// Songs remembered for one playlist.
pub const KEEP: usize = 50;

#[derive(Clone, Debug, PartialEq)]
pub struct Played { pub uri: String, pub name: String, pub artist: String }

impl Played {
    /// The same song: the same track, or the same name by the same artist (a single and its album version are two
    /// tracks). Windows can report more artists than the first, so one may hold the other.
    fn same(&self, o: &Played) -> bool {
        if !self.uri.is_empty() && self.uri == o.uri { return true; }
        let (a, b) = (self.artist.to_lowercase(), o.artist.to_lowercase());
        self.name.to_lowercase() == o.name.to_lowercase() && (a.contains(&b) || b.contains(&a))
    }
}

/// Per playlist (its Spotify id), the song played last at the front.
#[derive(Default)]
pub struct History { lists: Vec<(String, VecDeque<Played>)> }

impl History {
    /// One song per line, `playlist<tab>track<tab>artist<tab>name`, the last played first. Bad lines are left out.
    pub fn parse(text: &str) -> History {
        let mut h = History::default();
        for line in text.lines() {
            let mut f = line.splitn(4, '\t');
            let (Some(list), Some(uri), Some(artist), Some(name)) = (f.next(), f.next(), f.next(), f.next()) else { continue };
            if list.is_empty() || name.is_empty() { continue; }
            let songs = h.list(list);
            if songs.len() < KEEP { songs.push_back(Played { uri: uri.into(), name: name.into(), artist: artist.into() }); }
        }
        h
    }

    pub fn to_text(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\r', '\n'], " ");
        self.lists.iter().flat_map(|(id, songs)| songs.iter().map(move |p| format!("{id}\t{}\t{}\t{}\n", clean(&p.uri), clean(&p.artist), clean(&p.name)))).collect()
    }

    fn list(&mut self, id: &str) -> &mut VecDeque<Played> {
        let i = self.lists.iter().position(|l| l.0 == id).unwrap_or_else(|| { self.lists.push((id.to_string(), VecDeque::new())); self.lists.len() - 1 });
        &mut self.lists[i].1
    }

    /// `song` was just played from `list`. False: it was already the last one.
    pub fn note(&mut self, list: &str, song: Played) -> bool {
        let songs = self.list(list);
        if songs.front().is_some_and(|p| p.same(&song)) { return false; }
        songs.retain(|p| !p.same(&song));
        songs.push_front(song);
        songs.truncate(KEEP);
        true
    }

    /// How many other songs `list` has played since this one: 0 = it was the last, None = not played lately.
    pub fn age(&self, list: &str, song: &Played) -> Option<usize> {
        self.lists.iter().find(|l| l.0 == list)?.1.iter().position(|p| p.same(song))
    }
}

/// How many of the last songs a playlist of `total` does not repeat: two thirds of it, so a short one still varies.
pub fn no_repeat(total: u64) -> usize { (total * 2 / 3).clamp(1, KEEP as u64) as usize }

/// Which song to play, by the `ages` of those on offer (History::age): at random from those not among the last
/// `no_repeat`. None: all of them were.
pub fn fresh(ages: &[Option<usize>], no_repeat: usize, random_below: impl FnOnce(u64) -> u64) -> Option<usize> {
    let ok: Vec<usize> = (0..ages.len()).filter(|&i| ages[i].map_or(true, |a| a >= no_repeat)).collect();
    if ok.is_empty() { None } else { Some(ok[random_below(ok.len() as u64) as usize]) }
}

/// A song picked ahead has been played since (it followed by itself, or on another station with the same playlist).
pub fn stale(picked: Option<usize>, now: Option<usize>) -> bool {
    match (picked, now) { (_, None) => false, (None, Some(_)) => true, (Some(p), Some(n)) => n < p }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(n: usize) -> Played { Played { uri: format!("spotify:track:{n}"), name: format!("Song {n}"), artist: "Someone".into() } }
    /// A small generator, so the test is the same every time.
    fn random(seed: &mut u64) -> u64 { *seed ^= *seed << 13; *seed ^= *seed >> 7; *seed ^= *seed << 17; *seed }

    #[test]
    fn a_station_never_plays_the_same_song_twice_running() {
        let mut seed = 88172645463325252;
        for total in [2usize, 3, 5, 10, 30, 31, 50, 120] {
            let (mut h, mut played, all) = (History::default(), Vec::new(), (0..total).map(song).collect::<Vec<_>>());
            for _ in 0..3000 {
                let ages: Vec<_> = all.iter().map(|s| h.age("list", s)).collect();
                let i = fresh(&ages, no_repeat(total as u64), |n| random(&mut seed) % n).expect("a third is always free");
                assert!(!played.iter().rev().take(no_repeat(total as u64)).any(|p| *p == i), "{total} songs");
                played.push(i);
                assert!(h.note("list", all[i].clone()));
            }
            played.sort(); played.dedup();
            assert_eq!(played.len(), total, "every song gets its turn");
        }
    }

    #[test]
    fn a_new_game_goes_on_from_the_last() {
        let mut h = History::default();
        for n in 0..KEEP + 9 { h.note("a", song(n)); }
        h.note("b", Played { uri: String::new(), name: "Tab\there".into(), artist: "X\nY".into() });
        let h = History::parse(&format!("junk\n{}", h.to_text()));
        assert_eq!(h.age("a", &song(KEEP + 8)), Some(0));
        assert_eq!(h.age("a", &song(9)), Some(KEEP - 1));
        assert_eq!(h.age("a", &song(8)), None);
        assert_eq!(h.age("b", &Played { uri: String::new(), name: "tab here".into(), artist: "x y".into() }), Some(0));
        assert_eq!(h.age("c", &song(1)), None);
    }

    #[test]
    fn the_same_song_under_another_track_counts() {
        let mut h = History::default();
        let of = |uri: &str, artist: &str| Played { uri: uri.into(), name: "Burn It".into(), artist: artist.into() };
        assert!(h.note("a", of("spotify:track:1", "ok")));
        assert!(!h.note("a", of("spotify:track:2", "ok, fakemink")));
        assert!(h.note("a", of("spotify:track:3", "Linkin Park")));
        assert_eq!(h.age("a", &of("spotify:track:1", "ok")), Some(1));
    }

    #[test]
    fn a_song_picked_ahead_is_dropped_once_it_has_played() {
        assert!(!stale(None, None) && !stale(Some(3), Some(4)) && !stale(Some(3), None));
        assert!(stale(None, Some(0)) && stale(Some(35), Some(2)));
        assert!(!stale(Some(0), Some(0))); // a playlist of one song still plays
    }
}
