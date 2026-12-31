// New in VI OpenWorld Radio, written by an AI (Claude).

//! Sunburn FM Setup: choose which stations play which Spotify playlist. Writes sfm_radio_stations.txt next to the plugin.
#![windows_subsystem = "windows"]
#[path = "../../asi/src/config_format.rs"]
mod config_format;
mod diag;
#[cfg(test)] // the plugin's; its tests run here, on any system
#[path = "../../asi/src/history.rs"]
mod history;
#[cfg(windows)]
#[path = "../../asi/src/http.rs"]
mod http;
mod logo;
mod model;
mod spotify;
mod theme;
mod vise;

use config_format::{has_ads, ADS_EVERY_MAX, ADS_OFF, AD_GENRES, STATIONS};
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText};
use model::{playlist_id, Model, ALL, N, NAME_MAX_CHARS};
use theme::{BAD, GOOD};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

const CONFIG: &str = "sfm_radio_stations.txt";
const TOKEN: &str = "sfm_radio_spotify_token.txt";

#[derive(PartialEq, Clone, Copy)]
enum Tab { Stations, Customize, Ads, Account }

#[derive(PartialEq)]
enum SignIn { No, Saved, Working, Yes }

struct App {
    folder: String,
    dir: PathBuf,
    model: Model,
    saved: String,
    ask: Sender<spotify::Ask>,
    answers: Receiver<spotify::Answer>,
    sign_in: SignIn,
    sign_in_error: String,
    playlists: HashMap<String, Result<(String, u64), String>>,
    mine: Option<Result<Vec<spotify::Mine>, String>>, // the player's own playlists, for the side column
    covers: HashMap<String, egui::TextureHandle>,     // by playlist id
    cover_in: Receiver<(String, image::RgbaImage)>,
    cover_out: Sender<(String, image::RgbaImage)>,
    copied: String,                                   // name of the playlist whose link was copied last
    mine_asked: bool,
    filter: String,
    status: (String, Color32),
    tab: Tab,
    vise_installed: vise::Installed,
    vise_latest: Option<Result<[u32; 4], String>>,
    vise_asked: Option<Receiver<Result<[u32; 4], String>>>,
    ads_at: Option<usize>,                           // the station open on the Radio ads tab
    ads_picking: Option<usize>,                      // "Pick genres" was pressed there, nothing picked yet
    ads_kept: HashMap<usize, String>,                // genres picked before "Mix" or "No ads"
    all_stations: bool,                              // Customize lists every station
    pictures: HashMap<usize, image::RgbaImage>,      // picked, saved at Apply
    previews: HashMap<usize, Option<egui::TextureHandle>>,
    art: Option<theme::Art>,
    needle: theme::Needle,
}

fn start_folder() -> PathBuf {
    if let Some(a) = std::env::args_os().nth(1) { return a.into(); }
    std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default()
}

