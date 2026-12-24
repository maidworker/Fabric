use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use minifb::{Key as HostKey, KeyRepeat, MouseButton as HostButton, MouseMode, Window, WindowOptions};

use super::eng::{Event, EventSource, Key, KeyState, MouseButton};
use super::sys::SurfaceOutput;
use super::{Extent, Platform, WindowDescriptor, WindowError, WindowId};

const FRAME_TIME: Duration = Duration::from_millis(16);

struct Native {
    window: Window,
    size: (usize, usize),
    pointer: Option<(f32, f32)>,
    buttons: [bool; 3],
    active: bool,
    closed: bool,
}

#[derive(Default)]
pub struct NativePlatform {
    next_id: u64,
    windows: HashMap<WindowId, Native>,
    order: Vec<WindowId>,
    queue: VecDeque<Event>,
    presented: HashMap<WindowId, Vec<u8>>,
    pumped: bool,
}

impl NativePlatform {
    pub fn new() -> Self {
        Self::default()
    }
}

fn backend(error: impl std::fmt::Display) -> WindowError {
    WindowError::Backend(error.to_string())
}

fn translate_key(key: HostKey) -> Key {
    use HostKey as H;
    match key {
        H::Escape => Key::Escape,
        H::Enter | H::NumPadEnter => Key::Enter,
        H::Space => Key::Space,
        H::Up => Key::Up,
        H::Down => Key::Down,
        H::Left => Key::Left,
        H::Right => Key::Right,
        H::A => Key::Character('a'),
        H::B => Key::Character('b'),
        H::C => Key::Character('c'),
        H::D => Key::Character('d'),
        H::E => Key::Character('e'),
        H::F => Key::Character('f'),
        H::G => Key::Character('g'),
        H::H => Key::Character('h'),
        H::I => Key::Character('i'),
        H::J => Key::Character('j'),
        H::K => Key::Character('k'),
        H::L => Key::Character('l'),
        H::M => Key::Character('m'),
        H::N => Key::Character('n'),
        H::O => Key::Character('o'),
        H::P => Key::Character('p'),
        H::Q => Key::Character('q'),
        H::R => Key::Character('r'),
        H::S => Key::Character('s'),
        H::T => Key::Character('t'),
        H::U => Key::Character('u'),
        H::V => Key::Character('v'),
        H::W => Key::Character('w'),
        H::X => Key::Character('x'),
        H::Y => Key::Character('y'),
        H::Z => Key::Character('z'),
        H::Key0 => Key::Character('0'),
        H::Key1 => Key::Character('1'),
        H::Key2 => Key::Character('2'),
        H::Key3 => Key::Character('3'),
        H::Key4 => Key::Character('4'),
        H::Key5 => Key::Character('5'),
        H::Key6 => Key::Character('6'),
        H::Key7 => Key::Character('7'),
        H::Key8 => Key::Character('8'),
        H::Key9 => Key::Character('9'),
        _ => Key::Unknown,
    }
}

const BUTTONS: [(HostButton, MouseButton); 3] = [
    (HostButton::Left, MouseButton::Primary),
    (HostButton::Right, MouseButton::Secondary),
    (HostButton::Middle, MouseButton::Middle),
];

