// SPDX-License-Identifier: GPL-3.0-or-later
//! Object eraser: paint over something unwanted and it is filled in with
//! what would plausibly be behind it.
//!
//! The filling-in is MI-GAN (Picsart AI Research, MIT; 28 MB), the authors'
//! ONNX pipeline: it takes the whole picture and a mask, crops around the
//! painted area itself, fills it at 512×512 and pastes it back, so it works
//! on pictures of any size and the rest is left untouched.

use std::path::Path;

use anyhow::{Context, Result, bail};
use image::{GrayImage, RgbImage};
use rten::Model;
use rten_tensor::{NdTensor, prelude::*};

/// How far the painted area is grown (as a share of the picture's long
/// side, at least 3 px), so the object's edge and shadow go too.
const GROW: f32 = 0.004;

pub struct Eraser {
    model: Model,
}

impl Eraser {
    pub fn load(path: &Path) -> Result<Self> {
        let model = Model::load_file(path)
            .with_context(|| format!("cannot load eraser model {}", path.display()))?;
        Ok(Self { model })
    }

    /// Fill in the painted part of `img`. In `mask`, anything above 127 is
    /// painted (to erase); it must be the picture's size.
    pub fn erase(&self, img: &RgbImage, mask: &GrayImage) -> Result<RgbImage> {
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            bail!("the image is empty");
        }
        if mask.dimensions() != (w, h) {
            bail!(
                "the mask is {}×{}, the picture {w}×{h}",
                mask.width(),
                mask.height()
            );
        }
        let painted = grow(mask, w.max(h));
        if !painted.pixels().any(|p| p.0[0] > 0) {
            bail!("nothing is painted to erase");
        }
        let (wu, hu) = (w as usize, h as usize);
        let mut image = NdTensor::<u8, 4>::zeros([1, 3, hu, wu]);
        let mut keep = NdTensor::<u8, 4>::zeros([1, 1, hu, wu]);
        for (x, y, px) in img.enumerate_pixels() {
            let (xu, yu) = (x as usize, y as usize);
            for c in 0..3 {
                image[[0, c, yu, xu]] = px.0[c];
            }
            // The model's mask is the other way round: 255 keep, 0 fill.
            keep[[0, 0, yu, xu]] = if painted.get_pixel(x, y).0[0] > 0 {
                0
            } else {
                255
            };
        }
        let (image_id, mask_id) = match self.model.input_ids() {
            [a, b, ..] => (*a, *b),
            _ => bail!("the eraser model needs an image and a mask"),
        };
        let output = *self
            .model
            .output_ids()
            .first()
            .context("eraser model has no output")?;
        let [result] = self
            .model
            .run_n(
                vec![
                    (image_id, image.view().into()),
                    (mask_id, keep.view().into()),
                ],
                [output],
                None,
            )
            .context("erasing failed")?;
        let result: NdTensor<u8, 4> = result
            .try_into()
            .map_err(|e: rten::TryFromValueError| anyhow::anyhow!("eraser: {e}"))?;
        if result.shape() != [1, 3, hu, wu] {
            bail!(
                "the eraser model gave a {:?} picture for {w}×{h}",
                result.shape()
            );
        }
        Ok(RgbImage::from_fn(w, h, |x, y| {
            let (xu, yu) = (x as usize, y as usize);
            image::Rgb([0, 1, 2].map(|c| result[[0, c, yu, xu]]))
        }))
    }
}

/// The painted area (above 127), grown a little: 255 painted, 0 not.
fn grow(mask: &GrayImage, long_side: u32) -> GrayImage {
    // reason: picture sizes are small enough for f32.
    #[allow(clippy::cast_precision_loss)]
    let sigma = (long_side as f32 * GROW).max(3.0) / 2.0;
    let solid = GrayImage::from_fn(mask.width(), mask.height(), |x, y| {
        image::Luma([if mask.get_pixel(x, y).0[0] > 127 {
            255
        } else {
            0
        }])
    });
    // Blurred, then anything touched counts: a cheap dilation.
    let spread = image::imageops::fast_blur(&solid, sigma);
    GrayImage::from_fn(mask.width(), mask.height(), |x, y| {
        image::Luma([if spread.get_pixel(x, y).0[0] > 8 {
            255
        } else {
            0
        }])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn the_painted_area_grows_a_little() {
        let mut mask = GrayImage::new(60, 60);
        for y in 25..35 {
            for x in 25..35 {
                mask.put_pixel(x, y, Luma([255]));
            }
        }
        let grown = grow(&mask, 60);
        assert_eq!(grown.get_pixel(30, 30).0[0], 255);
        assert_eq!(grown.get_pixel(23, 30).0[0], 255, "grown by a couple of px");
        assert_eq!(grown.get_pixel(5, 5).0[0], 0, "far away untouched");
    }
}
