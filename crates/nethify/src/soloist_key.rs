//! İlk açılışta Soloist'i hazırlayan pencere: anahtar burada girilir, komut yazmak gerekmez.
use super::*;
use crate::soloist::Step;
use rust_glass::context::HostCommand;
use rust_glass::text::TextAlign;

const KEYS: &str = "https://developer.spotify.com/dashboard/soloist";

pub struct Form {
    key: String,
    opened: f64,
    /// Ayarlardan açıldı, çalışan anahtar değişecek.
    change: bool,
    focus: bool,
    /// Alan bir önceki karede seçiliydi: Enter seçimi kaldırır.
    typing: bool,
    last: Step,
}
impl Form {
    pub fn new(now: f64, change: bool) -> Self {
        Self { key: String::new(), opened: now, change, focus: true, typing: false, last: Step::Key }
    }
}

pub enum Act {
    Close,
    Retry,
    Save(String),
}

/// Soloist'in kabul ettiği biçim. Doğru olup olmadığını yalnız Spotify bilir.
pub fn valid(key: &str) -> bool {
    (1..=4096).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic())
}

/// Ortalı, birkaç satıra bölünebilen yazı.
fn lines(ui: &mut Ui, a: Rect, s: &str, c: Color) {
    let style = TextStyle::new(14.).weight(Weight::Medium).wrap(a.width()).align(TextAlign::Center);
    let words = ui.ctx.text.layout(s, &style);
    ui.painter().text(vec2((a.center().x - words.size.x * 0.5).round(), a.top()), &words, c);
}

pub fn window(ctx: &mut Context, form: &mut Form, step: Step, wrong: bool) -> Option<Act> {
    let t = if ctx.theme.reduce_motion { 1. } else { stage::phase(ctx.time, form.opened, 0.3).clamp(0., 1.) };
    if t < 1. {
        ctx.request_repaint()
    }
    // Soloist'in durumu başka bir iş parçacığında değişir.
    ctx.request_repaint_after(Duration::from_millis(250));
    let screen = ctx.screen;
    let block = ctx.layer(Id::new("soloist-scrim"), Order::Modal);
    ctx.interact(Id::new("soloist-block"), screen, screen, block, Sense::Click);
    ctx.painter(block, screen).fill(screen, 0., Color::black(0.5 * t));
    ctx.clear_focus_list();
    welcome_panel("soloist", screen, t, 0.).order(Order::Popup).show(ctx, |ui| {
        let a = ui.available();
        let w = a.width();
        let (secondary, primary) = updater::two_buttons(ui, a, tr("Close"));
        if step == Step::Pair {
            welcome_header(ui, tr("Choose Nethify in Spotify"), "", t, true);
            let how = tr("Open Spotify on your phone or computer on the same network, play something and choose “Nethify” in its device list.");
            lines(ui, sub(a, 20., 122., w - 40., 80.), how, text_color());
            ui.in_rect("busy", sub(a, w * 0.5 - 14., 228., 28., 28.), |ui| {
                ui.spinner();
            });
            if updater::update_primary(ui, primary, tr("Change key"), false, 0., false) {
                (form.change, form.focus) = (true, true);
            }
            return updater::update_secondary(ui, secondary, tr("Close")).then_some(Act::Close);
        }
        let busy = matches!(step, Step::Saving | Step::Loading);
        welcome_header(ui, tr("Set up playback"), "", t, busy);
        lines(ui, sub(a, 10., 108., w - 20., 40.), tr("Spotify’s own player, Soloist, plays the songs. It needs your personal key once."), muted_color());
        let label = tr("Get a key");
        let size = (ui.ctx.measure(label, 14., Weight::Semibold).x + 40.).min(w);
        if pill(ui, "soloist-get", sub(a, (w - size) * 0.5, 160., size, 34.), label, None, true) {
            ui.ctx.host_commands.push(HostCommand::OpenUrl(KEYS.into()))
        }
        let field = sub(a, 0., 208., w, 38.);
        let r = ui.in_rect("soloist-key", field, |ui| ui.add(TextEdit::new(&mut form.key).password().hint(tr("Paste your key here")).width(field.width())));
        let entered = std::mem::replace(&mut form.typing, r.focused) && ui.ctx.input.take_key(Key::Enter);
        form.focus |= entered;
        if std::mem::take(&mut form.focus) {
            ui.ctx.set_focus(Some(r.id))
        }
        let (note, color) = match step {
            Step::Loading => (tr("Downloading Spotify’s player…"), muted_color()),
            Step::Failed => (tr("Couldn’t download Spotify’s player. Check your connection."), text_color()),
            _ if wrong => (tr("This key can’t be used. Copy it again."), text_color()),
            _ => (tr("The key stays on this computer. Spotify Premium is required."), muted_color()),
        };
        lines(ui, sub(a, 0., 257., w, 40.), note, color);
        let closed = updater::update_secondary(ui, secondary, tr("Close"));
        if step == Step::Failed {
            if updater::update_primary(ui, primary, tr("Try again"), false, 0., false) {
                return Some(Act::Retry);
            }
        } else {
            let ready = step == Step::Key && valid(form.key.trim());
            if ui.add_enabled(ready, |ui| updater::update_primary(ui, primary, tr("Finish"), false, 0., false)) || ready && entered {
                return Some(Act::Save(std::mem::take(&mut form.key).trim().into()));
            }
        }
        closed.then_some(Act::Close)
    })
}

impl Desk {
    pub fn close_soloist(&mut self, ctx: &mut Context) {
        self.v.soloist = None;
        self.v.soloist_off = true;
        ctx.set_focus(None);
    }
    pub fn soloist_window(&mut self, ctx: &mut Context, covered: bool) {
        let (step, wrong) = crate::soloist::step();
        // Kapatılan pencere, bir şarkı çalınmak istenince yeniden açılır.
        if crate::soloist::wanted() {
            self.v.soloist_off = false
        }
        let Some(mut form) = self.v.soloist.take() else {
            if step.is_some() && !self.v.soloist_off && !covered && self.v.menu.is_none() && !self.updater.visible() {
                self.v.soloist = Some(Form::new(ctx.time, false));
                ctx.request_repaint()
            }
            return;
        };
        let shown = match step {
            Some(Step::Pair) | None if form.change => Step::Key,
            Some(step) => step,
            None => {
                if matches!(form.last, Step::Saving | Step::Pair) {
                    ctx.toast(Some(Icon::Check), tr("Everything is ready. Enjoy the music!"))
                }
                return ctx.set_focus(None);
            }
        };
        form.last = shown;
        self.v.editing = true;
        match window(ctx, &mut form, shown, wrong) {
            Some(Act::Close) => return self.close_soloist(ctx),
            Some(Act::Retry) => crate::soloist::retry(),
            Some(Act::Save(key)) => {
                form.change = false;
                crate::soloist::save_key(key)
            }
            None => {}
        }
        self.v.soloist = Some(form)
    }
}

#[test]
fn a_key_is_one_word() {
    assert!(valid("AbC-123_x") && valid(&"a".repeat(4096)));
    for bad in ["", "iki kelime", "satır\nsonu", "ş", &"a".repeat(4097)] {
        assert!(!valid(bad), "{bad:?}");
    }
}
