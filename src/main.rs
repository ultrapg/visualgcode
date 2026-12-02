mod app;
mod parser;
mod playback;
mod renderer;
mod ui;

fn main() -> eframe::Result<()> {
    let initial_file = std::env::args().nth(1);

    let wgpu_options = egui_wgpu::WgpuConfiguration {
        wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(
            egui_wgpu::WgpuSetupCreateNew {
                device_descriptor: std::sync::Arc::new(|adapter| {
                    wgpu::DeviceDescriptor {
                        required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                            .using_resolution(adapter.limits()),
                        ..Default::default()
                    }
                }),
                ..egui_wgpu::WgpuSetupCreateNew::without_display_handle()
            },
        ),
        ..Default::default()
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 920.0])
            .with_min_inner_size([640.0, 480.0])
            .with_drag_and_drop(true),
        wgpu_options,
        ..Default::default()
    };
    eframe::run_native(
        "Visual G-Code",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, initial_file)))),
    )
}
