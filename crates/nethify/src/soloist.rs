//! Spotify'ın şarkılarını bu uygulama çalmaz; Spotify'ın kendi programı Soloist çalar.
//! Buradaki kod onu açar, yerel bağlantısından yönetir ve çalma isteklerini ona iletir.
//! Bilgisayardaki dosyalar eskisi gibi uygulamanın kendi çalıcısında kalır.
use crate::connect::Remote;
use futures_util::{SinkExt, StreamExt};
use nethify_core::catalog::Track;
use nethify_player::{Player, PlayerCommand, PlayerState, RepeatMode};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::Message;

/// Soloist'in Spotify Connect'te görünen adı.
pub const DEVICE: &str = "Nethify";
/// Bir istekte en çok bu kadar şarkı gider.
const WINDOW: usize = 500;

/// Şarkıların çalması için eksik olan adım.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Soloist iniyor.
    Loading,
    Failed,
    Key,
    Saving,
    /// Spotify'da cihazlardan seçilmesi bekleniyor.
    Pair,
}

#[derive(Default)]
struct State {
    step: Option<Step>,
    /// Son girilen anahtar kabul edilmedi.
    wrong: bool,
    /// Anahtar şimdi girildi, giriş bekleniyor.
    fresh: bool,
    /// Anahtar yazılırken ve uygulama kapanırken Soloist açılmaz.
    hold: bool,
    /// Kullanıcı yeniden denemek isteyince artar.
    again: u64,
    /// Hazır değilken bir şarkı çalınmak istendi.
    wanted: bool,
    connected: bool,
    logged_in: bool,
    active: bool,
    playing: bool,
    /// Çalan şarkı.
    uri: String,
    /// Yüzde olarak ses.
    volume: Option<u32>,
    /// Buradan ses değiştirildiği an. Hemen ardından gelen eski değerler sayılmaz.
    volume_at: Option<Instant>,
    /// Şarkıdaki yer, hızı ve bunun öğrenildiği an.
    place: Option<(u64, f64, Instant)>,
    /// Her yeni şarkıda artar.
    changes: u64,
    /// Her çalma isteğinde artar.
    asked: u64,
    problem: Option<&'static str>,
}

impl State {
    fn position(&self) -> Option<u64> {
        let (ms, speed, at) = self.place?;
        let on = if self.playing { at.elapsed().as_millis() as f64 * speed } else { 0. };
        Some(ms + on as u64)
    }
    /// Giriş yokken Soloist her komutu reddeder.
    fn takes_commands(&self) -> bool {
        self.connected && (self.logged_in || self.active)
    }
}

struct Soloist {
    tx: UnboundedSender<Value>,
    state: Mutex<State>,
    child: Mutex<Option<Child>>,
}

static SOLOIST: OnceLock<Arc<Soloist>> = OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn log(text: &str) {
    use std::io::Write;
    let Some(path) = folder().map(|d| d.join("soloist.log")) else { return };
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{at} {text}");
    }
}

/// `soloist` klasörü uygulamanın yanında ya da üst klasörlerinden birindedir.
fn folder() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .map(|d| d.join("soloist"))
        .chain([crate::soloist_files::own_dir()])
        .find(|d| d.join("program").join("soloist.exe").is_file())
}

fn port(dir: &Path) -> Option<u16> {
    std::fs::read_to_string(dir.join("veri").join("ws.port")).ok()?.trim().parse().ok()
}

