//! Songs of an own playlist are carried to another place: one of them, or all that are selected.
use super::*;
use actions::PlaylistPosition as Position;
use changes::Change;
use rust_glass::geometry::lerp;
use std::collections::HashSet;

/// How far the pointer goes before a press on a song becomes a drag.
const SLOP: f32 = 6.;
/// This close to the upper and the lower edge the page goes along.
const EDGE: (f32, f32) = (90., 130.);
/// The slowest and the fastest the page goes along, in points per second.
const SPEED: (f32, f32) = (160., 2200.);

/// What hangs on the pointer.
#[derive(Clone)]
struct Carried {
    list: String,
    /// The rows in the order of the list.
    uids: Vec<String>,
    /// The song that was grabbed.
    track: Track,
}

/// Where `moved` rows go when they are let go above the row `slot`, or `None` if nothing would change.
fn landing(uids: &[String], moved: &[String], slot: usize) -> Option<Position> {
    let set: HashSet<&String> = moved.iter().collect();
    let slot = slot.min(uids.len());
    let stays = |u: &&String| !set.contains(u);
    let mut after = uids[..slot].iter().filter(stays).collect::<Vec<_>>();
    after.extend(moved);
    after.extend(uids[slot..].iter().filter(stays));
    if after.into_iter().eq(uids) {
        return None;
    }
    Some(uids[slot..].iter().find(stays).map_or(Position::Bottom, |u| Position::BeforeUid(u.clone())))
}
/// The list is shown whole and in its own order, so a place on the page is a place in the playlist.
fn in_own_order(list: &library::Rows) -> bool {
    list.order.is_none_or(|o| o.len() == list.tracks.len() && o.iter().enumerate().all(|(i, n)| i == *n))
}
/// How fast the page goes along with the pointer at `y`, which came from `from`.
fn pull(y: f32, from: f32, top: f32, bottom: f32) -> f32 {
    let speed = |deep: f32| lerp(SPEED.0, SPEED.1, deep.clamp(0., 1.).powi(2));
    let (up, down) = ((top + EDGE.0 - y) / EDGE.0, (y - bottom + EDGE.1) / EDGE.1);
    if up > 0. && y < from {
        -speed(up)
    } else if down > 0. && y > from {
        speed(down)
    } else {
        0.
    }
}

