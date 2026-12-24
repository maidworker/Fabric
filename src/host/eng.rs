//! `fabric::eng` — event-loop ownership and OS event translation.

use super::{WindowError, WindowId};

pub trait EventSource {
    /// Poll pending OS events without blocking.
    fn poll_events(&mut self) -> Result<Vec<Event>, WindowError>;
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Event {
    CloseRequested { window: WindowId },
    Resized { window: WindowId, width: u32, height: u32 },
    RedrawRequested { window: WindowId },
    Focused { window: WindowId, focused: bool },
    KeyboardInput { window: WindowId, key: Key, state: KeyState, repeat: bool },
    PointerMoved { window: WindowId, x: f64, y: f64 },
    PointerButton { window: WindowId, button: MouseButton, state: KeyState },
    Wheel { window: WindowId, delta_x: f64, delta_y: f64 },
    ScaleFactorChanged { window: WindowId, scale: f64 },
    Suspended,
    Resumed,
}

impl Event {
    pub fn window(&self) -> Option<WindowId> {
        match self {
            Event::CloseRequested { window }
            | Event::Resized { window, .. }
            | Event::RedrawRequested { window }
            | Event::Focused { window, .. }
            | Event::KeyboardInput { window, .. }
            | Event::PointerMoved { window, .. }
            | Event::PointerButton { window, .. }
            | Event::Wheel { window, .. }
            | Event::ScaleFactorChanged { window, .. } => Some(*window),
            Event::Suspended | Event::Resumed => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key { Escape, Enter, Space, Up, Down, Left, Right, Character(char), Unknown }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyState { Pressed, Released }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton { Primary, Secondary, Middle, Other(u16) }

/// Event-loop state. The platform owns the actual OS event queue.
#[derive(Debug, Default)]
pub struct Engine { running: bool, frame: u64 }

impl Engine {
    pub fn new() -> Self { Self { running: true, frame: 0 } }
    pub fn is_running(&self) -> bool { self.running }
    pub fn frame_number(&self) -> u64 { self.frame }

    pub fn poll<P: EventSource + ?Sized>(&mut self, platform: &mut P) -> Result<Vec<Event>, WindowError> {
        if !self.running { return Ok(Vec::new()); }
        let events = platform.poll_events()?;
        for event in &events {
            if matches!(event, Event::CloseRequested { .. }) { self.running = false; }
            if matches!(event, Event::RedrawRequested { .. }) { self.frame += 1; }
        }
        Ok(events)
    }

    pub fn stop(&mut self) { self.running = false; }
}
