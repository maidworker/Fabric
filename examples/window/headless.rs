use fabric::{
    brew::Color,
    ink::Options,
    react::{Reactor, Renderer},
};
use fabric::ink::{HeadlessPlatform, Window, WindowError};

struct Scene;
impl Renderer for Scene {
    fn render(&mut self, window: &mut Window) -> Result<(), WindowError> {
        let mut frame = window.frame();
        frame.clear(Color::rgba(12, 16, 32, 255));
        for x in 0..frame.extent().width {
            frame.put_pixel(x, frame.extent().height / 2, Color::rgba(235, 190, 90, 255));
        }
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut reactor = Reactor::new(HeadlessPlatform::default(), Options::new()
        .title("Fabric — Echoes")
        .width(320)
        .height(180)
        .resizable(true))?;
    let id = reactor.window().capability().id();
    reactor.platform_mut().push_event(fabric::eng::Event::RedrawRequested { window: id });
    reactor.step(&mut Scene)?;
    println!("Rendered {} frame(s) to the headless surface.", reactor.window().presented_frames());
    Ok(())
}
