// SPDX-License-Identifier: GPL-3.0-or-later
//! Auto-enhance: the one-tap fix phones have, without a model.
//!
//! 1. Levels: stretch the brightness so the darkest 0.5 % is black and the
//!    brightest 0.5 % is white (limited, so fog and night stay believable).
//! 2. Brightness curve: a gamma that brings the middle tone of a dark (or
//!    blown-out) photo towards normal.
//! 3. Local contrast: CLAHE on the brightness, half strength, which brings
//!    out detail in shadows without the "HDR" look.
//! 4. Colour: the colour is carried over from the original and lifted a
//!    little, more for dull colours than for vivid ones.
//!
//! Only brightness is reshaped; hue never changes.

use image::RgbImage;

/// How far levels may stretch: the brightness range used is at least this.
const MIN_RANGE: f32 = 0.35;
/// The middle tone a photo is brought towards.
const TARGET_MID: f32 = 0.42;
/// CLAHE: tiles across the long side, clip limit, and how much is mixed in.
const CLAHE_TILES: u32 = 8;
const CLAHE_CLIP: f32 = 2.5;
const CLAHE_MIX: f32 = 0.5;

/// Enhance a photo. Returns a new image the same size.
#[must_use]
pub fn auto(img: &RgbImage) -> RgbImage {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return img.clone();
    }
    let luma: Vec<f32> = img.pixels().map(|p| luminance(p.0)).collect();

    // 1. Levels.
    let hist = histogram(luma.iter().copied());
    let (mut lo, mut hi) = (percentile(&hist, 0.005), percentile(&hist, 0.995));
    if hi - lo < MIN_RANGE {
        let grow = (MIN_RANGE - (hi - lo)) / 2.0;
        lo = (lo - grow).max(0.0);
        hi = (hi + grow).min(1.0);
    }
    lo = lo.min(0.25);
    hi = hi.max(0.6);

    // 2. Brightness curve, from the middle tone after levels.
    let mid = ((percentile(&hist, 0.5) - lo) / (hi - lo)).clamp(0.01, 0.99);
    let gamma = if (mid - TARGET_MID).abs() < 0.04 {
        1.0
    } else {
        (TARGET_MID.ln() / mid.ln()).clamp(0.45, 1.3)
    };
    let tone = |y: f32| ((y - lo) / (hi - lo)).clamp(0.0, 1.0).powf(gamma);
    let toned: Vec<f32> = luma.iter().map(|&y| tone(y)).collect();

    // 3. Local contrast.
    let local = clahe(&toned, w, h);
    let final_luma: Vec<f32> = toned
        .iter()
        .zip(&local)
        .map(|(&t, &c)| CLAHE_MIX.mul_add(c - t, t))
        .collect();

    // 4. Colour: keep each pixel's colour around the new brightness.
    let mut out = RgbImage::new(w, h);
    for ((px, out_px), (&y0, &y1)) in img
        .pixels()
        .zip(out.pixels_mut())
        .zip(luma.iter().zip(&final_luma))
    {
        let rgb = px.0.map(|c| f32::from(c) / 255.0);
        let max = rgb.iter().copied().fold(0.0, f32::max);
        let min = rgb.iter().copied().fold(1.0, f32::min);
        // Dull colours are lifted more than vivid ones.
        let vibrance = 0.18f32.mul_add(1.0 - (max - min), 1.0);
        // Brightened shadows keep their colour (but not their noise, so less
        // than the full brightening).
        let lift = if y0 > 0.002 {
            (y1 / y0).sqrt().clamp(0.5, 2.5)
        } else {
            1.0
        };
        let gain = vibrance * lift;
        out_px.0 = rgb.map(|c| to_u8(gain.mul_add(c - y0, y1)));
    }
    out
}

fn luminance([r, g, b]: [u8; 3]) -> f32 {
    0.114f32.mul_add(
        f32::from(b),
        0.299f32.mul_add(f32::from(r), 0.587 * f32::from(g)),
    ) / 255.0
}

fn to_u8(v: f32) -> u8 {
    // reason: clamped to 0–255 first.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let v = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    v
}

fn bin(y: f32) -> usize {
    // reason: clamped to 0–255 first.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let b = (y.clamp(0.0, 1.0) * 255.0).round() as usize;
    b
}

fn histogram(values: impl Iterator<Item = f32>) -> [u32; 256] {
    let mut hist = [0u32; 256];
    for v in values {
        hist[bin(v)] += 1;
    }
    hist
}

/// The value (0–1) below which `fraction` of the histogram lies.
fn percentile(hist: &[u32; 256], fraction: f32) -> f32 {
    let total: u64 = hist.iter().map(|&c| u64::from(c)).sum();
    // reason: a pixel count; f64 is exact far beyond any image size.
    #[allow(clippy::cast_precision_loss)]
    let goal = (total as f64 * f64::from(fraction)).ceil();
    let mut seen = 0u64;
    for (i, &c) in hist.iter().enumerate() {
        seen += u64::from(c);
        // reason: as above.
        #[allow(clippy::cast_precision_loss)]
        if seen as f64 >= goal {
            // reason: i < 256.
            #[allow(clippy::cast_precision_loss)]
            return i as f32 / 255.0;
        }
    }
    1.0
}

