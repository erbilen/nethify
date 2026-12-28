//! Liste karıştırıcı: birkaç listenin şarkılarını, her birinin payına göre tek sırada çalar.
use super::*;
use crate::menus::row_back;

/// Karışımın çalarken kullanılan adresi. Spotify'da böyle bir liste yok.
pub const CONTEXT: &str = "nethify:karisim";
/// Karışık listedeki şarkı sınırı.
const MOST: usize = 500;
const WEIGHTS: [i32; 3] = [1, 2, 4];
const LINE: f32 = 46.;

/// Penceredeki seçimler: listelerin adresleri ve payları.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    pub query: String,
    pub picks: Vec<(String, usize)>,
}

fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

/// Her liste kendi içinde karışır, sonra paylarına göre sırayla birer şarkı verirler. Biten liste
/// yerini ötekilere bırakır. Birden çok listede olan şarkı bir kez çalar.
fn blend(lists: Vec<(Vec<Track>, usize)>, mut random: impl FnMut() -> u64) -> Vec<Track> {
    let mut seen = HashSet::new();
    let mut lists: Vec<(Vec<Track>, i32, i32)> = lists
        .into_iter()
        .map(|(mut songs, share)| {
            for n in (1..songs.len()).rev() {
                songs.swap(n, (random() % (n as u64 + 1)) as usize)
            }
            (songs, WEIGHTS[share.min(WEIGHTS.len() - 1)], 0)
        })
        .collect();
    let mut out = Vec::new();
    while out.len() < MOST {
        for (songs, ..) in &mut lists {
            while songs.last().is_some_and(|t| seen.contains(&t.uri)) {
                songs.pop();
            }
        }
        lists.retain(|l| !l.0.is_empty());
        let all: i32 = lists.iter().map(|l| l.1).sum();
        for l in &mut lists {
            l.2 += l.1
        }
        let Some(next) = lists.iter_mut().max_by_key(|l| l.2) else { break };
        next.2 -= all;
        let song = next.0.pop().expect("not empty");
        seen.insert(song.uri.clone());
        out.push(song)
    }
    out
}

impl Desk {
    /// Karıştırılabilecek listeler, klasörlerin içindekiler de. Klasörler ilk istendiğinde yüklenir.
    pub fn blend_lists(&mut self, query: &str) -> Vec<LibraryItem> {
        let mut out: Vec<LibraryItem> = Vec::new();
        let mut open = vec![Route::library()];
        let mut known = HashSet::new();
        while let Some(r) = open.pop() {
            if !known.insert(r.clone()) {
                continue;
            }
            self.ensure(&r);
            let Some(Page::Library(l)) = self.pages.get(&r).map(AsRef::as_ref) else { continue };
            for i in &l.items {
                match i.kind {
                    LibraryKind::Folder => open.push(Route::Library(i.uri.clone())),
                    LibraryKind::LikedSongs | LibraryKind::Playlist if !out.iter().any(|o| o.uri == i.uri) => out.push(i.clone()),
                    _ => {}
                }
            }
        }
        let query = query.trim().to_lowercase();
        out.retain(|i| query.is_empty() || i.name.to_lowercase().contains(&query));
        out
    }

    /// Penceredeki satırlar. Çalmaya basılınca doğru döner.
    pub fn blend_dialog(&mut self, ui: &mut Ui, choice: &mut Choice, lists: &[LibraryItem], a: Rect, close: &mut bool) -> bool {
        let chosen = choice.picks.len();
        let levels = [tr("Low"), tr("Normal"), tr("High")];
        let line = row(ui, 30.);
        text(ui, line, tr("Blend playlists"), 20., Weight::Bold, WHITE);
        let hint = if chosen < 2 { tr("Choose at least two playlists.").to_owned() } else { format!("{} · {}", tf("{count} selected", &[("count", &chosen.to_string())]), tr("Higher shares play more often.")) };
        let line = row(ui, 22.);
        text(ui, line, &hint, 13.5, Weight::Regular, MUTED);
        ui.space(4.);
        let r = ui.add(TextEdit::new(&mut choice.query).search().hint(tr("Search playlists")).width(a.width()));
        ui.ctx.access_label(r.id, tr("Search playlists"));
        ui.space(6.);
        let top = ui.available().top();
        let body = rect(a.left(), top, a.width(), (a.bottom() - 52. - top).max(LINE));
        ui.in_rect("blend-lists", body, |ui| {
            if lists.is_empty() {
                let line = row(ui, LINE);
                text(ui, line, if self.loading.is_empty() { tr("No results") } else { tr("Loading…") }, 14., Weight::Regular, MUTED);
            }
            ScrollArea::new().show(ui, |ui| {
                ui.spacing = 0.;
                for i in lists {
                    let at = choice.picks.iter().position(|p| p.0 == i.uri);
                    let b = row(ui, LINE);
                    let shares = if at.is_some() { 168. } else { 0. };
                    let line = sub(b, 0., 0., b.width() - shares, LINE);
                    let (r, h) = hit_line(ui, ("blend", &i.uri), line, &i.name);
                    if let Some(node) = ui.ctx.access_edit(r.id) {
                        node.role = rust_glass::accessibility::Role::CheckBox;
                        node.toggled(at.is_some());
                    }
                    row_back(ui, b.shrink(1.), h.max(if at.is_some() { 0.5 } else { 0. }));
                    let mark = vec2(b.left() + 20., b.center().y);
                    ui.painter().icon(mark, 20., if at.is_some() { Icon::CheckCircle } else { Icon::PlusCircle }, if at.is_some() { accent_color() } else { MUTED });
                    let liked = i.kind == LibraryKind::LikedSongs;
                    self.cover(ui, sub(b, 40., 6., 34., 34.), &i.art, false, if liked { Icon::Heart } else { Icon::Music });
                    text(ui, sub(line, 84., 0., line.width() - 92., LINE), &i.name, 14.5, Weight::Medium, WHITE);
                    if let Some(n) = at {
                        let place = sub(b, b.width() - shares + 4., 7., shares - 10., LINE - 14.);
                        ui.in_rect(("blend-share", &i.uri), place, |ui| {
                            ui.add(Segmented::new(&mut choice.picks[n].1, &levels).width(place.width()))
                        });
                    }
                    if r.clicked() {
                        match at {
                            Some(n) => drop(choice.picks.remove(n)),
                            None => choice.picks.push((i.uri.clone(), 1)),
                        }
                    }
                }
            })
        });
        menus::buttons(ui, a, tr("Play"), Tone::Main, close) && choice.picks.len() >= 2
    }

