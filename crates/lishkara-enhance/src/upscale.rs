// SPDX-License-Identifier: GPL-3.0-or-later
//! AI upscaling with Real-ESRGAN (`realesr-general-x4v3`, BSD-3-Clause).
//!
//! The model always makes the picture 4× bigger; for 2× the result is
//! scaled back down (as Real-ESRGAN's own tool does), which is still much
//! sharper than plain resizing. 1× ("clean up") scales it all the way back:
//! the same size, with noise and JPEG blocks removed. The image is processed in tiles with a
//! margin of context around each, so memory stays small and there are no
//! seams.

use std::path::Path;

use anyhow::{Context, Result, bail};
use image::{RgbImage, imageops::FilterType};
use rten::Model;
use rten_tensor::{NdTensor, prelude::*};

/// Largest picture that may be upscaled, in pixels: full HD (1920 × 1080)
/// and a little more. On an 8-thread laptop CPU that takes about 35 s
/// (640 × 360 takes 4 s); bigger pictures rarely need it anyway.
pub const MAX_UPSCALE_PIXELS: u64 = 2_100_000;
/// Tile size and the context margin around each tile (input pixels).
const TILE: u32 = 192;
const MARGIN: u32 = 12;
/// The model's own factor.
const MODEL_SCALE: u32 = 4;

pub struct Upscaler {
    model: Model,
}

impl Upscaler {
    pub fn load(path: &Path) -> Result<Self> {
        let model = Model::load_file(path)
            .with_context(|| format!("cannot load upscaling model {}", path.display()))?;
        Ok(Self { model })
    }

    /// Upscale 1× (clean up), 2× or 4×. `progress` gets the share done, 0–1,
    /// after each tile.
    pub fn upscale(
        &self,
        img: &RgbImage,
        scale: u32,
        mut progress: impl FnMut(f32),
    ) -> Result<RgbImage> {
        if !matches!(scale, 1 | 2 | 4) {
            bail!("can upscale 1×, 2× or 4×, not {scale}×");
        }
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            bail!("the image is empty");
        }
        if u64::from(w) * u64::from(h) > MAX_UPSCALE_PIXELS {
            bail!("the image is large ({w}×{h}); this works up to full HD (1920×1080)");
        }
        let mut out = RgbImage::new(w * MODEL_SCALE, h * MODEL_SCALE);
        let tiles = w.div_ceil(TILE) * h.div_ceil(TILE);
        let mut done = 0;
        for ty in (0..h).step_by(TILE as usize) {
            for tx in (0..w).step_by(TILE as usize) {
                self.tile(img, &mut out, tx, ty)?;
                done += 1;
                // reason: tile counts are small.
                #[allow(clippy::cast_precision_loss)]
                progress(done as f32 / tiles as f32);
            }
        }
        if scale == MODEL_SCALE {
            return Ok(out);
        }
        Ok(image::imageops::resize(
            &out,
            w * scale,
            h * scale,
            FilterType::Lanczos3,
        ))
    }

    /// Upscale the tile at (`tx`, `ty`) into `out`.
    fn tile(&self, img: &RgbImage, out: &mut RgbImage, tx: u32, ty: u32) -> Result<()> {
        let (w, h) = img.dimensions();
        // The tile and its margin of context, clipped to the image.
        let (x0, y0) = (tx.saturating_sub(MARGIN), ty.saturating_sub(MARGIN));
        let (x1, y1) = ((tx + TILE + MARGIN).min(w), (ty + TILE + MARGIN).min(h));
        let (cw, ch) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut input = NdTensor::<f32, 4>::zeros([1, 3, ch, cw]);
        for y in 0..ch {
            for x in 0..cw {
                // reason: within the image, whose size fits in u32.
                #[allow(clippy::cast_possible_truncation)]
                let px = img.get_pixel(x0 + x as u32, y0 + y as u32).0;
                for (c, v) in px.into_iter().enumerate() {
                    input[[0, c, y, x]] = f32::from(v) / 255.0;
                }
            }
        }
        let result: NdTensor<f32, 4> = self
            .model
            .run_one(input.view().into(), None)
            .context("upscaling failed")?
            .try_into()
            .map_err(|e: rten::TryFromValueError| anyhow::anyhow!("upscaling: {e}"))?;
        let [_, _, rh, rw] = result.shape();
        if rh != ch * MODEL_SCALE as usize || rw != cw * MODEL_SCALE as usize {
            bail!("the upscaling model gave a {rw}×{rh} tile for {cw}×{ch}");
        }
        // Copy only the tile itself, not its margin.
        let (ox, oy) = ((tx - x0) * MODEL_SCALE, (ty - y0) * MODEL_SCALE);
        let (tw, th) = ((tx + TILE).min(w) - tx, (ty + TILE).min(h) - ty);
        for y in 0..th * MODEL_SCALE {
            for x in 0..tw * MODEL_SCALE {
                let (sx, sy) = ((ox + x) as usize, (oy + y) as usize);
                let px = [0, 1, 2].map(|c| {
                    // reason: clamped to 0–255 first.
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let v = (result[[0, c, sy, sx]].clamp(0.0, 1.0) * 255.0).round() as u8;
                    v
                });
                out.put_pixel(tx * MODEL_SCALE + x, ty * MODEL_SCALE + y, image::Rgb(px));
            }
        }
        Ok(())
    }
}