fn open(dir: &Path) -> std::io::Result<Child> {
    let mut cmd = std::process::Command::new(dir.join("program").join("soloist.exe"));
    cmd.current_dir(dir)
        .args(["--device-name", DEVICE, "--data-dir", "veri", "--cache-dir", "onbellek"])
        .args(["--cache-size", "1024", "--ws", "127.0.0.1:0"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // penceresiz
    }
    let child = cmd.spawn()?;
    let _ = std::fs::write(name_file(dir), DEVICE);
    Ok(child)
}

/// Açılan Soloist'in adı burada durur, açık kalmış birinin eski adla çalıştığı buradan anlaşılır.
fn name_file(dir: &Path) -> PathBuf {
    dir.join("cihaz-adi")
}

/// Önceki açılıştan kalan Soloist'i kapatır. Yalnız bu klasördeki programa dokunur.
#[cfg(windows)]
pub fn stop_left(dir: &Path) {
    use windows::{
        core::PWSTR,
        Win32::{
            Foundation::CloseHandle,
            System::{ProcessStatus::EnumProcesses, Threading::*},
        },
    };
    let Ok(ours) = dir.join("program").join("soloist.exe").canonicalize() else { return };
    let mut ids = vec![0u32; 4096];
    let mut bytes = 0;
    // SAFETY: Windows yalnız verilen uzunluk kadar yazar, açılan her tutamaç kapatılır.
    unsafe {
        if EnumProcesses(ids.as_mut_ptr(), (ids.len() * 4) as u32, &mut bytes).is_err() {
            return;
        }
        for id in &ids[..bytes as usize / 4] {
            let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
            let Ok(process) = OpenProcess(rights, false, *id) else { continue };
            let mut name = [0u16; 1024];
            let mut len = name.len() as u32;
            let known = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut len).is_ok();
            let path = PathBuf::from(String::from_utf16_lossy(&name[..len as usize]));
            if known && path.canonicalize().is_ok_and(|p| p == ours) && TerminateProcess(process, 0).is_ok() {
                WaitForSingleObject(process, 3000);
                log("acik kalan soloist kapatildi");
            }
            let _ = CloseHandle(process);
        }
    }
}
#[cfg(not(windows))]
pub fn stop_left(_dir: &Path) {}

