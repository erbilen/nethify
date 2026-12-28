//! Başka bir program ses çıkarınca müziği kısar, susunca geri açar.
//! Windows'un ses karıştırıcısında yalnız müziğin satırı değişir; Spotify'ın kendi ses ayarı aynı kalır.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Condvar, Mutex};

/// Müziğin kısıldığında kalan payı: az, orta, çok.
const LOW: [f32; 3] = [0.55, 0.3, 0.12];
/// Bundan alçak ses sayılmaz.
#[cfg(windows)]
const HEARD: f32 = 0.004;

#[derive(Clone, Default, PartialEq)]
pub struct Settings {
    pub on: bool,
    pub level: usize,
    /// Programların dosya adları ve müziği kısıp kısmayacakları.
    pub apps: BTreeMap<String, bool>,
}

impl Settings {
    fn counts(&self, app: &str) -> bool {
        self.apps.get(app).copied().unwrap_or_else(|| usual(app))
    }
}

/// Seçim yapılmadan müziği kısanlar: tarayıcı, konuşma ve video programları. Oyunlar bunlardan değil.
pub fn usual(app: &str) -> bool {
    const TALK: [&str; 24] = [
        "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "browser", "discord", "discordptb", "discordcanary",
        "teams", "ms-teams", "zoom", "skype", "slack", "whatsapp", "whatsapp.root", "telegram", "signal", "vlc", "mpc-hc64", "mpv",
        "microsoft.media.player",
    ];
    TALK.contains(&app.trim_end_matches(".exe"))
}

/// Dosya adının ekranda görünen hâli.
pub fn shown(app: &str) -> String {
    let name = app.trim_end_matches(".exe");
    match name {
        "msedge" => "Microsoft Edge".into(),
        "msedgewebview2" => "Edge WebView".into(),
        "ms-teams" => "Teams".into(),
        "whatsapp.root" => "WhatsApp".into(),
        "vlc" | "mpv" => name.to_uppercase(),
        _ => {
            let mut letters = name.chars();
            letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
        }
    }
}

#[derive(Default)]
struct Shared {
    settings: Settings,
    heard: BTreeSet<String>,
    started: bool,
    closing: bool,
    done: bool,
}
static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
static CHANGED: Condvar = Condvar::new();

