//! The song that plays, as a page for the browser source of OBS. A small server gives it to this computer
//! only. It reads nothing from its visitors and has no way to change anything.
use super::*;
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex,
    },
};
use verse::SungLine;

pub const PORT: u16 = 38457;
const PAGE: &str = include_str!("obs.html");
/// Visitors at the same time. OBS needs one or two.
const MOST: usize = 12;

pub fn address() -> String {
    format!("http://127.0.0.1:{PORT}/")
}

/// What the page shows.
#[derive(Clone, Default)]
struct Shown {
    uri: String,
    title: String,
    artist: String,
    cover: Option<String>,
    duration: u64,
    position: u64,
    at: Option<Instant>,
    playing: bool,
    speed: f32,
    look: ObsLook,
    /// Counts the songs and their lyrics, so that the page asks only for what is new.
    song: u64,
    words: u64,
    lines: Arc<Vec<SungLine>>,
}
impl Shown {
    /// The page in OBS stays open when Nethify starts again. Its counters go on from the clock, or the page
    /// could take a new song for the one that it has already.
    fn first() -> Self {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        Self { song: now, words: now, ..Default::default() }
    }
    fn now(&self) -> u64 {
        let gone = self.at.filter(|_| self.playing).map_or(0., |at| at.elapsed().as_secs_f64() * 1000. * self.speed as f64);
        let now = self.position + gone as u64;
        if self.duration > 0 { now.min(self.duration) } else { now }
    }
    fn state(&self) -> serde_json::Value {
        serde_json::json!({
            "shown": !self.uri.is_empty(),
            "title": self.title,
            "artist": self.artist,
            "cover": self.cover.is_some(),
            "duration": self.duration,
            "position": self.now(),
            "playing": self.playing,
            "speed": self.speed,
            "look": self.look.class(),
            "song": self.song,
            "words": self.words,
        })
    }
    fn lines(&self) -> serde_json::Value {
        self.lines.iter().map(|l| serde_json::json!([l.from, l.until, l.words])).collect()
    }
}
static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
fn shown<T>(f: impl FnOnce(&mut Shown) -> T) -> T {
    f(SHOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Shown::first))
}

/// The server while it runs.
pub struct Server {
    stop: Arc<AtomicBool>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        shown(|s| *s = Shown { song: s.song, words: s.words, ..Default::default() })
    }
}
impl Server {
    fn start(port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let ends = stop.clone();
        std::thread::Builder::new().name("nethify-obs".into()).spawn(move || {
            let guests = Arc::new(AtomicUsize::new(0));
            while !ends.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) if guests.load(Ordering::Relaxed) < MOST => {
                        let count = guests.clone();
                        count.fetch_add(1, Ordering::Relaxed);
                        let spawned = std::thread::Builder::new().name("nethify-obs-guest".into()).spawn(move || {
                            let _ = serve(stream, port);
                            count.fetch_sub(1, Ordering::Relaxed);
                        });
                        if spawned.is_err() {
                            guests.fetch_sub(1, Ordering::Relaxed);
                        }
                    }
                    Ok(_) => (),
                    Err(_) => std::thread::sleep(Duration::from_millis(40)),
                }
            }
        })?;
        Ok(Self { stop })
    }
}

/// The path that is asked for, if the request is one from this computer to this server. A web page that
/// points its own name to this address sends that name, and gets nothing.
fn wanted(request: &str, port: u16) -> Result<&str, u16> {
    let mut lines = request.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, path) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
    let host = lines.find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("host")).map(|(_, v)| v.trim()));
    if !host.is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}")) {
        return Err(403);
    }
    if method != "GET" {
        return Err(405);
    }
    Ok(path.split('?').next().unwrap_or_default())
}
fn serve(mut stream: TcpStream, port: u16) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let (mut request, mut part) = (Vec::new(), [0; 1024]);
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut part)?;
        if n == 0 || request.len() > 16 * 1024 {
            return Ok(());
        }
        request.extend_from_slice(&part[..n])
    }
    let json = |v: serde_json::Value| (200, "application/json", v.to_string().into_bytes());
    let (code, kind, body) = match wanted(&String::from_utf8_lossy(&request), port) {
        Ok("/") => (200, "text/html; charset=utf-8", PAGE.as_bytes().to_vec()),
        Ok("/state") => json(shown(|s| s.state())),
        Ok("/lines") => json(shown(|s| s.lines())),
        Ok("/cover") => match cover() {
            Some((kind, bytes)) => (200, kind, bytes),
            None => (404, "text/plain", Vec::new()),
        },
        Ok(_) => (404, "text/plain", Vec::new()),
        Err(code) => (code, "text/plain", Vec::new()),
    };
    let head = format!(
        "HTTP/1.1 {code} Nethify\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\
         Content-Security-Policy: default-src 'self' 'unsafe-inline'\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&body)
}
fn cover() -> Option<(&'static str, Vec<u8>)> {
    let url = shown(|s| s.cover.clone())?;
    let bytes = cover_cache::load(&url).or_else(|| media::fetch_art_bytes(&media::art_client()?, &url))?;
    let kind = image::guess_format(&bytes).ok()?.to_mime_type();
    Some((kind, bytes))
}

