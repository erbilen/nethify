//! A calm picture of what plays, for a computer that nobody touches: the time, the cover and the lyrics.
use super::*;
use rust_glass::geometry::smoothstep;
use verse::SungLine;

pub const MINUTES: [u16; 4] = [2, 5, 10, 15];
/// Input right after it came may still belong to what opened it, or to the window that came to the front.
const GRACE: f64 = 1.5;

/// While it is shown.
pub struct Ambient {
    since: f64,
    /// Whether the window had the whole screen before.
    whole: bool,
    pointer: Option<Vec2>,
    focused: bool,
    /// The line that is sung, and since when.
    line: (String, String, f64),
}
pub fn minutes(saved: Option<u16>) -> u16 {
    saved.filter(|m| MINUTES.contains(m)).unwrap_or(5)
}
/// How long nobody has touched the computer. Elsewhere than on Windows only this window is known.
#[cfg(windows)]
fn idle() -> Option<Duration> {
    use windows::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut last).as_bool().then(|| Duration::from_millis(GetTickCount().wrapping_sub(last.dwTime) as u64)) }
}
#[cfg(not(windows))]
fn idle() -> Option<Duration> {
    None
}
/// A game or a film has the screen.
#[cfg(windows)]
fn screen_taken() -> bool {
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_ACCEPTS_NOTIFICATIONS, QUNS_QUIET_TIME};
    !matches!(unsafe { SHQueryUserNotificationState() }, Ok(QUNS_ACCEPTS_NOTIFICATIONS | QUNS_QUIET_TIME))
}
#[cfg(not(windows))]
fn screen_taken() -> bool {
    false
}
/// Month, day, weekday from Sunday, hour and minute here.
fn local_time() -> [usize; 5] {
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        [t.wMonth, t.wDay, t.wDayOfWeek, t.wHour, t.wMinute].map(usize::from)
    }
    #[cfg(not(windows))]
    {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as libc::time_t;
        // SAFETY: Both point to values of this function, and zeros are a valid `tm`.
        let t = unsafe {
            let mut t: libc::tm = std::mem::zeroed();
            libc::localtime_r(&now, &mut t);
            t
        };
        [t.tm_mon + 1, t.tm_mday, t.tm_wday, t.tm_hour, t.tm_min].map(|v| v as usize)
    }
}
fn date([month, day, weekday, ..]: [usize; 5], language: Language) -> String {
    let word = |list: &str, n: usize| list.split(' ').nth(n).unwrap_or_default().to_owned();
    match language {
        Language::Turkish => format!(
            "{day} {} {}",
            word("Ocak Şubat Mart Nisan Mayıs Haziran Temmuz Ağustos Eylül Ekim Kasım Aralık", month - 1),
            word("Pazar Pazartesi Salı Çarşamba Perşembe Cuma Cumartesi", weekday),
        ),
        Language::English => format!(
            "{}, {} {day}",
            word("Sunday Monday Tuesday Wednesday Thursday Friday Saturday", weekday),
            word("January February March April May June July August September October November December", month - 1),
        ),
        _ => i18n::format_date(None, month, day),
    }
}
/// The line at this moment, and the one after it. Between two lines the first is empty.
fn lines_at(lines: &[SungLine], ms: u64) -> (&str, &str) {
    let next = lines.partition_point(|l| l.from <= ms);
    let now = next.checked_sub(1).and_then(|n| lines.get(n)).filter(|l| ms < l.until);
    fn words(l: Option<&SungLine>) -> &str {
        l.map_or("", |l| l.words.as_str())
    }
    (words(now), words(lines.get(next)))
}

