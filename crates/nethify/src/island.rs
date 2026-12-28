//! Short, non-activating track notice. Unknown foreground apps stay quiet.
use super::{Desk, duck};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, RECT},
        Graphics::Gdi::*,
        UI::{
            Shell::{QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

static LAST: Mutex<Option<String>> = Mutex::new(None);
static SERIAL: AtomicU64 = AtomicU64::new(0);

pub fn sync(d: &Desk) {
    let Some(track) = d
        .audio
        .now_playing
        .as_ref()
        .filter(|_| d.audio.is_playing())
    else {
        SERIAL.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let mut last = LAST.lock().unwrap();
    if last.as_deref() == Some(&track.uri) {
        if !d.extra.island {
            SERIAL.fetch_add(1, Ordering::Relaxed);
        }
        return;
    }
    *last = Some(track.uri.clone());
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed) + 1;
    if !d.extra.island {
        return;
    }
    let title = track.title.clone();
    let artist = track.artist_names.clone();
    let reduce = d.extra.reduce;
    std::thread::spawn(move || unsafe { show(serial, &title, &artist, reduce) });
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

unsafe fn show(serial: u64, title: &str, artist: &str, reduce: bool) {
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
        let x = (area.left + area.right - 360) / 2;
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            w!("STATIC"),
            None,
            WS_POPUP | WINDOW_STYLE(4),
            x,
            area.top + 16,
            360,
            66,
            None,
            None,
            None,
            None,
        ) else {
            return;
        };
        let region = CreateRoundRectRgn(0, 0, 361, 67, 66, 66);
        if SetWindowRgn(hwnd, Some(region), false) == 0 {
            let _ = DeleteObject(region.into());
        }
        let mut title: Vec<_> = title.encode_utf16().collect();
        let mut artist: Vec<_> = artist.encode_utf16().collect();
        let start = Instant::now();
        let mut msg = MSG::default();
        let mut visible = false;
        while SERIAL.load(Ordering::Relaxed) == serial
            && GetForegroundWindow() == front
            && SHQueryUserNotificationState().ok() == Some(QUNS_ACCEPTS_NOTIFICATIONS)
        {
            let t = start.elapsed().as_secs_f32();
            if t >= 3.4 {
                break;
            }
            let opacity = if reduce {
                1.
            } else {
                (t.min(3.4 - t) / 0.22).min(1.)
            };
            let _ =
                SetLayeredWindowAttributes(hwnd, COLORREF(0), (opacity * 244.) as u8, LWA_ALPHA);
            let mut repaint = !visible;
            if !visible {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                visible = true;
            }
            while PeekMessageW(&mut msg, Some(hwnd), 0, 0, PM_REMOVE).as_bool() {
                repaint |= msg.message == WM_PAINT;
                DispatchMessageW(&msg);
            }
            if repaint {
                draw(hwnd, &mut title, &mut artist);
            }
            std::thread::sleep(Duration::from_millis(32));
        }
        let _ = DestroyWindow(hwnd);
    }
}

unsafe fn draw(hwnd: HWND, title: &mut [u16], artist: &mut [u16]) {
    unsafe {
        let dc = GetDC(Some(hwnd));
        if dc.is_invalid() {
            return;
        }
        let old = SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
        SetBkMode(dc, TRANSPARENT);
        for (line, top, color) in [(title, 11, 0xffffff), (artist, 33, 0xcacaca)] {
            SetTextColor(dc, COLORREF(color));
            let mut bounds = RECT {
                left: 25,
                right: 335,
                top,
                bottom: top + 22,
            };
            DrawTextW(
                dc,
                line,
                &mut bounds,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        SelectObject(dc, old);
        ReleaseDC(Some(hwnd), dc);
    }
}

#[test]
fn unknown_games_are_quiet_even_when_windowed() {
    assert!(!allowed("game.exe"));
    assert!(!allowed("valorant-win64-shipping.exe"));
    assert!(allowed("chrome.exe"));
    assert!(allowed("code.exe"));
}
