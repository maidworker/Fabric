use std::collections::{HashMap, VecDeque};

use super::brew::Frame;
use super::eng::{Engine, Event, Key, KeyState, MouseButton};
use super::ink::{Ink, Options, Window};
use super::{Extent, HeadlessPlatform, Platform, WindowId};

pub const MAX_EXTENT: u32 = 4096;

struct Slot {
    window: Window,
    queue: VecDeque<Event>,
    current: Option<Event>,
    lent: Option<u64>,
    redraw: bool,
}

pub struct World {
    platform: Box<dyn Platform>,
    engine: Engine,
    windows: HashMap<WindowId, Slot>,
    serial: u64,
    opened: u64,
    last: Option<(WindowId, Extent)>,
}

impl Default for World {
    fn default() -> Self {
        Self::headless()
    }
}

fn failure(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn whole(name: &str, value: f64) -> Result<u32, String> {
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > f64::from(u32::MAX) {
        return Err(format!("{name} must be a whole, non-negative number, got {value}"));
    }
    Ok(value as u32)
}

fn extent_of(width: f64, height: f64) -> Result<Extent, String> {
    let extent = Extent { width: whole("width", width)?, height: whole("height", height)? };
    if !valid_extent(extent) {
        return Err(format!("window size must be between 1x1 and {MAX_EXTENT}x{MAX_EXTENT}, got {}x{}", extent.width, extent.height));
    }
    Ok(extent)
}

fn valid_extent(extent: Extent) -> bool {
    (1..=MAX_EXTENT).contains(&extent.width) && (1..=MAX_EXTENT).contains(&extent.height)
}

pub fn kind_name(event: &Event) -> &'static str {
    match event {
        Event::CloseRequested { .. } => "close",
        Event::Resized { .. } => "resize",
        Event::RedrawRequested { .. } => "redraw",
        Event::Focused { .. } => "focus",
        Event::KeyboardInput { .. } => "key",
        Event::PointerMoved { .. } => "pointer",
        Event::PointerButton { .. } => "button",
        Event::Wheel { .. } => "wheel",
        Event::ScaleFactorChanged { .. } => "scale",
        Event::Suspended => "suspend",
        Event::Resumed => "resume",
    }
}

fn key_name(key: Key) -> String {
    match key {
        Key::Escape => "escape".into(),
        Key::Enter => "enter".into(),
        Key::Space => "space".into(),
        Key::Up => "up".into(),
        Key::Down => "down".into(),
        Key::Left => "left".into(),
        Key::Right => "right".into(),
        Key::Character(c) => c.to_string(),
        Key::Unknown => "unknown".into(),
    }
}

fn parse_key(name: &str) -> Result<Key, String> {
    Ok(match name {
        "escape" => Key::Escape,
        "enter" => Key::Enter,
        "space" => Key::Space,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        other => {
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Key::Character(c),
                _ => return Err(format!("unknown key name `{other}`; use escape, enter, space, up, down, left, right or a single character")),
            }
        }
    })
}

fn parse_button(name: &str) -> Result<MouseButton, String> {
    Ok(match name {
        "primary" => MouseButton::Primary,
        "secondary" => MouseButton::Secondary,
        "middle" => MouseButton::Middle,
        other => return Err(format!("unknown pointer button `{other}`; use primary, secondary or middle")),
    })
}

fn button_name(button: MouseButton) -> &'static str {
    match button {
        MouseButton::Primary => "primary",
        MouseButton::Secondary => "secondary",
        MouseButton::Middle => "middle",
        MouseButton::Other(_) => "other",
    }
}

impl World {
    pub fn headless() -> Self {
        Self::with_platform(Box::new(HeadlessPlatform::default()))
    }

    pub fn with_platform(platform: Box<dyn Platform>) -> Self {
        Self { platform, engine: Engine::new(), windows: HashMap::new(), serial: 0, opened: 0, last: None }
    }

    fn slot(&self, id: WindowId) -> Result<&Slot, String> {
        self.windows.get(&id).ok_or_else(|| format!("window #{} is closed", id.index()))
    }

    fn slot_mut(&mut self, id: WindowId) -> Result<&mut Slot, String> {
        self.windows.get_mut(&id).ok_or_else(|| format!("window #{} is closed", id.index()))
    }

