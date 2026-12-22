//! Draws the window into a picture, without a screen:
//! `cargo run --example picture --features demo -- window.png 2`

use i_slint_backend_testing::{TestingBackend, TestingBackendOptions};
use raswitcher::{demo, window::Window};
use slint::{ComponentHandle, LogicalSize, platform::WindowEvent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [file, scale, rest @ ..] = arguments.as_slice() else {
        return Err("usage: picture <file.png> <scale> [scene] [width] [height]".into());
    };
    let scene = rest.first().map_or("mockup", String::as_str);
    let side = |place: usize, usual: f32| rest.get(place).map_or(Ok(usual), |side| side.parse());
    let scale_factor: f32 = scale.parse()?;
    let size = LogicalSize::new(side(1, 712.0)?, side(2, 632.0)?).to_physical(scale_factor);
    let options = TestingBackendOptions {
        mock_time: true,
        renderer_name: Some("software".into()),
        ..Default::default()
    };
    slint::platform::set_platform(Box::new(TestingBackend::new(options)))?;

    let window = Window::new(if scene == "demo" {
        demo::accounts()
    } else {
        demo::mockup()
    })?;
    let ui = window.ui();
    ui.global::<raswitcher::ui::State>().set_round(true);
    ui.window()
        .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
    ui.window().set_size(size);
    ui.show()?;
    window.paint();
    let pixels = ui.window().take_snapshot()?;
    image::save_buffer(
        file,
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )?;
    Ok(())
}
