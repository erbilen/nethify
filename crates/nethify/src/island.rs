//! Non-activating Windows now-playing card. Only the UI thread dispatches playback.
use super::{
    cover_cache, duck, media,
    tray::{self, Command},
    verse::SungLine,
    Desk,
};
use std::{
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, POINT, RECT, SIZE},
        Graphics::Gdi::*,
        UI::{
            HiDpi::GetDpiForWindow,
            Shell::{SHQueryUserNotificationState, QUNS_ACCEPTS_NOTIFICATIONS},
            WindowsAndMessaging::*,
        },
    },
};
const W: i32 = 408;
const H: i32 = 218;
const CARD_SCALE: f32 = 0.5;
pub const SIZES: [u16; 4] = [100, 110, 125, 150];

pub fn size_index(saved: Option<u16>) -> usize {
    SIZES.iter().position(|&size| Some(size) == saved).unwrap_or(0)
}

fn card_scale(dpi: u32, size: usize) -> f32 {
    (dpi as f32 / 96.).clamp(1., 3.) * CARD_SCALE * SIZES[size] as f32 / 100.
}
const BAR_LEFT: f32 = 98.;
const BAR_WIDTH: f32 = 212.;
fn over_bar(x: f32, y: f32) -> bool {
    (BAR_LEFT - 6. ..=BAR_LEFT + BAR_WIDTH + 6.).contains(&x) && (101. ..=135.).contains(&y)
}
#[derive(Default)]
struct State {
    uri: String,
    changes: Option<mpsc::Sender<Song>>,
    missing: Option<Instant>,
    generation: u64,
    enabled: bool,
    size: usize,
    pinned: bool,
    playing: bool,
    position: u64,
    updated: Option<Instant>,
    lines: Arc<Vec<SungLine>>,
}
static STATE: std::sync::LazyLock<Mutex<State>> = std::sync::LazyLock::new(Default::default);
struct Song {
    title: String,
    artist: String,
    duration: u64,
    art: Option<String>,
    reduce: bool,
    size: usize,
    pinned: bool,
    generation: u64,
}
/// The line at this moment of the song.
fn line_at(lines: &[SungLine], ms: u64) -> Option<&SungLine> {
    let n = lines.partition_point(|l| l.from <= ms).checked_sub(1)?;
    lines.get(n).filter(|l| ms < l.until && !l.words.is_empty())
}
/// A line in the small card.
#[derive(Clone, Copy)]
struct Verse<'a> {
    line: &'a SungLine,
    ms: u64,
}
/// One step of a motion that takes `seconds`, towards 1 if `on`.
fn step(at: f32, on: bool, dt: f32, seconds: f32, reduce: bool) -> f32 {
    match (reduce, on) {
        (true, _) => on as u8 as f32,
        (_, true) => (at + dt / seconds).min(1.),
        _ => (at - dt / seconds).max(0.),
    }
}
fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
pub fn sync(d: &Desk, lines: Arc<Vec<SungLine>>) {
    let a = &d.audio;
    let mut s = STATE.lock().unwrap();
    let Some(t) = a
        .now_playing
        .as_ref()
        .filter(|_| d.extra.island && (a.playing || a.paused))
    else {
        // Loading the next track can temporarily clear now_playing.
        if d.extra.island
            && s.enabled
            && (a.audio_loading
                || s.missing.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(6))
        {
            s.playing = false;
            return;
        }
        s.changes = None;
        if s.enabled {
            s.enabled = false;
            s.generation += 1;
        }
        return;
    };
    s.missing = None;
    s.lines = lines;
    let playing = a.is_playing();
    if s.position != a.position_ms || s.playing != playing || s.uri != t.uri {
        s.position = a.position_ms;
        s.updated = Some(Instant::now());
        s.playing = playing;
    }
    let pinned = d.extra.island_pinned;
    let size = size_index(d.extra.island_size);
    if s.pinned != pinned || s.size != size {
        s.size = size;
        s.pinned = pinned;
        s.changes = None;
        s.enabled = false;
        s.generation += 1;
    }
    if (!playing && !pinned) || (s.enabled && s.uri == t.uri) {
        return;
    }
    s.enabled = true;
    s.uri = t.uri.clone();
    s.generation += 1;
    let song = Song {
        title: t.title.clone(),
        artist: t.artist_names.clone(),
        duration: if a.duration_ms > 0 {
            a.duration_ms
        } else {
            t.duration_ms
        },
        art: t.art.pick(300),
        reduce: d.extra.reduce,
        size,
        pinned,
        generation: s.generation,
    };
    // Keep the existing HWND, hover state and animation when skipping.
    let song = if let Some(changes) = &s.changes {
        match changes.send(song) {
            Ok(()) => return,
            Err(err) => err.0,
        }
    } else {
        song
    };
    let (tx, rx) = mpsc::channel();
    s.changes = Some(tx);
    std::thread::spawn(move || unsafe { show(song, rx) });
}