    pub fn open(&mut self, title: &str, width: f64, height: f64, resizable: bool) -> Result<WindowId, String> {
        let extent = extent_of(width, height)?;
        let options = Options::new().title(title).width(extent.width).height(extent.height).resizable(resizable);
        let window = Ink.open(&mut *self.platform, options).map_err(failure)?;
        let id = window.capability().id();
        self.platform.request_redraw(id).map_err(failure)?;
        self.opened += 1;
        self.windows.insert(id, Slot { window, queue: VecDeque::new(), current: None, lent: None, redraw: false });
        Ok(id)
    }

    pub fn windows_opened(&self) -> u64 {
        self.opened
    }

    pub fn close(&mut self, id: WindowId) -> Result<(), String> {
        self.slot(id)?;
        self.platform.destroy_window(id).map_err(failure)?;
        self.windows.remove(&id);
        if self.last.is_some_and(|(window, _)| window == id) {
            self.last = None;
        }
        Ok(())
    }

    pub fn title(&self, id: WindowId) -> Result<String, String> {
        Ok(self.slot(id)?.window.title().to_string())
    }

    pub fn set_title(&mut self, id: WindowId, title: &str) -> Result<(), String> {
        let slot = self.windows.get_mut(&id).ok_or_else(|| format!("window #{} is closed", id.index()))?;
        slot.window.set_title(&mut *self.platform, title).map_err(failure)
    }

    pub fn extent(&self, id: WindowId) -> Result<Extent, String> {
        Ok(self.slot(id)?.window.extent())
    }

    pub fn resizable(&self, id: WindowId) -> Result<bool, String> {
        Ok(self.slot(id)?.window.resizable())
    }

    pub fn presented(&self, id: WindowId) -> Result<u64, String> {
        Ok(self.slot(id)?.window.presented_frames())
    }

    pub fn resize(&mut self, id: WindowId, width: f64, height: f64) -> Result<(), String> {
        let extent = extent_of(width, height)?;
        let slot = self.slot_mut(id)?;
        slot.window.resize(extent).map_err(failure)?;
        slot.lent = None;
        slot.redraw = true;
        Ok(())
    }

    pub fn redraw(&mut self, id: WindowId) -> Result<(), String> {
        self.slot(id)?;
        self.platform.request_redraw(id).map_err(failure)
    }

    pub fn due(&self, id: WindowId) -> Result<bool, String> {
        Ok(self.slot(id)?.redraw)
    }

    pub fn running(&self) -> bool {
        self.engine.is_running()
    }

    pub fn stop(&mut self) {
        self.engine.stop();
    }

    pub fn frames(&self) -> u64 {
        self.engine.frame_number()
    }

    pub fn poll(&mut self) -> Result<usize, String> {
        let events = self.engine.poll(&mut *self.platform).map_err(failure)?;
        let count = events.len();
        for event in events {
            match event.window() {
                Some(id) => {
                    if let Some(slot) = self.windows.get_mut(&id) {
                        if Self::apply(slot, &event) {
                            slot.queue.push_back(event);
                        }
                    }
                }
                None => {
                    for slot in self.windows.values_mut() {
                        slot.queue.push_back(event.clone());
                    }
                }
            }
        }
        Ok(count)
    }

    fn apply(slot: &mut Slot, event: &Event) -> bool {
        match event {
            Event::Resized { width, height, .. } => {
                let extent = Extent { width: *width, height: *height };
                if !slot.window.resizable() || !valid_extent(extent) {
                    return false;
                }
                if slot.window.resize(extent).is_err() {
                    return false;
                }
                slot.lent = None;
                slot.redraw = true;
                true
            }
            Event::RedrawRequested { .. } => {
                slot.redraw = true;
                true
            }
            _ => true,
        }
    }

    pub fn begin_tick(&mut self, continuous: bool) -> Result<bool, String> {
        if !self.engine.is_running() {
            return Ok(false);
        }
        self.poll()?;
        if continuous {
            for slot in self.windows.values_mut() {
                slot.redraw = true;
            }
        }
        Ok(self.engine.is_running())
    }

    pub fn next(&mut self, id: WindowId) -> Result<bool, String> {
        let slot = self.slot_mut(id)?;
        slot.current = slot.queue.pop_front();
        Ok(slot.current.is_some())
    }

