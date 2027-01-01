//! Blue dots that lead to what an update has brought, and the word "New" on it. Each of them is seen once.
//!
//! The way goes from the picture of the listener over the settings to the part with the new setting.
//! A new setting needs one line in [`ALL`] and nothing else. Lines of old versions can go.
use super::*;
use std::cell::RefCell;

/// How far a listener has followed the way to something new.
const MENU: u8 = 1;
const SETTINGS: u8 = 2;
/// The page that has it is open.
const PAGE: u8 = 3;
/// The title above it was seen.
const TITLE: u8 = 4;
const SEEN: u8 = 5;

const BLUE: u32 = 0x0a84ff;

struct Fresh {
    /// Kept in the settings of the listener. Never used again for something else.
    id: &'static str,
    /// The words of its line in English and Turkish, as they stand there.
    label: (&'static str, &'static str),
    /// The title above it. Empty if it has none of its own.
    title: (&'static str, &'static str),
    /// It is in the tab "Appearance", not in the settings themselves.
    appearance: bool,
    /// This system has it.
    here: bool,
}
const WALLPAPER: bool = cfg!(any(windows, feature = "lab"));
const AMBIENT: (&str, &str) = ("Ambient screen", "Ortam ekranı");
const OBS: (&str, &str) = ("Streaming with OBS", "OBS ile yayın");
const ALL: &[Fresh] = &[
    Fresh { id: "obs", label: ("Now playing overlay for OBS", "OBS için Şimdi Çalıyor katmanı"), title: OBS, appearance: false, here: true },
    Fresh { id: "obs-look", label: ("Look of the overlay", "Katmanın tarzı"), title: OBS, appearance: false, here: true },
    Fresh { id: "wallpaper", label: ("Live wallpaper", "Canlı duvar kağıdı"), title: AMBIENT, appearance: true, here: WALLPAPER },
    Fresh { id: "wallpaper-look", label: ("Wallpaper style", "Duvar kağıdı tarzı"), title: AMBIENT, appearance: true, here: WALLPAPER },
    Fresh { id: "wallpaper-beat", label: ("Wallpaper moves with the beat", "Duvar kağıdı ritimle hareket etsin"), title: AMBIENT, appearance: true, here: WALLPAPER },
    Fresh { id: "wallpaper-clock", label: ("Clock on the wallpaper", "Duvar kağıdında saat ve tarih"), title: AMBIENT, appearance: true, here: WALLPAPER },
    Fresh { id: "wallpaper-monitor", label: ("Wallpaper monitor", "Duvar kağıdı monitörü"), title: AMBIENT, appearance: true, here: WALLPAPER },
    Fresh { id: "icon-liquid", label: ("App icon", ""), title: ("", ""), appearance: true, here: icons::TO_CHOOSE },
];

/// For each new thing how far the listener got. What is missing is not known to them at all.
pub type Followed = std::collections::BTreeMap<String, u8>;

/// Nothing is new for somebody who starts with this version.
pub fn all_known() -> Followed {
    ALL.iter().map(|f| (f.id.to_owned(), SEEN)).collect()
}
fn level(followed: &Followed, f: &Fresh) -> u8 {
    followed.get(f.id).copied().unwrap_or(0)
}
/// Whether something here is still to be found behind this step.
fn leads(followed: &Followed, step: u8) -> bool {
    ALL.iter().any(|f| f.here && level(followed, f) < step)
}
/// Remembers that the listener got this far with what `which` picks. Returns whether that is news.
fn reach(followed: &mut Followed, step: u8, which: impl Fn(&Fresh) -> bool) -> bool {
    let mut moved = false;
    for f in ALL.iter().filter(|f| f.here && which(f)) {
        if level(followed, f) < step {
            followed.insert(f.id.to_owned(), step);
            moved = true
        }
    }
    moved
}
fn words((english, turkish): (&'static str, &'static str)) -> &'static str {
    if turkish.is_empty() { tr(english) } else { said(english, turkish) }
}

/// A dot or the word behind these words on the page that is open.
struct Mark {
    words: &'static str,
    word: bool,
    seen: bool,
}
thread_local! {
    static MARKS: RefCell<Vec<Mark>> = const { RefCell::new(Vec::new()) };
}
/// What a page marks when it is opened at this point of the way.
fn marks(followed: &Followed, appearance: bool) -> Vec<Mark> {
    let mut all: Vec<Mark> = Vec::new();
    let mut add = |words: &'static str, word: bool| {
        if !words.is_empty() && !all.iter().any(|m| m.words == words) {
            all.push(Mark { words, word, seen: false })
        }
    };
    for f in ALL.iter().filter(|f| f.here) {
        let at = level(followed, f);
        if f.appearance == appearance {
            if at < SEEN {
                add(words(f.label), true)
            }
            if at < TITLE && !f.title.0.is_empty() {
                add(words(f.title), false)
            }
        } else if f.appearance && at < PAGE {
            add(tr("Appearance"), false);
            add(tr("Theme settings, zoom and performance"), false)
        }
    }
    all
}