fn cover(url: &str) -> Option<image::RgbImage> {
    let data =
        cover_cache::load(url).or_else(|| media::fetch_art_bytes(&media::art_client()?, url))?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    Some(
        reader
            .decode()
            .ok()?
            .resize_to_fill(160, 160, image::imageops::FilterType::Triangle)
            .to_rgb8(),
    )
}

fn button(x: i32, y: i32) -> Option<Command> {
    if !(142..198).contains(&y) {
        return None;
    }
    match x {
        86..=145 => Some(Command::Previous),
        174..=233 => Some(Command::Toggle),
        262..=321 => Some(Command::Next),
        _ => None,
    }
}

pub fn current(generation: u64) -> bool {
    STATE.lock().unwrap().generation == generation
}
pub fn stop() {
    let mut state = STATE.lock().unwrap();
    state.generation += 1;
    state.enabled = false;
    state.changes = None;
    state.lines = Default::default();
}
fn seek_ms(x: f32, duration: u64) -> u64 {
    (((x - BAR_LEFT) / BAR_WIDTH).clamp(0., 1.) * duration as f32).round() as u64
}
struct Cover {
    art: Option<image::RgbImage>,
    loading: Option<mpsc::Receiver<image::RgbImage>>,
}
impl Cover {
    fn start(url: Option<String>) -> Self {
        let loading = url.map(|url| {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                if let Some(pic) = cover(&url) {
                    let _ = tx.send(pic);
                }
            });
            rx
        });
        Self { art: None, loading }
    }
}
unsafe fn show(mut song: Song, changes: mpsc::Receiver<Song>) {
    let mut cover = Cover::start(song.art.clone());
    loop {
        {
            let state = STATE.lock().unwrap();
            if state.generation != song.generation {
                let Some(next) = changes
                    .try_iter()
                    .last()
                    .filter(|s| s.generation == state.generation)
                else {
                    return;
                };
                drop(state);
                song = next;
                cover = Cover::start(song.art.clone());
            }
        }
        unsafe {
            display(&mut song, &changes, &mut cover);
        }
        if !song.pinned {
            return;
        }
        std::thread::sleep(Duration::from_millis(180));
    }
}
unsafe fn display(song: &mut Song, changes: &mpsc::Receiver<Song>, cover: &mut Cover) {
    unsafe {
        let front = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(front, Some(&mut pid));
        if pid != std::process::id()
            && !duck::windows_audio::program(pid).is_some_and(|n| allowed(&n))
        {
            return;
        }
        if SHQueryUserNotificationState().ok() != Some(QUNS_ACCEPTS_NOTIFICATIONS) {
            return;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(
            MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST),
            &mut info,
        )
        .as_bool()
        {
            return;
        }
        let area = info.rcWork;
        let scale = card_scale(GetDpiForWindow(front), song.size);
        let Some(mut canvas) = Canvas::new(scale) else {
            return;
        };
        let x = (area.left + area.right - canvas.size.cx) / 2;
        let mut y = area.top;
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            w!("STATIC"),
            None,
            WS_POPUP | WINDOW_STYLE(0x100),
            x,
            y,
            canvas.size.cx,
            canvas.size.cy,
            None,
            None,
            None,
            None,
        ) else {
            return;
        };
        let start = Instant::now();
        let mut deadline = start + Duration::from_secs(5);
        let mut seek_preview: Option<(u64, Instant)> = None;
        let mut next_frame = start;
        let mut msg = MSG::default();
        let mut down = None;
        let mut last_hover = None;
        let mut first = true;
        let mut drag = None;
        let mut expanded_until = start;
        let mut phase = if song.pinned { 0_f32 } else { 1. };
        // How far the small card is open for a line, and for its translation.
        let (mut wide, mut tall) = (0_f32, 0_f32);
        let mut sung = None;
        let mut previous = start;
        let mut last_y = i32::MIN;
        let mut last_playing = false;
        let mut last_alpha = 0;
        while GetForegroundWindow() == front
            && SHQueryUserNotificationState().ok() == Some(QUNS_ACCEPTS_NOTIFICATIONS)
        {
            let (playing, position, lines) = {
                let s = STATE.lock().unwrap();
                if s.generation != song.generation {
                    let Some(next) = changes.try_iter().last() else {
                        break;
                    };
                    if next.generation != s.generation {
                        break;
                    }
                    *song = next;
                    seek_preview = None;
                    *cover = Cover::start(song.art.clone());
                    canvas.base.clear();
                    if drag.take().is_some() {
                        let _ = ReleaseCapture();
                    }
                    down = None;
                    next_frame = Instant::now();
                    deadline = next_frame + Duration::from_secs(5);
                }
                let elapsed = if s.playing {
                    s.updated.map_or(0, |t| t.elapsed().as_millis() as u64)
                } else {
                    0
                };
                (s.playing, (s.position + elapsed).min(song.duration), s.lines.clone())
            };
            let now = Instant::now();
            let mut pt = POINT::default();
            let inside = GetCursorPos(&mut pt).is_ok() && WindowFromPoint(pt) == hwnd;
            if seek_preview.is_some_and(|(ms, until)| now >= until || ms.abs_diff(position) < 500) {
                seek_preview = None;
            }
            if inside || drag.is_some() {
                expanded_until = now + Duration::from_millis(280)
            }
            let old_phase = phase;
            let compact = song.pinned && now >= expanded_until;
            let dt = (now - previous).as_secs_f32();
            previous = now;
            phase = if song.reduce {
                if compact {
                    0.
                } else {
                    1.
                }
            } else if compact {
                (phase - dt / 0.30).max(0.)
            } else {
                (phase + dt / 0.36).min(1.)
            };
            let line = line_at(&lines, position).filter(|_| song.pinned);
            let old_shape = (wide, tall);
            wide = step(wide, line.is_some(), dt, 0.30, song.reduce);
            tall = step(tall, line.is_some_and(|l| !l.below.is_empty()), dt, 0.24, song.reduce);
            let from = line.map(|l| l.from);
            if old_phase != phase || old_shape != (wide, tall) || sung != from {
                sung = from;
                next_frame = now;
            }
            let expanded = phase >= 0.95;
            let hit = |x: i32, y: i32| {
                if !expanded {
                    None
                } else {
                    button((x as f32 / scale) as i32, (y as f32 / scale) as i32)
                }
            };
            let hover = if inside {
                deadline = deadline.max(now + Duration::from_millis(1500));
                hit(pt.x - x, pt.y - y)
            } else {
                down = None;
                None
            };
            if song.pinned || drag.is_some() {
                deadline = now + Duration::from_secs(5);
            }
            if now >= deadline {
                break;
            }
            while PeekMessageW(&mut msg, Some(hwnd), 0, 0, PM_REMOVE).as_bool() {
                let target = hit(
                    msg.lParam.0 as i16 as i32,
                    (msg.lParam.0 >> 16) as i16 as i32,
                );
                match msg.message {
                    WM_LBUTTONDOWN => {
                        let mx = msg.lParam.0 as i16 as f32 / scale;
                        let my = (msg.lParam.0 >> 16) as i16 as f32 / scale;
                        if expanded && song.duration > 0 && over_bar(mx, my) {
                            SetCapture(hwnd);
                            drag = Some(seek_ms(mx, song.duration));
                            next_frame = now;
                        } else {
                            down = target
                        }
                    }
                    WM_MOUSEMOVE if drag.is_some() => {
                        drag = Some(seek_ms(msg.lParam.0 as i16 as f32 / scale, song.duration));
                        next_frame = now;
                    }
                    WM_CAPTURECHANGED => drag = None,
                    WM_LBUTTONUP if drag.is_some() => {
                        let ms = seek_ms(msg.lParam.0 as i16 as f32 / scale, song.duration);
                        drag = None;
                        let _ = ReleaseCapture();
                        tray::island_command(Command::IslandSeek(song.generation, ms));
                        seek_preview = Some((ms, now + Duration::from_millis(750)));
                        next_frame = now;
                    }
                    WM_LBUTTONUP => {
                        if let Some(cmd) = down.take().filter(|c| Some(*c) == target && inside) {
                            tray::island_command(cmd);
                            deadline = now + Duration::from_secs(4);
                        }
                    }
                    WM_SETCURSOR
                        if hover.is_some()
                            || (expanded
                                && inside
                                && song.duration > 0
                                && over_bar(
                                    (pt.x - x) as f32 / scale,
                                    (pt.y - y) as f32 / scale,
                                )) =>
                    {
                        if let Ok(cursor) = LoadCursorW(None, IDC_HAND) {
                            SetCursor(Some(cursor));
                        }
                    }
                    _ => {
                        DispatchMessageW(&msg);
                    }
                }
            }
            if let Some(pic) = cover.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
                cover.art = Some(pic);
                cover.loading = None;
                next_frame = now
            }
            let age = (now - start).as_secs_f32();
            let enter = if song.reduce {
                1.
            } else {
                1. - (1. - age / 0.38).clamp(0., 1.).powi(3)
            };
            let height = if song.pinned { 68. } else { H as f32 };
            y = area.top + ((6. - (1. - enter) * (height + 6.)) * scale).round() as i32;
            let alpha = if song.reduce {
                255
            } else {
                (255. * (age.min((deadline - now).as_secs_f32()) / 0.22).min(1.)) as u8
            };
            let redraw =
                first || now >= next_frame || hover != last_hover || playing != last_playing;
            if redraw {
                canvas.expansion = smooth(phase);
                (canvas.wide, canvas.tall) = (smooth(wide), smooth(tall));
                if old_phase != phase || old_shape != (wide, tall) {
                    canvas.base.clear();
                }
                let moves = canvas.render(
                    song,
                    cover.art.as_ref(),
                    drag.or(seek_preview.map(|(ms, _)| ms)).unwrap_or(position),
                    playing,
                    hover,
                    age,
                    line.map(|line| Verse { line, ms: position }),
                );
                last_hover = hover;
                last_playing = playing;
                next_frame =
                    now + Duration::from_millis(match (playing && !song.reduce, moves) {
                        (true, true) => 33,
                        (true, false) => 100,
                        _ => 500,
                    });
            }
            if redraw || alpha != last_alpha || y != last_y {
                last_y = y;
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: alpha,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                if UpdateLayeredWindow(
                    hwnd,
                    None,
                    Some(&POINT { x, y }),
                    Some(&canvas.size),
                    Some(canvas.dc),
                    Some(&POINT::default()),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
                .is_err()
                {
                    break;
                }
                last_alpha = alpha;
            }
            if first {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                first = false;
            }
            let settled = [wide, tall].iter().all(|t| *t == 0. || *t == 1.);
            let idle = compact && phase == 0. && age > 0.4 && settled && next_frame > now + Duration::from_millis(40);
            std::thread::sleep(Duration::from_millis(if idle { 45 } else { 16 }));
        }
        let _ = DestroyWindow(hwnd);
    }
}

