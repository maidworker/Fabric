//! `fabric::ink` — explicit OS-window capability and lifecycle.

use super::{brew::Frame, sys, Platform, WindowError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub(crate) u64);
impl WindowId {
    pub fn index(self) -> u64 { self.0 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent { pub width: u32, pub height: u32 }
impl Extent {
    pub fn validate(self) -> Result<(), WindowError> {
        if self.width == 0 || self.height == 0 { return Err(WindowError::InvalidExtent { width: self.width, height: self.height }); }
        let _ = self.byte_len()?; Ok(())
    }
    pub fn byte_len(self) -> Result<usize, WindowError> {
        (self.width as usize).checked_mul(self.height as usize).and_then(|n| n.checked_mul(4))
            .ok_or(WindowError::InvalidExtent { width: self.width, height: self.height })
    }
}

/// Window options. Builder methods provide a Rust-host equivalent of Fabric's
/// planned OCaml-style labelled arguments.
#[derive(Debug, Clone)]
pub struct Options { pub title: String, pub width: u32, pub height: u32, pub resizable: bool }
impl Options {
    pub fn new() -> Self { Self { title: String::from("Fabric"), width: 800, height: 600, resizable: true } }
    pub fn title(mut self, value: impl Into<String>) -> Self { self.title = value.into(); self }
    pub fn width(mut self, value: u32) -> Self { self.width = value; self }
    pub fn height(mut self, value: u32) -> Self { self.height = value; self }
    pub fn resizable(mut self, value: bool) -> Self { self.resizable = value; self }
    fn descriptor(&self) -> WindowDescriptor {
        WindowDescriptor { title: self.title.clone(), extent: Extent { width: self.width, height: self.height }, resizable: self.resizable }
    }
}
impl Default for Options { fn default() -> Self { Self::new() } }

#[derive(Debug, Clone)]
pub struct WindowDescriptor { pub title: String, pub extent: Extent, pub resizable: bool }

/// Unforgeable window authority minted only after the host creates a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capability { id: WindowId }
impl Capability { pub fn id(self) -> WindowId { self.id } }

#[derive(Debug)]
pub struct Window { capability: Capability, descriptor: WindowDescriptor, pixels: Vec<u8>, presented_frames: u64 }
impl Window {
    pub fn capability(&self) -> Capability { self.capability }
    pub fn extent(&self) -> Extent { self.descriptor.extent }
    pub fn title(&self) -> &str { &self.descriptor.title }
    pub fn resizable(&self) -> bool { self.descriptor.resizable }
    pub fn presented_frames(&self) -> u64 { self.presented_frames }
    pub fn frame(&mut self) -> Frame<'_> { Frame::new(self.descriptor.extent, &mut self.pixels) }
    pub fn resize(&mut self, extent: Extent) -> Result<(), WindowError> {
        extent.validate()?; self.descriptor.extent = extent; self.pixels.resize(extent.byte_len()?, 0); Ok(())
    }
    pub fn set_title<P: Platform + ?Sized>(&mut self, platform: &mut P, title: impl Into<String>) -> Result<(), WindowError> {
        let title = title.into(); platform.set_title(self.capability.id, &title)?; self.descriptor.title = title; Ok(())
    }
    pub fn request_redraw<P: Platform + ?Sized>(&self, platform: &mut P) -> Result<(), WindowError> { platform.request_redraw(self.capability.id) }
    pub fn present<P: Platform + ?Sized>(&mut self, platform: &mut P) -> Result<(), WindowError> {
        sys::out(platform, self.capability.id, self.descriptor.extent, &self.pixels)?; self.presented_frames += 1; Ok(())
    }
}

#[derive(Debug, Default)]
pub struct Ink;
impl Ink {
    pub fn open<P: Platform + ?Sized>(&mut self, platform: &mut P, options: Options) -> Result<Window, WindowError> {
        let descriptor = options.descriptor(); descriptor.extent.validate()?;
        let id = platform.create_window(&descriptor)?;
        let pixels = vec![0; descriptor.extent.byte_len()?];
        Ok(Window { capability: Capability { id }, descriptor, pixels, presented_frames: 0 })
    }
}

pub fn open<P: Platform + ?Sized>(platform: &mut P, options: Options) -> Result<Window, WindowError> { Ink.open(platform, options) }
