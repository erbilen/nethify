//! What is played, how loud, and with which equalizer while a chosen game runs. When it is closed the volume
//! and the equalizer are what they were, unless the listener changed them meanwhile.
use super::*;
use equalizer::Profile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Mutex;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameProfile {
    /// File name of the program, in lower case.
    pub app: String,
    /// The playlist that begins with the game, and its name. Empty for none.
    pub list: String,
    pub list_name: String,
    /// Place of the volume slider, 0 to 1. `None` leaves it.
    pub volume: Option<f32>,
    /// One of [`EQ_PRESETS`]. `None` leaves the equalizer.
    pub eq: Option<usize>,
}
/// How it was before the game. It is kept with the settings, so it also comes back after a crash.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Before {
    pub app: String,
    profile: GameProfile,
    /// The volume before and the one of the profile.
    volume: Option<(f32, f32)>,
    eq: Option<(Profile, Profile)>,
}
/// The first of the profiles whose game runs. One that is on already stays until it is closed.
fn running_profile<'a>(profiles: &'a [GameProfile], running: &BTreeSet<String>, now: Option<&str>) -> Option<&'a GameProfile> {
    let runs = |p: &&GameProfile| running.contains(&p.app);
    profiles.iter().filter(runs).find(|p| Some(p.app.as_str()) == now).or_else(|| profiles.iter().find(runs))
}
/// Whether the volume is still where the profile put it.
fn untouched(now: f32, set: f32) -> bool {
    (now - set).abs() < 0.015
}

