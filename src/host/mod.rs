//! Host-side runtime contracts for Fabric's window and rendering modules.
pub mod brew;
pub mod eng;
pub mod ffi;
pub mod fs;
pub mod ink;
pub mod args;
pub mod call;
pub mod pure;
pub mod raw;
pub mod rand;
pub mod trace;
pub mod atlas;
pub mod rack;
pub mod track;
pub mod cast;
#[cfg(feature = "gpu")]
pub mod gpu;
pub mod state;
pub mod strand;
pub mod wire;
#[cfg(feature = "window")]
pub mod native;
pub mod react;
pub mod sys;
pub mod world;

use std::fmt;
pub use ink::{Extent, WindowId};
pub use brew::{Color, Frame, PixelSink};
pub use ink::{Capability as WindowCapability, Ink, Options as WindowOptions, Window, WindowDescriptor};
pub use eng::{Engine, Event, EventSource, Key, KeyState, MouseButton};
pub use react::{Reactor, Task, TaskPoll};
pub use ffi::{Ffi, LibId};
pub use fs::{DirId, Fs};
pub use world::World;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowError {
    Backend(String), InvalidExtent { width: u32, height: u32 },
    InvalidBufferLength { expected: usize, actual: usize }, Closed,
}
impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Backend(message) => write!(f, "window backend: {message}"),
            Self::InvalidExtent { width, height } => write!(f, "invalid window extent {width}x{height}"),
            Self::InvalidBufferLength { expected, actual } => write!(f, "pixel buffer has {actual} bytes; expected {expected}"),
            Self::Closed => write!(f, "window is closed"),
        }
    }
}
impl std::error::Error for WindowError {}

pub trait Platform: EventSource + sys::SurfaceOutput {
    fn create_window(&mut self, descriptor: &WindowDescriptor) -> Result<WindowId, WindowError>;
    fn request_redraw(&mut self, window: WindowId) -> Result<(), WindowError>;
    fn set_title(&mut self, window: WindowId, title: &str) -> Result<(), WindowError>;
    fn destroy_window(&mut self, window: WindowId) -> Result<(), WindowError>;
    fn post_event(&mut self, event: Event) -> Result<(), WindowError> {
        let _ = event;
        Err(WindowError::Backend(String::from("this platform cannot inject events")))
    }
    fn last_frame(&self, window: WindowId) -> Option<&[u8]> {
        let _ = window;
        None
    }
}

#[derive(Default)]
pub struct HeadlessPlatform {
    next_id: u64,
    events: std::collections::VecDeque<Event>,
    windows: std::collections::HashMap<WindowId, WindowDescriptor>,
    presented: std::collections::HashMap<WindowId, Vec<u8>>,
}
impl HeadlessPlatform {
    pub fn push_event(&mut self, event: Event) { self.events.push_back(event); }
    pub fn last_frame(&self, window: WindowId) -> Option<&[u8]> { self.presented.get(&window).map(Vec::as_slice) }
    pub fn window_count(&self) -> usize { self.windows.len() }
}
impl EventSource for HeadlessPlatform {
    fn poll_events(&mut self) -> Result<Vec<Event>, WindowError> { Ok(self.events.drain(..).collect()) }
}
impl sys::SurfaceOutput for HeadlessPlatform {
    fn present_rgba(&mut self, window: WindowId, extent: Extent, bytes: &[u8]) -> Result<(), WindowError> {
        let expected = extent.byte_len()?;
        if bytes.len() != expected { return Err(WindowError::InvalidBufferLength { expected, actual: bytes.len() }); }
        if !self.windows.contains_key(&window) { return Err(WindowError::Closed); }
        self.presented.insert(window, bytes.to_vec()); Ok(())
    }
}
impl Platform for HeadlessPlatform {
    fn create_window(&mut self, descriptor: &WindowDescriptor) -> Result<WindowId, WindowError> {
        descriptor.extent.validate()?; self.next_id += 1; let id = WindowId(self.next_id);
        self.windows.insert(id, descriptor.clone()); Ok(id)
    }
    fn request_redraw(&mut self, window: WindowId) -> Result<(), WindowError> {
        if !self.windows.contains_key(&window) { return Err(WindowError::Closed); }
        self.events.push_back(Event::RedrawRequested { window }); Ok(())
    }
    fn set_title(&mut self, window: WindowId, title: &str) -> Result<(), WindowError> {
        let descriptor = self.windows.get_mut(&window).ok_or(WindowError::Closed)?;
        descriptor.title = title.to_owned(); Ok(())
    }
    fn destroy_window(&mut self, window: WindowId) -> Result<(), WindowError> {
        self.windows.remove(&window).ok_or(WindowError::Closed)?;
        self.events.retain(|event| event.window() != Some(window));
        Ok(())
    }
    fn post_event(&mut self, event: Event) -> Result<(), WindowError> {
        self.push_event(event); Ok(())
    }
    fn last_frame(&self, window: WindowId) -> Option<&[u8]> {
        self.presented.get(&window).map(Vec::as_slice)
    }
}
