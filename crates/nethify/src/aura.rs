//! Light in the colors of a cover that wanders slowly, for the ambient screen and the wallpaper.

/// A soft round light. Its place and its size are parts of what it lies on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub strength: f32,
    /// Which of the two colors.
    pub color: usize,
}
/// Lights all over a screen. `size` is a part of its height, `wide` its width over its height.
pub fn spots(t: f32, wide: f32) -> [Spot; 5] {
    std::array::from_fn(|n| {
        let f = n as f32;
        // No two of them take the same time, so the picture does not repeat.
        let (a, b) = (t * (0.13 + 0.031 * f) + f * 2.4, t * (0.17 - 0.021 * f) + f * 1.7);
        Spot {
            x: 0.5 + 0.44 * a.sin(),
            y: 0.5 + 0.42 * b.cos(),
            size: (0.62 + 0.1 * (t * 0.21 + f).sin()) * (wide / 1.78).clamp(0.6, 1.6),
            strength: 0.42 + 0.1 * (t * 0.29 + f * 1.3).sin(),
            color: n % 2,
        }
    })
}
/// Lights that circle behind a cover. Everything is in sides of the cover, from its middle.
pub fn halo(t: f32) -> [Spot; 3] {
    std::array::from_fn(|n| {
        let turn = t * 0.42 + n as f32 * std::f32::consts::TAU / 3.;
        Spot { x: 0.34 * turn.cos(), y: 0.34 * turn.sin(), size: 0.98 + 0.08 * (t * 1.3 + n as f32 * 2.).sin(), strength: 0.62, color: n % 2 }
    })
}
/// The screen with all lights, `w` by `h`, as blue, green, red and alpha. It is smooth, so a small picture
/// can be enlarged. `cover` is the middle and the side of the cover in parts of the width and the height.
#[cfg(any(windows, test))]
pub fn picture(w: usize, h: usize, t: f32, colors: [[f32; 3]; 2], cover: ([f32; 2], f32)) -> Vec<u8> {
    let wide = w as f32 / h as f32;
    // Everything in heights.
    let around = halo(t).map(|b| ([cover.0[0] * wide + b.x * cover.1, cover.0[1] + b.y * cover.1], b.size * cover.1, b));
    let all: Vec<_> = spots(t, wide).into_iter().map(|b| ([b.x * wide, b.y], b.size, b)).chain(around).collect();
    let base: [f32; 3] = std::array::from_fn(|n| (colors[0][n] + colors[1][n]) * 0.09);
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let at = [(x as f32 + 0.5) / h as f32, (y as f32 + 0.5) / h as f32];
            let mut c = base;
            for (middle, radius, b) in &all {
                let far = ((at[0] - middle[0]).powi(2) + (at[1] - middle[1]).powi(2)) / (radius * radius);
                if far < 1. {
                    let a = b.strength * (1. - far).powi(3);
                    let light = colors[b.color];
                    (0..3).for_each(|n| c[n] += (light[n] - c[n]) * a)
                }
            }
            out.extend([c[2], c[1], c[0], 1.].map(|v| (v * 255.).round() as u8))
        }
    }
    out
}
/// The two strongest colors of a cover from some of its pixels. The average of many colors is only mud.
pub fn dominant(pixels: impl Iterator<Item = [u8; 3]>) -> [u32; 2] {
    const HUES: usize = 24;
    // Weight and weighted color of every hue, and of what has none.
    let (mut hues, mut gray) = ([[0f32; 4]; HUES], [0f32; 4]);
    for p in pixels {
        let c = p.map(f32::from);
        let (high, low) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let span = high - low;
        let add = |to: &mut [f32; 4], weight: f32| {
            (0..3).for_each(|n| to[n] += c[n] * weight);
            to[3] += weight
        };
        if span < 26. {
            add(&mut gray, 1.);
            continue;
        }
        let sixth = if high == c[0] { ((c[1] - c[2]) / span).rem_euclid(6.) } else if high == c[1] { (c[2] - c[0]) / span + 2. } else { (c[0] - c[1]) / span + 4. };
        add(&mut hues[(sixth * HUES as f32 / 6.) as usize % HUES], span / 255. * (0.3 + high / 255.))
    }
    let color = |s: [f32; 4]| (0..3).fold(0, |all, n| all << 8 | (s[n] / s[3].max(0.001)).round().min(255.) as u32);
    let near = |a: usize, b: usize| a.abs_diff(b).min(HUES - a.abs_diff(b));
    // A color is spread over some hues next to each other.
    let around = |n: usize| [HUES - 1, 0, 1].map(|d| hues[(n + d) % HUES]).into_iter().fold([0.; 4], |a: [f32; 4], b| std::array::from_fn(|n| a[n] + b[n]));
    let best = |skip: Option<usize>| (0..HUES).filter(|n| skip.is_none_or(|s| near(*n, s) > 2)).max_by(|a, b| around(*a)[3].total_cmp(&around(*b)[3]));
    let Some(first) = best(None).filter(|n| around(*n)[3] > gray[3] * 0.01 + 0.001) else {
        return [color(gray); 2];
    };
    let one = around(first);
    let two = best(Some(first)).map(around).filter(|t| t[3] > one[3] * 0.08);
    [color(one), color(two.unwrap_or(one))]
}
/// Two colors of a cover as colors of light: strong, but dark enough for white words, and never the same.
pub fn pair(colors: [u32; 2]) -> [[f32; 3]; 2] {
    let [a, mut b] = colors.map(strong);
    let far: f32 = (0..3).map(|n| (a[n] - b[n]).abs()).sum();
    if far < 0.22 {
        // Each part of the color goes a step to the next one.
        b = lit([b[0] * 0.6 + b[2] * 0.4, b[1] * 0.6 + b[0] * 0.4, b[2] * 0.6 + b[1] * 0.4])
    }
    [a, b]
}
fn strong(rgb: u32) -> [f32; 3] {
    let c = [rgb >> 16 & 255, rgb >> 8 & 255, rgb & 255].map(|v| v as f32 / 255.);
    let (low, high) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    // Gray stays gray.
    let more = if high - low < 0.04 { 0. } else { 0.8 };
    lit(c.map(|v| v - low * more))
}
fn lit(c: [f32; 3]) -> [f32; 3] {
    let high = c[0].max(c[1]).max(c[2]).max(0.02);
    let c = c.map(|v| v / high * high.clamp(0.6, 0.95));
    let light = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    c.map(|v| v * (0.42 / light.max(0.01)).min(1.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_moves_slowly_and_stays_near() {
        for step in 0..4000 {
            let t = step as f32 * 0.25;
            for (a, b) in spots(t, 1.78).into_iter().zip(spots(t + 0.033, 1.78)) {
                assert!((0. ..=1.).contains(&a.x) && (0. ..=1.).contains(&a.y) && (0.2..0.6).contains(&a.strength));
                assert!((a.x - b.x).hypot(a.y - b.y) < 0.01, "it jumps");
            }
        }
        assert!(spots(0., 1.78) != spots(5., 1.78) && halo(0.) != halo(1.));
    }
    #[test]
    fn the_picture_is_smooth_and_dark_enough() {
        let (w, h) = (240, 135);
        let p = picture(w, h, 4., pair([0xffffff, 0xffff00]), ([0.29, 0.44], 0.4));
        assert_eq!(p.len(), w * h * 4);
        for y in 0..h {
            for x in 1..w {
                let i = (y * w + x) * 4;
                assert!((0..3).all(|c| p[i + c].abs_diff(p[i - 4 + c]) < 12), "an edge at {x} {y}");
                assert!(p[i] as f32 * 0.11 + p[i + 1] as f32 * 0.59 + p[i + 2] as f32 * 0.3 < 112.)
            }
        }
    }
    #[test]
    fn the_strongest_colors_are_found() {
        let sunset = || (0..100).map(|n| if n < 45 { [210, 110, 80] } else if n < 90 { [20, 60, 150] } else { [120, 120, 120] });
        let [a, b] = dominant(sunset());
        let mut both = [a, b];
        both.sort();
        assert_eq!(both, [0x143c96, 0xd26e50]);
        assert_eq!(dominant((0..9).map(|_| [90, 90, 90])), [0x5a5a5a; 2]);
        assert_eq!(dominant((0..9).map(|_| [200, 30, 30])), [0xc81e1e; 2]);
        dominant(std::iter::empty());
    }
    #[test]
    fn its_colors_differ_and_let_white_words_be_read() {
        for c in [0x000000, 0xffffff, 0xff0000, 0xffff00, 0x808080, 0x103050, 0x00ffcc] {
            let pair = pair([c, c]);
            for [r, g, b] in pair {
                assert!(0.3 * r + 0.59 * g + 0.11 * b < 0.43 && r.max(g).max(b) <= 1., "{c:06x}")
            }
        }
        let [a, b] = pair([0xe04020, 0xe04020]);
        assert!(a != b);
    }
}