/// Room that the mark behind these words takes, if they have one.
pub fn room(ui: &mut Ui, words: &str) -> f32 {
    match MARKS.with_borrow(|all| all.iter().find(|m| m.words == words).map(|m| m.word)) {
        Some(true) => 10. + word_width(ui),
        Some(false) => 18.,
        None => 0.,
    }
}
fn word_width(ui: &mut Ui) -> f32 {
    (ui.ctx.measure(tr("New|badge"), 11., Weight::Semibold).x + 14.).ceil()
}
/// Draws the mark of these words, if they have one. They end at `end`.
pub fn mark(ui: &mut Ui, words: &str, end: Vec2) {
    let Some(word) = MARKS.with_borrow(|all| all.iter().find(|m| m.words == words).map(|m| m.word)) else { return };
    let middle = if word {
        let b = rect(end.x + 10., (end.y - 9.).round(), word_width(ui), 18.);
        ui.painter().fill(b, Corner::Capsule, Color::hex(BLUE));
        let l = ui.layout_text(tr("New|badge"), &TextStyle::new(11.).weight(Weight::Semibold));
        let ink = if css::apple() { always_white(ui.ctx) } else { Color::WHITE };
        let at = b.center() - l.size * 0.5;
        ui.painter().text(vec2(at.x.round(), at.y.round()), &l, ink);
        b.center()
    } else {
        let at = vec2(end.x + 13., end.y);
        dot(ui, at);
        at
    };
    // Below the edge of the page nobody has seen it yet.
    if ui.clip.intersect(ui.ctx.screen).contains(middle) {
        MARKS.with_borrow_mut(|all| all.iter_mut().filter(|m| m.words == words).for_each(|m| m.seen = true))
    }
}
pub fn dot(ui: &mut Ui, at: Vec2) {
    ui.painter().fill(Rect::from_center_size(at, vec2(8., 8.)), Corner::Capsule, Color::hex(BLUE))
}
/// The dot on the picture of the listener, with an edge that parts it from the picture.
pub fn dot_on(ui: &mut Ui, at: Vec2) {
    ui.painter().fill(Rect::from_center_size(at, vec2(13., 13.)), Corner::Capsule, Color::black(0.55));
    ui.painter().fill(Rect::from_center_size(at, vec2(10., 10.)), Corner::Capsule, Color::hex(BLUE))
}

/// The page that is open, and how far the way was followed when it was opened. So its marks stay until
/// it is left.
pub struct Visit {
    page: (Route, bool),
    before: Followed,
}

impl Desk {
    /// Whether the picture of the listener leads to something new.
    pub fn fresh_on_me(&self) -> bool {
        leads(&self.extra.followed, MENU)
    }
    /// Whether an entry for the settings does.
    pub fn fresh_in_settings(&self) -> bool {
        leads(&self.extra.followed, SETTINGS)
    }
    /// Once per frame, after the page was drawn. Under the notes of a release it is not seen.
    pub fn follow_fresh(&mut self, ctx: &mut Context, covered: bool) {
        let page = (self.route.clone(), self.themes.adjusting);
        let appearance = page.1 && page.0 == Route::Themes;
        let open = !covered && !self.v.expanded;
        let opened = self.v.fresh.as_ref().is_none_or(|v| v.page != page);
        let drawn = MARKS.take();
        let followed = &mut self.extra.followed;
        let mut moved = false;
        if opened {
            self.v.fresh = Some(Visit { page, before: followed.clone() })
        } else if open {
            for m in drawn.iter().filter(|m| m.seen) {
                moved |= if m.word {
                    reach(followed, SEEN, |f| words(f.label) == m.words)
                } else {
                    reach(followed, TITLE, |f| f.appearance == appearance && !f.title.0.is_empty() && words(f.title) == m.words)
                }
            }
        }
        if open {
            if matches!(self.v.menu, Some(menus::Menu::Account)) {
                moved |= reach(followed, MENU, |_| true)
            }
            if self.route == Route::Settings {
                moved |= reach(followed, SETTINGS, |_| true)
            }
            if appearance {
                moved |= reach(followed, PAGE, |f| f.appearance)
            }
        }
        if appearance || self.route == Route::Settings {
            if let Some(v) = &self.v.fresh {
                MARKS.set(marks(&v.before, appearance))
            }
        }
        if moved {
            self.save()
        }
        if moved || opened {
            ctx.request_repaint()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_new_for_a_new_listener() {
        let known = all_known();
        assert!(!leads(&known, MENU) && !leads(&known, SETTINGS));
        assert!(marks(&known, true).is_empty() && marks(&known, false).is_empty());
    }
    #[test]
    fn every_step_of_the_way_is_seen_once() {
        if !ALL.iter().any(|f| f.here && f.appearance) {
            return;
        }
        let words_on = |way: &Followed, page| marks(way, page).iter().filter(|m| m.word).count();
        let mut way = Followed::new();
        assert!(leads(&way, MENU) && leads(&way, SETTINGS));
        assert!(reach(&mut way, MENU, |_| true) && !reach(&mut way, MENU, |_| true));
        assert!(!leads(&way, MENU) && leads(&way, SETTINGS), "the menu leads on");
        assert!(marks(&way, false).iter().any(|m| !m.word));
        reach(&mut way, PAGE, |_| true);
        assert!(!leads(&way, SETTINGS), "somebody who took another way needs none of it");
        assert!(!marks(&way, false).iter().any(|m| m.words == tr("Appearance")));
        assert!(words_on(&way, true) > 0 && words_on(&way, false) > 0);
        reach(&mut way, SEEN, |_| true);
        assert!(marks(&way, true).is_empty() && marks(&way, false).is_empty());
        assert!(!reach(&mut way, MENU, |_| true) && !leads(&way, MENU), "and nothing starts again");
    }
    #[test]
    fn what_a_later_version_brings_is_new() {
        let mut way = all_known();
        let Some(f) = ALL.iter().find(|f| f.here) else { return };
        way.remove(f.id);
        way.insert("of-an-old-version".into(), SEEN);
        assert!(leads(&way, MENU));
        assert_eq!(marks(&way, f.appearance).iter().filter(|m| m.word).count(), 1);
    }
    #[test]
    fn names_are_used_once() {
        let ids: HashSet<_> = ALL.iter().map(|f| f.id).collect();
        assert_eq!(ids.len(), ALL.len());
    }
}