fn has_plugin(dir: &std::path::Path) -> bool {
    std::fs::read_dir(dir).map(|d| d.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.starts_with("sfm_radio") && n.ends_with(".asi")
    })).unwrap_or(false)
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let (ask, answers) = spotify::start(move || ctx.request_repaint());
        let dir = start_folder();
        let (cover_out, cover_in) = std::sync::mpsc::channel();
        let mut app = App { folder: dir.display().to_string(), dir: PathBuf::new(), model: Model::load(""), saved: String::new(), ask, answers,
            sign_in: SignIn::No, sign_in_error: String::new(), playlists: HashMap::new(), mine: None, mine_asked: false, filter: String::new(), covers: HashMap::new(), cover_in, cover_out, copied: String::new(), status: (String::new(), GOOD),
            tab: Tab::Stations, ads_at: None, ads_picking: None, ads_kept: HashMap::new(), all_stations: false, vise_installed: vise::Installed::Missing, vise_latest: None, vise_asked: None, pictures: HashMap::new(), previews: HashMap::new(), art: theme::Art::load(&cc.egui_ctx), needle: theme::Needle::new(0) };
        app.open(dir);
        app.check_vise(&cc.egui_ctx);
        if app.sign_in == SignIn::No || !has_plugin(&app.dir) { app.tab = Tab::Account; }
        app.needle = theme::Needle::new(app.tab as usize);
        app
    }

    fn open(&mut self, dir: PathBuf) {
        config_format::adopt_old_files(&dir);
        let text = std::fs::read_to_string(dir.join(CONFIG)).unwrap_or_default();
        self.model = Model::load(&text);
        self.saved = self.model.to_text();
        self.sign_in = if dir.join(TOKEN).exists() { SignIn::Saved } else { SignIn::No };
        self.sign_in_error.clear();
        self.status = (String::new(), GOOD);
        self.vise_installed = vise::installed(&dir);
        self.dir = dir;
        self.pictures.clear();
        self.previews.clear();
        (self.mine, self.mine_asked) = (None, false);
        self.covers.clear();
        self.copied.clear();
        (self.ads_at, self.ads_picking) = (None, None);
        self.ads_kept.clear();
        self.check();
    }

    fn list(&mut self) {
        if self.sign_in == SignIn::No || self.model.client_id.trim().is_empty() { return; }
        self.mine_asked = true;
        self.mine = None;
        let _ = self.ask.send(spotify::Ask::List { dir: self.dir.clone(), client_id: self.model.client_id.trim().to_string() });
    }

    /// Ask Spotify about every linked playlist (only when signed in).
    fn check(&mut self) {
        if self.sign_in == SignIn::No || self.model.client_id.trim().is_empty() { return; }
        let mut ids: Vec<String> = self.model.rows.iter().filter_map(|r| playlist_id(&r.link))
            .filter(|id| !matches!(self.playlists.get(id), Some(Ok(_)))).collect();
        ids.sort(); ids.dedup();
        for id in &ids { self.playlists.remove(id); }
        let _ = self.ask.send(spotify::Ask::Check { dir: self.dir.clone(), client_id: self.model.client_id.trim().to_string(), ids });
    }

    fn apply(&mut self) {
        let bad = self.model.problems();
        if !bad.is_empty() {
            let names: Vec<String> = bad.iter().map(|&i| self.model.label(i)).collect();
            self.status = (format!("Not saved. Add a playlist link, or untick or remove: {}", names.join(", ")), BAD);
            return;
        }
        if let Err(e) = self.save_pictures() {
            self.status = (format!("Could not save a logo: {e}"), BAD);
            return;
        }
        let text = self.model.to_text();
        let (path, tmp) = (self.dir.join(CONFIG), self.dir.join(format!("{CONFIG}.tmp")));
        if path.exists() { let _ = std::fs::copy(&path, self.dir.join(format!("{CONFIG}.bak"))); }
        match std::fs::write(&tmp, &text).and_then(|()| std::fs::rename(&tmp, &path)) {
            Ok(()) => {
                self.saved = text;
                let n = self.model.rows.iter().filter(|r| r.on || r.made).count();
                self.status = (format!("Saved. {n} stations play your playlists. Start or restart the game to see the change."), GOOD);
                self.check();
            }
            Err(e) => self.status = (format!("Could not save: {e}"), BAD),
        }
    }

    fn save_pictures(&mut self) -> Result<(), String> {
        if self.pictures.is_empty() { return Ok(()); }
        std::fs::create_dir_all(self.dir.join(model::LOGO_DIR)).map_err(|e| e.to_string())?;
        for (&i, picture) in &self.pictures {
            picture.save(self.dir.join(model::logo_path(i))).map_err(|e| e.to_string())?;
        }
        self.pictures.clear();
        Ok(())
    }

    fn unsaved(&self) -> bool { !self.pictures.is_empty() || self.model.to_text() != self.saved }

    fn pick_picture(&mut self, i: usize, path: &std::path::Path) {
        match logo::load(path) {
            Ok(picture) => {
                self.pictures.insert(i, picture);
                self.previews.remove(&i);
                self.model.rows[i].logo = model::logo_path(i);
                self.status = (String::new(), GOOD);
            }
            Err(e) => self.status = (format!("Logo not used: {e}"), BAD),
        }
    }

    fn preview(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureHandle> {
        let plain = self.model.rows[i].logo.is_empty();
        if plain && i < N { return None; }
        if !self.previews.contains_key(&i) {
            let default = || image::load_from_memory(include_bytes!("../../asi/default_station.png")).ok().map(|p| p.to_rgba8());
            let picture = if plain { default() } else {
                self.pictures.get(&i).cloned().or_else(|| logo::load(&self.dir.join(&self.model.rows[i].logo)).ok())
            };
            let texture = picture.map(|p| {
                let size = [p.width() as usize, p.height() as usize];
                ctx.load_texture(format!("logo{i}"), egui::ColorImage::from_rgba_unmultiplied(size, p.as_raw()), theme::SMOOTH)
            });
            self.previews.insert(i, texture);
        }
        self.previews.get(&i).cloned().flatten()
    }

    fn customize(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 200.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(theme::title("Names and logos"));
                ui.label(theme::small("Leave a name empty, or press Reset, to keep the game's. Logos must be square and are resized, never cropped. You can also drag one onto a station's row."));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| theme::tick(ui, &mut self.all_stations, "Show all stations", false)
                .on_hover_text("Not only the ones with your playlists"));
        });
        ui.add_space(6.0);
        let shown: Vec<usize> = (0..ALL).filter(|&i| {
            let r = &self.model.rows[i];
            if i >= N { return r.made; }
            self.all_stations || r.on || !r.name.is_empty() || !r.logo.is_empty()
        }).collect();
        if shown.is_empty() { ui.label("No station has a playlist yet. Tick one on the Stations tab, or show all stations."); }
        let dropped = ui.ctx().input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        let pointer = ui.ctx().input(|i| i.pointer.latest_pos());
        let mut pick: Option<(usize, PathBuf)> = None;
        let ctx = ui.ctx().clone();
        ui.spacing_mut().item_spacing.y = 0.0;
        for i in shown {
            let preview = self.preview(&ctx, i);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 57.0), egui::Sense::hover());
            theme::list_row(ui, rect, false, dropped.is_none() && ui.input(|i| !i.raw.hovered_files.is_empty()) && pointer.is_some_and(|p| rect.contains(p)));
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(("custom", i)));
            theme::thumb(ui, Rect::from_center_size(rect.left_center() + vec2(28.0, 0.0), vec2(44.0, 44.0)), preview.as_ref());
            let station = if i < N { STATIONS[i].0 } else { "Your station" };
            theme::note(ui, Rect::from_min_size(rect.min + vec2(66.0, 0.0), vec2(176.0, rect.height())), station, theme::TEXT);
            let hint = if i < N { STATIONS[i].0.to_string() } else { config_format::new_name(i - N) };
            let name = &mut self.model.rows[i].name;
            theme::field(ui, Rect::from_center_size(rect.left_center() + vec2(402.0, 0.0), vec2(300.0, 32.0)), name, &hint, NAME_MAX_CHARS);
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(6.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                // a made station keeps its name here: Reset only takes its logo off
                let changed = (i < N && !self.model.rows[i].name.is_empty()) || !self.model.rows[i].logo.is_empty();
                if ui.add_enabled(changed, egui::Button::new("Reset")).clicked() {
                    if i < N { self.model.rows[i].name.clear(); }
                    self.model.rows[i].logo.clear();
                    self.pictures.remove(&i);
                    self.previews.remove(&i);
                }
                #[cfg(not(windows))] // for screenshots
                let _ = ui.button("Choose logo...");
                #[cfg(windows)]
                if ui.button("Choose logo...").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "bmp", "gif", "webp"]).pick_file() {
                        pick = Some((i, p));
                    }
                }
            });
            if let (Some(file), Some(p)) = (&dropped, pointer) {
                if rect.contains(p) { pick = Some((i, file.clone())); }
            }
        }
        if let Some((i, path)) = pick { self.pick_picture(i, &path); }
    }

    fn radio_ads(&mut self, ui: &mut egui::Ui) {
        let mut on = self.model.ads_every > 0;
        theme::card(ui, |ui| ui.horizontal(|ui| {
            if theme::switch(ui, &mut on, "Play ads between songs").changed() { self.model.ads_every = if on { 3 } else { 0 }; }
            let (words, _) = ui.allocate_exact_size(vec2(210.0, 32.0), egui::Sense::hover());
            theme::two_lines(ui, words.left_center() + vec2(4.0, 0.0), "Play ads between songs", "The game's own radio ads", 206.0);
            if !on { return; }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let n = self.model.ads_every;
                ui.add_sized([62.0, 20.0], egui::Label::new(RichText::new(if n == 1 { "1 song".into() } else { format!("{n} songs") }).font(theme::strong(14.0))));
                ui.spacing_mut().slider_width = 170.0;
                ui.spacing_mut().interact_size.y = 20.0;
                ui.visuals_mut().selection.bg_fill = theme::PICK;
                theme::slider(ui, &mut self.model.ads_every, 1..=ADS_EVERY_MAX);
                ui.label(RichText::new("Every").color(theme::DIM));
            });
        }));
        if !on {
            ui.add_space(4.0);
            ui.label(theme::small("Real GTA VI radio ads, played by the game itself. Your music stops for the ad, then the next song starts."));
            return;
        }
        ui.add_space(12.0);
        let shown = self.ad_rows();
        ui.horizontal(|ui| {
            ui.label(theme::title("Ads for each station"));
            if shown.is_empty() { return; }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(theme::small("Click a station to choose its ads")));
        });
        if shown.is_empty() { ui.label("No station has a playlist yet. Add one on the Stations tab."); return; }
        ui.spacing_mut().item_spacing.y = 0.0;
        for i in shown { self.ad_row(ui, i); }
    }

    /// The stations with a playlist.
    fn ad_rows(&self) -> Vec<usize> { (0..ALL).filter(|&i| { let r = &self.model.rows[i]; if i < N { r.on } else { r.made } }).collect() }
    /// The station whose adverts are on the right.
    fn ad_station(&self) -> Option<usize> {
        let shown = self.ad_rows();
        self.ads_at.filter(|i| shown.contains(i)).or_else(|| shown.iter().copied().find(|&i| i >= N)).or(shown.first().copied())
    }

    /// One station and its adverts as tags: a click opens it on the right, one on a tag takes that tag off.
    fn ad_row(&mut self, ui: &mut egui::Ui, i: usize) {
        let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), 45.0), egui::Sense::click());
        let label = shortened(&self.model.label(i), 20);
        row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        let here = self.ad_station() == Some(i);
        theme::list_row(ui, rect, here, row.hovered() || row.has_focus());
        let picture = self.preview(&ui.ctx().clone(), i);
        theme::thumb(ui, Rect::from_center_size(rect.left_center() + vec2(27.0, 0.0), vec2(30.0, 30.0)), picture.as_ref());
        ui.painter().text(rect.left_center() + vec2(54.0, 0.0), egui::Align2::LEFT_CENTER, &label, if here { theme::strong(15.0) } else { egui::FontId::proportional(15.0) }, theme::TEXT);
        let ads = self.model.rows[i].ads.clone();
        let (mut x, end) = (rect.left() + 216.0, rect.right() - 8.0);
        let quiet = |x: f32, text: &str| { ui.painter().text(pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(14.0), theme::DIM); };
        let tags = if i < N { Vec::new() } else { model::picked(&ads) };
        if tags.is_empty() {
            quiet(x, if i < N && !has_ads(STATIONS[i].1) { "The game has none here" } else if ads.eq_ignore_ascii_case(ADS_OFF) { "No ads" } else if i < N { "Its own ads" } else { "Mix of everything" });
        }
        for (k, name) in tags.iter().enumerate() {
            // room for this one, and for "+2" if more follow
            let more = tags.len() - k;
            if x + theme::tag_width(ui, name) + if more > 1 { 30.0 } else { 0.0 } > end { quiet(x, &format!("+{more}")); break; }
            let (right, off) = theme::tag(ui, pos2(x, rect.center().y), name, ui.scope_id().with(("tag", i, k)));
            if off { self.model.rows[i].ads = model::without(&ads, name); self.ads_at = Some(i); }
            x = right + 6.0;
        }
        if row.clicked() { self.ads_at = Some(i); }
    }

    /// The adverts of the station picked in the list.
    fn ads_panel(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.ad_station() else { return };
        let picture = self.preview(&ui.ctx().clone(), i);
        let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), egui::Sense::hover());
        theme::thumb(ui, Rect::from_min_size(top.min, vec2(52.0, 52.0)), picture.as_ref());
        let mut words = ui.new_child(egui::UiBuilder::new().max_rect(top.with_min_x(top.left() + 66.0)));
        words.spacing_mut().item_spacing.y = 2.0;
        words.label(theme::title(&shortened(&self.model.label(i), 26)).size(25.0));
        words.label(theme::small(&match playlist_id(&self.model.rows[i].link).and_then(|id| self.playlists.get(&id)) {
            Some(Ok((name, songs))) => format!("Plays {}, {songs} songs", shortened(name, 34)),
            _ if i < N => "One of the game's stations".into(),
            _ => "Your station".into(),
        }));
        ui.add_space(6.0);
        if i < N && !has_ads(STATIONS[i].1) { ui.label("The game has no ads to play on this station."); return; }
        let ads = self.model.rows[i].ads.clone();
        let off = ads.eq_ignore_ascii_case(ADS_OFF);
        let some = !model::picked(&ads).is_empty();
        if i < N {
            match theme::choices(ui, &["Its own ads", "No ads"], off as usize) { Some(0) => self.model.rows[i].ads.clear(), Some(_) => self.model.rows[i].ads = ADS_OFF.into(), None => {} }
            ui.add_space(6.0);
            ui.label("One of the game's stations plays the ads it has in the game. You can pick genres for the stations you create.");
            return;
        }
        let picking = some || (!off && self.ads_picking == Some(i));
        if let Some(to) = theme::choices(ui, &["Mix of everything", "Pick genres", "No ads"], if off { 2 } else { picking as usize }) {
            if some { self.ads_kept.insert(i, ads.clone()); } // for a change of mind
            self.ads_picking = (to == 1).then_some(i);
            self.model.rows[i].ads = match to { 0 => String::new(), 1 if some => ads.clone(), 1 => self.ads_kept.get(&i).cloned().unwrap_or_default(), _ => ADS_OFF.into() };
        }
        ui.add_space(6.0);
        ui.label(if some { "Ads come from these genres in turn:" } else if off { "This station plays no ads. Click a genre to change that." }
            else if picking { "Click the genres you want." } else { "Ads from every genre. To narrow it down, click the ones you want." });
        ui.add_space(2.0);
        let gap = 8.0;
        let size = egui::vec2((ui.available_width() - 2.0 * gap) / 3.0, 50.0);
        egui::Grid::new("genres").num_columns(3).spacing([gap, gap]).min_col_width(0.0).show(ui, |ui| for (g, (genre, stations)) in AD_GENRES.iter().enumerate() {
            match theme::tile(ui, size, genre, stations, &model::genre_state(&ads, g)) {
                theme::Hit::All => self.model.rows[i].ads = model::click_genre(&ads, g),
                theme::Hit::One(s) => self.model.rows[i].ads = model::click_station(&ads, g, s),
                theme::Hit::None => {}
            }
            if g % 3 == 2 { ui.end_row(); }
        });
        ui.add_space(6.0);
        ui.label(theme::small("Under each genre is the game station its ads come from. Where there are two, click one's name to use only that one."));
    }

    fn check_vise(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        self.vise_installed = vise::installed(&self.dir);
        self.vise_latest = None;
        self.vise_asked = Some(vise::latest(move || ctx.request_repaint()));
    }

    /// The newer release, when the installed VISE is behind it.
    fn vise_behind(&self) -> Option<[u32; 4]> {
        match &self.vise_latest { Some(Ok(l)) => vise::behind(&self.vise_installed, *l), _ => None }
    }

    fn vise_section(&mut self, ui: &mut egui::Ui) {
        ui.label(theme::title("VISE (mod loader)"));
        entry(ui, "Installed", |ui| match &self.vise_installed {
            vise::Installed::Version(v) => {
                ui.label(vise::show(*v));
                if self.vise_behind().is_some() { ui.colored_label(theme::YELLOW, "A newer VISE is available. Close the game before updating it."); }
                else if matches!(self.vise_latest, Some(Ok(_))) { ui.colored_label(GOOD, "Up to date"); }
            }
            vise::Installed::Unnumbered => { ui.label("Its version number could not be read. Compare with the latest release."); }
            vise::Installed::Missing => { ui.label("vise_core.dll was not found in your plugins folder or the folder above it."); }
        });
        entry(ui, "Latest release", |ui| match &self.vise_latest {
            None => { ui.label("Checking..."); }
            Some(Err(e)) => { ui.colored_label(theme::YELLOW, format!("Could not check ({e}).")); }
            Some(Ok(l)) => { ui.label(vise::show(*l)); }
        });
        entry(ui, "", |ui| {
            if ui.button("Check again").clicked() { let ctx = ui.ctx().clone(); self.check_vise(&ctx); }
            ui.add_space(6.0);
            ui.hyperlink_to("Download from VISE", vise::DOWNLOAD);
            ui.add_space(6.0);
            ui.hyperlink_to("VISE home page", vise::HOME);
        });
    }

    fn account(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 11.0;
        theme::card(ui, |ui| self.spotify_section(ui));
        ui.add_space(3.0);
        theme::card(ui, |ui| {
            ui.label(theme::title("Mod folder"));
            entry(ui, "Folder", |ui| {
                line_edit(ui, 520.0, &mut self.folder);
                if ui.button("Open").clicked() { let d = PathBuf::from(self.folder.trim().trim_matches('"')); self.open(d); }
            });
        });
        ui.add_space(3.0);
        theme::card(ui, |ui| self.vise_section(ui));
    }

    fn spotify_section(&mut self, ui: &mut egui::Ui) {
        ui.label(theme::title("Spotify account"));
        entry(ui, "Status", |ui| match self.sign_in {
            SignIn::No => ui.label("Not signed in"),
            SignIn::Saved => ui.label("A saved sign-in was found"),
            SignIn::Working => ui.label("Waiting for you to approve in the browser..."),
            SignIn::Yes => ui.colored_label(GOOD, "Signed in"),
        });
        if !self.sign_in_error.is_empty() { entry(ui, "", |ui| ui.add(egui::Label::new(RichText::new(&self.sign_in_error).color(BAD)).wrap())); }
        entry(ui, "Client ID", |ui| {
            line_edit(ui, 330.0, &mut self.model.client_id);
            let ready = !self.model.client_id.trim().is_empty() && self.sign_in != SignIn::Working;
            let again = matches!(self.sign_in, SignIn::Yes | SignIn::Saved);
            let pressed = if again { ui.add_enabled(ready, egui::Button::new("Sign in again")) } else { theme::step_button(ui, "Sign in with Spotify", ready) };
            if pressed.clicked() {
                self.sign_in = SignIn::Working;
                self.sign_in_error.clear();
                let _ = self.ask.send(spotify::Ask::SignIn { dir: self.dir.clone(), client_id: self.model.client_id.trim().to_string() });
            }
        });
        egui::CollapsingHeader::new(RichText::new("How to get a Client ID (one time)").color(theme::YELLOW)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label("1. Open the Spotify developer dashboard and create an app.");
            ui.hyperlink("https://developer.spotify.com/dashboard");
            ui.label("2. Add this Redirect URI to the app, exactly:");
            ui.monospace("http://127.0.0.1:8888/callback");
            ui.label("3. Choose Web API, save, then copy the Client ID here. The Client Secret is not needed.");
            ui.label("The playlists must be your own (or ones you collaborate on): Spotify does not let the app read others.");
        });
    }

    fn stations(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 214.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(theme::title("Stations"));
                ui.label(theme::small("Click a playlist on the right to copy its link, then paste it into a station (right-click or Ctrl+V). Unticked stations keep the game's own audio."));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Untick all").clicked() { for r in &mut self.model.rows { r.on = false; } }
                if ui.button("Check links").clicked() { self.check(); }
            });
        });
        let mut recheck = false;
        let mut removed = None;
        let ctx = ui.ctx().clone();
        let gap = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        for i in 0..ALL {
            if i >= N && !self.model.rows[i].made { continue; }
            let picture = if i >= N { self.preview(&ctx, i) } else { None };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 45.0), egui::Sense::hover());
            if !ui.is_rect_visible(rect) { continue; }
            theme::list_row(ui, rect, false, false);
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(("station", i)));
            let row = &mut self.model.rows[i];
            let y = rect.center().y;
            let part = |from: f32, to: f32| Rect::from_min_max(pos2(from, y - 16.0), pos2(to, y + 16.0));
            let x = rect.left();
            if i < N {
                let place = part(x + 12.0, x + 206.0).shrink2(vec2(0.0, 3.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| theme::tick(ui, &mut row.on, STATIONS[i].0, true));
            } else {
                theme::thumb(ui, part(x + 6.0, x + 38.0), picture.as_ref());
                theme::field(ui, part(x + 48.0, x + 202.0), &mut row.name, "Station name", NAME_MAX_CHARS);
            }
            let end = rect.right() - if i >= N { 38.0 } else { 6.0 };
            let link_end = x + 216.0 + ((rect.width() - 260.0) * 0.56).clamp(200.0, 330.0);
            let edit = theme::field(ui, part(x + 216.0, link_end), &mut row.link, "Paste a playlist link", usize::MAX);
            if edit.changed() && playlist_id(&row.link).is_some() { row.on = true; recheck = true; }
            let said = part(link_end + 14.0, end);
            match playlist_id(&row.link).map(|id| self.playlists.get(&id)) {
                Some(Some(Ok((name, total)))) => theme::found(ui, said, &format!("{name} ({total} songs)")),
                Some(Some(Err(e))) => theme::note(ui, said, e, BAD),
                Some(None) => {}
                None if row.on || row.made => theme::note(ui, said, "Needs a playlist link", BAD),
                None if !row.link.trim().is_empty() => theme::note(ui, said, "Not a playlist link", BAD),
                None => {}
            }
            if i >= N && theme::remove(ui, Rect::from_center_size(pos2(rect.right() - 20.0, y), vec2(28.0, 28.0)), "Remove this station") { removed = Some(i); }
        }
        ui.spacing_mut().item_spacing.y = gap;
        if let Some(i) = removed {
            self.model.rows[i] = Default::default();
            self.ads_kept.remove(&i);
            self.pictures.remove(&i);
            self.previews.remove(&i);
        }
        ui.add_space(8.0);
        let room = (N..ALL).any(|i| !self.model.rows[i].made);
        ui.horizontal(|ui| {
            if theme::step_button(ui, "+  Create a station", room).clicked() { self.model.create(); }
            ui.label(theme::small(if room { "Adds a new station to the wheel. Give it a logo on the Customize tab." } else { "That is the most stations you can create." }));
        });
        if recheck { self.check(); }
    }
}