impl Desk {
    /// Starts or ends the server, and tells it what plays.
    pub fn sync_obs(&mut self, lines: &Arc<Vec<SungLine>>) {
        if !self.extra.obs {
            self.v.obs = None;
            return;
        }
        // Another program may have the port for a moment.
        let retry = self.v.obs.as_ref().is_none_or(|(s, at)| s.is_none() && at.elapsed() > Duration::from_secs(5));
        if retry && !cfg!(test) {
            self.v.obs = Some((Server::start(PORT).ok(), Instant::now()))
        }
        let a = &self.audio;
        let song = a.now_playing.as_ref().filter(|_| a.playing || a.paused);
        let lines = if self.extra.obs_no_lyrics { Default::default() } else { lines.clone() };
        let look = self.extra.obs_look;
        shown(|s| {
            s.look = look;
            let Some(t) = song else {
                if !a.audio_loading {
                    s.uri.clear();
                    s.playing = false
                }
                return;
            };
            if s.uri != t.uri {
                *s = Shown {
                    uri: t.uri.clone(),
                    title: item_title(&t.uri, &t.title).to_owned(),
                    artist: t.artist_names.clone(),
                    cover: t.art.pick(300),
                    song: s.song + 1,
                    words: s.words + 1,
                    look,
                    ..Default::default()
                }
            }
            s.duration = if a.duration_ms > 0 { a.duration_ms } else { t.duration_ms };
            (s.speed, s.playing) = (a.speed(), a.is_playing());
            // The same position for a while means that nobody has told a new one.
            if s.at.is_none() || s.position != a.position_ms || !s.playing {
                (s.position, s.at) = (a.position_ms, Some(Instant::now()))
            }
            if s.lines != lines {
                (s.lines, s.words) = (lines, s.words + 1)
            }
        })
    }
    pub fn obs_options(&mut self, ui: &mut Ui) {
        if self.v.settings_query.trim().is_empty() {
            library::group(ui, said("Streaming with OBS", "OBS ile yayın"));
        }
        if self.setting_switch(ui, said("Now playing overlay for OBS", "OBS için Şimdi Çalıyor katmanı"), self.extra.obs) {
            self.extra.obs ^= true;
            self.save()
        }
        self.say(ui, said(
            "Shows the cover, the song and its progress on your stream. Only this computer can open it.",
            "Kapağı, şarkıyı ve ilerlemeyi yayınında gösterir. Yalnızca bu bilgisayardan açılabilir.",
        ));
        if !self.extra.obs {
            return;
        }
        let looks = if i18n::current() == Language::Turkish {
            ["Cam", "Gece", "Kapak", "Piksel", "Neon", "Plak", "Yalın"]
        } else {
            ["Glass", "Midnight", "Cover", "Pixel", "Neon", "Record", "Bare"]
        };
        let about = said(
            "The colors and the shape of the card. Record turns with the song, and Bare has no background. OBS follows at once.",
            "Kartın renkleri ve şekli. Plak şarkıyla döner, Yalın’ın arka planı yoktur. OBS hemen uyar.",
        );
        let size = library::control_width(ui);
        if let Some(b) = self.setting_about(ui, said("Look of the overlay", "Katmanın tarzı"), about, size) {
            let now = ObsLook::ALL.iter().position(|l| *l == self.extra.obs_look).unwrap_or(0);
            let mut at = now;
            ui.in_rect("obs-look", b, |ui| ComboBox::new(&mut at, &looks).width(b.width()).show(ui));
            if at != now {
                self.extra.obs_look = ObsLook::ALL[at];
                self.save()
            }
        }
        if self.setting_switch(ui, said("Lyrics in the overlay", "Katmanda şarkı sözleri"), !self.extra.obs_no_lyrics) {
            self.extra.obs_no_lyrics ^= true;
            self.save()
        }
        if !self.extra.obs_no_lyrics {
            self.say(ui, said(
                "They show for songs from Spotify whose lyrics are timed.",
                "Spotify’daki, sözleri zamanlanmış şarkılarda görünür.",
            ))
        }
        if let Some(b) = self.setting(ui, &address()) {
            if pill(ui, "obs-copy", b, said("Copy address", "Adresi kopyala"), Some(Icon::Copy), false) {
                ui.ctx.copy_text(address());
                ui.ctx.toast(Some(Icon::Check), said("Address copied", "Adres kopyalandı"))
            }
        }
        if self.v.obs.as_ref().is_some_and(|(s, _)| s.is_none()) {
            self.say(ui, said("Another program uses this address. Nethify keeps trying.", "Bu adresi başka bir program kullanıyor. Nethify denemeye devam ediyor."))
        } else {
            self.say(ui, said(
                "In OBS add a Browser source with this address, 700 wide and 200 high. The background is transparent. Playing music on a stream can still break copyright rules.",
                "OBS’te bu adresle bir Tarayıcı kaynağı ekle: genişlik 700, yükseklik 200. Arka plan saydamdır. Yayında müzik çalmak yine de telif kurallarına takılabilir.",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(port: u16, request: &str) -> String {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }
    #[test]
    fn only_requests_to_this_computer_count() {
        let of = |s: &str| wanted(s, 80).map(str::to_owned);
        assert_eq!(of("GET /state?x=1 HTTP/1.1\r\nHost: 127.0.0.1:80\r\n\r\n"), Ok("/state".into()));
        assert_eq!(of("GET / HTTP/1.1\r\nhost: localhost:80\r\n\r\n"), Ok("/".into()));
        assert_eq!(of("GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n"), Err(403));
        assert_eq!(of("GET / HTTP/1.1\r\n\r\n"), Err(403));
        assert_eq!(of("POST / HTTP/1.1\r\nHost: 127.0.0.1:80\r\n\r\n"), Err(405));
    }
    #[test]
    fn the_server_tells_what_plays_and_ends() {
        // Any free port, so that it does not meet a running Nethify.
        let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
        let server = Server::start(free).unwrap();
        shown(|s| {
            *s = Shown {
                uri: "spotify:track:a".into(),
                title: "<b>\"Water\"</b>".into(),
                duration: 9000,
                position: 4000,
                song: 7,
                lines: Arc::new(vec![SungLine { from: 1, until: 2, words: "Ağaç".into() }]),
                ..Default::default()
            }
        });
        let get = |path: &str| ask(free, &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{free}\r\n\r\n"));
        let body = |s: String| serde_json::from_str::<serde_json::Value>(s.split_once("\r\n\r\n").unwrap().1).unwrap();
        let state = body(get("/state"));
        assert_eq!((&state["title"], &state["position"], &state["song"]), (&"<b>\"Water\"</b>".into(), &4000.into(), &7.into()));
        assert_eq!(state["look"], "glass");
        for look in ObsLook::ALL.into_iter().skip(1) {
            assert!(PAGE.contains(&format!("#card.{}", look.class())), "{look:?} has a style");
        }
        assert_eq!(body(get("/lines")), serde_json::json!([[1, 2, "Ağaç"]]));
        assert!(get("/").contains("<!doctype html>") && get("/cover").starts_with("HTTP/1.1 404") && get("/../x").starts_with("HTTP/1.1 404"));
        assert!(ask(free, "GET /state HTTP/1.1\r\nHost: evil.example\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(Server::start(free).is_err(), "the port is taken");
        drop(server);
        std::thread::sleep(Duration::from_millis(300));
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, free)).is_err());
    }
    #[test]
    fn the_song_goes_on_between_two_reports() {
        let ago = Instant::now().checked_sub(Duration::from_secs(2));
        let mut s = Shown { position: 1000, at: ago, playing: true, speed: 1.5, duration: 100_000, ..Default::default() };
        assert!((4000..4300).contains(&s.now()), "{}", s.now());
        s.duration = 3000;
        assert_eq!(s.now(), 3000);
        s.playing = false;
        assert_eq!(s.now(), 1000);
    }
}
