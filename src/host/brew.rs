//! `fabric::brew` — a mutable render frame and pixel Sink.

use super::Extent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color { pub r: u8, pub g: u8, pub b: u8, pub a: u8 }
impl Color {
    pub const BLACK: Self = Self::rgba(0, 0, 0, 255);
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self { Self { r, g, b, a } }
}

pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub struct Stamp {
    pub source_x: i64,
    pub source_y: i64,
    pub source_width: i64,
    pub source_height: i64,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub tint: Color,
}

/// A borrowed render frame. It never owns or creates the OS window.
pub struct Frame<'a> { extent: Extent, pixels: &'a mut [u8] }
impl<'a> Frame<'a> {
    pub(crate) fn new(extent: Extent, pixels: &'a mut [u8]) -> Self { Self { extent, pixels } }
    pub fn extent(&self) -> Extent { self.extent }
    pub fn pixels(&self) -> &[u8] { self.pixels }
    pub fn pixels_mut(&mut self) -> &mut [u8] { self.pixels }
    pub fn clear(&mut self, color: Color) {
        for pixel in self.pixels.chunks_exact_mut(4) { pixel.copy_from_slice(&[color.r, color.g, color.b, color.a]); }
    }
    pub fn pixel(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.extent.width || y >= self.extent.height { return None; }
        let offset = ((y as usize * self.extent.width as usize) + x as usize) * 4;
        let p = &self.pixels[offset..offset + 4];
        Some(Color::rgba(p[0], p[1], p[2], p[3]))
    }
    pub fn blend(&mut self, x: i64, y: i64, color: Color) {
        if x < 0 || y < 0 || x >= self.extent.width as i64 || y >= self.extent.height as i64 || color.a == 0 { return; }
        let offset = ((y as usize * self.extent.width as usize) + x as usize) * 4;
        let target = &mut self.pixels[offset..offset + 4];
        if color.a == 255 {
            target.copy_from_slice(&[color.r, color.g, color.b, 255]);
            return;
        }
        let a = color.a as u32;
        let mix = |src: u8, dst: u8| ((src as u32 * a + dst as u32 * (255 - a) + 127) / 255) as u8;
        let alpha = (a + target[3] as u32 * (255 - a) / 255) as u8;
        target.copy_from_slice(&[mix(color.r, target[0]), mix(color.g, target[1]), mix(color.b, target[2]), alpha]);
    }
    pub fn fill_rect(&mut self, x: i64, y: i64, width: i64, height: i64, color: Color) {
        let left = x.max(0);
        let top = y.max(0);
        let right = x.saturating_add(width).min(self.extent.width as i64);
        let bottom = y.saturating_add(height).min(self.extent.height as i64);
        for row in top..bottom {
            for column in left..right { self.blend(column, row, color); }
        }
    }
    pub fn stamp(&mut self, texture: &Texture, job: &Stamp) {
        if job.width <= 0 || job.height <= 0 || job.source_width <= 0 || job.source_height <= 0 {
            return;
        }
        let left = job.x.max(0);
        let top = job.y.max(0);
        let right = job.x.saturating_add(job.width).min(i64::from(self.extent.width));
        let bottom = job.y.saturating_add(job.height).min(i64::from(self.extent.height));
        for row in top..bottom {
            let source_row = job.source_y + (((row - job.y) * 2 + 1) * job.source_height) / (job.height * 2);
            for column in left..right {
                let source_column = job.source_x + (((column - job.x) * 2 + 1) * job.source_width) / (job.width * 2);
                let offset = ((source_row as usize * texture.width as usize) + source_column as usize) * 4;
                let texel = &texture.pixels[offset..offset + 4];
                let scale = |value: u8, tint: u8| ((u32::from(value) * u32::from(tint) + 127) / 255) as u8;
                let color = Color::rgba(
                    scale(texel[0], job.tint.r),
                    scale(texel[1], job.tint.g),
                    scale(texel[2], job.tint.b),
                    scale(texel[3], job.tint.a),
                );
                self.blend(column, row, color);
            }
        }
    }
    pub fn line(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, color: Color) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut error) = (x0, y0, dx + dy);
        loop {
            self.blend(x, y, color);
            if x == x1 && y == y1 { break; }
            let doubled = 2 * error;
            if doubled >= dy { error += dy; x += sx; }
            if doubled <= dx { error += dx; y += sy; }
        }
    }
    pub fn put_pixel(&mut self, x: u32, y: u32, color: Color) {
        if x >= self.extent.width || y >= self.extent.height { return; }
        let offset = ((y as usize * self.extent.width as usize) + x as usize) * 4;
        self.pixels[offset..offset + 4].copy_from_slice(&[color.r, color.g, color.b, color.a]);
    }
}

/// Marker contract corresponding to Fabric's explicit `Sink` concept.
pub trait PixelSink {
    fn extent(&self) -> Extent;
    fn clear(&mut self, color: Color);
    fn put_pixel(&mut self, x: u32, y: u32, color: Color);
}
impl PixelSink for Frame<'_> {
    fn extent(&self) -> Extent { Frame::extent(self) }
    fn clear(&mut self, color: Color) { Frame::clear(self, color) }
    fn put_pixel(&mut self, x: u32, y: u32, color: Color) { Frame::put_pixel(self, x, y, color) }
}