/// `name`, cut to `max` characters.
fn shortened(name: &str, max: usize) -> String {
    if name.chars().count() <= max { return name.to_string(); }
    name.chars().take(max - 1).chain(Some('\u{2026}')).collect()
}

const COVER: f32 = 42.0;
const ROW: f32 = 54.0;

/// A line on the Account tab: what it is, then `add` beside it.
fn entry<R>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui) -> R) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(112.0, 22.0), egui::Sense::hover());
        ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(14.0), theme::DIM);
        add(ui);
    });
}
fn line_edit(ui: &mut egui::Ui, width: f32, text: &mut String) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 32.0), egui::Sense::hover());
    let mut at = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    theme::field(&mut at, rect, text, "", usize::MAX);
}

impl App {
    /// The player's playlists, beside the stations: a click copies the playlist's link.
    fn playlists_column(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(theme::title("Your playlists"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(self.sign_in == SignIn::Yes, egui::Button::new("Refresh")).clicked() { self.list(); }
            });
        });
        if self.sign_in == SignIn::No { ui.label("Sign in on the Account tab to see your playlists here."); return; }
        let list = match &self.mine {
            None => { ui.label("Loading your playlists..."); return; }
            Some(Err(e)) => { ui.colored_label(BAD, format!("Could not load your playlists: {e}")); return; }
            Some(Ok(list)) if list.is_empty() => { ui.label("You have no playlists of your own yet."); return; }
            Some(Ok(list)) => list,
        };
        if self.copied.is_empty() { ui.label(theme::small("Click one to copy its link.")); }
        else { ui.add(egui::Label::new(RichText::new(format!("Copied the link to {}. Paste it into a station's box.", shortened(&self.copied, 40))).size(13.5).color(GOOD)).wrap()); }
        let (search, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), egui::Sense::hover());
        let mut at = ui.new_child(egui::UiBuilder::new().max_rect(search));
        theme::field(&mut at, search, &mut self.filter, "Search your playlists", usize::MAX);
        ui.add_space(4.0);
        let wanted = self.filter.trim().to_lowercase();
        let shown: Vec<&spotify::Mine> = list.iter().filter(|p| p.name.to_lowercase().contains(&wanted)).collect();
        let mut clicked = None;
        // only the rows in view are drawn, however many playlists there are
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, shown.len(), |ui, rows| {
            for p in &shown[rows] {
                let sense = if p.songs > 0 { egui::Sense::click() } else { egui::Sense::hover() };
                let (rect, row) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), sense);
                let near = row.hovered() && p.songs > 0;
                if near { theme::lit(ui, rect); }
                let cover = Rect::from_min_size(rect.min + vec2(8.0, (ROW - COVER) / 2.0), vec2(COVER, COVER));
                theme::thumb(ui, cover, self.covers.get(&p.id));
                let room = rect.right() - cover.right() - 12.0 - if near { 100.0 } else { 8.0 };
                theme::two_lines(ui, pos2(cover.right() + 12.0, rect.center().y), &shortened(&p.name, 40), &format!("{} songs", p.songs), room);
                if near { theme::copy_mark(ui, rect.right_center() - vec2(12.0, 0.0)); }
                let row = row.on_hover_text(&p.name);
                if row.clicked() { clicked = Some((*p).clone()); }
            }
        });
        if let Some(p) = clicked {
            ui.ctx().copy_text(model::link_of(&p.id));
            self.playlists.insert(p.id, Ok((p.name.clone(), p.songs))); // its name shows as soon as the link is pasted
            self.copied = p.name;
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), theme::HEAD), egui::Sense::hover());
        let sun = theme::masthead(ui, bar, self.art.as_ref());
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar.with_max_x(sun - 28.0)).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            let (text, color) = match self.sign_in {
                SignIn::Yes => ("Spotify connected", GOOD),
                SignIn::Saved => ("Checking sign-in", theme::DIM),
                SignIn::Working => ("Waiting for Spotify", theme::YELLOW),
                SignIn::No => ("Not signed in", BAD),
            };
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new(text).size(13.5).color(color));
            let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.0, color);
            if self.vise_behind().is_some() {
                ui.add_space(14.0);
                let note = egui::Button::new(RichText::new("VISE update available").size(13.5).color(theme::YELLOW)).frame(false);
                if ui.add(note).clicked() { self.tab = Tab::Account; }
            }
        });
        const TABS: [Tab; 4] = [Tab::Stations, Tab::Customize, Tab::Ads, Tab::Account];
        let (scale, _) = ui.allocate_exact_size(vec2(ui.available_width(), theme::DIAL_HIGH), egui::Sense::hover());
        // the first frame after a pause must not count the pause
        if self.needle.go(self.tab as usize, ui.input(|i| i.stable_dt).min(1.0 / 30.0)) { ui.ctx().request_repaint(); }
        if let Some(i) = theme::dial(ui, scale, &["Stations", "Customize", "Radio ads", "Account"], self.tab as usize, &self.needle) {
            self.tab = TABS[i];
            ui.ctx().request_repaint();
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.painter().hline(ui.max_rect().x_range(), ui.max_rect().top() + 0.5, ui.visuals().widgets.noninteractive.bg_stroke);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(theme::SIDE);
            if theme::main_button(ui, "Apply").clicked() { self.apply(); }
            ui.add_space(8.0);
            if self.unsaved() { ui.label(RichText::new("Unsaved changes").color(theme::YELLOW)); }
            ui.add(egui::Label::new(RichText::new(&self.status.0).color(self.status.1)).wrap());
        });
        ui.add_space(12.0);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        while let Ok(a) = self.answers.try_recv() {
            match a {
                spotify::Answer::SignedIn(Ok(())) => {
                    let fresh = self.sign_in == SignIn::Working;
                    self.sign_in = SignIn::Yes;
                    self.sign_in_error.clear();
                    if fresh { self.check(); }
                    if fresh || !self.mine_asked { self.list(); }
                }
                spotify::Answer::SignedIn(Err(e)) => { self.sign_in = SignIn::No; self.sign_in_error = e; }
                spotify::Answer::Playlist(id, r) => { self.playlists.insert(id, r); }
                spotify::Answer::Mine(r) => {
                    if let Ok(list) = &r {
                        let wanted = list.iter().filter(|p| !p.cover.is_empty() && !self.covers.contains_key(&p.id))
                            .map(|p| (p.id.clone(), p.cover.clone())).collect();
                        let ctx = ui.ctx().clone();
                        spotify::covers(wanted, self.cover_out.clone(), move || ctx.request_repaint());
                    }
                    match &r {
                        Ok(list) => diag::note(&format!("playlists: {}", list.len())),
                        Err(e) => diag::note(&format!("playlists: {e}")),
                    }
                    self.mine = Some(r);
                }
            }
        }
        while let Ok((id, picture)) = self.cover_in.try_recv() {
            let size = [picture.width() as usize, picture.height() as usize];
            let picture = egui::ColorImage::from_rgba_unmultiplied(size, picture.as_raw());
            let texture = ui.ctx().load_texture(format!("cover {id}"), picture, theme::SMOOTH);
            self.covers.insert(id, texture);
            diag::note(&format!("cover shown ({} so far)", self.covers.len()));
        }
        if let Some(Ok(r)) = self.vise_asked.as_ref().map(|a| a.try_recv()) {
            self.vise_latest = Some(r);
            self.vise_asked = None;
        }
        let bare = egui::Frame::new().fill(theme::PANEL);
        let side = egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin { left: 24, right: 24, top: 20, bottom: 0 });
        let wide = (ui.available_width() * 0.373).clamp(390.0, 448.0);
        egui::Panel::top("head").show_separator_line(false).frame(bare).show(ui, |ui| self.header(ui));
        egui::Panel::bottom("apply").show_separator_line(false).frame(bare).show(ui, |ui| self.footer(ui));
        if self.tab == Tab::Stations {
            egui::Panel::right("mine").frame(side).resizable(false).exact_size(wide).show(ui, |ui| self.playlists_column(ui));
        }
        if self.tab == Tab::Ads && self.model.ads_every > 0 && self.ad_station().is_some() {
            egui::Panel::right("ads").frame(side).resizable(false).exact_size(wide).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("ads").auto_shrink(false).show(ui, |ui| self.ads_panel(ui));
            });
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG).inner_margin(egui::Margin { left: 28, right: 8, top: 20, bottom: 0 })).show(ui, |ui| {
            if !has_plugin(&self.dir) {
                ui.colored_label(BAD, "No Sunburn FM .asi in the mod folder. Set your plugins folder on the Account tab.");
            }
            if self.dir.join("ow_radio.asi").is_file() {
                ui.colored_label(BAD, "Delete ow_radio.asi (the mod's old name) from your plugins folder, or it may load instead. Your settings are already copied.");
            }
            if self.dir.join("vi_radio_allstations.asi").is_file() {
                ui.colored_label(BAD, "Delete vi_radio_allstations.asi (from beta 1 or 2) from your plugins folder, or it may load instead.");
            }
            egui::ScrollArea::vertical().id_salt(self.tab as u8).auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 20.0); // the scroll bar's place
                match self.tab {
                    Tab::Stations => self.stations(ui),
                    Tab::Customize => self.customize(ui),
                    Tab::Ads => self.radio_ads(ui),
                    Tab::Account => self.account(ui),
                }
                ui.add_space(16.0);
            });
        });
    }
}

fn main() -> eframe::Result {
    diag::start();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 780.0]).with_min_inner_size([1080.0, 460.0]).with_title("Sunburn FM Setup")
            .with_icon(theme::window_icon()),
        ..Default::default()
    };
    eframe::run_native("Sunburn FM Setup", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
