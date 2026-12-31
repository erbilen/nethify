//! A calm picture of what plays, for a computer that nobody touches: the time, the cover and the lyrics.
use super::*;
use rust_glass::geometry::smoothstep;
use verse::SungLine;

pub const MINUTES: std::ops::RangeInclusive<u16> = 1..=60;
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
/// Pictures in a second that are offered for the wallpaper. 0 is as many as the computer can draw.
#[cfg(any(windows, feature = "lab", test))]
pub const RATES: [u16; 4] = [60, 90, 120, 0];
#[cfg(any(windows, feature = "lab", test))]
pub fn rate(saved: Option<u16>) -> u16 {
    saved.filter(|r| RATES.contains(r)).unwrap_or(60)
}
pub fn minutes(saved: Option<u16>) -> u16 {
    saved.filter(|m| MINUTES.contains(m)).unwrap_or(2)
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
pub fn local_time() -> [usize; 5] {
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
pub fn date([month, day, weekday, ..]: [usize; 5], language: Language) -> String {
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
/// How many monitors there are to choose from.
#[cfg(windows)]
fn monitor_count() -> usize {
    wallpaper::monitors().len()
}
#[cfg(all(not(windows), feature = "lab"))]
fn monitor_count() -> usize {
    2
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
        let stays = self.extra.ambient_stays;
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
        if stays {
            return i.pressed;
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
    pub fn ambient(&mut self, ctx: &mut Context, g: ImageId) -> bool {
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
            // The light moves.
            let gap = if still || !self.audio.is_playing() { 500 } else { 33 };
            ctx.request_repaint_after(Duration::from_millis(gap))
        }
        let s = ctx.screen;
        ctx.background().fill(s, 0., Color::BLACK);
        // Light in the colors of the cover wanders behind everything, and gathers around the cover.
        let found = song.as_ref().and_then(|t| self.art.strongest(&t.art).or(t.color.map(|c| [c; 2]))).unwrap_or([0x7a5ac8, 0x3c6ec8]);
        let target = aura::pair(found).map(|[r, g, b]| Color::rgba(r, g, b, 1.));
        let colors = [0, 1].map(|n| {
            // From one song to the next they change slowly.
            let id = Id::new("ambient-light").with(n);
            let old = ctx.get::<Option<Color>>(id).unwrap_or(target[n]);
            let new = if still { target[n] } else { old.lerp(target[n], 0.04) };
            ctx.set(id, Some(new));
            new
        });
        // It wanders a little, so that nothing burns into the screen.
        let drift = if still { Vec2::ZERO } else { vec2((time / 97.).sin() as f32, (time / 131.).cos() as f32) * 14. };
        let k = (s.height() / 900.).min(s.width() / 1500.).clamp(0.5, 2.4);
        let edge = 84. * k;
        let place = Rect { min: s.min + vec2(edge, edge * 0.75), max: s.max - vec2(edge, edge) }.translate(drift);
        let clock = local_time();
        {
            let (w, h) = (s.width(), s.height());
            let mut p = ctx.background();
            p.gradient(s, 0., colors[0].fade(0.34 * come), colors[1].fade(0.16 * come), vec2(0.4, 1.));
            let light = if still { 0. } else { time as f32 };
            let art = place.min + vec2(105. * k, place.height() - 105. * k);
            let spots = aura::spots(light, w / h).into_iter().map(|b| (vec2(b.x * w, b.y * h), b.size * h, b));
            for (at, size, b) in spots.chain(aura::halo(light).map(|b| (art + vec2(b.x, b.y) * 210. * k, b.size * 210. * k, b))) {
                p.image(Rect::from_center_size(at + s.min, vec2(size, size) * 2.), 0., g, UV, colors[b.color].fade(b.strength * come))
            }
        }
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
    /// What the live wallpaper shows, and where.
    #[cfg(any(windows, feature = "lab"))]
    fn wallpaper_options(&mut self, ui: &mut Ui) {
        let choose = |d: &Desk, ui: &mut Ui, key: &'static str, label: &str, about: &str, words: &[&str], now: usize| {
            let size = library::choice_width(ui, words);
            let b = d.setting_about(ui, label, about, size)?;
            let mut at = now;
            ui.in_rect(key, b, |ui| ui.add(Segmented::new(&mut at, words).width(b.width()))).changed().then_some(at)
        };
        let mut changed = false;
        let looks = [said("Cover + lyrics", "Kapak + sözler"), said("Cover", "Kapak"), said("Lyrics", "Sözler"), said("Vinyl", "Plak"), said("Light", "Işık")];
        let about = said(
            "What it shows. Vinyl turns the cover on a record. Light is only the moving light. A song without lyrics shows its cover instead.",
            "Ne göstereceği. Plak, kapağı dönen bir plağın üstüne koyar. Işık, yalnızca hareketli ışıktır. Sözü olmayan şarkılarda onun yerine kapak görünür.",
        );
        let now = WallpaperLook::ALL.iter().position(|l| *l == self.extra.wallpaper_look).unwrap_or(0);
        if let Some(n) = choose(self, ui, "wallpaper-look", said("Wallpaper style", "Duvar kağıdı tarzı"), about, &looks, now) {
            self.extra.wallpaper_look = WallpaperLook::ALL[n];
            changed = true
        }
        let steps = [said("Off", "Kapalı"), said("Subtle", "Hafif"), said("Strong", "Güçlü")];
        let about = said(
            "The cover and the light move with the bass while music plays on this computer.",
            "Müzik bu bilgisayarda çalarken kapak ve ışık basla birlikte hareket eder.",
        );
        if let Some(n) = choose(self, ui, "wallpaper-beat", said("Wallpaper moves with the beat", "Duvar kağıdı ritimle hareket etsin"), about, &steps, self.extra.wallpaper_beat.min(2) as usize) {
            self.extra.wallpaper_beat = n as u8;
            changed = true
        }
        let about = said("Shows the time and the date at the top right.", "Saati ve tarihi sağ üstte gösterir.");
        if self.switch_about(ui, said("Clock on the wallpaper", "Duvar kağıdında saat ve tarih"), about, self.extra.wallpaper_clock) {
            self.extra.wallpaper_clock ^= true;
            changed = true
        }
        let count = monitor_count().min(6);
        if count > 1 {
            let names: Vec<String> = (0..=count).map(|n| if n == 0 { said("All", "Tümü").to_owned() } else { n.to_string() }).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let about = said(
                "Where it is shown. 1 is your main monitor, the others follow from left to right. A monitor without it keeps your own wallpaper.",
                "Nerede görüneceği. 1 ana monitörün, diğerleri soldan sağa sıralanır. Seçilmeyen monitörde kendi duvar kağıdın kalır.",
            );
            let now = self.extra.wallpaper_monitor.map_or(0, usize::from);
            let now = if now > count { 1 } else { now };
            if let Some(n) = choose(self, ui, "wallpaper-monitor", said("Wallpaper monitor", "Duvar kağıdı monitörü"), about, &names, now) {
                self.extra.wallpaper_monitor = (n > 0).then_some(n as u8);
                changed = true
            }
        }
        if changed {
            self.save()
        }
    }
    pub fn ambient_options(&mut self, ui: &mut Ui) {
        let searching = !self.v.settings_query.trim().is_empty();
        if !searching {
            library::group(ui, said("Ambient screen", "Ortam ekranı"));
        }
        let about = said(
            "While music plays and nobody uses the computer, the clock, the cover and the lyrics fill the screen. It stays away while Nethify is minimized or something else has the whole screen.",
            "Müzik çalarken bilgisayar boşta kalınca saat, kapak ve sözler ekranı kaplar. Nethify simge durumundayken veya başka bir şey tam ekrandayken açılmaz.",
        );
        if self.switch_about(ui, said("Open when idle", "Boşta kalınca aç"), about, self.extra.ambient) {
            self.extra.ambient ^= true;
            self.save()
        }
        if self.extra.ambient {
            let label = said("Opens after", "Bekleme süresi");
            let size = library::control_width(ui);
            let about = said("How long nobody has to touch the mouse and the keyboard.", "Ekranın açılması için fareye ve klavyeye ne kadar dokunulmaması gerektiği.");
            if let Some(b) = self.setting_about(ui, label, about, size) {
                let now = minutes(self.extra.ambient_minutes);
                let range = *MINUTES.start() as f32..=*MINUTES.end() as f32;
                let (value, done) = library::slider_in(ui, b, "ambient-minutes", label, now as f32, range, said(" min", " dk"), now != 2);
                if let Some(v) = value {
                    self.extra.ambient_minutes = v.map(|v| v.round() as u16)
                }
                if done {
                    self.save()
                }
            }
        }
        let ends = [said("When you move", "Hareket edince"), said("Never by itself", "Süresiz")];
        let about = said(
            "When you move: the mouse or any key closes it. Never by itself: it stays until you click or press Esc.",
            "Hareket edince: Fare veya herhangi bir tuş kapatır. Süresiz: Tıklayana ya da Esc’ye basana kadar açık kalır.",
        );
        let size = library::choice_width(ui, &ends);
        if let Some(b) = self.setting_about(ui, said("Closes", "Kapanma"), about, size) {
            let mut at = self.extra.ambient_stays as usize;
            if ui.in_rect("ambient-stays", b, |ui| ui.add(Segmented::new(&mut at, &ends).width(b.width()))).changed() {
                self.extra.ambient_stays = at == 1;
                self.save()
            }
        }
        let about = said("Opens it at once, without waiting.", "Beklemeden hemen açar.");
        let size = library::control_width(ui);
        if let Some(b) = self.setting_about(ui, said("Ambient screen now", "Şimdi göster"), about, size) {
            if pill(ui, "ambient-now", b, said("Open", "Aç"), Some(Icon::ArrowsOut), false) {
                self.open_ambient(ui.ctx)
            }
        }
        #[cfg(any(windows, feature = "lab"))]
        {
            let about = said(
                "The cover and the lyrics behind the icons of your desktop, with moving light in the colors of the cover. Your own wallpaper is back when the music ends.",
                "Masaüstü simgelerinin arkasında kapak ve sözler, kapağın renklerinde hareketli ışıkla. Müzik kapanınca kendi duvar kağıdın geri gelir.",
            );
            if self.switch_about(ui, said("Live wallpaper", "Canlı duvar kağıdı"), about, self.extra.wallpaper) {
                self.extra.wallpaper ^= true;
                self.save()
            }
            if self.extra.wallpaper {
                let label = said("Wallpaper frame rate", "Duvar kağıdı kare hızı");
                let about = said(
                    "More frames move smoother and use more of the processor and the graphics card. More than your monitor can show is not seen. Unlimited draws as many as the computer can and may heat it up. Eco mode always uses 30.",
                    "Yüksek kare hızı daha akıcıdır, işlemciyi ve ekran kartını daha çok kullanır. Monitörünün gösterebildiğinden fazlası görünmez. Sınırsız, bilgisayarın çizebildiği kadar çizer ve onu ısıtabilir. Eko modda hep 30 kullanılır.",
                );
                let names = ["60", said("90 (recommended)", "90 (önerilir)"), "120", said("Unlimited", "Sınırsız")];
                let size = library::choice_width(ui, &names);
                if let Some(b) = self.setting_about(ui, label, about, size) {
                    let now = rate(self.extra.wallpaper_fps);
                    let mut at = RATES.iter().position(|r| *r == now).unwrap_or(0);
                    if ui.in_rect("wallpaper-fps", b, |ui| ui.add(Segmented::new(&mut at, &names).width(b.width()))).changed() {
                        self.extra.wallpaper_fps = Some(RATES[at]);
                        self.save()
                    }
                }
                self.wallpaper_options(ui)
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
    fn only_the_offered_rates_count() {
        assert_eq!([None, Some(90), Some(0), Some(75)].map(rate), [60, 90, 0, 60]);
    }
    #[test]
    fn only_the_offered_waits_count() {
        assert_eq!([None, Some(7), Some(0), Some(15), Some(600)].map(minutes), [2, 7, 2, 15, 2]);
    }
}
