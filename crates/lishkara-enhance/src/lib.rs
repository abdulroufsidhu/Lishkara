// SPDX-License-Identifier: GPL-3.0-or-later
//! Photo enhancement on this machine, for the image viewer's Enhance.
//!
//! - [`auto`]: fix dark, flat or washed-out photos with classic image
//!   processing (no model): levels, a brightness curve, local contrast and
//!   a little colour. Self-limiting, so a good photo is left almost alone.
//! - [`Upscaler`]: make a photo 2× or 4× bigger and sharper with
//!   Real-ESRGAN's small general model (`realesr-general-x4v3`, BSD-3), which
//!   also removes noise and JPEG blocks. Runs on the CPU in tiles.
//! - [`Segmenter`]: lift the subject (person or thing) out of a photo, to
//!   cut it out or blur the background, with U²-Netp (Apache-2.0).
//! - [`Eraser`]: paint over something unwanted and it's filled in, with
//!   MI-GAN (MIT).
//!
//! See `docs/enhance.md`.

mod auto;
mod erase;
mod subject;
mod upscale;

pub use auto::auto;
pub use erase::Eraser;
pub use subject::{Segmenter, blur_background, cutout, found};
pub use upscale::{MAX_UPSCALE_PIXELS, Upscaler};

use anyhow::{Context, Result};
pub use image::{GrayImage, RgbImage};

/// Read an image (PNG, JPEG or WebP) for enhancing. Transparency is dropped.
pub fn load(bytes: &[u8]) -> Result<RgbImage> {
    Ok(image::load_from_memory(bytes)
        .context("not an image this can read (PNG, JPEG or WebP)")?
        .into_rgb8())
}

/// Read a mask (any image; its brightness is used).
pub fn load_mask(bytes: &[u8]) -> Result<GrayImage> {
    Ok(image::load_from_memory(bytes)
        .context("the mask is not an image this can read")?
        .into_luma8())
}

/// Encode as PNG (RGB, or RGBA for a cutout).
pub fn png<P, C>(img: &image::ImageBuffer<P, C>) -> Result<Vec<u8>>
where
    P: image::PixelWithColorType,
    [P::Subpixel]: image::EncodableLayout,
    C: std::ops::Deref<Target = [P::Subpixel]>,
{
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)?;
    Ok(out)
}