fn shared<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    f(SHARED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

pub fn configure(settings: Settings) {
    shared(|s| s.settings = settings);
    CHANGED.notify_all()
}

/// Uygulama açıldığından beri ses çıkaran programlar.
pub fn heard() -> Vec<String> {
    shared(|s| s.heard.iter().cloned().collect())
}

pub fn start() {
    #[cfg(windows)]
    if !shared(|s| std::mem::replace(&mut s.started, true)) {
        let spawned = std::thread::Builder::new().name("rustify-duck".into()).spawn(|| {
            windows_audio::run();
            shared(|s| s.done = true);
            CHANGED.notify_all()
        });
        if spawned.is_err() {
            shared(|s| s.done = true)
        }
    }
}

/// Uygulama kapanırken müziğin eski sesi geri verilir, yoksa Windows kısık olanı hatırlar.
pub fn close() {
    if !shared(|s| std::mem::replace(&mut s.closing, true) || !s.started) {
        CHANGED.notify_all();
        let guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        drop(CHANGED.wait_timeout_while(guard, Duration::from_millis(900), |s| s.as_ref().is_some_and(|s| !s.done)));
    }
}

/// Müziğin o anki payı, 0 ile 1 arasında.
struct Fade {
    gain: f32,
    low: bool,
    first: Option<f64>,
    last: f64,
}

impl Fade {
    /// Kısa bir bildirim sesi müziği kısmaz.
    const BEFORE: f64 = 0.3;
    /// Cümle aralarında müzik yükselmez.
    const AFTER: f64 = 2.;

    fn new() -> Self {
        Self { gain: 1., low: false, first: None, last: 0. }
    }
    fn step(&mut self, now: f64, dt: f64, sounds: bool, low: f32) -> f32 {
        if sounds {
            let first = *self.first.get_or_insert(now);
            self.last = now;
            self.low |= now - first >= Self::BEFORE;
        } else if !self.low || now - self.last >= Self::AFTER {
            (self.first, self.low) = (None, false);
        }
        let step = |secs: f64| (dt / secs) as f32 * (1. - low);
        self.gain = if self.low {
            if self.gain > low { (self.gain - step(0.3)).max(low) } else { (self.gain + step(1.2)).min(low) }
        } else {
            (self.gain + step(1.2)).min(1.)
        };
        self.gain
    }
    fn moves(&self, low: f32) -> bool {
        (self.gain - if self.low { low } else { 1. }).abs() > 0.001
    }
}

#[cfg(windows)]
mod windows_audio {
    use super::*;
    use std::time::Instant;
    use windows::core::{Interface, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, S_OK};
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// Müziğin karıştırıcıdaki bir satırı.
    struct Ours {
        id: String,
        volume: ISimpleAudioVolume,
    }

    fn managers() -> windows::core::Result<Vec<IAudioSessionManager2>> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            Ok((0..devices.GetCount()?).filter_map(|n| devices.Item(n).ok()?.Activate(CLSCTX_ALL, None).ok()).collect())
        }
    }

    fn program(pid: u32) -> Option<String> {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            let got = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
            let _ = CloseHandle(process);
            got.ok()?;
            let path = String::from_utf16_lossy(&path[..len as usize]);
            Some(path.rsplit('\\').next()?.to_lowercase())
        }
    }

    #[derive(Default)]
    struct Scan {
        ours: Vec<Ours>,
        /// Müzik o anda çalıyor.
        playing: bool,
        loud: Vec<String>,
    }

    fn scan(managers: &[IAudioSessionManager2], names: &mut HashMap<u32, String>) -> Scan {
        let mut out = Scan::default();
        for manager in managers {
            let Ok(sessions) = (unsafe { manager.GetSessionEnumerator() }) else { continue };
            for n in 0..unsafe { sessions.GetCount() }.unwrap_or(0) {
                let _ = look(&mut out, names, || unsafe { sessions.GetSession(n)?.cast() });
            }
        }
        out
    }

    fn look(
        out: &mut Scan,
        names: &mut HashMap<u32, String>,
        session: impl FnOnce() -> windows::core::Result<IAudioSessionControl2>,
    ) -> windows::core::Result<()> {
        unsafe {
            let session = session()?;
            if session.IsSystemSoundsSession() == S_OK {
                return Ok(());
            }
            let pid = session.GetProcessId()?;
            let name = names.entry(pid).or_insert_with(|| program(pid).unwrap_or_default()).clone();
            let active = session.GetState()? == AudioSessionStateActive;
            if pid == std::process::id() || name == "soloist.exe" {
                let id = session.GetSessionIdentifier()?;
                let text = id.to_string().unwrap_or_default();
                CoTaskMemFree(Some(id.0 as _));
                out.playing |= active;
                out.ours.push(Ours { id: text, volume: session.cast()? });
            } else if active && !name.is_empty() && session.cast::<IAudioMeterInformation>()?.GetPeakValue()? > HEARD {
                out.loud.push(name)
            }
        }
        Ok(())
    }

    /// Kısılmadan önceki sesler. Uygulama yarıda kapanırsa bir sonraki açılışta buradan geri verilir.
    struct Before {
        file: PathBuf,
        volumes: BTreeMap<String, f32>,
    }
    impl Before {
        fn load(file: PathBuf) -> Self {
            let volumes = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            Self { file, volumes }
        }
        fn save(&self) {
            if self.volumes.is_empty() {
                let _ = std::fs::remove_file(&self.file);
            } else if let Ok(bytes) = serde_json::to_vec(&self.volumes) {
                let _ = std::fs::write(&self.file, bytes);
            }
        }
        fn apply(&mut self, ours: &[Ours], gain: f32) {
            let count = self.volumes.len();
            if gain < 1. {
                for o in ours {
                    if !self.volumes.contains_key(&o.id) {
                        if let Ok(v) = unsafe { o.volume.GetMasterVolume() } {
                            self.volumes.insert(o.id.clone(), v);
                        }
                    }
                }
                // Önce yazılır, sonra kısılır.
                if self.volumes.len() != count {
                    self.save()
                }
            }
            let mut back = Vec::new();
            for o in ours {
                let Some(before) = self.volumes.get(&o.id) else { continue };
                let wanted = (before * gain).clamp(0., 1.);
                let there = unsafe { o.volume.GetMasterVolume() }.is_ok_and(|v| (v - wanted).abs() < 0.002);
                let set = there || unsafe { o.volume.SetMasterVolume(wanted, std::ptr::null()) }.is_ok();
                if gain >= 1. && set {
                    back.push(o.id.clone())
                }
            }
            if !back.is_empty() {
                self.volumes.retain(|id, _| !back.contains(id));
                self.save()
            }
        }
    }

    pub fn run() {
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            return;
        }
        follow();
        unsafe { CoUninitialize() }
    }

    fn follow() {
        let mut before = Before::load(user_data::data_dir().join("kisilan-ses.json"));
        let mut fade = Fade::new();
        let (mut devices, mut devices_at) = (Vec::new(), None::<Instant>);
        let (mut names, mut now) = (HashMap::new(), Scan::default());
        let (began, mut looked, mut last) = (Instant::now(), None::<Instant>, Instant::now());
        let mut sounds = false;
        loop {
            let (settings, closing) = shared(|s| (s.settings.clone(), s.closing));
            if !settings.on && before.volumes.is_empty() {
                // Yapacak bir şey yok.
                (devices, devices_at, now, looked, fade) = (Vec::new(), None, Scan::default(), None, Fade::new());
                if closing {
                    return;
                }
                let guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
                drop(CHANGED.wait_while(guard, |s| s.as_ref().is_some_and(|s| !s.settings.on && !s.closing)));
                last = Instant::now();
                continue;
            }
            let often = Duration::from_millis(if now.playing { 200 } else { 1000 });
            if closing || looked.is_none_or(|at| at.elapsed() >= often) {
                // Yeni takılan kulaklık ve yeniden kullanılan süreç numaraları için.
                if devices_at.is_none_or(|at| at.elapsed() >= Duration::from_secs(3)) {
                    devices = managers().unwrap_or_default();
                    devices_at = Some(Instant::now());
                    names.clear();
                }
                now = scan(&devices, &mut names);
                looked = Some(Instant::now());
                sounds = now.loud.iter().any(|app| settings.counts(app));
                shared(|s| s.heard.extend(now.loud.iter().cloned()));
            }
            if closing {
                before.apply(&now.ours, 1.);
                return;
            }
            let low = LOW[settings.level.min(LOW.len() - 1)];
            let dt = last.elapsed().as_secs_f64().min(0.25);
            last = Instant::now();
            if !settings.on {
                fade = Fade { gain: fade.gain, ..Fade::new() }
            }
            let gain = fade.step(began.elapsed().as_secs_f64(), dt, sounds && settings.on, low);
            before.apply(&now.ours, gain);
            let wait = Duration::from_millis(if fade.moves(low) { 30 } else { 200 });
            let guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            drop(CHANGED.wait_timeout(guard, wait));
        }
    }

    /// Bu bilgisayarın karıştırıcısında kendi sessiz satırını açıp kısar ve geri verir.
    #[test]
    #[ignore = "needs an audio device"]
    fn the_mixer_line_goes_down_and_comes_back() {
        use windows::Win32::Media::Audio::{eConsole, IAudioClient, AUDCLNT_SHAREMODE_SHARED};
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let client: IAudioClient = all.GetDefaultAudioEndpoint(eRender, eConsole).unwrap().Activate(CLSCTX_ALL, None).unwrap();
            let format = client.GetMixFormat().unwrap();
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, None).unwrap();
            client.Start().unwrap();
            let found = scan(&managers().unwrap(), &mut HashMap::new());
            let own: Vec<Ours> = found.ours.into_iter().filter(|o| o.id.to_lowercase().contains("nethify-")).collect();
            assert!(!own.is_empty(), "the line of this test");
            let volume = || own[0].volume.GetMasterVolume().unwrap();
            let usual = volume();
            let file = std::env::temp_dir().join(format!("nethify-duck-{}.json", uuid::Uuid::new_v4()));
            let mut before = Before::load(file.clone());
            before.apply(&own, 0.3);
            assert!((volume() - usual * 0.3).abs() < 0.01);
            // Yarıda kapanmış gibi: yalnız dosya kalır.
            let mut later = Before::load(file.clone());
            later.apply(&own, 0.5);
            assert!((volume() - usual * 0.5).abs() < 0.01, "the lowered volume is not taken for the usual one");
            later.apply(&own, 1.);
            assert!((volume() - usual).abs() < 0.01 && !file.exists());
        }
    }
}