    fn current(&self, id: WindowId) -> Result<Option<&Event>, String> {
        Ok(self.slot(id)?.current.as_ref())
    }

    pub fn kind(&self, id: WindowId) -> Result<&'static str, String> {
        Ok(self.current(id)?.map_or("none", kind_name))
    }

    pub fn key(&self, id: WindowId) -> Result<String, String> {
        Ok(match self.current(id)? {
            Some(Event::KeyboardInput { key, .. }) => key_name(*key),
            Some(Event::PointerButton { button, .. }) => button_name(*button).to_string(),
            _ => String::new(),
        })
    }

    pub fn pressed(&self, id: WindowId) -> Result<bool, String> {
        Ok(match self.current(id)? {
            Some(Event::KeyboardInput { state, .. } | Event::PointerButton { state, .. }) => *state == KeyState::Pressed,
            Some(Event::Focused { focused, .. }) => *focused,
            _ => false,
        })
    }

    pub fn x(&self, id: WindowId) -> Result<f64, String> {
        Ok(match self.current(id)? {
            Some(Event::PointerMoved { x, .. }) => *x,
            Some(Event::Wheel { delta_x, .. }) => *delta_x,
            Some(Event::Resized { width, .. }) => f64::from(*width),
            Some(Event::ScaleFactorChanged { scale, .. }) => *scale,
            _ => 0.0,
        })
    }

    pub fn y(&self, id: WindowId) -> Result<f64, String> {
        Ok(match self.current(id)? {
            Some(Event::PointerMoved { y, .. }) => *y,
            Some(Event::Wheel { delta_y, .. }) => *delta_y,
            Some(Event::Resized { height, .. }) => f64::from(*height),
            _ => 0.0,
        })
    }

    pub fn post(&mut self, id: WindowId, kind: &str, key: &str, pressed: bool, x: f64, y: f64) -> Result<(), String> {
        self.slot(id)?;
        let state = if pressed { KeyState::Pressed } else { KeyState::Released };
        let event = match kind {
            "close" => Event::CloseRequested { window: id },
            "resize" => Event::Resized { window: id, width: whole("x", x)?, height: whole("y", y)? },
            "redraw" => Event::RedrawRequested { window: id },
            "focus" => Event::Focused { window: id, focused: pressed },
            "key" => Event::KeyboardInput { window: id, key: parse_key(key)?, state, repeat: false },
            "pointer" => Event::PointerMoved { window: id, x, y },
            "button" => Event::PointerButton { window: id, button: parse_button(key)?, state },
            "wheel" => Event::Wheel { window: id, delta_x: x, delta_y: y },
            "scale" => Event::ScaleFactorChanged { window: id, scale: x },
            "suspend" => Event::Suspended,
            "resume" => Event::Resumed,
            other => return Err(format!("unknown event kind `{other}`")),
        };
        self.post_event(event)
    }

    pub fn post_event(&mut self, event: Event) -> Result<(), String> {
        self.platform.post_event(event).map_err(failure)
    }

    pub fn lend_frame(&mut self, id: WindowId) -> Result<u64, String> {
        self.serial += 1;
        let serial = self.serial;
        let slot = self.slot_mut(id)?;
        if slot.lent.is_some() {
            return Err(format!("window #{} already has an outstanding frame; present it with ink::present first", id.index()));
        }
        slot.lent = Some(serial);
        Ok(serial)
    }

    pub fn with_frame<R>(&mut self, id: WindowId, serial: u64, draw: impl FnOnce(&mut Frame<'_>) -> R) -> Result<R, String> {
        let slot = self.slot_mut(id)?;
        if slot.lent != Some(serial) {
            return Err(String::from("frame is no longer valid: it was already presented or its window changed"));
        }
        Ok(draw(&mut slot.window.frame()))
    }

    pub fn present(&mut self, id: WindowId, serial: u64) -> Result<(), String> {
        let slot = self.windows.get_mut(&id).ok_or_else(|| format!("window #{} is closed", id.index()))?;
        if slot.lent != Some(serial) {
            return Err(String::from("frame is no longer valid: it was already presented or its window changed"));
        }
        slot.window.present(&mut *self.platform).map_err(failure)?;
        slot.lent = None;
        slot.redraw = false;
        self.last = Some((id, slot.window.extent()));
        Ok(())
    }

    pub fn last_presented(&self) -> Option<(Extent, &[u8])> {
        let (id, extent) = self.last?;
        self.platform.last_frame(id).map(|bytes| (extent, bytes))
    }
}