impl Soloist {
    fn send(&self, command: &str) {
        let _ = self.tx.send(json!({"type": "command", "command": command}));
    }
    fn send_with(&self, command: &str, key: &str, value: Value) {
        let mut v = json!({"type": "command", "command": command});
        v[key] = value;
        let _ = self.tx.send(v);
    }
    fn pause(&self, on: bool) {
        self.hear(&json!({"status": if on { "paused" } else { "playing" }}));
        self.send(if on { "pause" } else { "play" });
    }
    fn seek(&self, ms: u64) {
        let mut s = lock(&self.state);
        s.place = Some((ms, 1., Instant::now()));
        drop(s);
        self.send_with("seek", "position_ms", json!(ms));
    }
    /// Çubuk tutulurken her karede gelir; yalnız değişen değer gider.
    fn set_volume(&self, percent: u32) {
        let mut s = lock(&self.state);
        s.volume_at = Some(Instant::now());
        if s.volume.replace(percent) != Some(percent) {
            drop(s);
            self.send_with("set_volume", "volume", json!(percent));
        }
    }
    /// Komut göndermeden önce girişi bekler: yeni açılan Soloist'te birkaç saniye sürer.
    /// Giriş yoksa eksik adımın penceresini açtırır.
    fn wait_login(&self, tries: u32, current: impl Fn() -> bool) -> bool {
        for left in (0..tries).rev() {
            if !current() {
                return false;
            }
            {
                let mut s = lock(&self.state);
                if s.takes_commands() {
                    return true;
                }
                if left == 0 || s.step.is_some() {
                    s.wanted = true;
                    if s.connected && s.step.is_none() {
                        s.step = Some(Step::Pair)
                    }
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        log("giris yok, sarki gonderilmedi");
        false
    }
    /// Açar. Bu sırada anahtar yazılıyor ya da uygulama kapanıyorsa açmaz.
    fn start(&self, open: impl FnOnce() -> std::io::Result<Child>) {
        // Kapatan da önce `hold` koyar, sonra `child`ı bekler: arada yenisi açılamaz.
        let mut child = lock(&self.child);
        if lock(&self.state).hold {
            return;
        }
        match open() {
            Ok(new) => *child = Some(new),
            Err(e) => log(&format!("acilamadi: {e}")),
        }
    }
    /// Açılanı ve onun açtığı ikinci süreci kapatır.
    fn stop(&self) {
        if let Some(mut child) = lock(&self.child).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(dir) = folder() {
            stop_left(&dir)
        }
    }
    fn problem(&self, text: &'static str) {
        log(text);
        lock(&self.state).problem = Some(text);
    }
    fn hear(&self, v: &Value) {
        let mut s = lock(&self.state);
        if let Some(on) = v["is_active"].as_bool() {
            s.active = on;
        }
        if let Some(status) = v["status"].as_str() {
            let on = matches!(status, "playing" | "buffering");
            if s.playing != on {
                // Durduğu ya da sürdüğü yer buradan sayılır.
                let speed = s.place.map_or(1., |p| if p.1 > 0. { p.1 } else { 1. });
                s.place = s.position().map(|ms| (ms, speed, Instant::now()));
            }
            s.playing = on;
        }
        if let Some(uri) = v["item"]["uri"].as_str() {
            if s.uri != uri {
                s.uri = uri.into();
                s.place = Some((0, 1., Instant::now()));
            }
        }
        if let Some(volume) = v["volume"].as_u64() {
            if s.volume_at.is_none_or(|at| at.elapsed() > Duration::from_millis(700)) {
                s.volume = Some(volume.min(100) as u32);
            }
        }
        if let Some(ms) = v["position"]["position_ms"].as_u64() {
            s.place = Some((ms, v["position"]["speed"].as_f64().unwrap_or(1.), Instant::now()));
        }
        match v["type"].as_str().unwrap_or_default() {
            "auth_state" => {
                s.logged_in = v["logged_in"].as_bool().unwrap_or_default();
                if s.logged_in {
                    s.fresh = false;
                    if matches!(s.step, Some(Step::Saving | Step::Pair)) {
                        s.step = None
                    }
                } else if s.fresh {
                    s.step = Some(Step::Pair)
                }
            }
            "track_changed" => s.changes += 1,
            "error" => {
                drop(s);
                log(&format!("hata: {}", v["message"].as_str().unwrap_or_default()));
            }
            _ => {}
        }
    }
    async fn talk(&self, port: u16, rx: &mut UnboundedReceiver<Value>) -> Option<()> {
        let stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        let (mut socket, _) = tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), stream).await.ok()?;
        log("baglandi");
        lock(&self.state).connected = true;
        for ask in ["get_auth_state", "get_state"] {
            socket.send(Message::text(json!({"type": "command", "command": ask}).to_string())).await.ok()?;
        }
        // Kayıtlı girişle açılırken birkaç saniye giriş yokmuş gibi görünür.
        let late = tokio::time::sleep(Duration::from_secs(20));
        tokio::pin!(late);
        let mut waited = false;
        loop {
            tokio::select! {
                _ = &mut late, if !waited => {
                    waited = true;
                    let mut s = lock(&self.state);
                    if !s.logged_in && s.step.is_none_or(|step| step == Step::Saving) {
                        s.step = Some(Step::Pair)
                    }
                }
                cmd = rx.recv() => socket.send(Message::text(cmd?.to_string())).await.ok()?,
                got = socket.next() => match got?.ok()? {
                    Message::Text(t) => if let Ok(v) = serde_json::from_str(t.as_str()) { self.hear(&v) },
                    Message::Close(_) => return Some(()),
                    _ => {}
                },
            }
        }
    }
    fn need(&self, step: Step) {
        lock(&self.state).step = Some(step)
    }
    /// Kullanıcı yeniden deneyene ya da anahtar girene kadar bekler.
    async fn wait_again(&self) {
        let before = lock(&self.state).again;
        while lock(&self.state).again == before {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
    async fn run(&self, mut rx: UnboundedReceiver<Value>) {
        if folder().is_none_or(|d| d == crate::soloist_files::own_dir()) {
            crate::soloist_files::adopt_from_shortcut();
        }
        let dir = loop {
            if let Some(dir) = folder() {
                break dir;
            }
            self.need(Step::Loading);
            if let Err(e) = crate::soloist_files::renew(&crate::soloist_files::own_dir()).await {
                log(&format!("soloist indirilemedi: {e}"));
                self.need(Step::Failed);
                self.wait_again().await;
            }
        };
        lock(&self.state).step = None;
        let mut renewed = false;
        // Uygulamanın eski adıyla açık kalan, Spotify'da o adla görünür ve komutlar ona ulaşmaz.
        if std::fs::read_to_string(name_file(&dir)).ok().as_deref() != Some(DEVICE) {
            stop_left(&dir);
        }
        let mut fails = 0;
        loop {
            if lock(&self.state).hold {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
            if !crate::soloist_files::has_login(&dir) {
                self.need(Step::Key);
                self.wait_again().await;
                // Beklerken basılanlar birden çalmasın.
                while rx.try_recv().is_ok() {}
                fails = 0;
                continue;
            }
            // Açık kalmış olan da olur.
            if let Some(port) = port(&dir) {
                self.talk(port, &mut rx).await;
                let mut s = lock(&self.state);
                if std::mem::take(&mut s.connected) {
                    fails = 0;
                }
                (s.active, s.playing, s.logged_in) = (false, false, false);
                if s.hold {
                    continue;
                }
            }
            let ended = lock(&self.child).as_mut().map(|c| c.try_wait().ok().flatten());
            match ended {
                Some(None) => {}
                Some(Some(status)) if status.code() == Some(10) => {
                    // Soloist'in her sürümü 90 gün çalışır.
                    if !std::mem::replace(&mut renewed, true) {
                        *lock(&self.child) = None;
                        match crate::soloist_files::renew(&dir).await {
                            Ok(()) => {
                                log("soloist yenilendi");
                                continue;
                            }
                            Err(e) => log(&format!("soloist yenilenemedi: {e}")),
                        }
                    }
                    return self.problem("Soloist'in süresi doldu, yeni sürümünü indirmek gerekiyor.");
                }
                _ => {
                    fails += 1;
                    if fails > 5 {
                        // Yeni girilen anahtarla açılmıyorsa sorun büyük olasılıkla ondadır.
                        let fresh = {
                            let mut s = lock(&self.state);
                            let fresh = std::mem::take(&mut s.fresh);
                            if fresh {
                                (s.step, s.wrong) = (Some(Step::Key), true)
                            }
                            fresh
                        };
                        if !fresh {
                            self.problem("Soloist açılamadı, şarkılar çalmayacak.");
                        }
                        self.wait_again().await;
                        fails = 0;
                        continue;
                    }
                    self.start(|| open(&dir));
                }
            }
            tokio::time::sleep(Duration::from_millis(700)).await;
        }
    }
}

/// Soloist'i açar ve `player`'a gelen istekleri ona bağlar.
pub fn attach(player: &Player, remote: Remote) {
    let soloist = SOLOIST
        .get_or_init(|| {
            let (tx, rx) = unbounded_channel();
            let it = Arc::new(Soloist { tx, state: Default::default(), child: Default::default() });
            let run = it.clone();
            std::thread::spawn(move || {
                if let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
                    rt.block_on(run.run(rx))
                }
            });
            it
        })
        .clone();
    let local = player.clone();
    player.set_route(Some(Arc::new(move |cmd| route(&soloist, &local, &remote, cmd))));
}

/// Uygulama kapanırken müzik de susar.
pub fn close() {
    if let Some(s) = SOLOIST.get() {
        lock(&s.state).hold = true;
        s.stop()
    }
}

/// Eksik adım ve son anahtarın reddedilip reddedilmediği.
pub fn step() -> (Option<Step>, bool) {
    if cfg!(any(test, feature = "lab")) {
        return (None, false);
    }
    SOLOIST.get().map_or((None, false), |s| {
        let s = lock(&s.state);
        (s.step, s.wrong)
    })
}

/// Hazır değilken bir şarkı çalınmak istendiyse bir kez `true`.
pub fn wanted() -> bool {
    SOLOIST.get().is_some_and(|s| std::mem::take(&mut lock(&s.state).wanted))
}

pub fn retry() {
    if let Some(s) = SOLOIST.get() {
        lock(&s.state).again += 1
    }
}

/// Anahtarı kaydeder ve Soloist'i onunla yeniden açar.
pub fn save_key(key: String) {
    let Some(s) = SOLOIST.get().cloned() else { return };
    {
        let mut st = lock(&s.state);
        (st.step, st.wrong, st.hold) = (Some(Step::Saving), false, true);
    }
    std::thread::spawn(move || {
        let saved = folder().ok_or_else(|| "soloist yok".to_string()).and_then(|dir| {
            s.stop();
            crate::soloist_files::save_key(&dir, &key)
        });
        let mut st = lock(&s.state);
        (st.hold, st.again) = (false, st.again + 1);
        match saved {
            Ok(()) => (st.fresh, st.logged_in) = (true, false),
            Err(e) => {
                (st.step, st.wrong) = (Some(Step::Key), true);
                drop(st);
                log(&format!("anahtar kaydedilemedi: {e}"));
            }
        }
    });
}

/// Ekranda gösterilecek bir sorun bildirir.
pub fn tell(text: &'static str) {
    if let Some(s) = SOLOIST.get() {
        s.problem(text)
    }
}

/// Kullanıcıya bir kez söylenecek sorun.
pub fn problem() -> Option<&'static str> {
    lock(&SOLOIST.get()?.state).problem.take()
}

/// Soloist'in şu anki durumu, internete sormadan.
pub struct Now {
    pub playing: bool,
    pub volume: Option<f32>,
    /// Çalan şarkı ve içindeki yer.
    pub uri: String,
    pub position_ms: Option<u64>,
}

pub fn now() -> Option<Now> {
    let s = lock(&SOLOIST.get()?.state);
    s.active.then(|| Now {
        playing: s.playing,
        volume: s.volume.map(|v| v as f32 / 100.),
        uri: s.uri.clone(),
        position_ms: s.position(),
    })
}

pub fn plays(uri: &str) -> bool {
    uri.starts_with("spotify:track:") || uri.starts_with("spotify:episode:")
}

/// `start` çevresindeki şarkılar ve onun bunlar içindeki yeri.
fn window(tracks: &[Track], start: usize) -> (Vec<&str>, usize) {
    let from = if tracks.len() <= WINDOW { 0 } else { start.saturating_sub(50) };
    let mut at = 0;
    let mut out = Vec::new();
    for (i, t) in tracks.iter().enumerate().skip(from).take(WINDOW) {
        if i == start {
            at = out.len();
        }
        if plays(&t.uri) {
            out.push(t.uri.as_str());
        }
    }
    (out, at)
}

fn request(context: &str, uris: &[&str], at: usize, position: u64, state: &PlayerState) -> Value {
    let context = if context.starts_with("spotify:") { context } else { uris[at] };
    let tracks: Vec<Value> = uris.iter().map(|u| json!({"uri": u})).collect();
    json!({
        "endpoint": "play",
        "context": {"uri": context, "url": format!("context://{context}"), "pages": [{"tracks": tracks}]},
        "play_origin": {"feature_identifier": "harmony"},
        "options": {
            "license": "premium",
            "initially_paused": false,
            "seek_to": position,
            "skip_to": {"page_index": 0, "track_index": at, "track_uri": uris[at]},
            "player_options_override": {
                "shuffling_context": state.shuffle,
                "repeating_context": state.repeat == RepeatMode::Context,
                "repeating_track": state.repeat == RepeatMode::Track,
            },
        },
    })
}

/// Yedek yolun Spotify sırasına eklediği şarkılar burada durur: sıra uygulama kapanınca da kalır.
fn added_file(dir: &Path) -> PathBuf {
    dir.join("siraya-eklenen")
}

/// Sıradan geri alınacak şarkılar. `None`: hangileri olduğu bilinmiyor, sıradakilerin hepsi.
fn added(dir: &Path) -> Option<Vec<String>> {
    match std::fs::read_to_string(added_file(dir)) {
        Ok(text) => Some(text.lines().map(String::from).collect()),
        // 1.0.1 ve öncesi eklediklerini yazmazdı, yalnız kayıtta izi vardır.
        Err(_) => std::fs::read_to_string(dir.join("soloist.log")).map_or(true, |l| !l.contains("dogrudan caliniyor")).then(Vec::new),
    }
}

/// Yeni liste açılınca yedek yoldan kalanlar sıradan çıkar, yoksa listenin şarkılarından önce çalarlar.
fn take_back(remote: &Remote, id: &str, song: &str, current: impl Fn() -> bool) {
    let Some(dir) = folder() else { return };
    let ours = added(&dir);
    if ours.as_ref().is_some_and(|o| o.is_empty()) || remote.unqueue(id, song, ours.as_deref(), current) {
        let _ = std::fs::write(added_file(&dir), "");
    }
}

fn play(s: &Arc<Soloist>, player: &Player, remote: &Remote, context: &str, tracks: &[Track], start: usize, position: u64) {
    let (uris, at) = window(tracks, start);
    let mut now = (*player.snapshot()).clone();
    // Karışımın sırası paylara göre kuruldu, karışık çalma onu bozar.
    now.shuffle &= context != crate::blend::CONTEXT;
    if now.is_on() {
        player.send_local(PlayerCommand::Stop);
    }
    let asked = {
        let mut st = lock(&s.state);
        st.wanted = st.step.is_some();
        st.asked += 1;
        st.asked
    };
    let ask = request(context, &uris, at, position, &now);
    let count = uris.len();
    let remote = remote.clone();
    // Spotify isteği iletmezse şarkı doğrudan Soloist'e söylenir, sonrakiler sıraya girer.
    let s = s.clone();
    let next: Vec<String> = uris[at..].iter().take(30).map(|u| u.to_string()).collect();
    std::thread::spawn(move || {
        let current = || lock(&s.state).asked == asked;
        // Yeni açılan Soloist cihazlar arasında birkaç saniye sonra görünür.
        let mut id = remote.device_named(DEVICE);
        for _ in 0..40 {
            if id.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
            if !current() {
                return;
            }
            id = remote.device_named(DEVICE);
        }
        if let Some(id) = id {
            let changes = lock(&s.state).changes;
            if !current() {
                return;
            }
            log(&format!("istek: {count} sarki, sira {at}"));
            remote.command(&id, ask);
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(100));
                if !current() {
                    return;
                }
                if lock(&s.state).changes != changes {
                    return take_back(&remote, &id, &next[0], current);
                }
            }
            log("istek ulasmadi, dogrudan caliniyor");
        } else {
            log("cihaz listede yok, dogrudan caliniyor");
        }
        if !s.wait_login(40, current) {
            return;
        }
        s.send_with("play", "uri", json!(next[0]));
        std::thread::sleep(Duration::from_millis(1500));
        if position > 0 {
            s.send_with("seek", "position_ms", json!(position));
        }
        if let Some(dir) = folder().filter(|_| next.len() > 1) {
            // Öncekiler bilinmiyorsa öyle kalır, hepsi birlikte geri alınır.
            if let Some(mut all) = added(&dir) {
                all.extend_from_slice(&next[1..]);
                let _ = std::fs::write(added_file(&dir), all.join("\n"));
            }
        }
        for uri in &next[1..] {
            if !current() || !lock(&s.state).takes_commands() {
                return;
            }
            s.send_with("add_to_queue", "uri", json!(uri));
        }
    });
}