// Top-down BGRA DIB. UpdateLayeredWindow expects premultiplied alpha.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    size: SIZE,
    scale: f32,
    base: Vec<u32>,
    with_art: bool,
    expansion: f32,
    /// From 0 to 1, how far the small card is open for a line and for a second one below it.
    wide: f32,
    tall: f32,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let dx = x.abs() - w + r;
    let dy = y.abs() - h + r;
    (dx.max(0.).powi(2) + dy.max(0.).powi(2)).sqrt() + dx.max(dy).min(0.) - r
}
fn pixel(rgb: [f32; 3], alpha: f32) -> u32 {
    let [r, g, b] = rgb.map(|c| (c * alpha) as u8);
    u32::from_le_bytes([b, g, r, (alpha * 255.) as u8])
}
fn time(ms: u64) -> String {
    format!("{}:{:02}", ms / 60000, ms / 1000 % 60)
}
impl Canvas {
    fn new(scale: f32) -> Option<Self> {
        unsafe {
            let size = SIZE {
                cx: (W as f32 * scale) as i32,
                cy: (H as f32 * scale) as i32,
            };
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.cx,
                    biHeight: -size.cy,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                let _ = DeleteObject(bitmap.into());
                return None;
            }
            let old = SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            Some(Self {
                dc,
                bitmap,
                old,
                bits: bits.cast(),
                size,
                scale,
                base: Vec::new(),
                with_art: false,
                expansion: 1.,
                wide: 0.,
                tall: 0.,
            })
        }
    }
    fn text(&self, s: &str, rect: [i32; 4], size: f32, bold: bool, color: u32, right: bool) {
        let [left, top, right_edge, bottom] = rect.map(|v| (v as f32 * self.scale) as i32);
        let mut bounds = RECT {
            left,
            top,
            right: right_edge,
            bottom,
        };
        let mut line: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let font = CreateFontW(
                -(size * self.scale).round() as i32,
                0,
                0,
                0,
                if bold { 650 } else { 450 },
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let old = SelectObject(self.dc, font.into());
            SetTextColor(self.dc, COLORREF(color));
            DrawTextW(
                self.dc,
                &mut line,
                &mut bounds,
                DT_VCENTER
                    | DT_SINGLELINE
                    | DT_END_ELLIPSIS
                    | DT_NOPREFIX
                    | if right { DT_RIGHT } else { DT_LEFT },
            );
            SelectObject(self.dc, old);
            let _ = DeleteObject(font.into());
        }
    }
    /// Half the width and half the height of the card.
    fn half(&self) -> (f32, f32) {
        let k = self.expansion;
        (85. + 111. * (k + (1. - k) * self.wide), 25. + 74. * k + 10. * self.tall * (1. - k))
    }
    /// A line of the lyrics. One that is too long moves along while it is sung, unless it is to be `still`.
    /// Tells whether it moves now.
    fn sung(&self, s: &str, rect: [f32; 4], size: f32, bold: bool, shade: u8, part: f32, still: bool) -> bool {
        let [left, top, right, bottom] = rect.map(|v| (v * self.scale).round() as i32);
        let rtl = s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| ('\u{590}'..='\u{8ff}').contains(&c));
        let mut words: Vec<u16> = s.encode_utf16().collect();
        let style = DT_SINGLELINE | DT_NOPREFIX | if rtl { DT_RTLREADING } else { DT_LEFT };
        unsafe {
            let saved = SaveDC(self.dc);
            let font = CreateFontW(-(size * self.scale).round() as i32, 0, 0, 0, if bold { 650 } else { 450 }, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
            SelectObject(self.dc, font.into());
            SetTextColor(self.dc, COLORREF(u32::from_le_bytes([shade, shade, shade, 0])));
            let mut all = RECT::default();
            DrawTextW(self.dc, &mut words, &mut all, style | DT_CALCRECT);
            let over = all.right - all.left - (right - left);
            let mut place = RECT { left, top, right, bottom };
            let mut style = style | DT_VCENTER;
            if over <= 0 || still {
                style |= DT_END_ELLIPSIS;
                if rtl {
                    style |= DT_RIGHT
                }
            } else {
                IntersectClipRect(self.dc, left, top, right, bottom);
                // It rests at its beginning and at its end.
                let gone = (over as f32 * smooth(((part - 0.15) / 0.65).clamp(0., 1.))).round() as i32;
                place.left = left - if rtl { over - gone } else { gone };
                place.right = place.left + all.right - all.left
            }
            DrawTextW(self.dc, &mut words, &mut place, style);
            let _ = RestoreDC(self.dc, saved);
            let _ = DeleteObject(font.into());
            over > 0 && !still && (0.1..0.85).contains(&part)
        }
    }
    fn background(&mut self, art: Option<&image::RgbImage>) {
        let tint = art
            .map(|pic| {
                image::imageops::resize(pic, 1, 1, image::imageops::FilterType::Triangle)
                    .get_pixel(0, 0)
                    .0
            })
            .unwrap_or([115, 93, 185]);
        self.base.clear();
        let k = self.expansion;
        let (half_w, half_h) = self.half();
        let cx = 230. - half_w + 33. * k;
        let cy = 32. + 28. * k + 10. * self.tall * (1. - k);
        let side = 17. + 18. * k;
        for j in 0..self.size.cy {
            for i in 0..self.size.cx {
                let x = (i as f32 + 0.5) / self.scale;
                let y = (j as f32 + 0.5) / self.scale;
                if y > 14. + 2. * half_h || (x - 204.).abs() > half_w + 7. {
                    self.base.push(0);
                    continue;
                }
                let d = rounded(x - 204., y - (7. + half_h), half_w, half_h, 25. + 23. * k);
                let edge = (0.5 - d * self.scale).clamp(0., 1.);
                let shadow = 0.22 * (1. - d.max(0.) / 7.).max(0.).powi(2);
                let shine = (1. - y / 202.).max(0.);
                let glow = (1. - ((x - 55.) / 290.).powi(2) - ((y - 36.) / 190.).powi(2))
                    .max(0.)
                    .powi(2);
                let rim = (1. - (d + 0.85).abs()).max(0.) * (38. + 94. * shine.powi(4));
                let mut rgb = tint
                    .map(|c| 10. + 14. * shine.powi(3) + rim + c as f32 * (0.045 + 0.31 * glow));
                let mut alpha = 0.89 + 0.05 * shine;
                let mask = (0.5 - rounded(x - cx, y - cy, side, side, 8. + 6. * k) * self.scale)
                    .clamp(0., 1.);
                if mask > 0. {
                    let cover = if let Some(pic) = art {
                        pic.get_pixel(
                            ((x - cx + side) * 80. / side).clamp(0., 159.) as u32,
                            ((y - cy + side) * 80. / side).clamp(0., 159.) as u32,
                        )
                        .0
                        .map(f32::from)
                    } else {
                        [76., 66., 103.]
                    };
                    for k in 0..3 {
                        rgb[k] += (cover[k] - rgb[k]) * mask
                    }
                    alpha += (1. - alpha) * mask;
                }
                self.base.push(if edge == 0. {
                    pixel([0.; 3], shadow)
                } else {
                    pixel(rgb, alpha * edge)
                });
            }
        }
        self.with_art = art.is_some();
    }
    /// Tells whether the words move, so that the next picture is wanted soon.
    fn render(
        &mut self,
        song: &Song,
        art: Option<&image::RgbImage>,
        position: u64,
        playing: bool,
        hover: Option<Command>,
        age: f32,
        verse: Option<Verse>,
    ) -> bool {
        let mut moves = false;
        if self.base.is_empty() || self.with_art != art.is_some() {
            self.background(art)
        }
        let width = self.size.cx as usize;
        let scale = self.scale;
        unsafe { std::ptr::copy_nonoverlapping(self.base.as_ptr(), self.bits, self.base.len()) }
        let k = self.expansion;
        // Anchor the timeline and buttons to the moving edge of the glass.
        let reveal = ((k - 0.64) / 0.36).clamp(0., 1.);
        let inset = 111. * (1. - k);
        let lift = 148. * (1. - k);
        let bar_y = 118. - lift * 0.58;
        let controls_y = 170. - lift;
        let offset = inset.round() as i32;
        let line = bar_y.round() as i32;
        let (half_w, half_h) = self.half();
        // How far the small card reaches further than without a line.
        let more = half_w - 85. - 111. * k;
        let lower = half_h - 25. - 74. * k;
        if k < 0.3 && art.is_none() {
            let (x, y) = (more.round() as i32, lower.round() as i32);
            self.text("♫", [136 - x, 14 + y, 163 - x, 50 + y], 21., true, 0xffffff, false);
        }
        if let Some(Verse { line, ms }) = verse.filter(|_| k < 0.3 && self.wide > 0.6) {
            let since = ms.saturating_sub(line.from) as f32;
            let part = since / line.until.saturating_sub(line.from).max(1) as f32;
            // It rises to its place and lights up.
            let come = if song.reduce { 1. } else { smooth((since / 220.).min(1.)) };
            let seen = come * (1. - k / 0.3) * ((self.wide - 0.6) / 0.4).min(1.);
            let shade = |full: f32| (64. + (full - 64.) * seen) as u8;
            let (left, right, y) = (258. - half_w, 146. + half_w, 7. + half_h + (1. - come) * 5.);
            let up = 13. * self.tall;
            moves = since < 260. && !song.reduce;
            moves |= self.sung(&line.words, [left, y - up - 16., right, y - up + 16.], 22., true, shade(255.), part, song.reduce);
            if !line.below.is_empty() && self.tall > 0.6 {
                moves |= self.sung(&line.below, [left, y + 2., right, y + 28.], 17., false, shade(200.), part, song.reduce);
            }
        }
        if reveal > 0. {
            self.text(
                &song.title,
                [119 + offset / 2, 27, 330 - offset, 60],
                25.,
                true,
                0xffffff,
                false,
            );
            self.text(
                &song.artist,
                [120 + offset / 2, 59, 330 - offset, 87],
                21.,
                false,
                0xcac6c4,
                false,
            );
            if art.is_none() {
                self.text("♫", [53, 32, 99, 89], 31., true, 0xffffff, false)
            }
            self.text(
                &time(position),
                [30 + offset, line - 13, 94 + offset, line + 13],
                18.,
                true,
                0xcac6c4,
                false,
            );
            self.text(
                &format!("-{}", time(song.duration.saturating_sub(position))),
                [314 - offset, line - 13, 378 - offset, line + 13],
                18.,
                true,
                0xcac6c4,
                true,
            );
        }
        // GDI clears alpha on glyphs. Restore it before compositing the controls.
        unsafe {
            let _ = GdiFlush();
        }
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits, self.base.len()) };
        for (p, b) in pixels.iter_mut().zip(&self.base) {
            if *p != *b {
                *p |= 0xff000000
            }
        }
        let progress = position as f32 / song.duration.max(1) as f32;
        let mut paint =
            |cx: f32, cy: f32, w: f32, h: f32, opacity: f32, dist: &dyn Fn(f32, f32) -> f32| {
                for j in ((cy - h - 1.) * scale) as usize..((cy + h + 1.) * scale).ceil() as usize {
                    for i in
                        ((cx - w - 1.) * scale) as usize..((cx + w + 1.) * scale).ceil() as usize
                    {
                        let a = opacity
                            * (0.5
                                - scale
                                    * dist(
                                        (i as f32 + 0.5) / scale - cx,
                                        (j as f32 + 0.5) / scale - cy,
                                    ))
                            .clamp(0., 1.);
                        if a > 0. {
                            let p = &mut pixels[j * width + i];
                            *p = u32::from_le_bytes(
                                p.to_le_bytes()
                                    .map(|v| (v as f32 + (255 - v) as f32 * a) as u8),
                            );
                        }
                    }
                }
            };
        let mut pill = |x, y, w, h, r, a| paint(x, y, w, h, a, &|u, v| rounded(u, v, w, h, r));
        if reveal > 0. {
            let half = BAR_WIDTH / 2. - inset;
            pill(204., bar_y, half, 3., 3., 0.2);
            let fill = (half * progress).max(3.);
            pill(204. - half + fill, bar_y, fill, 3., 3., 0.9);
        }
        for n in 0..5 {
            let pulse = if playing && !song.reduce {
                (age * 7. + n as f32 * 2.).sin() * 3.
            } else {
                0.
            };
            let height = if playing {
                [6., 11., 15., 10., 6.][n] + pulse
            } else {
                2.
            };
            pill(
                243. + 102. * k + more + 6. * n as f32,
                32. + 28. * k + lower,
                1.8,
                height * (0.75 + 0.25 * k),
                1.8,
                0.75,
            );
        }
        if reveal == 0. {
            return moves;
        }
        if let Some(c) = hover {
            pill(
                match c {
                    Command::Previous => 116.,
                    Command::Next => 292.,
                    _ => 204.,
                },
                controls_y,
                26.,
                26.,
                26.,
                0.14,
            )
        }
        if playing {
            for x in [197., 211.] {
                pill(x, controls_y, 4.6, 15., 2.4, 1.)
            }
        }
        let mut triangle = |x, dir: f32, size: f32| {
            paint(x, controls_y, size, size, 1., &|u, v| {
                (-u * dir - size * 0.72).max((v.abs() + 0.62 * u * dir - size * 0.55) * 0.85) - 1.
            })
        };
        for dir in [-1., 1.] {
            for dx in [-7., 7.] {
                triangle(204. + (88. - inset * 0.5) * dir + dx, dir, 10.)
            }
        }
        if !playing {
            triangle(206., 1., 15.)
        }
        if reveal < 1. {
            for (p, b) in pixels.iter_mut().zip(&self.base) {
                if p != b {
                    let a = p.to_le_bytes();
                    let old = b.to_le_bytes();
                    *p = u32::from_le_bytes(std::array::from_fn(|i| {
                        (old[i] as f32 + (a[i] as f32 - old[i] as f32) * reveal) as u8
                    }));
                }
            }
        }
        moves
    }
}