/// Contrast-limited adaptive histogram equalization of a brightness plane.
fn clahe(luma: &[f32], w: u32, h: u32) -> Vec<f32> {
    let tile = (w.max(h) / CLAHE_TILES).max(16);
    let (tx, ty) = (w.div_ceil(tile), h.div_ceil(tile));
    // One brightness mapping (256 entries) per tile.
    let mut maps = Vec::with_capacity((tx * ty) as usize);
    for j in 0..ty {
        for i in 0..tx {
            let (x0, y0) = (i * tile, j * tile);
            let (x1, y1) = ((x0 + tile).min(w), (y0 + tile).min(h));
            let mut hist = [0f32; 256];
            for y in y0..y1 {
                for x in x0..x1 {
                    hist[bin(luma[(y * w + x) as usize])] += 1.0;
                }
            }
            // reason: a tile's pixel count, small.
            #[allow(clippy::cast_precision_loss)]
            let count = ((x1 - x0) * (y1 - y0)) as f32;
            let limit = CLAHE_CLIP * count / 256.0;
            let mut excess = 0.0;
            for c in &mut hist {
                if *c > limit {
                    excess += *c - limit;
                    *c = limit;
                }
            }
            let share = excess / 256.0;
            let mut map = [0f32; 256];
            let mut sum = 0.0;
            for (m, c) in map.iter_mut().zip(hist) {
                sum += c + share;
                *m = sum / count;
            }
            maps.push(map);
        }
    }
    // Each pixel: blend the mappings of the four nearest tile centres.
    let mut out = Vec::with_capacity(luma.len());
    // reason: tile counts and pixel coordinates are small.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    for y in 0..h {
        let fy = ((y as f32 + 0.5) / tile as f32 - 0.5).clamp(0.0, (ty - 1) as f32);
        let (j0, wy) = (fy.floor() as u32, fy.fract());
        let j1 = (j0 + 1).min(ty - 1);
        for x in 0..w {
            let fx = ((x as f32 + 0.5) / tile as f32 - 0.5).clamp(0.0, (tx - 1) as f32);
            let (i0, wx) = (fx.floor() as u32, fx.fract());
            let i1 = (i0 + 1).min(tx - 1);
            let b = bin(luma[(y * w + x) as usize]);
            let at = |i: u32, j: u32| maps[(j * tx + i) as usize][b];
            let top = wx.mul_add(at(i1, j0) - at(i0, j0), at(i0, j0));
            let bottom = wx.mul_add(at(i1, j1) - at(i0, j1), at(i0, j1));
            out.push(wy.mul_add(bottom - top, top));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn mean_luma(img: &RgbImage) -> f32 {
        let n = img.pixels().len() as f32;
        img.pixels().map(|p| luminance(p.0)).sum::<f32>() / n
    }

    /// A dark, flat photo: a gradient between two dim colours.
    fn dark_photo() -> RgbImage {
        RgbImage::from_fn(120, 80, |x, y| {
            let t = (x + y) as f32 / 200.0;
            Rgb([
                (20.0 + 30.0 * t) as u8,
                (15.0 + 25.0 * t) as u8,
                (10.0 + 20.0 * t) as u8,
            ])
        })
    }

    #[test]
    fn dark_photos_get_brighter_and_keep_their_colour() {
        let dark = dark_photo();
        let fixed = auto(&dark);
        assert_eq!(fixed.dimensions(), dark.dimensions());
        assert!(
            mean_luma(&fixed) > mean_luma(&dark) + 0.2,
            "{}",
            mean_luma(&fixed)
        );
        // Still warm: red above green above blue.
        let p = fixed.get_pixel(60, 40).0;
        assert!(p[0] > p[1] && p[1] > p[2], "{p:?}");
    }

    #[test]
    fn a_good_photo_is_left_mostly_alone() {
        let good = RgbImage::from_fn(100, 100, |x, y| {
            let v = ((x * 255) / 99) as u8;
            Rgb([v, ((y * 255) / 99) as u8, 128])
        });
        let fixed = auto(&good);
        let diff: f32 = good
            .pixels()
            .zip(fixed.pixels())
            .map(|(a, b)| (luminance(a.0) - luminance(b.0)).abs())
            .sum::<f32>()
            / 10_000.0;
        assert!(diff < 0.08, "{diff}");
    }

    #[test]
    fn tiny_and_flat_images_are_fine() {
        let flat = RgbImage::from_pixel(3, 2, Rgb([200, 200, 200]));
        assert_eq!(auto(&flat).dimensions(), (3, 2));
        assert_eq!(auto(&RgbImage::new(0, 0)).dimensions(), (0, 0));
    }
}