#[derive(Default)]
struct Watch {
    /// Programs to look for. Without any nothing is looked at.
    wanted: BTreeSet<String>,
    /// The settings are open and want to know every program with a window.
    asked: Option<Instant>,
    running: BTreeSet<String>,
    looked: bool,
    /// Programs with a window that were open since Nethify began.
    seen: BTreeSet<String>,
    started: bool,
}
static WATCH: Mutex<Option<Watch>> = Mutex::new(None);
fn watch<T>(f: impl FnOnce(&mut Watch) -> T) -> T {
    f(WATCH.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

impl Desk {
    /// Begins and ends the profiles. This also runs while the window is minimized.
    pub fn game_tick(&mut self) {
        if self.extra.games.is_empty() && self.extra.game_before.is_none() {
            self.v.game_list = None;
            watch(|w| w.wanted.clear());
            return;
        }
        let wanted: BTreeSet<_> = self.extra.games.iter().map(|p| p.app.clone()).collect();
        let (looked, running) = watch(|w| {
            if w.wanted != wanted {
                // What is known so far says nothing about the new ones.
                (w.looked, w.wanted) = (false, wanted)
            }
            #[cfg(windows)]
            if !std::mem::replace(&mut w.started, true) {
                let _ = std::thread::Builder::new().name("nethify-games".into()).spawn(programs::follow);
            }
            (w.looked, w.running.clone())
        });
        if looked || self.extra.games.is_empty() {
            self.game_change(&running)
        }
        self.start_game_list()
    }
    pub(crate) fn game_change(&mut self, running: &BTreeSet<String>) {
        let before = self.extra.game_before.as_ref().map(|b| b.app.clone());
        let next = running_profile(&self.extra.games, running, before.as_deref()).cloned();
        if next.as_ref().map(|p| &p.app) == before.as_ref() {
            return;
        }
        self.leave_game();
        if let Some(p) = next {
            self.enter_game(p)
        }
        self.save()
    }
    fn enter_game(&mut self, p: GameProfile) {
        let volume = p.volume.map(|set| {
            let old = self.audio.volume;
            self.set_volume_active(set);
            (old, set)
        });
        let eq = p.eq.map(|n| {
            let old = self.extra.profile();
            self.extra.preset(n.min(EQ_PRESETS.len() - 1));
            self.extra.eq_enabled = true;
            self.player.equalizer().configure(self.extra.eq_config());
            (old, self.extra.profile())
        });
        self.extra.game_before = Some(Before { app: p.app.clone(), profile: p.clone(), volume, eq });
        self.v.game_list = Route::link(&p.list).map(|r| (r, Instant::now()))
    }
    fn leave_game(&mut self) {
        self.v.game_list = None;
        let Some(before) = self.extra.game_before.take() else { return };
        if let Some((old, _)) = before.volume.filter(|(_, set)| untouched(self.audio.volume, *set)) {
            self.set_volume_active(old)
        }
        if let Some((old, _)) = before.eq.filter(|(_, set)| *set == self.extra.profile()) {
            self.extra.restore_profile(old);
            self.player.equalizer().configure(self.extra.eq_config())
        }
    }
    /// Starts the playlist of the game as soon as its songs are there.
    pub(crate) fn start_game_list(&mut self) {
        let Some((route, since)) = self.v.game_list.clone() else { return };
        if since.elapsed() > Duration::from_secs(60) {
            self.v.game_list = None;
            return;
        }
        if self.audio.is_context_active(route.uri()) {
            self.v.game_list = None;
            if !self.audio.is_on() {
                self.toggle()
            }
            return;
        }
        self.ensure(&route);
        let Some(page) = self.pages.get(&route).cloned() else { return };
        self.v.game_list = None;
        let songs = match &*page {
            Page::List(l) => Some((l.title.clone(), l.uri.clone(), self.playlist_tracks_ordered(l))),
            other => other.playback().map(|(l, u, ts)| (l.to_owned(), u.to_owned(), ts.to_vec())),
        };
        if let Some((label, uri, songs)) = songs.filter(|s| !s.2.is_empty()) {
            self.v.pending_play = None;
            self.v.restore = None;
            self.start(&label, &uri, &songs, 0)
        }
    }
    /// The profiles in the settings.
    #[cfg(any(windows, feature = "lab"))]
    pub fn game_options(&mut self, ui: &mut Ui) {
        use library::{control_width, setting_row, settings_hit_any, settings_mark, slider_in};
        let query = self.v.settings_query.trim();
        if !query.is_empty() {
            if !settings_hit_any(query, &["Game profiles", "Oyun profilleri", "game", "oyun"]) {
                return;
            }
            settings_mark()
        } else {
            library::group(ui, said("Game profiles", "Oyun profilleri"));
        }
        self.say(ui, said(
            "Open a game once and add it here. Its playlist, volume and equalizer begin with it. The volume and the equalizer return when you close it.",
            "Oyunu bir kez açıp buradan ekle. Çalma listesi, ses ve ekolayzer oyunla birlikte devreye girer. Oyun kapanınca ses ve ekolayzer eski hâline döner.",
        ));
        let before = self.extra.games.clone();
        let keep = said("Don’t change", "Değiştirme");
        let size = control_width(ui);
        let lists: Vec<(String, String)> = self
            .library()
            .iter()
            .filter(|i| matches!(i.kind, LibraryKind::Playlist | LibraryKind::LikedSongs | LibraryKind::Album))
            .map(|i| (i.uri.clone(), item_title(&i.uri, &i.name).to_owned()))
            .collect();
        let (mut gone, mut held, mut written) = (None, false, false);
        for (n, p) in self.extra.games.iter_mut().enumerate() {
            let on = self.extra.game_before.as_ref().is_some_and(|b| b.app == p.app);
            ui.space(6.);
            let a = row(ui, 38.);
            text(ui, sub(a, 2., 0., a.width() - 200., 38.), &shown(&p.app), 17., Weight::Bold, WHITE);
            if on {
                right(ui, sub(a, a.width() - 200., 0., 150., 38.), said("Active", "Etkin"), 13., Weight::Semibold, accent_color())
            }
            if icon(ui, ("game-remove", &p.app), sub(a, a.width() - 38., 2., 34., 34.), Icon::Trash, said("Remove game", "Oyunu kaldır"), false) {
                gone = Some(n)
            }
            let b = setting_row(ui, said("Playlist", "Çalma listesi"), size);
            let mut at = lists.iter().position(|l| l.0 == p.list).map_or(0, |n| n + 1);
            let mut names = vec![keep];
            names.extend(lists.iter().map(|l| l.1.as_str()));
            // One that left the library is still there.
            if at == 0 && !p.list.is_empty() {
                at = names.len();
                names.push(&p.list_name)
            }
            let picked = ui.in_rect(("game-list", &p.app), b, |ui| ComboBox::new(&mut at, &names).width(b.width()).max_height(260.).show(ui));
            if picked {
                match at.checked_sub(1) {
                    None => (p.list, p.list_name) = Default::default(),
                    Some(n) => {
                        if let Some((uri, name)) = lists.get(n) {
                            (p.list, p.list_name) = (uri.clone(), name.clone())
                        }
                    }
                }
            }
            let label = said("Volume", "Ses");
            let b = setting_row(ui, label, size);
            // Several sliders share this code, so each has a place of its own.
            let (value, done) = ui.in_rect(("game-volume", &p.app), b, |ui| {
                let b = ui.available();
                if p.volume.is_none() {
                    let set = pill(ui, "set", b, keep, None, false);
                    return (set.then_some(Some(50.)), true);
                }
                slider_in(ui, b, "volume", label, p.volume.unwrap_or(0.5) * 100., 0. ..=100., "%", true)
            });
            if let Some(v) = value {
                p.volume = v.map(|v| v / 100.)
            }
            // A drag is written down when it ends.
            written |= done;
            held |= value.is_some() && !done;
            let b = setting_row(ui, tr("Equalizer"), size);
            let mut at = p.eq.map_or(0, |n| n + 1);
            let mut names = vec![keep];
            names.extend(EQ_PRESETS.iter().map(|e| tr(e.0)));
            if ui.in_rect(("game-eq", &p.app), b, |ui| ComboBox::new(&mut at, &names).width(b.width()).max_height(260.).show(ui)) {
                p.eq = at.checked_sub(1)
            }
        }
        if let Some(n) = gone {
            self.extra.games.remove(n);
        }
        let seen: Vec<String> = watch(|w| {
            w.asked = Some(Instant::now());
            w.seen.iter().filter(|s| !self.extra.games.iter().any(|p| p.app == **s)).cloned().collect()
        });
        #[cfg(windows)]
        if !watch(|w| std::mem::replace(&mut w.started, true)) {
            let _ = std::thread::Builder::new().name("nethify-games".into()).spawn(programs::follow);
        }
        ui.space(6.);
        let b = setting_row(ui, said("Add a game", "Oyun ekle"), size);
        let shown_names: Vec<String> = seen.iter().map(|s| shown(s)).collect();
        let mut names = vec![if seen.is_empty() { said("No open apps yet", "Henüz açık uygulama yok") } else { said("Choose an open app", "Açık bir uygulama seç") }];
        names.extend(shown_names.iter().map(String::as_str));
        let mut at = 0;
        if ui.in_rect("game-add", b, |ui| ComboBox::new(&mut at, &names).width(b.width()).max_height(260.).show(ui)) && at > 0 {
            self.extra.games.push(GameProfile { app: seen[at - 1].clone(), ..Default::default() })
        }
        let changed = self.extra.games != before;
        if changed {
            ui.ctx.request_repaint()
        }
        if (changed || written) && !held {
            self.refresh_game();
            self.save()
        }
    }
    /// The profile of the game that runs was changed.
    #[cfg(any(windows, feature = "lab"))]
    fn refresh_game(&mut self) {
        let Some(app) = self.extra.game_before.as_ref().map(|b| b.app.clone()) else { return };
        let Some(p) = self.extra.games.iter().find(|p| p.app == app).cloned() else { return };
        let same = self.extra.game_before.as_ref().is_some_and(|b| b.profile == p);
        if !same {
            let list = self.extra.game_before.as_ref().is_some_and(|b| b.profile.list == p.list);
            self.leave_game();
            self.enter_game(p);
            if list {
                self.v.game_list = None
            }
        }
    }
    /// For pictures of the settings.
    #[cfg(feature = "lab")]
    pub fn pretend_games(&mut self, open: &[&str]) {
        watch(|w| w.seen.extend(open.iter().map(|s| s.to_string())))
    }
}
/// The file name as it is shown.
#[cfg(any(windows, feature = "lab", test))]
fn shown(app: &str) -> String {
    let name = app.trim_end_matches(".exe");
    let mut letters = name.chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[cfg(windows)]
mod programs {
    use super::*;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible};

    /// Programs of Windows and Nethify itself are no games.
    const NEVER: [&str; 8] = ["nethify.exe", "explorer.exe", "textinputhost.exe", "applicationframehost.exe", "systemsettings.exe", "shellexperiencehost.exe", "searchhost.exe", "startmenuexperiencehost.exe"];

    /// Every process by its number.
    pub(super) fn all() -> Option<HashMap<u32, String>> {
        unsafe {
            let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
            let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut out = HashMap::new();
            let mut more = Process32FirstW(list, &mut entry).is_ok();
            while more {
                let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                out.insert(entry.th32ProcessID, String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase());
                more = Process32NextW(list, &mut entry).is_ok()
            }
            let _ = CloseHandle(list);
            (!out.is_empty()).then_some(out)
        }
    }
    unsafe extern "system" fn window(hwnd: HWND, to: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                (*(to.0 as *mut BTreeSet<u32>)).insert(pid);
            }
        }
        true.into()
    }
    pub fn follow() {
        loop {
            let (busy, asked) = watch(|w| (!w.wanted.is_empty(), w.asked.is_some_and(|at| at.elapsed() < Duration::from_secs(5))));
            if busy || asked {
                if let Some(all) = all() {
                    let mut pids = BTreeSet::<u32>::new();
                    // Also while the settings are closed: a game covers them.
                    unsafe {
                        let _ = EnumWindows(Some(window), LPARAM(&mut pids as *mut _ as isize));
                    }
                    let seen = pids.iter().filter_map(|p| all.get(p)).filter(|n| !NEVER.contains(&n.as_str())).cloned();
                    let changed = watch(|w| {
                        w.seen.extend(seen);
                        let running: BTreeSet<_> = all.values().filter(|n| w.wanted.contains(*n)).cloned().collect();
                        let changed = !std::mem::replace(&mut w.looked, true) || w.running != running;
                        w.running = running;
                        changed
                    });
                    if changed {
                        tray::wake()
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(if asked { 1 } else { 3 }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_that_runs_decides() {
        let of = |app: &str| GameProfile { app: app.into(), ..Default::default() };
        let all = [of("a.exe"), of("b.exe")];
        let run = |names: &[&str], now| running_profile(&all, &names.iter().map(|s| s.to_string()).collect(), now).map(|p| p.app.clone());
        assert_eq!(run(&["chrome.exe"], None), None);
        assert_eq!(run(&["b.exe"], None).as_deref(), Some("b.exe"));
        // A second game does not interrupt the first one.
        assert_eq!(run(&["a.exe", "b.exe"], Some("b.exe")).as_deref(), Some("b.exe"));
        assert_eq!(run(&["a.exe"], Some("b.exe")).as_deref(), Some("a.exe"));
    }
    #[test]
    fn a_volume_that_was_changed_stays() {
        assert!(untouched(0.5, 0.5) && untouched(0.505, 0.5) && !untouched(0.7, 0.5));
        assert_eq!(shown("valorant.exe"), "Valorant");
    }
    #[test]
    fn profiles_are_kept_and_old_settings_have_none() {
        let old: Extras = serde_json::from_str("{}").unwrap();
        assert!(old.games.is_empty() && old.game_before.is_none());
        let mut e = Extras { games: vec![GameProfile { app: "a.exe".into(), volume: Some(0.3), eq: Some(2), ..Default::default() }], ..Default::default() };
        e.game_before = Some(Before { app: "a.exe".into(), profile: e.games[0].clone(), volume: Some((0.9, 0.3)), eq: Some((e.profile(), e.profile())) });
        let back: Extras = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(back.games, e.games);
        assert_eq!(back.game_before.unwrap().volume, Some((0.9, 0.3)));
    }
    #[cfg(windows)]
    #[test]
    fn this_very_program_is_among_those_that_run() {
        let all = programs::all().unwrap();
        assert!(all.get(&std::process::id()).is_some_and(|n| n.ends_with(".exe")), "{all:?}");
    }
}
