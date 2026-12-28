//! Non-activating Windows now-playing card. Only the UI thread dispatches playback.
use super::{
    cover_cache, duck, media,
    tray::{self, Command},
    Desk,
};
use std::{
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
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
#[derive(Default)]
struct State {
    uri: String,
    generation: u64,
    enabled: bool,
    playing: bool,
    position: u64,
    updated: Option<Instant>,
}
static STATE: std::sync::LazyLock<Mutex<State>> = std::sync::LazyLock::new(Default::default);
struct Song {
    title: String,
    artist: String,
    duration: u64,
    art: Option<String>,
    reduce: bool,
    generation: u64,
}
pub fn sync(d: &Desk) {
    let a = &d.audio;
    let mut s = STATE.lock().unwrap();
    let Some(t) = a
        .now_playing
        .as_ref()
        .filter(|_| d.extra.island && (a.playing || a.paused))
    else {
        if s.enabled {
            s.enabled = false;
            s.generation += 1;
        }
        return;
    };
    let playing = a.is_playing();
    if s.position != a.position_ms || s.playing != playing || s.uri != t.uri {
        s.position = a.position_ms;
        s.updated = Some(Instant::now());
        s.playing = playing;
    }
    if !playing || (s.enabled && s.uri == t.uri) {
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
        generation: s.generation,
    };
    std::thread::spawn(move || unsafe { show(song) });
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

unsafe fn show(song: Song) {
    unsafe {
        let front = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(front, Some(&mut pid));
        if pid != std::process::id()
            && !duck::windows_audio::program(pid).is_some_and(|n| allowed(&n))
        {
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
        let scale = (GetDpiForWindow(front) as f32 / 96.).clamp(1., 3.);
        let Some(mut canvas) = Canvas::new(scale) else {
            return;
        };
        let x = (area.left + area.right - canvas.size.cx) / 2;
        let y = area.top + (10. * scale) as i32;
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
        let (tx, rx) = mpsc::channel();
        if let Some(url) = song.art.clone() {
            std::thread::spawn(move || {
                if let Some(pic) = cover(&url) {
                    let _ = tx.send(pic);
                }
            });
        }
        let start = Instant::now();
        let mut deadline = start + Duration::from_secs(5);
        let mut next_frame = start;
        let mut msg = MSG::default();
        let mut down = None;
        let mut last_hover = None;
        let mut first = true;
        let mut art = None;
        let mut last_playing = false;
        let mut last_alpha = 0;
        while GetForegroundWindow() == front
            && SHQueryUserNotificationState().ok() == Some(QUNS_ACCEPTS_NOTIFICATIONS)
        {
            let (playing, position) = {
                let s = STATE.lock().unwrap();
                if s.generation != song.generation {
                    break;
                }
                let elapsed = if s.playing {
                    s.updated.map_or(0, |t| t.elapsed().as_millis() as u64)
                } else {
                    0
                };
                (s.playing, (s.position + elapsed).min(song.duration))
            };
            let now = Instant::now();
            let mut pt = POINT::default();
            let inside = GetCursorPos(&mut pt).is_ok() && WindowFromPoint(pt) == hwnd;
            let hit = |x: i32, y: i32| button((x as f32 / scale) as i32, (y as f32 / scale) as i32);
            let hover = if inside {
                deadline = deadline.max(now + Duration::from_millis(1500));
                hit(pt.x - x, pt.y - y)
            } else {
                down = None;
                None
            };
            if now >= deadline {
                break;
            }
            while PeekMessageW(&mut msg, Some(hwnd), 0, 0, PM_REMOVE).as_bool() {
                let target = hit(
                    msg.lParam.0 as i16 as i32,
                    (msg.lParam.0 >> 16) as i16 as i32,
                );
                match msg.message {
                    WM_LBUTTONDOWN => down = target,
                    WM_LBUTTONUP => {
                        if let Some(cmd) = down.take().filter(|c| Some(*c) == target && inside) {
                            tray::island_command(cmd);
                            deadline = now + Duration::from_secs(4);
                        }
                    }
                    WM_SETCURSOR if hover.is_some() => {
                        if let Ok(cursor) = LoadCursorW(None, IDC_HAND) {
                            SetCursor(Some(cursor));
                        }
                    }
                    _ => {
                        DispatchMessageW(&msg);
                    }
                }
            }
            if let Ok(pic) = rx.try_recv() {
                art = Some(pic);
                next_frame = now
            }
            let age = (now - start).as_secs_f32();
            let alpha = if song.reduce {
                255
            } else {
                (255. * (age.min((deadline - now).as_secs_f32()) / 0.22).min(1.)) as u8
            };
            let redraw =
                first || now >= next_frame || hover != last_hover || playing != last_playing;
            if redraw {
                canvas.render(&song, art.as_ref(), position, playing, hover, age);
                last_hover = hover;
                last_playing = playing;
                next_frame =
                    now + Duration::from_millis(if playing && !song.reduce { 100 } else { 500 });
            }
            if redraw || alpha != last_alpha {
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
            std::thread::sleep(Duration::from_millis(20));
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
    fn background(&mut self, art: Option<&image::RgbImage>) {
        let tint = art
            .map(|pic| {
                image::imageops::resize(pic, 1, 1, image::imageops::FilterType::Triangle)
                    .get_pixel(0, 0)
                    .0
            })
            .unwrap_or([115, 93, 185]);
        self.base.clear();
        for j in 0..self.size.cy {
            for i in 0..self.size.cx {
                let x = (i as f32 + 0.5) / self.scale;
                let y = (j as f32 + 0.5) / self.scale;
                let d = rounded(x - 204., y - 106., 196., 99., 48.);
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
                let mask =
                    (0.5 - rounded(x - 67., y - 60., 35., 35., 14.) * self.scale).clamp(0., 1.);
                if mask > 0. {
                    let cover = if let Some(pic) = art {
                        pic.get_pixel(
                            ((x - 32.) * 160. / 70.).clamp(0., 159.) as u32,
                            ((y - 25.) * 160. / 70.).clamp(0., 159.) as u32,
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
    fn render(
        &mut self,
        song: &Song,
        art: Option<&image::RgbImage>,
        position: u64,
        playing: bool,
        hover: Option<Command>,
        age: f32,
    ) {
        if self.base.is_empty() || self.with_art != art.is_some() {
            self.background(art)
        }
        let width = self.size.cx as usize;
        let scale = self.scale;
        unsafe { std::ptr::copy_nonoverlapping(self.base.as_ptr(), self.bits, self.base.len()) }
        self.text(&song.title, [119, 32, 330, 61], 21., true, 0xffffff, false);
        self.text(
            &song.artist,
            [120, 61, 330, 86],
            16.,
            false,
            0xcac6c4,
            false,
        );
        if art.is_none() {
            self.text("♫", [53, 32, 99, 89], 31., true, 0xffffff, false)
        }
        self.text(
            &time(position),
            [34, 106, 84, 130],
            13.,
            true,
            0xcac6c4,
            false,
        );
        self.text(
            &format!("-{}", time(song.duration.saturating_sub(position))),
            [320, 106, 374, 130],
            13.,
            true,
            0xcac6c4,
            true,
        );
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
        pill(204., 118., 118., 2.6, 2.6, 0.2);
        let fill = (118. * progress).max(2.6);
        pill(86. + fill, 118., fill, 2.6, 2.6, 0.9);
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
            pill(345. + 6. * n as f32, 60., 1.8, height, 1.8, 0.75);
        }
        if let Some(c) = hover {
            pill(
                match c {
                    Command::Previous => 116.,
                    Command::Next => 292.,
                    _ => 204.,
                },
                170.,
                26.,
                26.,
                26.,
                0.14,
            )
        }
        if playing {
            for x in [197., 211.] {
                pill(x, 170., 4.6, 15., 2.4, 1.)
            }
        }
        let mut triangle = |x, dir: f32, size: f32| {
            paint(x, 170., size, size, 1., &|u, v| {
                (-u * dir - size * 0.72).max((v.abs() + 0.62 * u * dir - size * 0.55) * 0.85) - 1.
            })
        };
        for dir in [-1., 1.] {
            for dx in [-7., 7.] {
                triangle(204. + 88. * dir + dx, dir, 10.)
            }
        }
        if !playing {
            triangle(206., 1., 15.)
        }
    }
}

#[test]
fn playback_targets() {
    assert_eq!(button(116, 170), Some(Command::Previous));
    assert_eq!(button(204, 170), Some(Command::Toggle));
    assert_eq!(button(292, 170), Some(Command::Next));
    assert_eq!(button(204, 118), None);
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
    for scale in [1., 1.25, 1.5, 2., 3.] {
        let mut canvas = Canvas::new(scale).unwrap();
        canvas.render(&song, None, 2000, false, None, 0.);
        canvas.render(&song, Some(&art), 42000, true, None, 1.);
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
