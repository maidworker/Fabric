//! `fabric::react` — event/task/render coordination.

use super::{brew::Color, ink::{Ink, Options as WindowOptions, Window}, eng::{Engine, Event}, Platform, WindowError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskPoll { Pending, Complete }

/// Host-side counterpart of a Fabric `%task` worker.
pub trait Task: Send {
    fn poll(&mut self) -> TaskPoll;
}

/// A tiny cooperative worker queue. Workers never own the OS window; they
/// return control to the reactor between polls.
#[derive(Default)]
pub struct TaskQueue { tasks: Vec<Box<dyn Task>> }
impl TaskQueue {
    pub fn spawn<T: Task + 'static>(&mut self, task: T) { self.tasks.push(Box::new(task)); }
    pub fn poll(&mut self) {
        self.tasks.retain_mut(|task| task.poll() == TaskPoll::Pending);
    }
    pub fn active(&self) -> usize { self.tasks.len() }
}

pub trait Renderer {
    fn render(&mut self, window: &mut Window) -> Result<(), WindowError>;
}

/// Connects `eng` events, cooperative tasks, `brew` frames and compositor
/// output. A native host drives `step` from its platform event loop.
pub struct Reactor<P> {
    platform: P,
    engine: Engine,
    window: Window,
    tasks: TaskQueue,
}

impl<P: Platform> Reactor<P> {
    pub fn new(platform: P, descriptor: WindowOptions) -> Result<Self, WindowError> {
        let mut platform = platform;
        let mut ink = Ink;
        let window = ink.open(&mut platform, descriptor)?;
        Ok(Self { platform, engine: Engine::new(), window, tasks: TaskQueue::default() })
    }
    pub fn window(&self) -> &Window { &self.window }
    pub fn window_mut(&mut self) -> &mut Window { &mut self.window }
    pub fn platform(&self) -> &P { &self.platform }
    pub fn platform_mut(&mut self) -> &mut P { &mut self.platform }
    pub fn tasks_mut(&mut self) -> &mut TaskQueue { &mut self.tasks }
    pub fn is_running(&self) -> bool { self.engine.is_running() }

    /// Poll one batch of events, advance workers, and render requested frames.
    pub fn step<R: Renderer>(&mut self, renderer: &mut R) -> Result<Vec<Event>, WindowError> {
        let events = self.engine.poll(&mut self.platform)?;
        for event in &events {
            match event {
                Event::Resized { window, width, height } if *window == self.window.capability().id() => {
                    self.window.resize(super::Extent { width: *width, height: *height })?;
                }
                Event::RedrawRequested { window } if *window == self.window.capability().id() => {
                    renderer.render(&mut self.window)?;
                    self.window.present(&mut self.platform)?;
                }
                _ => {}
            }
        }
        self.tasks.poll();
        Ok(events)
    }

    pub fn clear_and_present(&mut self, color: Color) -> Result<(), WindowError> {
        self.window.frame().clear(color);
        self.window.present(&mut self.platform)
    }

    pub fn into_parts(self) -> (P, Window) { (self.platform, self.window) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{eng::Event, HeadlessPlatform, WindowOptions};

    struct Solid(Color);
    impl Renderer for Solid {
        fn render(&mut self, window: &mut Window) -> Result<(), WindowError> {
            window.frame().clear(self.0);
            Ok(())
        }
    }

    #[test]
    fn redraw_renders_and_presents_rgba_frame() {
        let mut reactor = Reactor::new(HeadlessPlatform::default(), WindowOptions::new().title("test").width(2).height(2)).unwrap();
        let id = reactor.window().capability().id();
        reactor.platform_mut().push_event(Event::RedrawRequested { window: id });
        let mut renderer = Solid(Color::rgba(12, 34, 56, 255));
        reactor.step(&mut renderer).unwrap();
        let frame = reactor.platform().last_frame(id).unwrap();
        assert_eq!(frame.len(), 16);
        assert_eq!(&frame[0..4], &[12, 34, 56, 255]);
        assert_eq!(reactor.window().presented_frames(), 1);
    }

    #[test]
    fn close_event_stops_engine() {
        let mut reactor = Reactor::new(HeadlessPlatform::default(), WindowOptions::new().title("test").width(1).height(1)).unwrap();
        let id = reactor.window().capability().id();
        reactor.platform_mut().push_event(Event::CloseRequested { window: id });
        let mut renderer = Solid(Color::BLACK);
        reactor.step(&mut renderer).unwrap();
        assert!(!reactor.is_running());
    }
}
