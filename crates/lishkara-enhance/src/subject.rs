// SPDX-License-Identifier: GPL-3.0-or-later
//! Lift the subject: find the main person or thing in a photo, then cut it
//! out (transparent background) or blur everything behind it.
//!
//! The mask comes from U²-Netp (Qin et al., Apache-2.0; 4.6 MB), the small
//! version of U²-Net, a salient-object model: it finds whatever a photo is
//! *of*. It reads a 320×320 copy; the mask is scaled back up and its edge
//! softened, so hair and fur fade out instead of being cut with a hard line.

use std::path::Path;

use anyhow::{Context, Result, bail};
use image::{GrayImage, Luma, RgbImage, RgbaImage, imageops::FilterType};
use rten::Model;
use rten_tensor::{NdTensor, prelude::*};

/// The model's input size.
const SIDE: u32 = 320;
/// ImageNet colour statistics, as the model was trained with.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];
/// Mask values below this count as background, above `SOLID` as subject.
const CLEAR: f32 = 0.15;
const SOLID: f32 = 0.85;

pub struct Segmenter {
    model: Model,
}

impl Segmenter {
    pub fn load(path: &Path) -> Result<Self> {
        let model = Model::load_file(path)
            .with_context(|| format!("cannot load subject model {}", path.display()))?;
        Ok(Self { model })
    }

    /// How much each pixel belongs to the subject: 255 subject, 0 background.
    pub fn mask(&self, img: &RgbImage) -> Result<GrayImage> {
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            bail!("the image is empty");
        }
        let small = image::imageops::resize(img, SIDE, SIDE, FilterType::Triangle);
        // Scaled so the brightest value is 1 (as the model's authors do),
        // then normalized per channel.
        let peak = small.as_raw().iter().copied().max().unwrap_or(255).max(1);
        let side = SIDE as usize;
        let mut input = NdTensor::<f32, 4>::zeros([1, 3, side, side]);
        for (x, y, px) in small.enumerate_pixels() {
            for c in 0..3 {
                let v = f32::from(px.0[c]) / f32::from(peak);
                input[[0, c, y as usize, x as usize]] = (v - MEAN[c]) / STD[c];
            }
        }
        let out: NdTensor<f32, 4> = self
            .model
            .run_one(input.view().into(), None)
            .context("finding the subject failed")?
            .try_into()
            .map_err(|e: rten::TryFromValueError| anyhow::anyhow!("subject model: {e}"))?;
        let [_, _, oh, ow] = out.shape();
        // Stretched to 0–1, then a soft edge: clearly background → 0,
        // clearly subject → 1, a smooth ramp between.
        let (lo, hi) = out
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        let range = (hi - lo).max(1e-6);
        let small_mask = GrayImage::from_fn(ow as u32, oh as u32, |x, y| {
            let v = (out[[0, 0, y as usize, x as usize]] - lo) / range;
            let t = ((v - CLEAR) / (SOLID - CLEAR)).clamp(0.0, 1.0);
            let soft = t * t * 2.0f32.mul_add(-t, 3.0);
            // reason: 0–255.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            Luma([(soft * 255.0).round() as u8])
        });
        Ok(image::imageops::resize(
            &small_mask,
            w,
            h,
            FilterType::CatmullRom,
        ))
    }
}

/// Whether the mask found anything: at least 0.5 % of the picture.
#[must_use]
pub fn found(mask: &GrayImage) -> bool {
    let solid = mask.pixels().filter(|p| p.0[0] > 128).count();
    let total = mask.pixels().len().max(1);
    solid * 200 >= total
}

/// The subject alone, with a transparent background, trimmed to it (with a
/// small margin).
#[must_use]
pub fn cutout(img: &RgbImage, mask: &GrayImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let full = RgbaImage::from_fn(w, h, |x, y| {
        let [r, g, b] = img.get_pixel(x, y).0;
        image::Rgba([r, g, b, mask.get_pixel(x, y).0[0]])
    });
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y, px) in mask.enumerate_pixels() {
        if px.0[0] > 24 {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    if x0 > x1 {
        return full;
    }
    let margin = (w.max(h) / 100).max(2);
    let (x0, y0) = (x0.saturating_sub(margin), y0.saturating_sub(margin));
    let (x1, y1) = ((x1 + margin).min(w - 1), (y1 + margin).min(h - 1));
    image::imageops::crop_imm(&full, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

/// The photo with everything but the subject blurred, like a phone's
/// portrait mode.
#[must_use]
pub fn blur_background(img: &RgbImage, mask: &GrayImage) -> RgbImage {
    let (w, h) = img.dimensions();
    // reason: picture sizes are small enough for f32.
    #[allow(clippy::cast_precision_loss)]
    let sigma = (w.max(h) as f32 / 120.0).max(2.0);
    let blurred = image::imageops::fast_blur(img, sigma);
    // Feather the mask a little so the subject's edge blends in.
    let soft = image::imageops::fast_blur(mask, (sigma / 6.0).max(1.0));
    RgbImage::from_fn(w, h, |x, y| {
        let a = f32::from(soft.get_pixel(x, y).0[0]) / 255.0;
        let (sharp, blur) = (img.get_pixel(x, y).0, blurred.get_pixel(x, y).0);
        image::Rgb([0, 1, 2].map(|c| {
            let v = a.mul_add(f32::from(sharp[c]) - f32::from(blur[c]), f32::from(blur[c]));
            // reason: a blend of two 0–255 values.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let v = v.round().clamp(0.0, 255.0) as u8;
            v
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    /// A white square in the middle of a grey picture, and its mask.
    fn scene() -> (RgbImage, GrayImage) {
        let img = RgbImage::from_fn(100, 80, |x, y| {
            if (30..70).contains(&x) && (20..60).contains(&y) {
                Rgb([250, 250, 250])
            } else {
                // A checkerboard, which blurring visibly changes.
                if (x / 4 + y / 4) % 2 == 0 {
                    Rgb([20, 20, 20])
                } else {
                    Rgb([200, 120, 40])
                }
            }
        });
        let mask = GrayImage::from_fn(100, 80, |x, y| {
            Luma([if (30..70).contains(&x) && (20..60).contains(&y) {
                255
            } else {
                0
            }])
        });
        (img, mask)
    }

    #[test]
    fn cutout_is_trimmed_and_transparent_around() {
        let (img, mask) = scene();
        let cut = cutout(&img, &mask);
        assert!(
            cut.width() < 50 && cut.height() < 50,
            "{:?}",
            cut.dimensions()
        );
        assert_eq!(cut.get_pixel(0, 0).0[3], 0);
        let mid = cut.get_pixel(cut.width() / 2, cut.height() / 2).0;
        assert_eq!(mid, [250, 250, 250, 255]);
    }

    #[test]
    fn blur_keeps_the_subject_and_changes_the_rest() {
        let (img, mask) = scene();
        let out = blur_background(&img, &mask);
        assert_eq!(out.get_pixel(50, 40).0, [250, 250, 250]);
        assert_ne!(out.get_pixel(5, 5).0, img.get_pixel(5, 5).0);
    }

    #[test]
    fn an_empty_mask_finds_nothing() {
        assert!(!found(&GrayImage::new(50, 50)));
        assert!(found(&scene().1));
    }
}