    pub fn start_blend(&mut self, ctx: &mut Context, picks: Vec<(String, usize)>) {
        let picks: Vec<(Route, usize)> = picks.into_iter().map(|(uri, share)| (Route::item(&uri), share)).collect();
        for (r, _) in &picks {
            if self.errors.contains_key(r) {
                self.reload(r.clone())
            } else {
                self.ensure(r)
            }
        }
        self.v.pending_play = None;
        self.v.blend = Some(picks);
        ctx.toast(Some(Icon::Shuffle), tr("Loading…"));
        self.blend_tick(ctx)
    }

    /// Seçilen listelerin hepsi gelince çalmaya başlar.
    pub fn blend_tick(&mut self, ctx: &mut Context) {
        let Some(picks) = self.v.blend.take() else { return };
        if picks.iter().any(|(r, _)| self.loading.contains_key(r)) {
            self.v.blend = Some(picks);
            return;
        }
        let mut lists = Vec::new();
        for (r, share) in &picks {
            let Some(Page::List(l)) = self.pages.get(r).map(AsRef::as_ref) else {
                return ctx.toast(Some(Icon::Warning), tr("Try again"));
            };
            let songs = l.tracks.iter().filter(|t| t.is_playable() && t.uri.starts_with("spotify:track:") && !self.track_blocked(t));
            lists.push((songs.cloned().collect(), *share))
        }
        let songs = blend(lists, random);
        if songs.is_empty() {
            return ctx.toast(Some(Icon::Info), tr("No tracks found"));
        }
        self.start(tr("Playlist blend"), CONTEXT, &songs, 0);
        ctx.request_repaint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(name: &str, n: usize) -> Vec<Track> {
        (0..n).map(|i| Track { uri: format!("spotify:track:{name}{i}"), ..Default::default() }).collect()
    }
    fn dice() -> impl FnMut() -> u64 {
        let mut n = 7u64;
        move || {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            n >> 33
        }
    }
    fn count(songs: &[Track], name: &str) -> usize {
        songs.iter().filter(|t| t.uri.starts_with(&format!("spotify:track:{name}"))).count()
    }

    #[test]
    fn each_list_gives_its_share_all_along() {
        let out = blend(vec![(list("a", 400), 2), (list("b", 400), 1), (list("c", 400), 0)], dice());
        assert_eq!(out.len(), MOST);
        for part in out[..490].chunks(70) {
            assert_eq!((count(part, "a"), count(part, "b"), count(part, "c")), (40, 20, 10));
        }
    }

    #[test]
    fn a_short_list_leaves_its_place_to_the_others() {
        let out = blend(vec![(list("a", 3), 2), (list("b", 50), 0), (Vec::new(), 1)], dice());
        assert_eq!((out.len(), count(&out, "a"), count(&out, "b")), (53, 3, 50));
        assert!(blend(Vec::new(), dice()).is_empty());
    }

    #[test]
    fn a_song_of_two_lists_is_played_once_and_the_order_is_mixed() {
        let out = blend(vec![(list("a", 30), 1), (list("a", 40), 1)], dice());
        let different: HashSet<&str> = out.iter().map(|t| t.uri.as_str()).collect();
        assert_eq!((out.len(), different.len()), (40, 40));
        assert!(out.iter().zip(list("a", 40)).any(|(x, y)| x.uri != y.uri));
    }
}
