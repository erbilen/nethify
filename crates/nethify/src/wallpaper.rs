//! The song as the wallpaper of the desktop: the cover, the lyrics next to it, and light in the colors
//! of the cover that wanders behind them. It is a window of its own below the icons, drawn by the
//! graphics card. The wallpaper of the listener is never changed and is back when this is gone.
use super::{ambient, aura, cover_cache, media, model::item_title, native, verse::SungLine, worker, Desk};
use nethify_core::{canvas, pathfinder::Pathfinder};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{w, Interface, BOOL, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::{EnumDisplayMonitors, MonitorFromWindow, RedrawWindow, BeginPaint, EndPaint, PAINTSTRUCT, HDC, HMONITOR, MONITOR_DEFAULTTONULL, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE},
        },
        System::Threading::{CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS},
        UI::WindowsAndMessaging::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

/// Sides of the cover in its picture.
const COVER: u32 = 640;
/// Height of the picture of the light.
const LIGHT: u32 = 135;
/// Sides of the pictures of a video.
const CLIP: (usize, usize) = (360, 640);
const CLASS: PCWSTR = w!("NethifyWallpaper");

#[derive(Clone)]
struct Scene {
    uri: String,
    title: String,
    artist: String,
    art: Option<String>,
    duration: u64,
    position: u64,
    at: Instant,
    playing: bool,
    speed: f32,
    lines: Arc<Vec<SungLine>>,
    still: bool,
    /// Pictures in a second, or 0 for as many as there can be.
    fps: u64,
    /// Since when nothing plays. Between two songs that is short.
    gone: Option<Instant>,
}
impl Scene {
    fn now(&self) -> u64 {
        let more = if self.playing { (self.at.elapsed().as_secs_f32() * 1000. * self.speed) as u64 } else { 0 };
        (self.position + more).min(self.duration.max(1))
    }
}
static SCENE: Mutex<Option<Scene>> = Mutex::new(None);
static RUNS: AtomicBool = AtomicBool::new(false);
fn scene() -> std::sync::MutexGuard<'static, Option<Scene>> {
    SCENE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The video of the song that plays. It is loaded here and not by the player, which lets go of its own when
/// the window is minimized, and just then the desktop is seen.
struct Reel {
    uri: String,
    task: Option<tokio::task::JoinHandle<()>>,
    frames: Option<Frames>,
}
type Frames = Arc<Vec<Arc<Vec<u8>>>>;
static REEL: Mutex<Reel> = Mutex::new(Reel { uri: String::new(), task: None, frames: None });
fn reel() -> std::sync::MutexGuard<'static, Reel> {
    REEL.lock().unwrap_or_else(|e| e.into_inner())
}
/// Loads the video of `uri` if there is one. Nothing is kept of any other, and "" only lets go.
fn want_clip(jobs: Option<&worker::Jobs>, uri: &str) {
    let mut r = reel();
    if r.uri == uri {
        return;
    }
    if let Some(t) = r.task.take() {
        t.abort()
    }
    (r.uri, r.frames) = (uri.to_owned(), None);
    let Some(api) = jobs.filter(|_| uri.starts_with("spotify:track:")).map(|j| j.api.clone()) else { return };
    let uri = uri.to_owned();
    r.task = Some(tokio::spawn(async move {
        for wait in [0, 5, 20] {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            let info = match canvas::load_canvas(&Pathfinder::new(api.clone()), &uri).await {
                Ok(Some(info)) if info.kind.starts_with("VIDEO") => info,
                // It has none.
                Ok(_) => return,
                Err(_) => continue,
            };
            let Ok(bytes) = canvas::download_canvas(&api, &info).await else { continue };
            if bytes.len() > 24 << 20 {
                return;
            }
            let frames = tokio::task::spawn_blocking(move || native::decode_canvas_at(bytes, CLIP)).await.ok().flatten().unwrap_or_default();
            let mut r = reel();
            if r.uri == uri && !frames.is_empty() {
                r.frames = Some(Arc::new(frames))
            }
            return;
        }
    }))
}

