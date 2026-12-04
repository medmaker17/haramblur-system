// HaramBlur System - Pure Rust SIMD Image Processor (Gaussian, Pixelation, Grayscale)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::types::{BlurEngineError, BlurMode, BlurParams, BoundingBox};
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{PixelType, ResizeAlg, ResizeOptions, Resizer};

/// Trait boundary allowing future optional OpenCV backend without changing callers.
pub trait ImageProcessor: Send + Sync {
    fn resize_rgb(
        &self,
        src: &[u8],
        src_w: u32,
        src_h: u32,
        dst_w: u32,
        dst_h: u32,
    ) -> Result<Vec<u8>, BlurEngineError>;

    fn apply_region_blur_argb(
        &self,
        src_rgb: &[u8],
        src_w: u32,
        src_h: u32,
        rect: BoundingBox,
        params: BlurParams,
    ) -> Result<(u32, u32, Vec<u8>), BlurEngineError>;
}

pub struct SimdImageProcessor;

impl Default for SimdImageProcessor {
    fn default() -> Self {
        Self
    }
}

impl SimdImageProcessor {
    pub fn new() -> Self {
        Self
    }

    pub fn crop_rgb(
        src: &[u8],
        src_w: u32,
        src_h: u32,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    ) -> Result<Vec<u8>, BlurEngineError> {
        let expected = (src_w as usize) * (src_h as usize) * 3;
        if src.len() != expected || w == 0 || h == 0 || x + w > src_w || y + h > src_h {
            return Err(BlurEngineError::InvalidDimensions(format!(
                "crop ({x},{y} {w}x{h}) out of {src_w}x{src_h} (len={})",
                src.len()
            )));
        }
        let row_bytes = (w as usize) * 3;
        let src_stride = (src_w as usize) * 3;
        let mut out = vec![0u8; (h as usize) * row_bytes];
        for row in 0..(h as usize) {
            let s_off = ((y as usize) + row) * src_stride + (x as usize) * 3;
            let d_off = row * row_bytes;
            out[d_off..d_off + row_bytes].copy_from_slice(&src[s_off..s_off + row_bytes]);
        }
        Ok(out)
    }
}

impl ImageProcessor for SimdImageProcessor {
    fn resize_rgb(
        &self,
        src: &[u8],
        src_w: u32,
        src_h: u32,
        dst_w: u32,
        dst_h: u32,
    ) -> Result<Vec<u8>, BlurEngineError> {
        let expected = (src_w as usize) * (src_h as usize) * 3;
        if src.len() != expected || src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
            return Err(BlurEngineError::InvalidDimensions(format!(
                "resize {src_w}x{src_h} -> {dst_w}x{dst_h} (len={})",
                src.len()
            )));
        }
        if src_w == dst_w && src_h == dst_h {
            return Ok(src.to_vec());
        }
        let src_img = ImageRef::new(src_w, src_h, src, PixelType::U8x3)
            .map_err(|e| BlurEngineError::Resize(e.to_string()))?;
        let mut dst_img = Image::new(dst_w, dst_h, PixelType::U8x3);
        let mut resizer = Resizer::new();
        let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(
            fast_image_resize::FilterType::Bilinear,
        ));
        resizer
            .resize(&src_img, &mut dst_img, Some(&opts))
            .map_err(|e| BlurEngineError::Resize(e.to_string()))?;
        Ok(dst_img.into_vec())
    }

    fn apply_region_blur_argb(
        &self,
        src_rgb: &[u8],
        src_w: u32,
        src_h: u32,
        rect: BoundingBox,
        params: BlurParams,
    ) -> Result<(u32, u32, Vec<u8>), BlurEngineError> {
        let clamped = rect.clamp(src_w as f32, src_h as f32);
        let x = clamped.x.floor() as u32;
        let y = clamped.y.floor() as u32;
        let w = (clamped.width.ceil() as u32).min(src_w.saturating_sub(x));
        let h = (clamped.height.ceil() as u32).min(src_h.saturating_sub(y));
        if w == 0 || h == 0 {
            return Err(BlurEngineError::InvalidDimensions(
                "clamped blur rect has zero area".into(),
            ));
        }

        let mut crop = Self::crop_rgb(src_rgb, src_w, src_h, x, y, w, h)?;

        if params.grayscale {
            apply_bt709_grayscale(&mut crop);
        }

        match params.mode {
            BlurMode::Gaussian => {
                // Map upstream blurAmount (10..=30) to strong privacy-safe box-blur radius (8..=28)
                let radius = (params.blur_amount.clamp(10, 30) as usize).saturating_sub(2);
                separable_gaussian_approx_rgb(&mut crop, w as usize, h as usize, radius);
            }
            BlurMode::Pixelation => {
                let block = (params.blur_amount.clamp(10, 30) as usize).max(6);
                pixelate_rgb(&mut crop, w as usize, h as usize, block);
            }
        }

        // Convert RGB24 -> little-endian ARGB8888 (B, G, R, A=0xFF) for wl_shm / X11 / Win32
        let mut argb = Vec::with_capacity((w as usize) * (h as usize) * 4);
        for px in crop.chunks_exact(3) {
            argb.push(px[2]); // B
            argb.push(px[1]); // G
            argb.push(px[0]); // R
            argb.push(0xFF); // A
        }
        Ok((w, h, argb))
    }
}