#[test]
fn size_preserves_previous_default_and_respects_dpi() {
    assert_eq!(card_scale(96, size_index(None)), CARD_SCALE);
    assert_eq!(size_index(Some(999)), 0);
    for (i, percent) in SIZES.into_iter().enumerate() {
        assert_eq!(size_index(Some(percent)), i);
        assert_eq!(card_scale(192, i), percent as f32 / 100.);
    }
}

#[test]
fn playback_targets() {
    assert_eq!(button(116, 170), Some(Command::Previous));
    assert_eq!(button(204, 170), Some(Command::Toggle));
    assert_eq!(button(292, 170), Some(Command::Next));
    assert_eq!(button(204, 118), None);
    assert_eq!(seek_ms(204., 120000), 60000);
    assert!(over_bar(204., 118.));
    assert!(!over_bar(204., 170.));
    assert_eq!(seek_ms(BAR_LEFT + BAR_WIDTH * 0.75, 120000), 90000);
    assert_eq!(seek_ms(50., 120000), 0);
    assert_eq!(seek_ms(380., 120000), 120000);
    assert_eq!(time(121000), "2:01");
}
#[test]
fn render_card() {
    let song = Song {
        title: "Talk".into(),
        artist: "Yeat".into(),
        duration: 173000,
        art: None,
        reduce: false,
        size: 0,
        pinned: false,
        generation: 0,
    };
    let source = match std::env::var("NETHIFY_ISLAND_SAMPLE") {
        Ok(sample) => {
            let (path, bounds) = sample.split_once('|').unwrap();
            let [x, y, w, h]: [u32; 4] = bounds
                .split(',')
                .map(|n| n.parse().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            image::open(path).unwrap().crop_imm(x, y, w, h)
        }
        Err(_) => {
            image::load_from_memory(include_bytes!("../../../assets/nethify_logo_512.png")).unwrap()
        }
    };
    let art = source
        .resize_to_fill(160, 160, image::imageops::FilterType::Triangle)
        .to_rgb8();
    if let Ok(dir) = std::env::var("NETHIFY_ISLAND_FRAMES") {
        let mut canvas = Canvas::new(CARD_SCALE * 1.25).unwrap();
        for i in 0..120 {
            let age = i as f32 / 30.;
            let phase = ((age - 0.9) / 0.36).min((3.2 - age) / 0.30).clamp(0., 1.);
            let k = phase * phase * (3. - 2. * phase);
            if canvas.expansion != k {
                canvas.base.clear();
            }
            canvas.expansion = k;
            canvas.render(&song, Some(&art), 42000 + i * 1000 / 30, true, None, age, None);
            let data = unsafe { std::slice::from_raw_parts(canvas.bits, canvas.base.len()) };
            let enter = 1. - (1. - age / 0.38).clamp(0., 1.).powi(3);
            let top = ((6. - (1. - enter) * 74.) * canvas.scale).round() as i32;
            image::RgbImage::from_fn(520, 214, |x, y| {
                let u = x as i32 - (520 - canvas.size.cx) / 2;
                let v = y as i32 - top;
                let [b, g, r, a] = if u >= 0 && u < canvas.size.cx && v >= 0 && v < canvas.size.cy {
                    data[(v * canvas.size.cx + u) as usize].to_le_bytes()
                } else {
                    [0; 4]
                };
                let bg = [
                    48. + x as f32 / 7.,
                    53. + y as f32 / 5.,
                    98. + x as f32 / 9.,
                ];
                let fg = [r, g, b];
                let opacity = (age / 0.22).min(1.);
                image::Rgb(std::array::from_fn(|j| {
                    (fg[j] as f32 * opacity + bg[j] * (1. - opacity * a as f32 / 255.)) as u8
                }))
            })
            .save(format!("{dir}/{i:03}.png"))
            .unwrap();
        }
    }
    for scale in [0.5, 0.55, 0.625, 0.6875, 0.75, 0.78125, 0.875, 0.9375, 1., 1.25, 1.5, 2.25] {
        let mut canvas = Canvas::new(scale).unwrap();
        for k in [0., 0.5, 0.8, 1.] {
            canvas.expansion = k;
            canvas.base.clear();
            canvas.render(&song, None, 2000, false, None, 0., None);
            if k == 0. {
                let i = (118. * scale) as usize * canvas.size.cx as usize + (204. * scale) as usize;
                assert_eq!(canvas.base[i], 0);
            }
        }
        canvas.render(&song, Some(&art), 42000, true, None, 1., None);
        let data = unsafe { std::slice::from_raw_parts(canvas.bits, canvas.base.len()) };
        assert_eq!(data[0], 0);
        let center = (canvas.size.cy / 2) * canvas.size.cx + canvas.size.cx / 2;
        assert!(data[center as usize] >> 24 > 200);
        if let Some(path) = std::env::var("NETHIFY_ISLAND_PREVIEW")
            .ok()
            .filter(|_| scale == 1.5)
        {
            image::RgbaImage::from_fn(canvas.size.cx as u32, canvas.size.cy as u32, |x, y| {
                let [b, g, r, a] = data[(y * canvas.size.cx as u32 + x) as usize].to_le_bytes();
                let straight = |v: u8| (u32::from(v) * 255 / u32::from(a.max(1))).min(255) as u8;
                image::Rgba([straight(r), straight(g), straight(b), a])
            })
            .save(path)
            .unwrap();
        }
    }
}
#[test]
fn the_line_that_is_sung_is_found() {
    let line = |from, until, words: &str| SungLine { from, until, words: words.into(), below: String::new() };
    let lines = [line(1000, 2000, "a"), line(2000, 3000, "b"), line(9000, 9500, "c")];
    let at = |ms| line_at(&lines, ms).map(|l| l.words.as_str());
    assert_eq!([500, 1000, 1999, 2000, 5000, 9000, 9500].map(at), [None, Some("a"), Some("a"), Some("b"), None, Some("c"), None]);
}
#[test]
fn a_line_opens_the_small_card_and_stays_inside() {
    let song = Song { title: "Talk".into(), artist: "Yeat".into(), duration: 173000, art: None, reduce: false, size: 0, pinned: true, generation: 0 };
    let long = "A line that is much too long for the small card and has to move along while it is sung";
    let lines = [("Every lamp", ""), (long, "Söylenirken kayması gereken, küçük karta sığmayacak kadar uzun bir satır, gerçekten çok uzun"), ("東京の空", "Tokyo’nun gökyüzü"), ("שלום לכולם", "Herkese merhaba")];
    for scale in [0.5, 0.625, 1., 1.5, 2.25] {
        let mut canvas = Canvas::new(scale).unwrap();
        for (n, (words, below)) in lines.into_iter().enumerate() {
            let line = SungLine { from: 1000, until: 5000, words: words.into(), below: below.into() };
            for ms in [1000, 1100, 3000, 4999] {
                for (k, wide) in [(0., 1.), (0., 0.7), (0.2, 1.), (1., 1.)] {
                    (canvas.expansion, canvas.wide, canvas.tall) = (k, wide, if below.is_empty() { 0. } else { wide });
                    canvas.base.clear();
                    let moves = canvas.render(&song, None, ms, true, None, 1., Some(Verse { line: &line, ms }));
                    if k == 0. && wide == 1. {
                        // A short line lights up and then stands still.
                        assert_eq!(moves, ms < 1260 || (n == 1 && ms == 3000), "{scale} {words} {ms}");
                    }
                    let data = unsafe { std::slice::from_raw_parts(canvas.bits, canvas.base.len()) };
                    // Nothing is painted where the card is not.
                    assert!(data.iter().zip(&canvas.base).all(|(p, b)| *b != 0 || *p == 0), "{scale} {words} {ms} {k}");
                    let width = canvas.size.cx as usize;
                    let ink = |from: f32, to: f32| (0..canvas.base.len()).filter(|i| ((from * scale) as usize..(to * scale) as usize).contains(&(i % width)) && data[*i] != canvas.base[*i]).count();
                    assert!(ink(90., 330.) > 0, "{scale} {words} {ms} {k}");
                    if k == 0. && wide == 1. {
                        assert_eq!(ink(344., 350.), 0, "the words reach the bars: {scale} {words} {ms}");
                    }
                    if let Some(dir) = std::env::var_os("NETHIFY_ISLAND_LYRICS").filter(|_| scale == 1.5 && k == 0. && wide == 1.) {
                        image::RgbImage::from_fn(canvas.size.cx as u32, 130, |x, y| {
                            let [b, g, r, a] = data[(y * canvas.size.cx as u32 + x) as usize].to_le_bytes();
                            image::Rgb([r, g, b].map(|v| (v as u32 + 120 * (255 - a as u32) / 255).min(255) as u8))
                        })
                        .save(std::path::Path::new(&dir).join(format!("{n}-{ms}.png")))
                        .unwrap();
                    }
                }
            }
        }
        // Without a line it is as small as before.
        (canvas.expansion, canvas.wide, canvas.tall) = (0., 0., 0.);
        assert_eq!(canvas.half(), (85., 25.));
    }
}
fn allowed(name: &str) -> bool {
    duck::usual(name)
        || matches!(
            name,
            "explorer.exe"
                | "notepad.exe"
                | "code.exe"
                | "devenv.exe"
                | "windowsterminal.exe"
                | "winword.exe"
                | "excel.exe"
                | "outlook.exe"
                | "paintdotnet.exe"
                | "mspaint.exe"
                | "figma.exe"
                | "obs64.exe"
                | "chatgpt.exe"
                | "codex.exe"
        )
}

#[test]
fn unknown_games_are_quiet_even_when_windowed() {
    assert!(!allowed("game.exe"));
    assert!(!allowed("valorant-win64-shipping.exe"));
    assert!(allowed("chrome.exe"));
    assert!(allowed("code.exe"));
}
