use std::path::Path;
use std::sync::{Arc, RwLock};

use crate::parser::{self, MachineMode, ParserOptions, SampleModel, ViewMode};
use crate::playback::PlaybackState;
use crate::renderer;
use crate::ui::{self, UiState, ViewportState};

pub struct App {
    program: Option<parser::GCodeProgram>,
    raw_source: Option<String>,
    display_name: String,
    status: String,
    machine_mode: MachineMode,
    viewport: ViewportState,
    playback: PlaybackState,
    ui_state: UiState,
    shared_state: Arc<RwLock<renderer::SharedState>>,
    last_frame_time: std::time::Instant,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, initial_file: Option<String>) -> Self {
        let shared = Arc::new(RwLock::new(renderer::SharedState::new(None)));

        if let Some(render_state) = &cc.wgpu_render_state {
            let device = &render_state.device;
            let target_format = render_state.target_format;

            let resources = renderer::create_render_resources(device, target_format);
            render_state
                .renderer
                .write()
                .callback_resources
                .insert(resources);

            shared.write().unwrap().target_format = Some(target_format);
        }

        let ui_state = UiState::default();
        ui::theme::apply_theme(&cc.egui_ctx, ui_state.light_theme);

        let mut app = Self {
            program: None,
            raw_source: None,
            display_name: String::new(),
            status: String::from("Ready — drop a file or pick a sample"),
            machine_mode: MachineMode::Printer3D,
            viewport: ViewportState::new(None),
            playback: PlaybackState::new(),
            ui_state,
            shared_state: shared,
            last_frame_time: std::time::Instant::now(),
        };

        if let Some(path) = initial_file {
            app.load_file(&path);
        }

        app
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let now = std::time::Instant::now();
        let dt = now.duration_since(self.last_frame_time).as_secs_f64();
        self.last_frame_time = now;

        // Advance playback timer
        if self.playback.playing && self.playback.total_segments > 0 {
            let prev = self.playback.current_segment_index;
            self.playback.advance(dt);
            if self.playback.current_segment_index != prev {
                let mut state = self.shared_state.write().unwrap();
                state.max_segment_index = self.playback.current_segment_index;
            }
            ui.ctx().request_repaint();
        }

        let actions = crate::ui::show_ui(
            ui,
            &self.shared_state,
            &mut self.viewport,
            &mut self.machine_mode,
            &mut self.playback,
            &self.program,
            &self.display_name,
            &self.status,
            &mut self.ui_state,
        );

        if actions.theme_changed {
            ui::theme::apply_theme(ui.ctx(), self.ui_state.light_theme);
            self.shared_state.write().unwrap().grid_dirty = true;
        }

        if let Some(path) = actions.open_file_path {
            self.load_file(&path);
        }

        if let Some(sample) = actions.load_sample {
            self.load_sample(sample);
        }

        if actions.reparse_requested {
            self.reparse_current(false);
        }

        // Check for dropped files via egui input system
        let mut drop_path = String::new();
        ui.input(|i| {
            for dropped in &i.raw.dropped_files {
                if let Some(path) = &dropped.path {
                    drop_path = path.to_string_lossy().to_string();
                }
            }
        });
        if !drop_path.is_empty() {
            self.load_file(&drop_path);
        }
    }
}

impl App {
    fn load_file(&mut self, path: &str) {
        match std::fs::read_to_string(path) {
            Ok(source) => {
                let name = Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(path)
                    .to_string();
                self.display_name = name;
                self.raw_source = Some(source);
                self.reparse_current(true);
            }
            Err(e) => {
                self.status = format!("File error: {}", e);
            }
        }
    }

    fn load_sample(&mut self, sample: SampleModel) {
        self.machine_mode = sample.mode();
        self.viewport.view_mode = match sample.mode() {
            MachineMode::Plotter => ViewMode::View2D,
            MachineMode::Printer3D => ViewMode::View3D,
        };
        self.display_name = sample.name().to_string();
        self.raw_source = Some(sample.generate());
        self.reparse_current(true);
    }

    fn reparse_current(&mut self, reset_camera: bool) {
        let Some(ref source) = self.raw_source else {
            return;
        };

        let options = ParserOptions {
            machine_mode: self.machine_mode,
            plotter_pen_down_z: self.ui_state.plotter_pen_down_z,
        };

        match parser::parse_gcode_with_options(source, options) {
            Ok(program) => {
                let total = program.segments.len();
                let layers = program.layers.len();
                let fit_bounds = if program.draw_bounds.is_valid() {
                    program.draw_bounds.clone()
                } else {
                    program.bounds.clone()
                };

                self.program = Some(program.clone());
                self.playback.reset(total as u32, layers);
                self.playback.current_segment_index = (total as u32).saturating_sub(1);
                self.ui_state.layer_min = 0;
                self.ui_state.layer_max = u32::MAX;

                if reset_camera {
                    let prev_view_mode = self.viewport.view_mode;
                    self.viewport = ViewportState::new(Some(&fit_bounds));
                    self.viewport.view_mode = prev_view_mode;
                }

                self.status = format!("Loaded {} segments across {} layers", total, layers);

                let mut state = self.shared_state.write().unwrap();
                state.program = Some(program);
                state.bounds = Some(fit_bounds);
                state.needs_upload = true;
                state.grid_dirty = true;
                state.layer_min = 0;
                state.layer_max = u32::MAX;
                state.max_segment_index = self.playback.current_segment_index;
            }
            Err(e) => {
                self.status = format!("Parse error: {}", e);
            }
        }
    }
}