pub fn sync(d: &Desk, lines: Arc<Vec<SungLine>>) {
    show(d, lines);
    let uri = scene().as_ref().filter(|s| d.extra.wallpaper_clip && !s.still).map(|s| s.uri.clone());
    want_clip(Some(&d.jobs), uri.as_deref().unwrap_or_default())
}
fn show(d: &Desk, lines: Arc<Vec<SungLine>>) {
    let a = &d.audio;
    let mut s = scene();
    if !d.extra.wallpaper {
        *s = None;
        return;
    }
    let Some(t) = a.now_playing.as_ref().filter(|_| a.playing || a.paused) else {
        let over = s.as_mut().is_some_and(|s| {
            s.playing = false;
            !a.audio_loading && s.gone.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(6)
        });
        if over {
            *s = None
        }
        return;
    };
    let (playing, position) = (a.is_playing(), a.position_ms);
    let same = s.as_ref().filter(|s| s.uri == t.uri && s.playing == playing && s.position == position).map(|s| s.at);
    *s = Some(Scene {
        uri: t.uri.clone(),
        title: item_title(&t.uri, &t.title).to_owned(),
        artist: t.artist_names.clone(),
        art: t.art.pick(COVER),
        duration: if a.duration_ms > 0 { a.duration_ms } else { t.duration_ms },
        position,
        at: same.unwrap_or_else(Instant::now),
        playing,
        speed: a.speed(),
        lines,
        still: d.extra.reduce,
        fps: if d.extra.eco { 30 } else { ambient::rate(d.extra.wallpaper_fps) as u64 },
        gone: None,
    });
    if !RUNS.swap(true, Ordering::AcqRel) {
        let spawned = std::thread::Builder::new().name("nethify-wallpaper".into()).spawn(|| {
            if let Err(e) = unsafe { run() } {
                eprintln!("wallpaper: {e}");
                // Not again right away.
                std::thread::sleep(Duration::from_secs(20))
            }
            RUNS.store(false, Ordering::Release)
        });
        if spawned.is_err() {
            RUNS.store(false, Ordering::Release)
        }
    }
}
/// Takes it away, and waits a moment until the desktop is as before.
pub fn stop() {
    *scene() = None;
    want_clip(None, "");
    let start = Instant::now();
    while RUNS.load(Ordering::Acquire) && start.elapsed() < Duration::from_millis(600) {
        std::thread::sleep(Duration::from_millis(15))
    }
}

/// Where a test is, to tell what it waits for.
#[cfg(test)]
static STEP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[cfg(test)]
fn step(line: u32) {
    STEP.store(line, Ordering::Relaxed)
}
#[cfg(not(test))]
fn step(_: u32) {}

/// Where the window goes: into `parent`, and below `under` if there is one.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    parent: HWND,
    under: Option<HWND>,
}
unsafe extern "system" fn behind_icons(top: HWND, to: LPARAM) -> BOOL {
    unsafe {
        if FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None).is_ok() {
            if let Ok(worker) = FindWindowExW(None, Some(top), w!("WorkerW"), None) {
                *(to.0 as *mut Option<HWND>) = Some(worker)
            }
        }
    }
    true.into()
}
unsafe fn desktop() -> Option<Place> {
    unsafe {
        let shell = FindWindowW(w!("Progman"), None).ok()?;
        // Asks the shell for the window between the wallpaper and the icons, as its own animations do.
        for l in [0, 1] {
            SendMessageTimeoutW(shell, 0x052c, WPARAM(0xd), LPARAM(l), SMTO_NORMAL, 1000, None);
        }
        // Newer versions of Windows 11 keep the icons in the same window, on a layer above.
        let raised = GetWindowLongPtrW(shell, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0;
        if raised {
            let icons = FindWindowExW(Some(shell), None, w!("SHELLDLL_DefView"), None).ok()?;
            return Some(Place { parent: shell, under: Some(icons) });
        }
        let mut worker: Option<HWND> = None;
        let _ = EnumWindows(Some(behind_icons), LPARAM(&mut worker as *mut _ as isize));
        Some(Place { parent: worker?, under: None })
    }
}
unsafe extern "system" fn monitor(_: HMONITOR, _: HDC, area: *mut RECT, to: LPARAM) -> BOOL {
    unsafe { (*(to.0 as *mut Vec<RECT>)).push(*area) }
    true.into()
}
unsafe fn monitors() -> Vec<RECT> {
    let mut all = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(monitor), LPARAM(&mut all as *mut _ as isize));
    }
    all
}
/// Whether a window hides all of the monitor.
unsafe fn covered(area: &RECT) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        let mut class = [0; 32];
        let n = GetClassNameW(front, &mut class) as usize;
        if front.is_invalid() || ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&class[..n]).as_str()) {
            return false;
        }
        let mut r = RECT::default();
        if MonitorFromWindow(front, MONITOR_DEFAULTTONULL).is_invalid() || GetWindowRect(front, &mut r).is_err() {
            return false;
        }
        let full = r.left <= area.left && r.top <= area.top && r.right >= area.right && r.bottom >= area.bottom;
        let middle = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let here = (area.left..area.right).contains(&middle.0) && (area.top..area.bottom).contains(&middle.1);
        full || here && IsZoomed(front).as_bool()
    }
}

/// A cover and its light.
struct Art {
    id: u64,
    /// Blue, green, red and alpha of a square.
    pixels: Option<Vec<u8>>,
    colors: [[f32; 3]; 2],
    since: Instant,
}
fn load(url: &str) -> Option<image::RgbImage> {
    let data = cover_cache::load(url).or_else(|| media::fetch_art_bytes(&media::art_client()?, url))?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(4096), Some(4096), Some(64 << 20));
    reader.limits(limits);
    Some(reader.decode().ok()?.resize_to_fill(COVER, COVER, image::imageops::FilterType::CatmullRom).to_rgb8())
}
fn art_of(id: u64, picture: Option<image::RgbImage>) -> Art {
    let colors = picture.as_ref().map_or([0x7a5ac8, 0x3c6ec8], |p| aura::dominant(p.pixels().step_by(37).map(|c| c.0)));
    let pixels = picture.map(|p| p.pixels().flat_map(|c| [c[2], c[1], c[0], 255]).collect());
    Art { id, pixels, colors: aura::pair(colors), since: Instant::now() }
}