impl Desk {
    /// The rows of the own playlist `l` that are selected, in the order of the list.
    pub fn selected_rows(&self, l: &PlaylistPage) -> Vec<String> {
        if !self.v.selecting || self.v.selection_uri != canonical_uri(&l.uri) || l.uids.len() != l.tracks.len() {
            return Vec::new();
        }
        l.uids.iter().filter(|id| !id.is_empty() && self.v.selected_tracks.contains(*id)).cloned().collect()
    }
    /// The selected songs go to the top of their playlist.
    pub fn selected_to_top(&mut self, ctx: &mut Context, list: &library::Rows) {
        let Some(l) = list.own else { return };
        if !in_own_order(list) {
            return ctx.toast(Some(Icon::Info), tr("Use custom order and clear the search to move songs."));
        }
        let rows = self.selected_rows(l);
        self.place_rows_at(ctx, l, rows, 0)
    }
    fn place_rows_at(&mut self, ctx: &mut Context, l: &PlaylistPage, rows: Vec<String>, slot: usize) {
        let Some(to) = landing(&l.uids, &rows, slot) else { return };
        let free = self.pending.is_none();
        if free && rows.len() > 1 {
            self.clear_track_selection()
        }
        self.change(ctx, Change::Move(l.uri.clone(), rows, to))
    }
    /// A song is being carried, so letting go of it is no click.
    pub fn carrying(&self, ctx: &Context) -> bool {
        ctx.dragged::<Carried>().is_some()
    }
    /// Picks up the song in the row `src` of `list` when the press `r` on it moves on.
    pub fn pick_up(&mut self, ui: &mut Ui, list: &library::Rows, src: usize, r: &rust_glass::context::Response) {
        let (Some(l), Some(p)) = (list.own, r.pointer) else { return };
        let from = ui.ctx.input.press_origin;
        // Also by the names of the artists and the album, which are links of their own.
        if !ui.ctx.input.down || ui.ctx.dragged_id().is_some() || (p - from).length() <= SLOP || !r.rect.contains(from) || !ui.clip.contains(from) || !ui.ctx.pressed_on(ui.layer) {
            return;
        }
        let (Some(id), Some(track)) = (l.uids.get(src).filter(|id| !id.is_empty() && l.uids.len() == l.tracks.len()), l.tracks.get(src)) else { return };
        if !in_own_order(list) {
            ui.ctx.cancel_press();
            return ui.ctx.toast(Some(Icon::Info), tr("Use custom order and clear the search to move songs."));
        }
        let picked = self.selected_rows(l);
        let uids = if picked.contains(id) { picked } else { vec![id.clone()] };
        let c = Carried { list: list.uri.to_owned(), uids, track: track.clone() };
        ui.ctx.start_drag(r.id, Box::new(c), from - r.rect.min, r.rect.size())
    }
    /// Shows where the carried songs would go in the rows of `area`, each `step` tall, moves the page
    /// along, and puts them there once they are let go.
    pub fn put_down(&mut self, ui: &mut Ui, list: &library::Rows, area: Rect, step: f32) {
        let (Some(l), Some(c), Some(p)) = (list.own, ui.ctx.dragged::<Carried>(), ui.ctx.input.pointer) else { return };
        if c.list != list.uri {
            return;
        }
        let view = ui.clip;
        // Above and below the view the page still goes along.
        let y = p.y.clamp(view.top(), view.bottom());
        let slot = ((y - area.top()) / step).round().clamp(0., l.uids.len() as f32) as usize;
        let accent = accent_color();
        let set: HashSet<&String> = c.uids.iter().collect();
        let first = ((view.top() - area.top()) / step).floor().max(0.) as usize;
        let last = ((view.bottom() - area.top()) / step).ceil().max(0.) as usize;
        for (i, _) in l.uids.iter().enumerate().take(last).skip(first).filter(|(_, id)| set.contains(id)) {
            ui.painter().fill(sub(area, 0., step * i as f32, area.width(), step - 2.), 8., accent.fade(0.16))
        }
        let place = Rect { min: vec2(area.left(), ui.ctx.screen.top()), max: vec2(area.right(), ui.ctx.screen.bottom()) };
        if !place.contains(p) {
            return;
        }
        if landing(&l.uids, &c.uids, slot).is_some() {
            self.v.carry_place = Some(slot + 1 - l.uids[..slot].iter().filter(|id| set.contains(id)).count());
            let y = area.top() + step * slot as f32 - 1.5;
            ui.painter().fill(rect(area.left(), y, area.width(), 3.), Corner::Capsule, accent)
        }
        // In the Apple Music version the page goes on below the bars.
        let bars = if css::apple() { (50., 70.) } else { (0., 0.) };
        self.v.carry_speed = pull(y, ui.ctx.input.press_origin.y, view.top() + bars.0, view.bottom() - bars.1);
        if let Some(c) = ui.ctx.take_drop::<Carried>(place) {
            self.v.carry_speed = 0.;
            self.place_rows_at(ui.ctx, l, c.uids, slot)
        }
    }
    /// The songs next to the pointer while they are carried.
    pub fn carried_preview(&mut self, ctx: &mut Context) {
        let (Some(c), Some(p)) = (ctx.dragged::<Carried>(), ctx.input.pointer) else { return };
        ctx.cursor = rust_glass::context::Cursor::Grab;
        let s = ctx.screen;
        let (w, h) = (236f32.min((s.width() - 16.).max(140.)), 52.);
        let x = (p.x + 14.).clamp(s.left() + 8., (s.right() - w - 8.).max(s.left() + 8.));
        let y = (p.y + 12.).clamp(s.top() + 8., (s.bottom() - h - 8.).max(s.top() + 8.));
        let a = rect(x, y, w, h);
        let layer = ctx.layer(Id::new("carried-songs"), Order::Tooltip);
        let mut ui = Ui::new(ctx, layer, Id::new("carried-songs"), a);
        if css::spotify() {
            ui.painter().fill(a, 10., spotify::card_color());
            ui.painter().stroke(a, 10., 1.2, Color::white(0.18))
        } else {
            let mut g = rust_glass::material::Glass::new(a, Corner::Radius(16.), ui.ctx.theme.thick);
            ui.ctx.prepare_glass(Id::new("carried-songs-glass"), &mut g, true);
            ui.painter().glass(&g)
        }
        self.cover(&mut ui, sub(a, 8., 8., 36., 36.), &c.track.art, false, Icon::Music);
        let title = match c.uids.len() {
            1 => item_title(&c.track.uri, &c.track.title).to_owned(),
            n => i18n::tn("{count} track", "{count} tracks", n as u64),
        };
        // The rows show no numbers while songs are selected.
        let below = match self.v.carry_place.take() {
            Some(n) => format!("→ #{}", format_count(n as u64)),
            None => tr("No change").to_owned(),
        };
        text(&mut ui, sub(a, 54., 7., w - 66., 20.), &title, 13.5, Weight::Semibold, WHITE);
        text(&mut ui, sub(a, 54., 27., w - 66., 18.), &below, 12., Weight::Regular, MUTED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ids(names: &str) -> Vec<String> {
        names.chars().map(String::from).collect()
    }
    /// The page shows the new order at once, as it will be on Spotify.
    fn moved(list: &str, rows: &str, slot: usize) -> Option<String> {
        let uids = ids(list);
        let to = landing(&uids, &ids(rows), slot)?;
        let tracks = uids.iter().map(|u| Track { uri: u.clone(), ..Default::default() }).collect();
        let mut p = Page::List(PlaylistPage { tracks, uids, ..Default::default() });
        Change::Move("p".into(), ids(rows), to).preview(&mut p, false);
        let Page::List(l) = p else { panic!() };
        assert!(l.tracks.iter().map(|t| &t.uri).eq(&l.uids), "a song lost its row");
        Some(l.uids.concat())
    }
    #[test]
    fn songs_land_where_the_line_is() {
        assert_eq!(moved("abcdef", "e", 1).unwrap(), "aebcdf");
        assert_eq!(moved("abcdef", "ef", 1).unwrap(), "aefbcd");
        assert_eq!(moved("abcdef", "bf", 0).unwrap(), "bfacde");
        assert_eq!(moved("abcdef", "ab", 6).unwrap(), "cdefab");
        // Between two that go along, and right before one of them.
        assert_eq!(moved("abcdef", "be", 3).unwrap(), "acbedf");
        assert_eq!(moved("abcdef", "be", 1).unwrap(), "abecdf");
        assert_eq!(moved("abcdef", "c", 2), None);
        assert_eq!(moved("abcdef", "cd", 3), None);
        assert_eq!(moved("abcdef", "f", 6), None);
    }
    #[test]
    fn the_page_goes_along_only_at_its_edges() {
        assert_eq!(pull(400., 500., 0., 800.), 0.);
        assert!(pull(10., 500., 0., 800.) < pull(80., 500., 0., 800.));
        assert!(pull(790., 500., 0., 800.) > 0.);
        // A song at the edge that is only just picked up does not run away.
        assert_eq!(pull(780., 785., 0., 800.), 0.);
    }
}
