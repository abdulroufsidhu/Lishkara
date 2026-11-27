// SPDX-License-Identifier: GPL-3.0-or-later
//! Photo enhancement on this machine, for the image viewer's Enhance.
//!
//! - [`auto`]: fix dark, flat or washed-out photos with classic image
//!   processing (no model): levels, a brightness curve, local contrast and
//!   a little colour. Self-limiting, so a good photo is left almost alone.
//! - [`Upscaler`]: make a photo 2× or 4× bigger and sharper with
//!   Real-ESRGAN's small general model (`realesr-general-x4v3`, BSD-3), which
//!   also removes noise and JPEG blocks. Runs on the CPU in tiles.
//!
//! See `docs/enhance.md`.

mod auto;
mod upscale;

pub use auto::auto;
pub use upscale::{MAX_UPSCALE_PIXELS, Upscaler};

use anyhow::{Context, Result};
use image::RgbImage;

/// Read an image (PNG, JPEG or WebP) for enhancing. Transparency is dropped.
pub fn load(bytes: &[u8]) -> Result<RgbImage> {
    Ok(image::load_from_memory(bytes)
        .context("not an image this can read (PNG, JPEG or WebP)")?
        .into_rgb8())
}

/// Encode as PNG.
pub fn png(img: &RgbImage) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)?;
    Ok(out)
}