fn f(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}
fn area(left: f32, top: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left, top, right: left + w, bottom: top + h }
}
/// A line of the lyrics with its place among the others.
struct Row {
    layout: IDWriteTextLayout,
    top: f32,
    high: f32,
}
/// A video that is shown, and its picture of now.
struct Film {
    id: u64,
    uri: String,
    frames: Frames,
    /// The light when it began, which only moves while the song plays.
    from: f32,
    at: usize,
    /// Blue, green, red and alpha.
    pixels: Vec<u8>,
}
impl Film {
    fn new(id: u64, uri: String, frames: Frames, light: f32) -> Self {
        let pixels = bgra(&frames[0], CLIP);
        Self { id, uri, frames, from: light, at: 0, pixels }
    }
    fn go(&mut self, light: f32) {
        let at = ((light - self.from).max(0.) as f64 * worker::FPS) as usize % self.frames.len();
        if at != self.at {
            (self.at, self.pixels) = (at, bgra(&self.frames[at], CLIP))
        }
    }
}
/// The colors of a picture of a video, which has its brightness first and then a color for every four pixels.
fn bgra(nv12: &[u8], (w, h): (usize, usize)) -> Vec<u8> {
    let (bright, tint) = nv12.split_at(w * h);
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let c = y / 2 * w + (x & !1);
            let l = (bright[y * w + x] as f32 - 16.) * 1.1644;
            let (u, v) = (tint[c] as f32 - 128., tint[c + 1] as f32 - 128.);
            // BT.709, the colors of HD. `as` keeps them from 0 to 255.
            out.extend([(l + 2.1124 * u).round() as u8, (l - 0.2132 * u - 0.5329 * v).round() as u8, (l + 1.7927 * v).round() as u8, 255])
        }
    }
    out
}
/// What one picture shows.
struct Shot<'a> {
    scene: &'a Scene,
    /// The cover, and the one before it while that fades.
    art: &'a Art,
    old: Option<&'a Art>,
    /// The video over the cover, and how far it is there.
    film: Option<(&'a Film, f32)>,
    /// How far the new cover is there.
    fade: f32,
    /// Seconds for the light, and since the last picture.
    light: f32,
    dt: f32,
}
/// Draws into anything Direct2D draws into.
struct Paint {
    to: ID2D1RenderTarget,
    write: IDWriteFactory,
    w: f32,
    h: f32,
    covers: Vec<(u64, ID2D1Bitmap)>,
    /// The video and which of its pictures it is.
    film: Option<((u64, usize), ID2D1Bitmap)>,
    rows: Vec<Option<Row>>,
    /// The lyrics the rows were made of.
    of: Option<Arc<Vec<SungLine>>>,
    scroll: Option<f32>,
    /// From 0 to 1: the cover makes room for the lyrics.
    beside: Option<f32>,
    /// Hides the steps in dark gradients.
    grain: Option<ID2D1BitmapBrush>,
    glow: Option<ID2D1Bitmap>,
}
impl Paint {
    fn new(to: ID2D1RenderTarget, write: IDWriteFactory, w: f32, h: f32) -> Self {
        Self { to, write, w, h, covers: Vec::new(), film: None, rows: Vec::new(), of: None, scroll: None, beside: None, grain: None, glow: None }
    }
    unsafe fn picture(&self, pixels: &[u8], w: u32, h: u32) -> windows::core::Result<ID2D1Bitmap> {
        let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: format, dpiX: 96., dpiY: 96. };
        unsafe { self.to.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(pixels.as_ptr().cast()), w * 4, &props) }
    }
    unsafe fn layout(&self, s: &str, size: f32, bold: bool, wide: f32, one_line: bool, middle: bool) -> windows::core::Result<IDWriteTextLayout> {
        let words: Vec<u16> = s.encode_utf16().collect();
        let weight = if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_MEDIUM };
        unsafe {
            let font = self.write.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
            if s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| ('\u{590}'..='\u{8ff}').contains(&c)) {
                font.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?
            }
            if middle {
                font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?
            }
            if one_line {
                font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let dots = self.write.CreateEllipsisTrimmingSign(&font)?;
                font.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?
            }
            self.write.CreateTextLayout(&words, &font, wide, 4000.)
        }
    }
    unsafe fn high(layout: &IDWriteTextLayout) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { layout.GetMetrics(&mut m).map_or(0., |_| m.height) }
    }
    unsafe fn cover(&mut self, art: &Art, at: D2D_RECT_F, corner: f32, opacity: f32) -> windows::core::Result<()> {
        unsafe {
            let shape = D2D1_ROUNDED_RECT { rect: at, radiusX: corner, radiusY: corner };
            let Some(pixels) = &art.pixels else {
                let brush = self.to.CreateSolidColorBrush(&f(1., 1., 1., 0.12 * opacity), None)?;
                self.to.FillRoundedRectangle(&shape, &brush);
                return Ok(());
            };
            if !self.covers.iter().any(|c| c.0 == art.id) {
                // The one before still fades.
                if self.covers.len() > 1 {
                    self.covers.remove(0);
                }
                let picture = self.picture(pixels, COVER, COVER)?;
                self.covers.push((art.id, picture))
            }
            let Some((_, picture)) = self.covers.iter().find(|c| c.0 == art.id) else { return Ok(()) };
            self.fill(picture, (COVER as f32, COVER as f32), &shape, opacity)
        }
    }
    /// Fills all of the shape with the middle of a picture.
    unsafe fn fill(&self, picture: &ID2D1Bitmap, (w, h): (f32, f32), shape: &D2D1_ROUNDED_RECT, opacity: f32) -> windows::core::Result<()> {
        let r = shape.rect;
        let k = ((r.right - r.left) / w).max((r.bottom - r.top) / h);
        let (left, top) = ((r.left + r.right - w * k) * 0.5, (r.top + r.bottom - h * k) * 0.5);
        unsafe {
            let props = D2D1_BRUSH_PROPERTIES { opacity, transform: Matrix3x2 { M11: k, M12: 0., M21: 0., M22: k, M31: left, M32: top } };
            let brush = self.to.CreateBitmapBrush(picture, None, Some(&props))?;
            brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            self.to.FillRoundedRectangle(shape, &brush);
        }
        Ok(())
    }
    unsafe fn film(&mut self, film: &Film, at: D2D_RECT_F, corner: f32, opacity: f32) -> windows::core::Result<()> {
        let (w, h) = (CLIP.0 as u32, CLIP.1 as u32);
        let now = (film.id, film.at);
        unsafe {
            match &mut self.film {
                Some((of, _)) if *of == now => {}
                Some((of, picture)) => {
                    picture.CopyFromMemory(None, film.pixels.as_ptr().cast(), w * 4)?;
                    *of = now
                }
                None => self.film = Some((now, self.picture(&film.pixels, w, h)?)),
            }
            let Some((_, picture)) = &self.film else { return Ok(()) };
            self.fill(picture, (w as f32, h as f32), &D2D1_ROUNDED_RECT { rect: at, radiusX: corner, radiusY: corner }, opacity)
        }
    }
    unsafe fn draw(&mut self, shot: &Shot) -> windows::core::Result<()> {
        unsafe {
            self.to.BeginDraw();
            let drawn = self.scene(shot);
            let ended = self.to.EndDraw(None, None);
            drawn.and(ended)
        }
    }
    unsafe fn scene(&mut self, shot: &Shot) -> windows::core::Result<()> {
        let (w, h) = (self.w, self.h);
        let k = (h / 1080.).min(w / 1920.).max(0.2);
        let s = shot.scene;
        let still = s.still;
        let ease = |now: f32, to: f32, speed: f32| if still { to } else { now + (to - now) * (1. - (-shot.dt * speed).exp()) };
        let colors: [[f32; 3]; 2] = std::array::from_fn(|n| {
            let old = shot.old.map_or(shot.art.colors[n], |o| o.colors[n]);
            std::array::from_fn(|c| old[c] + (shot.art.colors[n][c] - old[c]) * shot.fade)
        });
        unsafe {
            // The lyrics.
            if !self.of.as_ref().is_some_and(|of| Arc::ptr_eq(of, &s.lines)) {
                let same = self.of.as_ref().is_some_and(|of| **of == *s.lines);
                self.of = Some(s.lines.clone());
                if !same {
                    let mut top = 0.;
                    self.rows.clear();
                    for l in s.lines.iter() {
                        if l.words.trim().is_empty() {
                            self.rows.push(None);
                            continue;
                        }
                        let layout = self.layout(&l.words, 44. * k, true, w * 0.40, false, false)?;
                        let high = Self::high(&layout);
                        self.rows.push(Some(Row { layout, top, high }));
                        top += high + 26. * k
                    }
                    self.scroll = None
                }
            }
            let sings = self.rows.iter().any(Option::is_some);
            let beside = ease(self.beside.unwrap_or(sings as u8 as f32), sings as u8 as f32, 4.);
            self.beside = Some(beside);
            // The cover, with its light around it.
            let side = 440. * k;
            // A video is upright, so the cover grows into its shape.
            let there = shot.film.map_or(0., |f| f.1);
            let high = side + 180. * k * there;
            let across = side + (high * CLIP.0 as f32 / CLIP.1 as f32 - side) * there;
            let (x, y) = (w * (0.5 - 0.21 * beside), h * 0.5 - 62. * k);
            // It is as smooth in small, and looks the same with every graphics card.
            let (wide, down) = ((LIGHT as f32 * w / h).round().clamp(32., 640.) as u32, LIGHT);
            let pixels = aura::picture(wide as usize, down as usize, shot.light, colors, ([x / w, y / h], high / h));
            if self.glow.is_none() {
                self.glow = Some(self.picture(&pixels, wide, down)?)
            }
            if let Some(glow) = &self.glow {
                glow.CopyFromMemory(None, pixels.as_ptr().cast(), wide * 4)?;
                self.to.DrawBitmap(glow, Some(&area(0., 0., w, h)), 1., D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None)
            }
            let at = area(x - across * 0.5, y - high * 0.5, across, high);
            if let Some(old) = shot.old.filter(|_| shot.fade < 1.) {
                self.cover(old, at, 26. * k, 1.)?
            }
            // Nothing is seen of the cover below a whole video.
            if there < 1. {
                self.cover(shot.art, at, 26. * k, shot.fade)?
            }
            match shot.film {
                Some((film, there)) => self.film(film, at, 26. * k, there)?,
                None => self.film = None,
            }
            let white = self.to.CreateSolidColorBrush(&f(1., 1., 1., 1.), None)?;
            let wide = 640. * k;
            let mut below = y + high * 0.5 + 30. * k;
            for (words, size, bold, opacity) in [(&s.title, 38., true, 1.), (&s.artist, 25., false, 0.72)] {
                let l = self.layout(words, size * k, bold, wide, true, true)?;
                white.SetOpacity(opacity);
                self.to.DrawTextLayout(Vector2 { X: x - wide * 0.5, Y: below }, &l, &white, D2D1_DRAW_TEXT_OPTIONS_NONE);
                below += Self::high(&l) + 4. * k
            }
            if sings {
                let ms = s.now();
                let begun = s.lines.partition_point(|l| l.from <= ms);
                let now = (0..begun).rev().find(|n| self.rows.get(*n).is_some_and(Option::is_some));
                let first = self.rows.iter().position(Option::is_some).unwrap_or(0);
                let target = self.rows[now.unwrap_or(first)].as_ref().map_or(0., |r| r.top + r.high * 0.5);
                let scroll = ease(self.scroll.unwrap_or(target), target, 5.);
                self.scroll = Some(scroll);
                for (n, row) in self.rows.iter().enumerate() {
                    let Some(r) = row else { continue };
                    let middle = r.top + r.high * 0.5 - scroll;
                    let near = 1. - middle.abs() / (h * 0.36);
                    if near <= 0. {
                        continue;
                    }
                    let sung = now == Some(n);
                    white.SetOpacity(if sung { 1. } else { 0.42 * near.min(1.) } * ((beside - 0.5) * 2.).clamp(0., 1.));
                    self.to.DrawTextLayout(Vector2 { X: w * 0.54, Y: h * 0.5 + r.top - scroll }, &r.layout, &white, D2D1_DRAW_TEXT_OPTIONS_NONE)
                }
            }
            if self.grain.is_none() {
                let mut seed = 0x2545_f491u32;
                let noise: Vec<u8> = (0..128 * 128)
                    .flat_map(|_| {
                        seed ^= seed << 13;
                        seed ^= seed >> 17;
                        seed ^= seed << 5;
                        let a = (seed >> 24) as u8 % 5;
                        // Half of them light, half of them dark.
                        [if seed & 1 == 0 { a } else { 0 }; 3].into_iter().chain([a])
                    })
                    .collect();
                let props = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_WRAP, extendModeY: D2D1_EXTEND_MODE_WRAP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR };
                self.grain = Some(self.to.CreateBitmapBrush(&self.picture(&noise, 128, 128)?, Some(&props), None)?)
            }
            if let Some(grain) = &self.grain {
                self.to.FillRectangle(&area(0., 0., w, h), grain)
            }
        }
        Ok(())
    }
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // The picture stays until the next one.
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => unsafe {
            // Only this ends every kind of request to paint. One that is left comes again at once.
            let mut p = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut p);
            let _ = EndPaint(hwnd, &p);
            LRESULT(0)
        },
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}
/// Waits for the next picture. The usual clock of Windows only ticks 64 times a second, which would
/// leave out pictures, so this has one of its own.
pub struct Pace {
    timer: Option<HANDLE>,
    due: Instant,
}
impl Drop for Pace {
    fn drop(&mut self) {
        if let Some(t) = self.timer {
            unsafe {
                let _ = CloseHandle(t);
            }
        }
    }
}
impl Pace {
    pub fn new() -> Self {
        // Windows before 10 1803 does not know the exact kind.
        let timer = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) };
        Self { timer: timer.ok(), due: Instant::now() }
    }
    /// Waits until `gap` after the last time and leaves all messages where they are.
    pub fn wait(&mut self, gap: Duration) {
        let now = Instant::now();
        self.due = (self.due + gap).max(now);
        let left = self.due - now;
        let steps = -((left.as_nanos() / 100).max(1) as i64);
        unsafe {
            match self.timer.filter(|t| SetWaitableTimer(*t, &steps, 0, None, None, false).is_ok()) {
                Some(t) => {
                    WaitForSingleObject(t, left.as_millis() as u32 + 20);
                }
                None => std::thread::sleep(left),
            }
        }
    }
    /// Waits until `gap` after the last time, however long the picture took. Answers messages at once: the
    /// desktop shares its input with windows inside of it. Returns how many there were, and the last one.
    unsafe fn rest(&mut self, gap: Duration) -> (u32, u32) {
        let now = Instant::now();
        // What is missed is not made up for.
        self.due = (self.due + gap).max(now);
        let mut seen = (0, 0);
        unsafe {
            // Also when it is late, but never for long.
            let end = self.due.max(now + Duration::from_millis(2));
            let mut msg = MSG::default();
            loop {
                while Instant::now() < end && PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    seen = (seen.0 + 1, msg.message);
                    DispatchMessageW(&msg);
                }
                let left = self.due.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                // In steps of 100 ns, and from now on if it is negative.
                let steps = -((left.as_nanos() / 100).max(1) as i64);
                let set = self.timer.filter(|t| SetWaitableTimer(*t, &steps, 0, None, None, false).is_ok());
                let whole = left.as_millis() as u32 + 1;
                MsgWaitForMultipleObjects(set.as_ref().map(std::slice::from_ref), false, whole, QS_ALLINPUT);
            }
        }
        seen
    }
}
/// The wallpaper of one monitor.
struct Screen {
    hwnd: HWND,
    area: RECT,
    /// Only gone while this is dropped.
    paint: Option<Paint>,
    drawn: Option<Instant>,
}
impl Drop for Screen {
    fn drop(&mut self) {
        // What draws into the window goes before the window. The other way around it may wait for it forever.
        self.paint = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
impl Screen {
    unsafe fn new(d2: &ID2D1Factory, write: &IDWriteFactory, place: Place, area: RECT) -> windows::core::Result<Self> {
        unsafe {
            let mut origin = RECT::default();
            GetWindowRect(place.parent, &mut origin)?;
            let (w, h) = (area.right - area.left, area.bottom - area.top);
            // Fails when it is there already.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window), lpszClassName: CLASS, ..Default::default() });
            // On a raised desktop only layers are seen.
            let ex = WS_EX_NOACTIVATE | if place.under.is_some() { WS_EX_LAYERED } else { WINDOW_EX_STYLE(0) };
            let hwnd = CreateWindowExW(ex, CLASS, None, WS_CHILD, area.left - origin.left, area.top - origin.top, w, h, Some(place.parent), None, None, None)?;
            let target = || -> windows::core::Result<ID2D1RenderTarget> {
                if let Some(icons) = place.under {
                    SetLayeredWindowAttributes(hwnd, Default::default(), 255, LWA_ALPHA)?;
                    SetWindowPos(hwnd, Some(icons), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)?
                }
                // `run` keeps the time, so nothing waits for a monitor, which may be off or gone.
                step(line!());
                let own = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd, pixelSize: D2D_SIZE_U { width: w as u32, height: h as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY };
                d2.CreateHwndRenderTarget(&properties(), &own)?.cast()
            };
            match target() {
                Ok(to) => Ok(Self { hwnd, area, paint: Some(Paint::new(to, write.clone(), w as f32, h as f32)), drawn: None }),
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    Err(e)
                }
            }
        }
    }
}
fn properties() -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
        dpiX: 96.,
        dpiY: 96.,
        ..Default::default()
    }
}
unsafe fn run() -> windows::core::Result<()> {
    unsafe {
        let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut place: Option<Place> = None;
        let mut screens: Vec<Screen> = Vec::new();
        let mut looked: Option<Instant> = None;
        let (mut wanted, mut count) = (None, 0);
        let mut loading: Option<mpsc::Receiver<Option<image::RgbImage>>> = None;
        let mut art = art_of(0, None);
        let mut old: Option<Art> = None;
        let mut light = 0.;
        let mut film: Option<Film> = None;
        let (mut films, mut there) = (0, 0f32);
        let mut pace = Pace::new();
        let mut last = Instant::now();
        loop {
            let Some(s) = scene().clone() else { break };
            // The shell may have begun anew, and monitors come and go.
            if looked.is_none_or(|at| at.elapsed() > Duration::from_secs(3)) {
                looked = Some(Instant::now());
                let now = monitors();
                let same = !screens.is_empty() && screens.iter().map(|s| s.area).eq(now.iter().copied()) && screens.iter().all(|s| IsWindow(Some(s.hwnd)).as_bool());
                if !same {
                    screens.clear();
                    place = desktop();
                    if let Some(place) = place {
                        screens = now.into_iter().filter_map(|a| Screen::new(&d2, &write, place, a).ok()).collect()
                    }
                }
            }
            if wanted.as_ref() != Some(&s.uri) {
                wanted = Some(s.uri.clone());
                let (tx, rx) = mpsc::channel();
                let url = s.art.clone();
                std::thread::spawn(move || tx.send(url.and_then(|u| load(&u))));
                loading = Some(rx)
            }
            // Until the new cover is there, the old one stays.
            if let Some(picture) = loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
                loading = None;
                count += 1;
                old = Some(std::mem::replace(&mut art, art_of(count, picture)))
            }
            let now = Instant::now();
            let dt = (now - last).as_secs_f32().min(1.5);
            last = now;
            if s.playing && !s.still {
                light += dt
            }
            let fade = if s.still { 1. } else { ((now - art.since).as_secs_f32() / 0.9).min(1.) };
            let fade = fade * fade * (3. - 2. * fade);
            // The video of the song before goes first, and only then the next one comes.
            if film.is_none() {
                let next = reel();
                if let Some(frames) = next.frames.clone().filter(|_| next.uri == s.uri) {
                    drop(next);
                    films += 1;
                    film = Some(Film::new(films, s.uri.clone(), frames, light))
                }
            }
            let stays = film.as_ref().is_some_and(|f| {
                let r = reel();
                f.uri == s.uri && r.uri == s.uri && r.frames.is_some()
            });
            let step = if s.still { 1. } else { dt / 0.6 };
            there = (there + if stays { step } else { -step }).clamp(0., 1.);
            if !stays && there <= 0. {
                film = None
            }
            if let Some(f) = &mut film {
                f.go(light)
            }
            let shown = there * there * (3. - 2. * there);
            let moves = s.playing && !s.still || fade < 1. || film.is_some() && there < 1.;
            let (mut seen, mut failed) = (false, false);
            screens.retain_mut(|screen| {
                if covered(&screen.area) {
                    return true;
                }
                seen = true;
                let first = screen.drawn.is_none();
                let gone = screen.drawn.map_or(0., |at| (now - at).as_secs_f32());
                let shot = Shot { scene: &s, art: &art, old: old.as_ref(), film: film.as_ref().map(|f| (f, shown)), fade, light, dt: gone };
                if screen.paint.as_mut().is_none_or(|p| p.draw(&shot).is_err()) {
                    // The graphics card was changed or reset.
                    looked = None;
                    failed = true;
                    return false;
                }
                screen.drawn = Some(now);
                if first {
                    let _ = ShowWindow(screen.hwnd, SW_SHOWNOACTIVATE);
                }
                true
            });
            if fade >= 1. {
                old = None
            }
            pace.rest(Duration::from_micros(match (seen, moves) {
                _ if failed => 1_000_000,
                (true, true) => 1_000_000u64.checked_div(s.fps).unwrap_or(0),
                (true, false) => 250_000,
                // Nobody sees it.
                _ => 400_000,
            }));
        }
        screens.clear();
        if let Some(p) = place {
            let _ = RedrawWindow(Some(p.parent), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::*;

    fn song(lines: Vec<SungLine>) -> Scene {
        Scene {
            uri: "spotify:track:a".into(),
            title: "Gece Yolculuğu".into(),
            artist: "Nethify".into(),
            art: None,
            duration: 180_000,
            position: 9000,
            at: Instant::now(),
            playing: false,
            speed: 1.,
            lines: Arc::new(lines),
            still: true,
            fps: 60,
            gone: None,
        }
    }
    #[test]
    fn a_video_goes_round_with_the_music() {
        let plain = |y: u8| Arc::new([vec![y; CLIP.0 * CLIP.1], vec![128; CLIP.0 * CLIP.1 / 2]].concat());
        let mut f = Film::new(1, String::new(), Arc::new(vec![plain(16), plain(235), plain(126)]), 10.);
        assert_eq!((f.at, &f.pixels[..4]), (0, &[0, 0, 0, 255][..]));
        let mut at = |pictures: f32| {
            f.go(10. + pictures / worker::FPS as f32);
            (f.at, f.pixels[0])
        };
        assert_eq!([at(1.5), at(2.5), at(3.5)], [(1, 255), (2, 128), (0, 0)]);
    }
    #[test]
    fn it_keeps_sixty_pictures_a_second() {
        // The machine may be busy with other tests, so the best of some tries counts.
        let best = (0..5).map(|_| {
            let mut pace = Pace::new();
            let start = Instant::now();
            for _ in 0..30 {
                // A picture takes a while itself.
                std::thread::sleep(Duration::from_micros(500));
                unsafe { pace.rest(Duration::from_micros(1_000_000 / 60)) };
            }
            30. / start.elapsed().as_secs_f32()
        });
        let best = best.fold(0f32, f32::max);
        assert!((55. ..62.).contains(&best), "{best} a second")
    }
    /// A window of our own stands for the desktop.
    #[test]
    fn it_opens_inside_of_a_window_and_is_drawn() {
        // Windows of one thread can wait for each other forever, so that has an end here.
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            open_draw_and_close();
            let _ = tx.send(());
        });
        if let Err(e) = rx.recv_timeout(Duration::from_secs(20)) {
            panic!("{e}, last at line {}", STEP.load(Ordering::Relaxed))
        }
    }
    fn open_draw_and_close() {
        unsafe {
            let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            step(line!());
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            step(line!());
            let parent = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP, 0, 0, 640, 360, None, None, None, None).unwrap();
            step(line!());
            let icons = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_CHILD, 0, 0, 640, 360, Some(parent), None, None, None).unwrap();
            let all = RECT { left: 0, top: 0, right: 640, bottom: 360 };
            for under in [None, Some(icons)] {
                step(line!());
                let mut screen = Screen::new(&d2, &write, Place { parent, under }, all).unwrap();
                let (scene, art) = (song(vec![SungLine { from: 0, until: 20_000, words: "a".into() }]), art_of(0, None));
                step(line!());
                screen.paint.as_mut().unwrap().draw(&Shot { scene: &scene, art: &art, old: None, film: None, fade: 1., light: 0., dt: 0. }).unwrap();
                step(line!());
                if under.is_some() {
                    assert_eq!(GetWindow(icons, GW_HWNDNEXT).unwrap(), screen.hwnd, "right below the icons");
                }
                let hwnd = screen.hwnd;
                step(line!());
                let (many, last) = Pace::new().rest(Duration::from_millis(100));
                assert!(many < 100, "message {last:#x} came {many} times");
                step(line!());
                drop(screen);
                step(line!());
                assert!(!IsWindow(Some(hwnd)).as_bool());
            }
            step(line!());
            let _ = DestroyWindow(parent);
        }
    }
    /// Everything but the desktop itself: with and without lyrics, and with moved light.
    #[test]
    fn the_picture_has_cover_lyrics_and_moving_light() {
        const W: i32 = 1280;
        const H: i32 = 720;
        let words = ["Şehrin ışıkları söner", "Yollar uzar gecede", "Bir şarkı kalır bizden geriye, uzun mu uzun bir satırda", "", "Rüzgâr taşır sesimi", "Sabaha kadar"];
        let lines: Vec<_> = words.iter().enumerate().map(|(n, w)| SungLine { from: n as u64 * 4000, until: n as u64 * 4000 + 4000, words: (*w).into() }).collect();
        let picture = image::RgbImage::from_fn(COVER, COVER, |x, y| {
            let sun = (x as f32 - 400.).hypot(y as f32 - 220.) < 110.;
            image::Rgb(if sun { [250, 210, 150] } else if y < 330 { [200, 90 + (y / 6) as u8, 80] } else { [20, 50, 110 + (x / 10) as u8] })
        });
        let art = art_of(1, Some(picture));
        unsafe {
            let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: W, biHeight: -H, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let dc = CreateCompatibleDC(None);
            let before = SelectObject(dc, bitmap.into());
            let target = d2.CreateDCRenderTarget(&properties()).unwrap();
            let all = RECT { left: 0, top: 0, right: W, bottom: H };
            let mut shots = Vec::new();
            // Its second picture is red.
            let gray = vec![128; CLIP.0 * CLIP.1 * 3 / 2];
            let mut red = vec![63; CLIP.0 * CLIP.1];
            red.extend([102, 240].repeat(CLIP.0 * CLIP.1 / 4));
            let mut film = Film::new(1, "spotify:track:a".into(), Arc::new(vec![Arc::new(gray), Arc::new(red)]), 0.);
            film.go(1.5 / worker::FPS as f32);
            for (n, (lines, light, video)) in [(lines.clone(), 3., 0.), (lines, 9., 0.), (vec![], 3., 0.), (vec![], 3., 1.)].into_iter().enumerate() {
                target.BindDC(dc, &all).unwrap();
                let mut paint = Paint::new(target.cast().unwrap(), write.clone(), W as f32, H as f32);
                let scene = song(lines);
                paint.draw(&Shot { scene: &scene, art: &art, old: None, film: (video > 0.).then_some((&film, video)), fade: 1., light, dt: 0.03 }).unwrap();
                let _ = GdiFlush();
                let data = std::slice::from_raw_parts(bits as *const u8, (W * H * 4) as usize).to_vec();
                if let Some(dir) = std::env::var_os("NETHIFY_WALLPAPER") {
                    image::RgbImage::from_fn(W as u32, H as u32, |x, y| {
                        let i = (y * W as u32 + x) as usize * 4;
                        image::Rgb([data[i + 2], data[i + 1], data[i]])
                    })
                    .save(std::path::Path::new(&dir).join(format!("wallpaper-{n}.png")))
                    .unwrap()
                }
                shots.push(data)
            }
            let white = |d: &[u8], from: i32, to: i32| d.chunks_exact(4).enumerate().filter(|(i, p)| (from..to).contains(&(*i as i32 % W)) && p[..3].iter().all(|c| *c > 235)).count();
            assert!(white(&shots[0], W * 54 / 100, W) > 200, "the line that is sung");
            assert_eq!(white(&shots[2], W * 80 / 100, W), 0, "nothing is beside the cover without lyrics");
            assert!(shots[0] != shots[1], "the light moves");
            // Above where the cover ends, in the middle.
            let up = |d: &[u8]| {
                let i = ((H / 2 - 41 - 180) * W + W / 2) as usize * 4;
                [d[i + 2], d[i + 1], d[i]]
            };
            assert!(up(&shots[3])[0] > 245 && up(&shots[3])[1] < 10, "the video is there and higher than the cover: {:?}", up(&shots[3]));
            assert!(up(&shots[2])[0] < 245, "only with a video");
            SelectObject(dc, before);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bitmap.into());
        }
    }
}