pub fn encode_ppm(extent: Extent, rgba: &[u8]) -> Vec<u8> {
    let mut out = format!("P6\n{} {}\n255\n", extent.width, extent.height).into_bytes();
    for pixel in rgba.chunks_exact(4) {
        out.extend_from_slice(&pixel[..3]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world_with_window(resizable: bool) -> (World, WindowId) {
        let mut world = World::headless();
        let id = world.open("test", 8.0, 6.0, resizable).unwrap();
        (world, id)
    }

    #[test]
    fn opening_requests_an_initial_redraw() {
        let (mut world, id) = world_with_window(true);
        assert!(!world.due(id).unwrap());
        world.poll().unwrap();
        assert!(world.due(id).unwrap());
        assert!(world.next(id).unwrap());
        assert_eq!(world.kind(id).unwrap(), "redraw");
    }

    #[test]
    fn window_size_is_validated() {
        let mut world = World::headless();
        assert!(world.open("x", 0.0, 10.0, true).is_err());
        assert!(world.open("x", 10.5, 10.0, true).is_err());
        assert!(world.open("x", 5000.0, 10.0, true).is_err());
        assert!(world.open("x", -1.0, 10.0, true).is_err());
    }

    #[test]
    fn frame_lifecycle_is_enforced() {
        let (mut world, id) = world_with_window(true);
        let serial = world.lend_frame(id).unwrap();
        assert!(world.lend_frame(id).is_err());
        world.with_frame(id, serial, |frame| frame.clear(super::super::brew::Color::rgba(1, 2, 3, 255))).unwrap();
        world.present(id, serial).unwrap();
        assert!(world.with_frame(id, serial, |_| ()).is_err());
        assert!(world.present(id, serial).is_err());
        assert_eq!(world.presented(id).unwrap(), 1);
        let (extent, bytes) = world.last_presented().unwrap();
        assert_eq!((extent.width, extent.height, &bytes[..4]), (8, 6, &[1u8, 2, 3, 255][..]));
    }

    #[test]
    fn non_resizable_windows_ignore_os_resizes() {
        let (mut world, id) = world_with_window(false);
        world.post(id, "resize", "", true, 20.0, 20.0).unwrap();
        world.poll().unwrap();
        assert_eq!(world.extent(id).unwrap().width, 8);
        let (mut world, id) = world_with_window(true);
        world.post(id, "resize", "", true, 20.0, 10.0).unwrap();
        world.poll().unwrap();
        assert_eq!((world.extent(id).unwrap().width, world.extent(id).unwrap().height), (20, 10));
    }

    #[test]
    fn close_stops_the_engine_and_closed_windows_error() {
        let (mut world, id) = world_with_window(true);
        world.post(id, "close", "", true, 0.0, 0.0).unwrap();
        world.poll().unwrap();
        assert!(!world.running());
        world.close(id).unwrap();
        assert!(world.title(id).is_err());
    }

    #[test]
    fn key_events_expose_name_and_state() {
        let (mut world, id) = world_with_window(true);
        world.post(id, "key", "space", true, 0.0, 0.0).unwrap();
        world.post(id, "key", "q", false, 0.0, 0.0).unwrap();
        world.poll().unwrap();
        assert!(world.next(id).unwrap());
        assert_eq!(world.kind(id).unwrap(), "redraw");
        assert!(world.next(id).unwrap());
        assert_eq!((world.kind(id).unwrap(), world.key(id).unwrap().as_str(), world.pressed(id).unwrap()), ("key", "space", true));
        assert!(world.next(id).unwrap());
        assert_eq!((world.key(id).unwrap().as_str(), world.pressed(id).unwrap()), ("q", false));
        assert!(!world.next(id).unwrap());
        assert_eq!(world.kind(id).unwrap(), "none");
    }

    #[test]
    fn bad_event_names_are_rejected() {
        let (mut world, id) = world_with_window(true);
        assert!(world.post(id, "explode", "", true, 0.0, 0.0).is_err());
        assert!(world.post(id, "key", "spacebar", true, 0.0, 0.0).is_err());
        assert!(world.post(id, "button", "left", true, 0.0, 0.0).is_err());
    }
}