impl Native {
    fn collect(&mut self, id: WindowId, out: &mut VecDeque<Event>) {
        for key in self.window.get_keys_pressed(KeyRepeat::No) {
            out.push_back(Event::KeyboardInput { window: id, key: translate_key(key), state: KeyState::Pressed, repeat: false });
        }
        for key in self.window.get_keys_released() {
            out.push_back(Event::KeyboardInput { window: id, key: translate_key(key), state: KeyState::Released, repeat: false });
        }
        let pointer = self.window.get_mouse_pos(MouseMode::Discard);
        if pointer != self.pointer {
            if let Some((x, y)) = pointer {
                out.push_back(Event::PointerMoved { window: id, x: f64::from(x), y: f64::from(y) });
            }
            self.pointer = pointer;
        }
        for (slot, (host, button)) in BUTTONS.iter().enumerate() {
            let down = self.window.get_mouse_down(*host);
            if down != self.buttons[slot] {
                self.buttons[slot] = down;
                let state = if down { KeyState::Pressed } else { KeyState::Released };
                out.push_back(Event::PointerButton { window: id, button: *button, state });
            }
        }
        if let Some((dx, dy)) = self.window.get_scroll_wheel() {
            if dx != 0.0 || dy != 0.0 {
                out.push_back(Event::Wheel { window: id, delta_x: f64::from(dx), delta_y: f64::from(dy) });
            }
        }
        let size = self.window.get_size();
        if size != self.size && size.0 > 0 && size.1 > 0 {
            self.size = size;
            out.push_back(Event::Resized { window: id, width: size.0 as u32, height: size.1 as u32 });
        }
        let active = self.window.is_active();
        if active != self.active {
            self.active = active;
            out.push_back(Event::Focused { window: id, focused: active });
        }
        if !self.window.is_open() && !self.closed {
            self.closed = true;
            out.push_back(Event::CloseRequested { window: id });
        }
    }
}

impl EventSource for NativePlatform {
    fn poll_events(&mut self) -> Result<Vec<Event>, WindowError> {
        let pumped = std::mem::take(&mut self.pumped);
        let mut events: VecDeque<Event> = std::mem::take(&mut self.queue);
        for id in &self.order {
            if let Some(native) = self.windows.get_mut(id) {
                if !pumped {
                    native.window.update();
                }
                native.collect(*id, &mut events);
            }
        }
        Ok(events.into())
    }
}

impl SurfaceOutput for NativePlatform {
    fn present_rgba(&mut self, window: WindowId, extent: Extent, bytes: &[u8]) -> Result<(), WindowError> {
        let native = self.windows.get_mut(&window).ok_or(WindowError::Closed)?;
        let buffer: Vec<u32> = bytes
            .chunks_exact(4)
            .map(|p| (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2]))
            .collect();
        native
            .window
            .update_with_buffer(&buffer, extent.width as usize, extent.height as usize)
            .map_err(backend)?;
        self.pumped = true;
        self.presented.insert(window, bytes.to_vec());
        Ok(())
    }
}

impl Platform for NativePlatform {
    fn create_window(&mut self, descriptor: &WindowDescriptor) -> Result<WindowId, WindowError> {
        let options = WindowOptions { resize: descriptor.resizable, ..WindowOptions::default() };
        let (width, height) = (descriptor.extent.width as usize, descriptor.extent.height as usize);
        let mut window = Window::new(&descriptor.title, width, height, options).map_err(backend)?;
        window.limit_update_rate(Some(FRAME_TIME));
        self.next_id += 1;
        let id = WindowId(self.next_id);
        let active = window.is_active();
        self.windows.insert(
            id,
            Native { window, size: (width, height), pointer: None, buttons: [false; 3], active, closed: false },
        );
        self.order.push(id);
        Ok(id)
    }

    fn request_redraw(&mut self, window: WindowId) -> Result<(), WindowError> {
        if !self.windows.contains_key(&window) {
            return Err(WindowError::Closed);
        }
        self.queue.push_back(Event::RedrawRequested { window });
        Ok(())
    }

    fn set_title(&mut self, window: WindowId, title: &str) -> Result<(), WindowError> {
        self.windows.get_mut(&window).ok_or(WindowError::Closed)?.window.set_title(title);
        Ok(())
    }

    fn destroy_window(&mut self, window: WindowId) -> Result<(), WindowError> {
        self.windows.remove(&window).ok_or(WindowError::Closed)?;
        self.order.retain(|id| *id != window);
        self.presented.remove(&window);
        self.queue.retain(|event| event.window() != Some(window));
        Ok(())
    }

    fn post_event(&mut self, event: Event) -> Result<(), WindowError> {
        self.queue.push_back(event);
        Ok(())
    }

    fn last_frame(&self, window: WindowId) -> Option<&[u8]> {
        self.presented.get(&window).map(Vec::as_slice)
    }
}