fn apply_bt709_grayscale(rgb: &mut [u8]) {
    for px in rgb.chunks_exact_mut(3) {
        let y = ((px[0] as u32 * 54 + px[1] as u32 * 183 + px[2] as u32 * 19) >> 8) as u8;
        px[0] = y;
        px[1] = y;
        px[2] = y;
    }
}

fn pixelate_rgb(rgb: &mut [u8], width: usize, height: usize, block_size: usize) {
    let block = block_size.max(2);
    for by in (0..height).step_by(block) {
        let y_end = (by + block).min(height);
        for bx in (0..width).step_by(block) {
            let x_end = (bx + block).min(width);
            let mut sum_r = 0u32;
            let mut sum_g = 0u32;
            let mut sum_b = 0u32;
            let mut count = 0u32;
            for y in by..y_end {
                for x in bx..x_end {
                    let idx = (y * width + x) * 3;
                    sum_r += rgb[idx] as u32;
                    sum_g += rgb[idx + 1] as u32;
                    sum_b += rgb[idx + 2] as u32;
                    count += 1;
                }
            }
            if count == 0 {
                continue;
            }
            let avg_r = (sum_r / count) as u8;
            let avg_g = (sum_g / count) as u8;
            let avg_b = (sum_b / count) as u8;
            for y in by..y_end {
                for x in bx..x_end {
                    let idx = (y * width + x) * 3;
                    rgb[idx] = avg_r;
                    rgb[idx + 1] = avg_g;
                    rgb[idx + 2] = avg_b;
                }
            }
        }
    }
}

/// 3-pass separable sliding-window box blur (O(W*H) independent of radius),
/// closely approximating a Gaussian blur.
fn separable_gaussian_approx_rgb(rgb: &mut [u8], width: usize, height: usize, radius: usize) {
    if radius == 0 || width == 0 || height == 0 {
        return;
    }
    let mut tmp = vec![0u8; rgb.len()];
    for _ in 0..3 {
        box_blur_horizontal(rgb, &mut tmp, width, height, radius);
        box_blur_vertical(&tmp, rgb, width, height, radius);
    }
}

fn box_blur_horizontal(src: &[u8], dst: &mut [u8], width: usize, height: usize, radius: usize) {
    let win = (2 * radius + 1) as u32;
    for y in 0..height {
        let row = y * width * 3;
        let mut sr = 0u32;
        let mut sg = 0u32;
        let mut sb = 0u32;
        for dx in -(radius as isize)..=(radius as isize) {
            let sx = dx.clamp(0, (width - 1) as isize) as usize;
            let idx = row + sx * 3;
            sr += src[idx] as u32;
            sg += src[idx + 1] as u32;
            sb += src[idx + 2] as u32;
        }
        for x in 0..width {
            let d_idx = row + x * 3;
            dst[d_idx] = (sr / win) as u8;
            dst[d_idx + 1] = (sg / win) as u8;
            dst[d_idx + 2] = (sb / win) as u8;

            let rem_x = (x as isize - radius as isize).clamp(0, (width - 1) as isize) as usize;
            let add_x = (x as isize + radius as isize + 1).clamp(0, (width - 1) as isize) as usize;
            let r_idx = row + rem_x * 3;
            let a_idx = row + add_x * 3;
            sr = sr + src[a_idx] as u32 - src[r_idx] as u32;
            sg = sg + src[a_idx + 1] as u32 - src[r_idx + 1] as u32;
            sb = sb + src[a_idx + 2] as u32 - src[r_idx + 2] as u32;
        }
    }
}

fn box_blur_vertical(src: &[u8], dst: &mut [u8], width: usize, height: usize, radius: usize) {
    let win = (2 * radius + 1) as u32;
    let stride = width * 3;
    for x in 0..width {
        let col = x * 3;
        let mut sr = 0u32;
        let mut sg = 0u32;
        let mut sb = 0u32;
        for dy in -(radius as isize)..=(radius as isize) {
            let sy = dy.clamp(0, (height - 1) as isize) as usize;
            let idx = sy * stride + col;
            sr += src[idx] as u32;
            sg += src[idx + 1] as u32;
            sb += src[idx + 2] as u32;
        }
        for y in 0..height {
            let d_idx = y * stride + col;
            dst[d_idx] = (sr / win) as u8;
            dst[d_idx + 1] = (sg / win) as u8;
            dst[d_idx + 2] = (sb / win) as u8;

            let rem_y = (y as isize - radius as isize).clamp(0, (height - 1) as isize) as usize;
            let add_y = (y as isize + radius as isize + 1).clamp(0, (height - 1) as isize) as usize;
            let r_idx = rem_y * stride + col;
            let a_idx = add_y * stride + col;
            sr = sr + src[a_idx] as u32 - src[r_idx] as u32;
            sg = sg + src[a_idx + 1] as u32 - src[r_idx + 1] as u32;
            sb = sb + src[a_idx + 2] as u32 - src[r_idx + 2] as u32;
        }
    }
}