impl Extras {
    pub fn duck_settings(&self) -> Settings {
        Settings { on: self.duck, level: self.duck_level, apps: self.duck_apps.clone() }
    }
}

impl Desk {
    pub fn duck_options(&mut self, ui: &mut Ui) {
        let before = self.extra.duck_settings();
        if self.setting_switch(ui, "Başka ses gelince müziği kıs", self.extra.duck) {
            self.extra.duck ^= true
        }
        let searching = !self.v.settings_query.trim().is_empty();
        let note = |ui: &mut Ui, s: &str| {
            if !searching {
                ui.styled_text(s, TextStyle::new(14.).wrap(ui.available_width()), muted_color());
            }
        };
        note(ui, "Video açılınca ya da biri konuşunca müzik kısılır, ses bitince eski düzeyine döner.");
        if self.extra.duck {
            let labels = ["Az", "Orta", "Çok"];
            if let Some(b) = self.setting(ui, "Ne kadar kısılsın") {
                let mut level = self.extra.duck_level.min(labels.len() - 1);
                if ui.in_rect("duck-level", b, |ui| ui.add(Segmented::new(&mut level, &labels).width(b.width()))).changed() {
                    self.extra.duck_level = level
                }
            }
            for app in heard() {
                self.extra.duck_apps.entry(app.clone()).or_insert_with(|| usual(&app));
            }
            note(ui, if self.extra.duck_apps.is_empty() {
                "Ses çıkaran programlar burada listelenir, müziği hangilerinin kısacağını seçersin."
            } else {
                "Müziği kısacak programlar. Ses çıkaran her program bu listeye eklenir."
            });
            let apps: Vec<(String, bool)> = self.extra.duck_apps.iter().map(|(a, on)| (a.clone(), *on)).collect();
            for (app, on) in apps {
                if self.setting_switch(ui, &shown(&app), on) {
                    self.extra.duck_apps.insert(app, !on);
                }
            }
        }
        let now = self.extra.duck_settings();
        if now != before {
            configure(now);
            self.save();
            ui.ctx.request_repaint()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Her 0,1 saniyede bir adım; `sounds` o anda ses olup olmadığını söyler.
    fn gains(secs: f64, sounds: impl Fn(f64) -> bool) -> Vec<f32> {
        let mut fade = Fade::new();
        (0..(secs * 10.) as usize).map(|n| fade.step(n as f64 / 10., 0.1, sounds(n as f64 / 10.), 0.3)).collect()
    }

    #[test]
    fn a_short_ding_does_not_lower_the_music() {
        assert!(gains(4., |t| t < 0.25).iter().all(|g| *g == 1.));
        // Tek tek gelen bildirimler de birbirine eklenmez.
        assert!(gains(8., |t| t % 1. < 0.15).iter().all(|g| *g == 1.));
    }

    #[test]
    fn talking_lowers_it_and_silence_brings_it_back() {
        let g = gains(10., |t| t < 4.);
        assert!((g[15] - 0.3).abs() < 0.001 && (g[55] - 0.3).abs() < 0.001, "{g:?}");
        assert_eq!(g[80], 1.);
        assert!(g.windows(2).all(|w| (w[0] - w[1]).abs() < 0.3), "no jumps");
        // Cümle arası.
        assert!(gains(9., |t| !(4. ..5.5).contains(&t))[10..].iter().all(|g| *g < 0.31));
    }

    #[test]
    fn a_choice_counts_more_than_the_usual() {
        let mut s = Settings::default();
        assert!(s.counts("discord.exe") && s.counts("chrome.exe") && !s.counts("game.exe"));
        s.apps.extend([("discord.exe".into(), false), ("game.exe".into(), true)]);
        assert!(!s.counts("discord.exe") && s.counts("game.exe"));
        assert_eq!((shown("msedge.exe"), shown("discord.exe")), ("Microsoft Edge".into(), "Discord".into()));
    }
}