/// Soloist'e giden isteği alır, uygulamanın kendi çalıcısında kalanı geri verir.
fn route(s: &Arc<Soloist>, player: &Player, remote: &Remote, cmd: PlayerCommand) -> Option<PlayerCommand> {
    use PlayerCommand::*;
    let (active, playing) = {
        let st = lock(&s.state);
        (st.active, st.playing)
    };
    let now = player.snapshot();
    let ours = active && !now.is_on();
    let kept = || {
        // Geçen seferden kalan şarkı ve ardından gelenler.
        let first = now.now_playing.clone().filter(|t| !now.is_on() && plays(&t.uri))?;
        Some(std::iter::once(first).chain(now.upcoming.iter().map(|u| u.track.clone())).collect::<Vec<_>>())
    };
    match cmd {
        PlayContext { uri, tracks, start, .. } if tracks.get(start).is_some_and(|t| plays(&t.uri)) => {
            play(s, player, remote, &uri, &tracks, start, 0);
            None
        }
        PlayTrack(t) if plays(&t.uri) => {
            play(s, player, remote, "", &[t], 0, 0);
            None
        }
        Transfer { uri, tracks, index, position_ms, paused, .. } if tracks.get(index).is_some_and(|t| plays(&t.uri)) => {
            if !paused {
                play(s, player, remote, &uri, &tracks, index, position_ms);
            }
            None
        }
        // Yerel bir dosya başlıyor.
        cmd @ (PlayContext { .. } | PlayTrack(_) | Transfer { .. }) => {
            if ours && playing {
                s.send("pause");
            }
            Some(cmd)
        }
        Prefetch(uri) if plays(&uri) => None,
        TogglePause if ours => {
            s.pause(playing);
            None
        }
        SetPaused(on) if ours => {
            s.pause(on);
            None
        }
        TogglePause | SetPaused(false) => match kept() {
            Some(tracks) => {
                play(s, player, remote, &now.context_uri, &tracks, 0, now.position_ms);
                None
            }
            None => Some(cmd),
        },
        Next if ours => {
            s.send("skip_next");
            None
        }
        Previous if ours => {
            s.send("skip_prev");
            None
        }
        Next | Previous if kept().is_some() => {
            let tracks = kept()?;
            let at = usize::from(matches!(cmd, Next) && tracks.len() > 1);
            play(s, player, remote, &now.context_uri, &tracks, at, 0);
            None
        }
        PlayUpcoming(n) if kept().is_some_and(|t| t.get(n + 1).is_some_and(|t| plays(&t.uri))) => {
            play(s, player, remote, &now.context_uri, &kept()?, n + 1, 0);
            None
        }
        SeekMs(ms) if ours => {
            s.seek(ms);
            None
        }
        SetVolume(v) => {
            if ours {
                s.set_volume((v.clamp(0., 1.) * 100.).round() as u32);
            }
            Some(cmd)
        }
        SetShuffle(on) if ours => {
            s.send_with("set_shuffle", "enabled", json!(on));
            Some(cmd)
        }
        PlayNext(t) | AddToQueue(t) if ours && plays(&t.uri) => {
            s.send_with("add_to_queue", "uri", json!(t.uri));
            None
        }
        Stop => {
            if ours && playing {
                s.send("pause");
            }
            Some(cmd)
        }
        cmd => Some(cmd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(n: usize) -> Track {
        Track { uri: format!("spotify:track:{n}"), ..Default::default() }
    }

    #[test]
    fn a_long_list_is_cut_around_the_song() {
        let list: Vec<Track> = (0..2000).map(song).collect();
        let (uris, at) = window(&list, 1500);
        assert_eq!((uris.len(), uris[at]), (WINDOW, "spotify:track:1500"));
        let (uris, at) = window(&list[..10], 3);
        assert_eq!((uris.len(), at), (10, 3));
    }

    #[test]
    fn local_files_in_a_list_do_not_move_the_song() {
        let mut list: Vec<Track> = (0..6).map(song).collect();
        list[1].uri = "spotify:local:a".into();
        let (uris, at) = window(&list, 4);
        assert_eq!((uris.len(), uris[at]), (5, "spotify:track:4"));
    }

    #[test]
    fn a_song_without_a_list_is_its_own_context() {
        let state = PlayerState { shuffle: true, ..Default::default() };
        let v = request("", &["spotify:track:1"], 0, 5, &state);
        assert_eq!(v["context"]["uri"], "spotify:track:1");
        assert_eq!(v["options"]["skip_to"]["track_uri"], "spotify:track:1");
        assert_eq!(v["options"]["player_options_override"]["shuffling_context"], true);
        assert_eq!(request("spotify:album:9", &["spotify:track:1"], 0, 0, &state)["context"]["uri"], "spotify:album:9");
    }

    #[test]
    fn a_held_volume_bar_sends_each_value_once_and_does_not_jump_back() {
        let (tx, mut rx) = unbounded_channel();
        let s = Soloist { tx, state: Default::default(), child: Default::default() };
        for v in [40, 40, 41, 41, 41, 42] {
            s.set_volume(v);
        }
        s.hear(&json!({"type": "volume_changed", "volume": 40}));
        assert_eq!(lock(&s.state).volume, Some(42));
        let sent: Vec<u64> = std::iter::from_fn(|| rx.try_recv().ok()).map(|v| v["volume"].as_u64().unwrap()).collect();
        assert_eq!(sent, [40, 41, 42]);
    }

    #[test]
    fn a_seek_is_shown_at_once_and_a_pause_holds_it() {
        let s = Soloist { tx: unbounded_channel().0, state: Default::default(), child: Default::default() };
        s.hear(&json!({"type": "playback_state", "status": "playing", "volume": 30, "item": {"uri": "spotify:track:1"},
            "position": {"position_ms": 1000, "timestamp_ms": 5, "speed": 1.0}}));
        s.seek(60_000);
        s.pause(true);
        let at = lock(&s.state).position().unwrap();
        assert!((60_000..60_500).contains(&at), "{at}");
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(lock(&s.state).position(), Some(at));
        s.hear(&json!({"type": "track_changed", "item": {"uri": "spotify:track:2"}}));
        assert_eq!(lock(&s.state).position(), Some(0));
    }

    #[test]
    fn nothing_is_sent_before_the_login() {
        let s = Soloist { tx: unbounded_channel().0, state: Default::default(), child: Default::default() };
        // Yeni bir şarkı istendi, eskisi pencere açtırmaz.
        assert!(!s.wait_login(1, || false) && !lock(&s.state).wanted);
        // Soloist açık değil: seçilecek cihaz da yok.
        assert!(!s.wait_login(1, || true) && lock(&s.state).step.is_none());
        lock(&s.state).connected = true;
        assert!(!s.wait_login(1, || true));
        assert!(lock(&s.state).wanted && lock(&s.state).step == Some(Step::Pair));
        s.hear(&json!({"type": "auth_state", "logged_in": true}));
        assert!(s.wait_login(1, || true) && lock(&s.state).step.is_none());
    }

    #[test]
    fn it_is_not_opened_again_while_closing() {
        let s = Soloist { tx: unbounded_channel().0, state: Default::default(), child: Default::default() };
        lock(&s.state).hold = true;
        s.start(|| panic!("kapanirken acildi"));
        assert!(lock(&s.child).is_none());
    }

    #[test]
    fn what_soloist_says_is_kept() {
        let s = Soloist { tx: unbounded_channel().0, state: Default::default(), child: Default::default() };
        s.hear(&json!({"type": "auth_state", "logged_in": true, "is_active": true}));
        s.hear(&json!({"type": "playback_changed", "status": "playing"}));
        s.hear(&json!({"type": "track_changed", "item": {}}));
        {
            let st = lock(&s.state);
            assert!(st.logged_in && st.active && st.playing && st.changes == 1 && st.problem.is_none());
        }
        s.hear(&json!({"type": "device_changed", "is_active": false}));
        s.hear(&json!({"type": "playback_changed", "status": "paused"}));
        let st = lock(&s.state);
        assert!(!st.active && !st.playing);
    }
}

#[cfg(all(test, windows))]
mod left {
    use super::*;

    /// Yalnız kendi klasöründeki programı kapatır, başka yerdeki aynı adlı programa dokunmaz.
    #[test]
    fn only_the_program_in_this_folder_is_stopped() {
        let at = std::env::temp_dir().join(format!("nethify-soloist-{}", uuid::Uuid::new_v4()));
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let open = |name: &str| {
            let dir = at.join(name);
            std::fs::create_dir_all(dir.join("program")).unwrap();
            let exe = dir.join("program").join("soloist.exe");
            std::fs::copy(windows.join("System32").join("ping.exe"), &exe).unwrap();
            let child = std::process::Command::new(exe).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
            (dir, child)
        };
        let ((ours, mut left), (_, mut other)) = (open("bizim"), open("baska"));
        stop_left(&ours);
        let (gone, stays) = (left.try_wait().unwrap().is_some(), other.try_wait().unwrap().is_none());
        let _ = other.kill();
        let _ = (left.wait(), other.wait());
        let _ = std::fs::remove_dir_all(&at);
        assert!(gone && stays, "{gone} {stays}");
    }
}