impl Desk {
    /// Opens it once nobody has touched anything for long enough. Only asked while the window is drawn.
    pub fn ambient_tick(&mut self, ctx: &mut Context, window: Option<&Window>) {
        let i = &ctx.input;
        let touched = i.down || i.released || i.secondary_clicked || !i.keys.is_empty() || i.delta != Vec2::ZERO || i.scroll != Vec2::ZERO;
        if touched || !i.focused && idle().is_none() {
            self.v.touched = ctx.time
        }
        if self.v.ambient.is_some() || !self.extra.ambient || !self.audio.is_playing() {
            return;
        }
        if window.is_some_and(|w| w.is_minimized() == Some(true) || w.is_visible() == Some(false)) {
            return;
        }
        let quiet = idle().map_or(ctx.time - self.v.touched, |d| d.as_secs_f64());
        if quiet >= minutes(self.extra.ambient_minutes) as f64 * 60. && (self.v.fullscreen && ctx.input.focused || !screen_taken()) {
            self.open_ambient(ctx);
            // It may be behind others.
            ctx.show_window()
        }
    }
    pub fn open_ambient(&mut self, ctx: &mut Context) {
        ctx.close_popups();
        ctx.set_focus(None);
        self.v.ambient = Some(Ambient {
            since: ctx.time,
            whole: self.v.fullscreen,
            pointer: None,
            focused: false,
            line: Default::default(),
        });
        self.v.fullscreen = true;
        ctx.request_repaint()
    }
    /// Whether somebody is back.
    fn ambient_ends(&mut self, ctx: &Context) -> bool {
        let Some(a) = &mut self.v.ambient else { return false };
        let i = &ctx.input;
        if i.keys.iter().any(|k| k.0 == Key::Escape) {
            return true;
        }
        if ctx.time - a.since < GRACE {
            a.pointer = i.pointer;
            a.focused = i.focused;
            return false;
        }
        // A table that shakes moves the mouse by a pixel or two.
        let moved = match (a.pointer, i.pointer) {
            (Some(a), Some(b)) => (a - b).length() > 8.,
            (None, Some(_)) => {
                a.pointer = i.pointer;
                false
            }
            _ => false,
        };
        let left = a.focused && !i.focused;
        a.focused |= i.focused;
        moved || left || i.pressed || i.secondary_clicked || i.scroll != Vec2::ZERO || !i.keys.is_empty() || !i.focused && idle().is_some_and(|d| d < Duration::from_millis(500))
    }
    /// Draws it instead of everything else. Returns whether it is there.
    pub fn ambient(&mut self, ctx: &mut Context) -> bool {
        if self.v.ambient.is_none() {
            return false;
        }
        if self.ambient_ends(ctx) {
            self.v.fullscreen = self.v.ambient.take().is_some_and(|a| a.whole);
            // What closed it does nothing else.
            ctx.input.keys.clear();
            ctx.input.pressed = false;
            ctx.input.secondary_clicked = false;
            ctx.input.scroll = Vec2::ZERO;
            ctx.request_repaint();
            return false;
        }
        let song = self.audio.now_playing.clone();
        let sung = self.sung_lines();
        let (now, next) = lines_at(&sung, self.audio.position_ms);
        let time = ctx.time;
        let Some(a) = &mut self.v.ambient else { return false };
        if (a.line.0.as_str(), a.line.1.as_str()) != (now, next) {
            a.line = (now.to_owned(), next.to_owned(), time)
        }
        let (now, next, line_since) = a.line.clone();
        let still = self.extra.reduce;
        let come = if still { 1. } else { smoothstep(0., 1., ((time - a.since) / 0.9) as f32) };
        let line_come = if still { 1. } else { smoothstep(0., 1., ((time - line_since) / 0.35) as f32) };
        if come < 1. || line_come < 1. {
            ctx.request_repaint()
        } else {
            ctx.request_repaint_after(Duration::from_millis(if song.is_some() { 120 } else { 1000 }))
        }
        let s = ctx.screen;
        ctx.background().fill(s, 0., Color::BLACK);
        // The cover fills the screen in every theme, dark enough for white words.
        // The Spotify theme keeps no blurred covers, so there it is their color.
        let cover = song.as_ref().filter(|t| !css::spotify() && !t.art.sources.is_empty()).and_then(|t| self.art.backdrop(ctx.frame, &t.art));
        match cover {
            Some((picture, light)) => {
                let strength = (96. / light.max(1.)).clamp(0.3, 0.72);
                ctx.background().image(s, 0., picture, rect(0.03, 0.06, 0.94, 0.88), Color::white(strength * come))
            }
            None => {
                let c = song.as_ref().and_then(|t| t.color.or_else(|| self.art.color(&t.art))).unwrap_or(0x5a4a86);
                let [r, g, b] = [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v as f32);
                let k = (105. / (0.3 * r + 0.59 * g + 0.11 * b).max(1.)).min(1.);
                let [r, g, b] = [r, g, b].map(|v| (v * k) as u32);
                let c = Color::hex(r << 16 | g << 8 | b);
                ctx.background().gradient(s, 0., c.fade(come), c.fade(0.28 * come), vec2(0.35, 1.))
            }
        }
        ctx.background().gradient(s, 0., Color::black(0.12), Color::black(0.42), vec2(0., 1.));
        // It wanders a little, so that nothing burns into the screen.
        let drift = if still { Vec2::ZERO } else { vec2((time / 97.).sin() as f32, (time / 131.).cos() as f32) * 14. };
        let k = (s.height() / 900.).min(s.width() / 1500.).clamp(0.5, 2.4);
        let edge = 84. * k;
        let place = Rect { min: s.min + vec2(edge, edge * 0.75), max: s.max - vec2(edge, edge) }.translate(drift);
        let clock = local_time();
        region(ctx, "ambient", place, |ui| {
            ui.opacity = come;
            let a = ui.available();
            let (w, h) = (a.width(), a.height());
            let white = Color::white(1.);
            let l = ui.layout_text(&format!("{:02}:{:02}", clock[3], clock[4]), &TextStyle::new(150. * k).weight(Weight::Bold));
            ui.painter().text(a.min, &l, white);
            let below = l.size.y;
            let l = ui.layout_text(&date(clock, i18n::current()), &TextStyle::new(27. * k).weight(Weight::Medium));
            ui.painter().text(a.min + vec2(6. * k, below), &l, Color::white(0.74));
            let Some(t) = &song else { return };
            let side = 210. * k;
            let art = sub(a, 0., h - side, side, side);
            self.now_cover(ui, art);
            let (x, room) = (side + 32. * k, (w - side - 32. * k).max(80.));
            let bar = h - 10. * k;
            let l = clamp(ui, i18n::label(&t.artist_names), 23. * k, Weight::Medium, room, 1);
            let artist = bar - 28. * k - l.size.y;
            ui.painter().text(a.min + vec2(x, artist), &l, Color::white(0.74));
            let l = clamp(ui, item_title(&t.uri, &t.title), 40. * k, Weight::Bold, room, 1);
            ui.painter().text(a.min + vec2(x, artist - l.size.y - 4. * k), &l, white);
            let line = sub(a, x, bar, room.min(620. * k), 5. * k);
            let part = self.audio.position_ms as f32 / self.audio.duration_ms.max(t.duration_ms).max(1) as f32;
            ui.painter().fill(line, Corner::Capsule, Color::white(0.24));
            ui.painter().fill(sub(line, 0., 0., line.width() * part.clamp(0., 1.), line.height()), Corner::Capsule, white);
            // The lyrics have the room between the clock and the cover.
            let (top, bottom) = (below + 60. * k, h - side - 40. * k);
            let wide = w.min(1150. * k);
            let l = clamp(ui, &now, 58. * k, Weight::Bold, wide, 2);
            let n = clamp(ui, &next, 32. * k, Weight::Semibold, wide, 1);
            let high = l.size.y + 18. * k + n.size.y;
            if now.is_empty() && next.is_empty() || high > bottom - top {
                return;
            }
            let y = (top + bottom - high) * 0.5 + 10. * k * (1. - line_come);
            ui.painter().text(a.min + vec2(0., y), &l, Color::white(line_come));
            ui.painter().text(a.min + vec2(0., y + l.size.y + 18. * k), &n, Color::white(0.4 * line_come))
        });
        true
    }
    pub fn ambient_options(&mut self, ui: &mut Ui) {
        if self.v.settings_query.trim().is_empty() {
            library::group(ui, said("Ambient screen", "Ortam ekranı"));
        }
        if self.setting_switch(ui, said("Ambient screen when idle", "Boştayken ortam ekranı"), self.extra.ambient) {
            self.extra.ambient ^= true;
            self.save()
        }
        self.say(ui, said(
            "While music plays and nobody uses the computer, the clock, the cover and the lyrics fill the screen. Move the mouse or press a key to return. It stays away while Nethify is minimized or something else has the whole screen.",
            "Müzik çalarken bilgisayar boşta kalınca saat, kapak ve sözler ekranı kaplar. Fareyi oynat veya bir tuşa bas, geri döner. Nethify simge durumundayken ya da başka bir şey tam ekrandayken açılmaz.",
        ));
        if self.extra.ambient {
            let turkish = i18n::current() == Language::Turkish;
            let words = MINUTES.map(|m| if turkish { format!("{m} dk") } else { format!("{m} min") });
            let labels = words.each_ref().map(String::as_str);
            if let Some(b) = self.setting_of(ui, said("Wait", "Bekleme süresi"), &labels) {
                let now = minutes(self.extra.ambient_minutes);
                let mut at = MINUTES.iter().position(|m| *m == now).unwrap_or(1);
                if ui.in_rect("ambient-minutes", b, |ui| ui.add(Segmented::new(&mut at, &labels).width(b.width()))).changed() {
                    self.extra.ambient_minutes = Some(MINUTES[at]);
                    self.save()
                }
            }
        }
        if let Some(b) = self.setting(ui, said("Try the ambient screen", "Ortam ekranını dene")) {
            if pill(ui, "ambient-now", b, said("Show now", "Şimdi göster"), Some(Icon::ArrowsOut), false) {
                self.open_ambient(ui.ctx)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_and_the_next_one_are_found() {
        let line = |from, until, words: &str| SungLine { from, until, words: words.into() };
        let all = [line(1000, 2000, "a"), line(2000, 3000, "b"), line(9000, 9500, "c")];
        let at = |ms| lines_at(&all, ms);
        assert_eq!([0, 1500, 2500, 5000, 9100, 9900].map(at), [("", "a"), ("a", "b"), ("b", "c"), ("", "c"), ("c", ""), ("", "")]);
        assert_eq!(lines_at(&[], 5), ("", ""));
    }
    #[test]
    fn the_time_and_the_date_are_those_of_here() {
        let [month, day, weekday, hour, minute] = local_time();
        assert!((1..=12).contains(&month) && (1..=31).contains(&day) && weekday < 7 && hour < 24 && minute < 60);
        let at = [12, 29, 2, 9, 5];
        assert_eq!(date(at, Language::Turkish), "29 Aralık Salı");
        assert_eq!(date(at, Language::English), "Tuesday, December 29");
    }
    #[test]
    fn only_the_offered_waits_count() {
        assert_eq!([None, Some(2), Some(0), Some(15)].map(minutes), [5, 2, 5, 15]);
    }
}
