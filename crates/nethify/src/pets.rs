//! The pixel cat and dog next to the Dynamic Island. Only pictures: where they stand is up to the island.
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

/// Pixels of a picture. The animal is [`TALL`] high and stands at the bottom, a jump and the hearts go above.
pub const W: usize = 24;
pub const H: usize = 24;
const TALL: usize = 16;
/// How long the music is quiet before they fall asleep, in seconds.
const TIRED: f32 = 20.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pets {
    #[default]
    None,
    Cat,
    Dog,
    Both,
}
impl Pets {
    pub const ALL: [Self; 4] = [Self::None, Self::Cat, Self::Dog, Self::Both];
    /// Who stands on the left of the island and who on its right.
    pub fn sides(self) -> [Option<Pet>; 2] {
        match self {
            Self::None => [None, None],
            Self::Cat => [None, Some(Pet::Cat)],
            Self::Dog => [None, Some(Pet::Dog)],
            Self::Both => [Some(Pet::Cat), Some(Pet::Dog)],
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pet {
    Cat,
    Dog,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Dances,
    Waits,
    Sleeps,
    /// The pointer is on it.
    Happy,
}
/// `quiet` is how long nothing has played, in seconds.
pub fn mood(playing: bool, quiet: f32, petted: bool) -> Mood {
    match (petted, playing) {
        (true, _) => Mood::Happy,
        (_, true) => Mood::Dances,
        _ if quiet >= TIRED => Mood::Sleeps,
        _ => Mood::Waits,
    }
}
pub type Picture = [[Option<[u8; 3]>; W]; H];

/// The parts in `pets.txt`, a letter for each pixel.
static PARTS: LazyLock<HashMap<&str, Vec<&[u8]>>> = LazyLock::new(|| {
    let mut parts: HashMap<&str, Vec<&[u8]>> = HashMap::new();
    let mut name = "";
    for line in include_str!("pets.txt").lines() {
        match line.strip_prefix('@') {
            Some(new) => name = new,
            None => parts.entry(name).or_default().push(line.as_bytes()),
        }
    }
    parts
});
/// Breeds in English and Turkish, with the word for them in `pets.txt` and the two colors of their fur.
type Breed = (&'static str, &'static str, &'static str, [[u8; 3]; 2]);
const CATS: [Breed; 4] = [
    ("Tabby", "Tekir", "tabby", [[244, 160, 70], [205, 110, 40]]),
    ("Siamese", "Siyam", "siamese", [[240, 222, 190], [112, 78, 66]]),
    ("Persian", "İran", "persian", [[172, 176, 192], [128, 132, 152]]),
    ("Turkish Van", "Van", "van", [[255, 250, 240], [216, 206, 204]]),
];
const DOGS: [Breed; 4] = [
    ("Beagle", "Beagle", "beagle", [[214, 160, 104], [128, 80, 50]]),
    ("Golden", "Golden", "golden", [[236, 184, 104], [202, 140, 66]]),
    ("Husky", "Husky", "husky", [[186, 192, 206], [92, 100, 122]]),
    ("Kangal", "Kangal", "kangal", [[226, 194, 146], [122, 92, 74]]),
];
/// Colors of the fur besides the usual one of the breed.
const FURS: [(&str, &str, [[u8; 3]; 2]); 6] = [
    ("Orange", "Turuncu", [[244, 160, 70], [205, 110, 40]]),
    ("Gray", "Gri", [[166, 172, 188], [112, 118, 138]]),
    ("Black", "Siyah", [[84, 80, 96], [58, 54, 68]]),
    ("White", "Beyaz", [[244, 240, 234], [204, 200, 204]]),
    ("Brown", "Kahverengi", [[156, 104, 68], [104, 66, 44]]),
    ("Cream", "Krem", [[246, 222, 178], [214, 180, 128]]),
];
/// What one of them looks like: places in the lists above, and 0 for the usual color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Coat {
    pub breed: usize,
    pub fur: usize,
}
impl Pet {
    fn all(self) -> &'static [Breed; 4] {
        match self {
            Self::Cat => &CATS,
            Self::Dog => &DOGS,
        }
    }
    pub fn breeds(self, turkish: bool) -> [&'static str; 4] {
        self.all().map(|b| if turkish { b.1 } else { b.0 })
    }
}
pub fn furs(turkish: bool) -> [&'static str; 7] {
    let usual = if turkish { "Doğal" } else { "Natural" };
    std::array::from_fn(|n| n.checked_sub(1).map_or(usual, |n| if turkish { FURS[n].1 } else { FURS[n].0 }))
}
fn color(letter: u8, fur: [[u8; 3]; 2]) -> Option<[u8; 3]> {
    Some(match letter {
        b'K' => [38, 28, 40],
        b'O' => fur[0],
        b'D' => fur[1],
        b'W' => [255, 250, 240],
        b'P' => [255, 150, 165],
        b'R' => [225, 60, 70],
        b'Y' => [255, 205, 70],
        b'G' => [90, 180, 255],
        b'E' => [40, 200, 120],
        // The muzzle of a Kangal.
        b'N' => [66, 50, 52],
        _ => return None,
    })
}
/// Draws a part as if the letters in `as_if` were others.
fn put(to: &mut Picture, part: &str, down: usize, fur: [[u8; 3]; 2], as_if: &[(u8, u8)]) {
    let Some(rows) = PARTS.get(part) else { return };
    for (y, row) in rows.iter().enumerate() {
        for (x, &letter) in row.iter().enumerate().take(W) {
            let letter = as_if.iter().find(|l| l.0 == letter).map_or(letter, |l| l.1);
            if let (Some(c), Some(line)) = (color(letter, fur), to.get_mut(down + y)) {
                line[x] = Some(c)
            }
        }
    }
}
const HEART: [&str; 4] = ["R.R", "RRR", "RRR", ".R."];
const SNORE: [&str; 4] = ["WWW", "..W", ".W.", "WWW"];
fn sign(to: &mut Picture, sign: &[&str], x: usize, y: usize) {
    for (n, row) in sign.iter().enumerate() {
        for (m, letter) in row.bytes().enumerate() {
            if let (Some(c), Some(p)) = (color(letter, [[0; 3]; 2]), to.get_mut(y + n).and_then(|l| l.get_mut(x + m))) {
                *p = Some(c)
            }
        }
    }
}
/// The animal `t` seconds after it came. `still` is for people who want less motion.
/// It looks to the right, or to the left if it is `turned`.
pub fn draw(pet: Pet, coat: Coat, mood: Mood, t: f32, still: bool, turned: bool) -> Picture {
    let mut to: Picture = [[None; W]; H];
    let step = |per_second: f32, of: usize| if still { 0 } else { (t * per_second) as usize % of };
    let ground = H - TALL;
    let (_, _, breed, usual) = pet.all()[coat.breed.min(3)];
    let fur = coat.fur.checked_sub(1).and_then(|n| FURS.get(n)).map_or(usual, |f| f.2);
    let kind = if pet == Pet::Cat { "cat" } else { "dog" };
    if mood == Mood::Sleeps {
        // It breathes by a pixel.
        put(&mut to, &format!("{kind} {breed} sleep"), ground, fur, &[]);
        if turned {
            to.iter_mut().for_each(|l| l.reverse())
        }
        if !still {
            let rise = step(1.5, 4);
            let x = 19 + rise % 2;
            sign(&mut to, &SNORE, if turned { W - 3 - x } else { x }, 9 - rise * 2)
        }
        return to;
    }
    let (hop, tail, legs) = match mood {
        Mood::Dances => ([0, 1, 2, 1][step(8., 4)], [0, 1, 2, 1][step(8., 4)], step(4., 2)),
        Mood::Happy => ([0, 2, 3, 2][step(10., 4)], [0, 1, 2, 1][step(12., 4)], step(5., 2)),
        // Dogs wag their tail faster than cats.
        _ => (0, [0, 1, 2, 1][step(if pet == Pet::Dog { 5. } else { 2.5 }, 4)], 0),
    };
    let down = ground - hop;
    let shut = mood == Mood::Waits && !still && t % 3.2 > 3.05 || mood == Mood::Happy && !still;
    // Closed eyes have the color of the darker fur, and so have those of dogs when they are open.
    let eyes: &[(u8, u8)] = if shut { &[(b'E', b'D'), (b'G', b'D')] } else if pet == Pet::Dog { &[(b'E', b'K')] } else { &[] };
    let tails = if matches!(breed, "persian" | "golden" | "husky") { "fluffy" } else { kind };
    let (tail_as, legs_as): (&[(u8, u8)], &[(u8, u8)]) = match breed {
        "siamese" => (&[(b'O', b'D')], &[(b'O', b'D'), (b'W', b'D')]),
        "persian" => (&[], &[(b'W', b'O')]),
        "van" => (&[], &[(b'O', b'W')]),
        "kangal" => (&[(b'W', b'D')], &[]),
        _ => (&[], &[]),
    };
    put(&mut to, &format!("{tails} tail{tail}"), down + 3, fur, tail_as);
    put(&mut to, &format!("{kind} {breed} body"), down, fur, eyes);
    put(&mut to, &format!("{kind} legs{legs}"), down + 13, fur, legs_as);
    if turned {
        to.iter_mut().for_each(|l| l.reverse())
    }
    if mood == Mood::Happy {
        sign(&mut to, &HEART, if turned { W - 8 } else { 5 }, 6 - step(4., 4))
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Mood; 4] = [Mood::Dances, Mood::Waits, Mood::Sleeps, Mood::Happy];

    fn every() -> impl Iterator<Item = (Pet, Coat)> {
        [Pet::Cat, Pet::Dog].into_iter().flat_map(|p| (0..4).map(move |breed| (p, Coat { breed, fur: 0 })))
    }
    #[test]
    fn every_part_is_there_in_full() {
        let known = |name: String, rows: usize| {
            let lines = &PARTS[name.as_str()];
            assert_eq!(lines.len(), rows, "{name}");
            assert!(lines.iter().all(|l| l.len() == W && l.iter().all(|c| *c == b'.' || color(*c, [[0; 3]; 2]).is_some())), "{name}")
        };
        for (kind, pet) in [("cat", Pet::Cat), ("dog", Pet::Dog)] {
            for breed in pet.all() {
                known(format!("{kind} {} body", breed.2), 13);
                known(format!("{kind} {} sleep", breed.2), 16)
            }
            (0..2).for_each(|n| known(format!("{kind} legs{n}"), 3));
            (0..3).for_each(|n| known(format!("{kind} tail{n}"), 6))
        }
        (0..3).for_each(|n| known(format!("fluffy tail{n}"), 6))
    }
    #[test]
    fn they_move_unless_they_are_to_be_still() {
        for (pet, coat) in every() {
            for mood in ALL {
                let frames = |still| (0..80).map(|n| draw(pet, coat, mood, n as f32 / 20., still, false)).collect::<Vec<_>>();
                assert!(frames(false).windows(2).any(|w| w[0] != w[1]), "{pet:?} {coat:?} {mood:?}");
                assert!(frames(true).windows(2).all(|w| w[0] == w[1]), "{pet:?} {coat:?} {mood:?}");
            }
        }
    }
    #[test]
    fn every_breed_and_color_looks_different() {
        let mut seen = std::collections::HashSet::new();
        for (pet, coat) in every() {
            for fur in 0..furs(false).len() {
                // Some breeds usually have one of the colors to choose from.
                let usual = fur > 0 && FURS[fur - 1].2 == pet.all()[coat.breed].3;
                assert!(seen.insert(draw(pet, Coat { fur, ..coat }, Mood::Waits, 0., true, false)) != usual, "{pet:?} {coat:?} {fur}")
            }
        }
        // Settings of another version do not break it.
        draw(Pet::Cat, Coat { breed: 90, fur: 90 }, Mood::Dances, 1., false, true);
    }
    #[test]
    fn a_van_cat_is_white_with_a_blue_and_a_green_eye() {
        let cat = draw(Pet::Cat, Coat { breed: 3, fur: 0 }, Mood::Waits, 0., true, false);
        let eyes = &cat[H - TALL + 5];
        assert_eq!((eyes[14], eyes[17]), (Some([90, 180, 255]), Some([40, 200, 120])));
        for c in [b'O', b'D', b'W'].map(|l| color(l, CATS[3].3).unwrap()) {
            assert!(c.iter().all(|v| *v > 200), "{c:?}")
        }
    }
    #[test]
    fn nobody_comes_unasked() {
        // Neither on a new install nor with the settings of an older version, even with the island on.
        assert_eq!(crate::model::Extras::default().pets, Pets::None);
        let old: crate::model::Extras = serde_json::from_str(r#"{"island":true,"island_pinned":true}"#).unwrap();
        assert!(old.island && old.pets == Pets::None);
        assert_eq!(old.pets.sides(), [None, None])
    }
    #[test]
    fn they_dance_wait_and_fall_asleep() {
        assert_eq!(mood(true, 0., false), Mood::Dances);
        assert_eq!((mood(false, 3., false), mood(false, 60., false)), (Mood::Waits, Mood::Sleeps));
        assert_eq!(mood(false, 60., true), Mood::Happy);
        assert_eq!(Pets::Both.sides(), [Some(Pet::Cat), Some(Pet::Dog)]);
        assert_eq!(Pets::None.sides(), [None, None]);
    }
    /// With `NETHIFY_PETS` set to a file, a sheet of them is saved there.
    #[test]
    fn a_sheet_of_them() {
        let Some(file) = std::env::var_os("NETHIFY_PETS") else { return };
        let mut sheet = image::RgbImage::from_pixel(W as u32 * 8 * 5, H as u32 * 8 * 5, image::Rgb([70, 90, 140]));
        for (row, (pet, coat)) in every().enumerate() {
            let shown = [(Mood::Dances, 0.13, 0), (Mood::Dances, 0.38, 0), (Mood::Waits, 0.5, 0), (Mood::Happy, 0.4, 0), (Mood::Sleeps, 1., 0), (Mood::Dances, 0., 3), (Mood::Waits, 0., 4), (Mood::Waits, 0., 2)];
            for (n, (mood, t, fur)) in shown.into_iter().enumerate() {
                for (y, line) in draw(pet, Coat { fur, ..coat }, mood, t, false, n == 4).iter().enumerate() {
                    for (x, c) in line.iter().enumerate() {
                        let Some(c) = c else { continue };
                        for k in 0..25 {
                            sheet.put_pixel(((n * W + x) * 5 + k % 5) as u32, ((row * H + y) * 5 + k / 5) as u32, image::Rgb(*c))
                        }
                    }
                }
            }
        }
        sheet.save(file).unwrap()
    }
}
