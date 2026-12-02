use std::sync::{Arc, RwLock};

use egui::{Align2, Color32, Key, RichText, Stroke, Vec2};

use crate::parser::{self, ColorMode, MachineMode, SampleModel, ViewMode};
use crate::playback::PlaybackState;
use crate::renderer;
use crate::renderer::camera::{Camera2D, Camera3D, CameraPreset};

pub mod theme;

pub struct UiState {
    pub color_mode: ColorMode,
    pub show_travel: bool,
    pub travel_opacity: f32,
    pub show_grid: bool,
    pub show_toolhead: bool,
    pub line_width: f32,
    pub light_theme: bool,
    pub show_left_sidebar: bool,
    pub show_gcode_inspector: bool,
    pub plotter_pen_down_z: f32,
    pub layer_min: u32,
    pub layer_max: u32,
    pub cursor_world_xy: Option<[f32; 2]>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            color_mode: ColorMode::MoveType,
            show_travel: true,
            travel_opacity: 0.45,
            show_grid: true,
            show_toolhead: true,
            line_width: 2.0,
            light_theme: false,
            show_left_sidebar: true,
            show_gcode_inspector: false,
            plotter_pen_down_z: 0.001,
            layer_min: 0,
            layer_max: u32::MAX,
            cursor_world_xy: None,
        }
    }
}

#[derive(Default)]
pub struct UiActions {
    pub open_file_path: Option<String>,
    pub load_sample: Option<SampleModel>,
    pub reparse_requested: bool,
    pub theme_changed: bool,
}

pub struct ViewportState {
    pub camera_2d: Camera2D,
    pub camera_3d: Camera3D,
    pub view_mode: ViewMode,
    bounds: Option<parser::BoundingBox>,
    last_aspect: f32,
}

impl ViewportState {
    pub fn new(bounds: Option<&parser::BoundingBox>) -> Self {
        let valid_bounds = bounds.filter(|b| b.is_valid());
        let center = valid_bounds
            .map(|b| b.center())
            .unwrap_or(parser::Point3D {
                x: 110.0,
                y: 110.0,
                z: 0.0,
            });
        let target = [center.x, center.y, center.z];
        let dist = valid_bounds
            .map(|b| {
                let s = b.size();
                (s.x * s.x + s.y * s.y + s.z * s.z).sqrt().max(5.0) * 1.15
            })
            .unwrap_or(260.0);

        let mut cam2d = Camera2D::new();
        if let Some(b) = valid_bounds {
            cam2d.fit_bounds(b, 1.4);
        } else {
            cam2d.pan = [110.0, 110.0, 0.0];
            cam2d.zoom = 0.12;
        }

        Self {
            camera_2d: cam2d,
            camera_3d: Camera3D::new(target, dist),
            view_mode: ViewMode::View3D,
            bounds: valid_bounds.cloned(),
            last_aspect: 1.4,
        }
    }

    pub fn reset_view(&mut self) {
        self.camera_3d.reset();
        if let Some(ref b) = self.bounds {
            self.camera_2d.fit_bounds(b, self.last_aspect);
        } else {
            self.camera_2d.pan = [110.0, 110.0, 0.0];
            self.camera_2d.zoom = 0.12;
        }
    }

    pub fn fit_view(&mut self) {
        if let Some(ref b) = self.bounds {
            self.camera_3d.fit_bounds(b);
            self.camera_2d.fit_bounds(b, self.last_aspect);
        } else {
            self.reset_view();
        }
    }

    pub fn apply_preset(&mut self, preset: CameraPreset) {
        self.view_mode = ViewMode::View3D;
        self.camera_3d.set_preset(preset);
    }
}

pub fn show_ui(
    ui: &mut egui::Ui,
    shared_state: &Arc<RwLock<renderer::SharedState>>,
    viewport: &mut ViewportState,
    machine_mode: &mut MachineMode,
    playback: &mut PlaybackState,
    program: &Option<parser::GCodeProgram>,
    display_name: &str,
    status: &str,
    ui_state: &mut UiState,
) -> UiActions {
    let mut actions = UiActions::default();

    handle_keyboard_shortcuts(ui.ctx(), viewport, playback, ui_state);

    let total_w = ui.available_width();
    let side_max = (total_w * 0.38).max(200.0);
    let side_min = 190.0_f32.min(side_max);

    // 1. Top Toolbar (auto-height so wrapped items never clip or overlap)
    egui::Panel::top("top_toolbar").show_inside(ui, |ui| {
        draw_top_toolbar(
            ui,
            viewport,
            machine_mode,
            program,
            display_name,
            ui_state,
            &mut actions,
        );
    });

    // 2. Bottom Playback Bar (auto-height so wrapped controls never overlap)
    egui::Panel::bottom("bottom_playback_bar").show_inside(ui, |ui| {
        draw_bottom_playback_bar(ui, playback, program, *machine_mode);
    });

    // 3. Left Controls Sidebar
    if ui_state.show_left_sidebar {
        egui::Panel::left("left_sidebar")
            .min_size(side_min)
            .max_size(side_max)
            .default_size(260.0_f32.min(side_max))
            .resizable(true)
            .show_inside(ui, |ui| {
                draw_left_sidebar(
                    ui,
                    program,
                    *machine_mode,
                    status,
                    ui_state,
                    &mut actions,
                );
            });
    }

    // 4. Optional Right G-Code Inspector
    if ui_state.show_gcode_inspector {
        egui::Panel::right("gcode_inspector")
            .min_size(side_min)
            .max_size(side_max)
            .default_size(290.0_f32.min(side_max))
            .resizable(true)
            .show_inside(ui, |ui| {
                draw_gcode_inspector(ui, program, playback);
            });
    }

    // 5. Center Viewport
    let avail = ui.available_size();
    let size = Vec2::new(avail.x.max(1.0), avail.y.max(1.0));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::drag());

    let aspect = size.x / size.y.max(1.0);
    viewport.last_aspect = aspect;

    let needs_repaint = handle_viewport_input(&response, ui, rect, viewport, aspect, ui_state);

    let view_proj = match viewport.view_mode {
        ViewMode::View2D => viewport.camera_2d.view_proj(aspect),
        ViewMode::View3D => viewport.camera_3d.view_proj(aspect),
    };

    let ppp = ui.ctx().pixels_per_point();
    let vp_px = [
        (rect.width() * ppp).round().max(2.0) as u32,
        (rect.height() * ppp).round().max(2.0) as u32,
    ];

    {
        let mut state = shared_state.write().unwrap();
        state.view_proj = view_proj;
        state.viewport_size_px = vp_px;
        state.color_mode = ui_state.color_mode;
        state.show_travel = ui_state.show_travel;
        state.travel_opacity = ui_state.travel_opacity;
        state.show_grid = ui_state.show_grid;
        state.show_toolhead = ui_state.show_toolhead;
        state.line_width = ui_state.line_width;
        state.light_theme = ui_state.light_theme;
        state.is_2d = viewport.view_mode == ViewMode::View2D;
        state.layer_min = ui_state.layer_min;
        state.layer_max = ui_state.layer_max;

        if let Some(prog) = program {
            if !prog.segments.is_empty() {
                let idx = playback
                    .current_segment_index
                    .min(prog.segments.len() as u32 - 1) as usize;
                let seg = &prog.segments[idx];
                state.max_segment_index = idx as u32;
                state.head_pos = [seg.end.x, seg.end.y, seg.end.z];
                state.head_is_drawing = seg.is_drawing;
                state.has_head = true;
            } else {
                state.has_head = false;
            }
        } else {
            state.has_head = false;
        }
    }

    let cb = renderer::RenderCallback::new(shared_state.clone());
    let paint_callback = egui_wgpu::Callback::new_paint_callback(rect, cb);
    ui.painter().add(paint_callback);

    // 6. Floating Viewport Overlays
    draw_viewport_overlays(
        ui,
        rect,
        viewport,
        program,
        ui_state,
        &mut actions,
    );

    if needs_repaint {
        ui.ctx().request_repaint();
    }

    actions
}

fn handle_keyboard_shortcuts(
    ctx: &egui::Context,
    viewport: &mut ViewportState,
    playback: &mut PlaybackState,
    ui_state: &mut UiState,
) {
    if ctx.egui_wants_keyboard_input() {
        return;
    }

    ctx.input(|i| {
        let shift = i.modifiers.shift;
        if i.key_pressed(Key::Space) && playback.total_segments > 0 {
            if !playback.playing
                && playback.current_segment_index >= playback.total_segments.saturating_sub(1)
            {
                playback.current_segment_index = 0;
            }
            playback.playing = !playback.playing;
        }
        if i.key_pressed(Key::ArrowRight) && playback.total_segments > 0 {
            playback.playing = false;
            let step = if shift { 25 } else { 1 };
            playback.current_segment_index = (playback.current_segment_index + step)
                .min(playback.total_segments.saturating_sub(1));
        }
        if i.key_pressed(Key::ArrowLeft) && playback.total_segments > 0 {
            playback.playing = false;
            let step = if shift { 25 } else { 1 };
            playback.current_segment_index =
                playback.current_segment_index.saturating_sub(step);
        }
        if i.key_pressed(Key::Home) {
            playback.playing = false;
            playback.skip_to_start();
        }
        if i.key_pressed(Key::End) {
            playback.playing = false;
            playback.skip_to_end();
        }
        if i.key_pressed(Key::F) {
            viewport.fit_view();
        }
        if i.key_pressed(Key::R) {
            viewport.reset_view();
        }
        if i.key_pressed(Key::V) {
            viewport.view_mode = match viewport.view_mode {
                ViewMode::View2D => ViewMode::View3D,
                ViewMode::View3D => ViewMode::View2D,
            };
        }
        if i.key_pressed(Key::T) {
            ui_state.show_travel = !ui_state.show_travel;
        }
        if i.key_pressed(Key::G) {
            ui_state.show_grid = !ui_state.show_grid;
        }
        if i.key_pressed(Key::Num1) {
            viewport.apply_preset(CameraPreset::Isometric);
        }
        if i.key_pressed(Key::Num2) {
            viewport.apply_preset(CameraPreset::Top);
        }
        if i.key_pressed(Key::Num3) {
            viewport.apply_preset(CameraPreset::Front);
        }
        if i.key_pressed(Key::Num4) {
            viewport.apply_preset(CameraPreset::Side);
        }
    });
}

fn draw_top_toolbar(
    ui: &mut egui::Ui,
    viewport: &mut ViewportState,
    machine_mode: &mut MachineMode,
    program: &Option<parser::GCodeProgram>,
    display_name: &str,
    ui_state: &mut UiState,
    actions: &mut UiActions,
) {
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("📂 Open...").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("G-Code", &["gcode", "gco", "g", "nc", "cnc", "ngc"])
                .pick_file()
            {
                actions.open_file_path = Some(path.to_string_lossy().to_string());
            }
        }

        ui.menu_button("✨ Samples", |ui| {
            for sample in SampleModel::ALL {
                if ui.button(sample.name()).clicked() {
                    actions.load_sample = Some(sample);
                    ui.close();
                }
            }
        });

        ui.separator();

        // Machine Mode segmented toggle
        let prev_mode = *machine_mode;
        ui.selectable_value(machine_mode, MachineMode::Plotter, "Pen Plotter");
        ui.selectable_value(machine_mode, MachineMode::Printer3D, "3D Printer");
        if *machine_mode != prev_mode && program.is_some() {
            actions.reparse_requested = true;
        }

        ui.separator();

        // View Mode segmented toggle
        ui.selectable_value(&mut viewport.view_mode, ViewMode::View2D, "2D");
        ui.selectable_value(&mut viewport.view_mode, ViewMode::View3D, "3D");

        if viewport.view_mode == ViewMode::View3D {
            ui.separator();
            if ui.small_button("Iso").on_hover_text("Isometric (1)").clicked() {
                viewport.apply_preset(CameraPreset::Isometric);
            }
            if ui.small_button("Top").on_hover_text("Top view (2)").clicked() {
                viewport.apply_preset(CameraPreset::Top);
            }
            if ui.small_button("Front").on_hover_text("Front view (3)").clicked() {
                viewport.apply_preset(CameraPreset::Front);
            }
            if ui.small_button("Side").on_hover_text("Side view (4)").clicked() {
                viewport.apply_preset(CameraPreset::Side);
            }
        }

        ui.separator();
        if ui.small_button("Fit").on_hover_text("Fit model (F)").clicked() {
            viewport.fit_view();
        }
        if ui.small_button("Reset").on_hover_text("Reset camera (R)").clicked() {
            viewport.reset_view();
        }

        ui.separator();

        if ui
            .selectable_label(ui_state.show_travel, "Travel")
            .on_hover_text("Toggle travel moves (T)")
            .clicked()
        {
            ui_state.show_travel = !ui_state.show_travel;
        }

        if ui
            .selectable_label(ui_state.show_grid, "Grid")
            .on_hover_text("Toggle bed grid (G)")
            .clicked()
        {
            ui_state.show_grid = !ui_state.show_grid;
        }

        if ui
            .selectable_label(ui_state.show_left_sidebar, "Controls")
            .on_hover_text("Toggle left controls sidebar")
            .clicked()
        {
            ui_state.show_left_sidebar = !ui_state.show_left_sidebar;
        }

        if ui
            .selectable_label(ui_state.show_gcode_inspector, "G-Code")
            .on_hover_text("Toggle G-Code inspector panel")
            .clicked()
        {
            ui_state.show_gcode_inspector = !ui_state.show_gcode_inspector;
        }

        let theme_label = if ui_state.light_theme { "🌙 Dark" } else { "☀ Light" };
        if ui.small_button(theme_label).clicked() {
            ui_state.light_theme = !ui_state.light_theme;
            actions.theme_changed = true;
        }

        if !display_name.is_empty() {
            ui.separator();
            ui.add(
                egui::Label::new(
                    RichText::new(display_name)
                        .strong()
                        .color(ui.visuals().hyperlink_color),
                )
                .truncate(),
            );
        }
    });
    ui.add_space(2.0);
}

fn draw_left_sidebar(
    ui: &mut egui::Ui,
    program: &Option<parser::GCodeProgram>,
    machine_mode: MachineMode,
    status: &str,
    ui_state: &mut UiState,
    actions: &mut UiActions,
) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(4.0);

        // Appearance card
        theme::card_frame(ui).show(ui, |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 95.0).clamp(50.0, 140.0);
            ui.spacing_mut().combo_width = (ui.available_width() - 80.0).clamp(60.0, 130.0);
            ui.label(RichText::new("Appearance").strong().size(13.5));
            ui.add_space(4.0);

            egui::ComboBox::from_label("Color by")
                .selected_text(ui_state.color_mode.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut ui_state.color_mode, ColorMode::MoveType, "Move Type");
                    ui.selectable_value(&mut ui_state.color_mode, ColorMode::HeightZ, "Height (Z)");
                    ui.selectable_value(&mut ui_state.color_mode, ColorMode::Feedrate, "Feedrate");
                    ui.selectable_value(&mut ui_state.color_mode, ColorMode::Progress, "Progress");
                });

            ui.add(
                egui::Slider::new(&mut ui_state.line_width, 0.8..=6.0)
                    .step_by(0.2)
                    .text("Line width"),
            );

            ui.checkbox(&mut ui_state.show_travel, "Show travel moves");
            if ui_state.show_travel {
                ui.add(
                    egui::Slider::new(&mut ui_state.travel_opacity, 0.1..=1.0)
                        .step_by(0.05)
                        .text("Travel alpha"),
                );
            }

            ui.checkbox(&mut ui_state.show_toolhead, "Show toolhead marker");
            ui.checkbox(&mut ui_state.show_grid, "Show build grid & axes");

            if machine_mode == MachineMode::Plotter {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Pen-down Z ≤");
                    let resp = ui.add(
                        egui::DragValue::new(&mut ui_state.plotter_pen_down_z)
                            .speed(0.05)
                            .range(-50.0..=50.0)
                            .suffix(" mm"),
                    );
                    if resp.changed() && program.is_some() {
                        actions.reparse_requested = true;
                    }
                });
            }
        });

        ui.add_space(8.0);

        // Model Statistics card
        theme::card_frame(ui).show(ui, |ui| {
            ui.label(RichText::new("Model Stats").strong().size(13.5));
            ui.add_space(4.0);
            ui.label(RichText::new(status).small().weak());

            if let Some(prog) = program {
                ui.add_space(4.0);
                let b = if prog.draw_bounds.is_valid() {
                    &prog.draw_bounds
                } else {
                    &prog.bounds
                };
                let sz = b.raw_size();
                egui::Grid::new("stats_grid")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Size").weak());
                        ui.add(egui::Label::new(format!("{:.1} × {:.1} × {:.1} mm", sz.x, sz.y, sz.z)).wrap());
                        ui.end_row();

                        ui.label(RichText::new("Segments").weak());
                        ui.add(
                            egui::Label::new(format!(
                                "{} ({} draw / {} travel)",
                                prog.stats.total_segments,
                                prog.stats.draw_segments,
                                prog.stats.travel_segments
                            ))
                            .wrap(),
                        );
                        ui.end_row();

                        ui.label(RichText::new("Draw dist").weak());
                        ui.label(format_distance(prog.stats.draw_distance_mm));
                        ui.end_row();

                        ui.label(RichText::new("Travel dist").weak());
                        ui.label(format_distance(prog.stats.travel_distance_mm));
                        ui.end_row();

                        ui.label(RichText::new("Est. time").weak());
                        ui.label(format_duration(prog.stats.estimated_time_secs));
                        ui.end_row();

                        ui.label(RichText::new("Layers").weak());
                        ui.label(format!("{}", prog.layers.len()));
                        ui.end_row();

                        if prog.stats.max_feedrate > 0.0 {
                            ui.label(RichText::new("Feedrate").weak());
                            ui.add(
                                egui::Label::new(format!(
                                    "{:.0} – {:.0} mm/min",
                                    prog.stats.min_feedrate, prog.stats.max_feedrate
                                ))
                                .wrap(),
                            );
                            ui.end_row();
                        }
                    });
            }
        });

        ui.add_space(8.0);

        // Compact Controls & Shortcuts reference
        theme::card_frame(ui).show(ui, |ui| {
            ui.collapsing("Controls & Shortcuts", |ui| {
                ui.label(RichText::new("Mouse").strong().small());
                ui.label(RichText::new("• Left drag: Orbit (3D) / Pan (2D)").small());
                ui.label(RichText::new("• Right or Shift+Left drag: Pan").small());
                ui.label(RichText::new("• Scroll: Zoom (to cursor in 2D)").small());
                ui.add_space(4.0);
                ui.label(RichText::new("Keyboard").strong().small());
                ui.label(RichText::new("• Space: Play / Pause").small());
                ui.label(RichText::new("• ← / →: Step (Shift = ×25)").small());
                ui.label(RichText::new("• Home / End: Start / End").small());
                ui.label(RichText::new("• F / R: Fit / Reset view").small());
                ui.label(RichText::new("• V / T / G: 2D↔3D / Travel / Grid").small());
                ui.label(RichText::new("• 1–4: Iso / Top / Front / Side").small());
            });
        });
    });
}

fn draw_gcode_inspector(
    ui: &mut egui::Ui,
    program: &Option<parser::GCodeProgram>,
    playback: &mut PlaybackState,
) {
    ui.add_space(4.0);
    ui.label(RichText::new("G-Code Inspector").strong().size(14.0));

    let Some(prog) = program else {
        ui.label(RichText::new("Load a file to inspect G-code lines.").weak());
        return;
    };

    if prog.segments.is_empty() {
        ui.label(RichText::new("No motion segments in program.").weak());
        return;
    }

    let idx = playback
        .current_segment_index
        .min(prog.segments.len() as u32 - 1) as usize;
    let active_seg = &prog.segments[idx];
    let active_line = active_seg.source_line as usize;

    theme::card_frame(ui).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let kind = if active_seg.is_drawing { "DRAW" } else { "TRAVEL" };
            let badge_col = if active_seg.is_drawing {
                Color32::from_rgb(56, 189, 248)
            } else {
                Color32::from_rgb(245, 158, 11)
            };
            ui.label(RichText::new(kind).strong().color(badge_col));
            ui.label(format!("Line {}", active_line));
            ui.label(format!("F{:.0}", active_seg.feedrate));
        });
        ui.label(
            RichText::new(format!(
                "X{:.2}  Y{:.2}  Z{:.2}",
                active_seg.end.x, active_seg.end.y, active_seg.end.z
            ))
            .monospace()
            .small(),
        );
    });

    ui.add_space(6.0);
    ui.label(RichText::new("Click any line to jump to segment:").small().weak());

    let total_lines = prog.source_lines.len();
    let window_radius = 40usize;
    let start_line = active_line.saturating_sub(1 + window_radius);
    let end_line = (active_line + window_radius).min(total_lines);

    egui::ScrollArea::both()
        .id_salt("gcode_lines_scroll")
        .show(ui, |ui| {
            for line_idx in start_line..end_line {
                let line_num = line_idx + 1;
                let text = &prog.source_lines[line_idx];
                let is_active = line_num == active_line;

                let label = format!("{:>5} | {}", line_num, text);
                let rich = if is_active {
                    RichText::new(label)
                        .monospace()
                        .strong()
                        .color(ui.visuals().selection.stroke.color)
                } else {
                    RichText::new(label).monospace()
                };

                let resp = ui.selectable_label(is_active, rich);
                if resp.clicked() {
                    if let Some(target_seg) = prog
                        .segments
                        .iter()
                        .find(|s| s.source_line as usize >= line_num)
                    {
                        playback.playing = false;
                        playback.current_segment_index = target_seg.segment_index;
                    }
                }
            }
        });
}

fn draw_bottom_playback_bar(
    ui: &mut egui::Ui,
    playback: &mut PlaybackState,
    program: &Option<parser::GCodeProgram>,
    machine_mode: MachineMode,
) {
    ui.vertical(|ui| {
        ui.add_space(4.0);

        // Row 1: Wide progress scrubber + percentage
        ui.horizontal(|ui| {
            let max_idx = playback.total_segments.saturating_sub(1);
            let enabled = playback.total_segments > 0;
            ui.add_enabled_ui(enabled, |ui| {
                let avail_w = (ui.available_width() - 165.0).max(60.0);
                ui.spacing_mut().slider_width = avail_w;
                if ui
                    .add(
                        egui::Slider::new(&mut playback.current_segment_index, 0..=max_idx)
                            .show_value(false),
                    )
                    .changed()
                {
                    playback.playing = false;
                    ui.ctx().request_repaint();
                }
            });

            if playback.total_segments > 0 {
                ui.label(
                    RichText::new(format!(
                        "{} / {} ({:.1}%)",
                        playback.current_segment_index + 1,
                        playback.total_segments,
                        playback.progress() * 100.0
                    ))
                    .monospace()
                    .small(),
                );
            } else {
                ui.label(RichText::new("0 / 0").monospace().small().weak());
            }
        });

        // Row 2: Transport, speed presets, loop, live status (wrapped cleanly on small windows)
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(playback.total_segments > 0, |ui| {
                if ui.button("⏮").on_hover_text("Start (Home)").clicked() {
                    playback.playing = false;
                    playback.skip_to_start();
                }
                if ui.button("◀").on_hover_text("Step back (←)").clicked() {
                    playback.playing = false;
                    playback.step_backward_one();
                }
                let play_label = if playback.playing { "⏸ Pause" } else { "▶ Play" };
                if ui.button(play_label).on_hover_text("Play / Pause (Space)").clicked() {
                    if !playback.playing
                        && playback.current_segment_index >= playback.total_segments.saturating_sub(1)
                    {
                        playback.current_segment_index = 0;
                    }
                    playback.playing = !playback.playing;
                }
                if ui.button("▶").on_hover_text("Step forward (→)").clicked() {
                    playback.playing = false;
                    playback.step_forward_one();
                }
                if ui.button("⏭").on_hover_text("End (End)").clicked() {
                    playback.playing = false;
                    playback.skip_to_end();
                }
            });

            ui.separator();
            ui.checkbox(&mut playback.loop_playback, "Loop");

            ui.separator();
            ui.label(RichText::new("Speed:").small());
            for preset in [0.5_f32, 1.0, 2.0, 5.0, 10.0] {
                let selected = (playback.speed - preset).abs() < 0.05;
                let label = if preset < 1.0 {
                    format!("{preset:.1}x")
                } else {
                    format!("{preset:.0}x")
                };
                if ui.selectable_label(selected, label).clicked() {
                    playback.speed = preset;
                }
            }
            ui.spacing_mut().slider_width = 70.0;
            ui.add(
                egui::Slider::new(&mut playback.speed, 0.1..=25.0)
                    .step_by(0.1)
                    .suffix("x"),
            );

            if let Some(prog) = program {
                if !prog.segments.is_empty() {
                    ui.separator();
                    let idx = playback
                        .current_segment_index
                        .min(prog.segments.len() as u32 - 1) as usize;
                    let seg = &prog.segments[idx];
                    match machine_mode {
                        MachineMode::Printer3D => {
                            let li = seg.layer_index as usize;
                            let z = prog
                                .layers
                                .get(li)
                                .map(|l| l.z_height)
                                .unwrap_or(seg.end.z);
                            ui.label(
                                RichText::new(format!(
                                    "Layer {}/{}  •  Z {:.2} mm",
                                    li + 1,
                                    prog.layers.len().max(1),
                                    z
                                ))
                                .strong()
                                .small(),
                            );
                        }
                        MachineMode::Plotter => {
                            let (state, col) = if seg.is_drawing {
                                ("Pen Down", Color32::from_rgb(34, 197, 94))
                            } else {
                                ("Pen Up", Color32::from_rgb(245, 158, 11))
                            };
                            ui.label(RichText::new(state).strong().color(col).small());
                            ui.label(RichText::new(format!("Z {:.2} mm", seg.end.z)).small());
                        }
                    }
                }
            }
        });
        ui.add_space(2.0);
    });
}

fn handle_viewport_input(
    response: &egui::Response,
    ui: &egui::Ui,
    rect: egui::Rect,
    viewport: &mut ViewportState,
    aspect: f32,
    ui_state: &mut UiState,
) -> bool {
    let mut needs_repaint = false;

    // Update live 2D cursor world coordinates when hovered
    ui_state.cursor_world_xy = None;
    if viewport.view_mode == ViewMode::View2D {
        if let Some(pos) = response.hover_pos() {
            if rect.contains(pos) {
                let ndc_x = ((pos.x - rect.left()) / rect.width().max(1.0)) * 2.0 - 1.0;
                let ndc_y = 1.0 - ((pos.y - rect.top()) / rect.height().max(1.0)) * 2.0;
                ui_state.cursor_world_xy =
                    Some(viewport.camera_2d.screen_to_world(ndc_x, ndc_y, aspect));
            }
        }
    }

    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta);
        if scroll.y != 0.0 {
            match viewport.view_mode {
                ViewMode::View2D => {
                    let factor = (1.0 + scroll.y * 0.004).clamp(0.5, 2.0);
                    if let Some(pos) = response.hover_pos() {
                        let ndc_x =
                            ((pos.x - rect.left()) / rect.width().max(1.0)) * 2.0 - 1.0;
                        let ndc_y =
                            1.0 - ((pos.y - rect.top()) / rect.height().max(1.0)) * 2.0;
                        viewport.camera_2d.zoom_at(ndc_x, ndc_y, aspect, factor);
                    } else {
                        viewport.camera_2d.zoom =
                            (viewport.camera_2d.zoom * factor).clamp(0.01, 1000.0);
                    }
                }
                ViewMode::View3D => {
                    let s = (1.0 + scroll.y * 0.004).clamp(0.5, 2.0);
                    viewport.camera_3d.distance =
                        (viewport.camera_3d.distance / s).clamp(0.5, 10000.0);
                }
            }
            needs_repaint = true;
        }
    }

    if response.dragged() {
        let delta = response.drag_delta();
        let (primary, shift) = ui.input(|i| (i.pointer.primary_down(), i.modifiers.shift));

        match viewport.view_mode {
            ViewMode::View2D => {
                let z = viewport.camera_2d.zoom.max(0.01);
                let half_h = 10.0 / z;
                let half_w = aspect * 10.0 / z;
                let scale_x = (2.0 * half_w) / rect.width().max(1.0);
                let scale_y = (2.0 * half_h) / rect.height().max(1.0);
                viewport.camera_2d.pan[0] -= delta.x * scale_x;
                viewport.camera_2d.pan[1] += delta.y * scale_y;
            }
            ViewMode::View3D => {
                if primary && !shift {
                    viewport.camera_3d.yaw -= delta.x * 0.0055;
                    viewport.camera_3d.pitch =
                        (viewport.camera_3d.pitch + delta.y * 0.0055).clamp(-1.55, 1.55);
                } else {
                    let dist = viewport.camera_3d.distance.max(0.1);
                    let scale = dist * 0.0012;
                    let (sy, cy) = viewport.camera_3d.yaw.sin_cos();
                    let (sp, cp) = viewport.camera_3d.pitch.sin_cos();
                    let rx = -sy;
                    let ry = cy;
                    let ux = -cy * sp;
                    let uy = -sy * sp;
                    let uz = cp;
                    viewport.camera_3d.target[0] -= (delta.x * rx - delta.y * ux) * scale;
                    viewport.camera_3d.target[1] -= (delta.x * ry - delta.y * uy) * scale;
                    viewport.camera_3d.target[2] -= (-delta.y) * uz * scale;
                }
            }
        }
        needs_repaint = true;
    }

    needs_repaint
}

fn draw_viewport_overlays(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    viewport: &ViewportState,
    program: &Option<parser::GCodeProgram>,
    ui_state: &mut UiState,
    actions: &mut UiActions,
) {
    if rect.width() < 60.0 || rect.height() < 60.0 {
        return;
    }

    // 1. Empty state welcome card
    if program.is_none() {
        let card_w = (rect.width() - 24.0).clamp(180.0, 360.0);
        let max_h = (rect.height() - 48.0).max(80.0);
        let pad = if rect.width() < 280.0 { 12 } else { 20 };

        egui::Area::new(egui::Id::new("empty_welcome_card"))
            .fixed_pos(rect.center())
            .pivot(Align2::CENTER_CENTER)
            .constrain_to(rect)
            .show(ui.ctx(), |ui| {
                theme::hud_frame(ui)
                    .inner_margin(egui::Margin::same(pad))
                    .show(ui, |ui| {
                        ui.set_max_width(card_w);
                        egui::ScrollArea::vertical()
                            .max_height(max_h)
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.label(RichText::new("Visual G-Code").heading().strong());
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(
                                            "Drop a .gcode / .nc file anywhere, open one from disk, or try a built-in demo:",
                                        )
                                        .weak(),
                                    );
                                    ui.add_space(10.0);
                                    let btn_w = (card_w - 20.0).clamp(130.0, 220.0);
                                    if ui
                                        .add_sized(
                                            [btn_w, 32.0],
                                            egui::Button::new("📂 Open G-Code File..."),
                                        )
                                        .clicked()
                                    {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .add_filter(
                                                "G-Code",
                                                &["gcode", "gco", "g", "nc", "cnc", "ngc"],
                                            )
                                            .pick_file()
                                        {
                                            actions.open_file_path =
                                                Some(path.to_string_lossy().to_string());
                                        }
                                    }
                                    ui.add_space(10.0);
                                    ui.label(RichText::new("Quick Demos").small().weak());
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for sample in SampleModel::ALL {
                                            if ui.button(sample.name()).clicked() {
                                                actions.load_sample = Some(sample);
                                            }
                                        }
                                    });
                                });
                            });
                    });
            });
    }

    // 2. Drag-and-drop hover overlay
    let hovering_files = ui.input(|i| !i.raw.hovered_files.is_empty());
    if hovering_files {
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(
            rect,
            0.0,
            Color32::from_rgba_unmultiplied(15, 23, 42, 165),
        );
        painter.rect_stroke(
            rect.shrink(12.0),
            12.0,
            Stroke::new(2.0_f32, Color32::from_rgb(96, 165, 250)),
            egui::StrokeKind::Inside,
        );
        let font_size = (rect.width() * 0.045).clamp(13.0, 20.0);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Drop G-Code file to load",
            egui::FontId::proportional(font_size),
            Color32::WHITE,
        );
    }

    // 3. Floating Layer Range HUD (top-right inside viewport when >1 layer and space permits)
    let mut showing_layer_hud = false;
    if let Some(prog) = program {
        let layer_count = prog.layers.len();
        if layer_count > 1 && rect.width() >= 180.0 && rect.height() >= 140.0 {
            showing_layer_hud = true;
            let max_layer_idx = (layer_count - 1) as u32;
            if ui_state.layer_max > max_layer_idx && ui_state.layer_max != u32::MAX {
                ui_state.layer_max = max_layer_idx;
            }
            let mut active_max = ui_state.layer_max.min(max_layer_idx);
            let mut active_min = ui_state.layer_min.min(active_max);

            let hud_w = (rect.width() - 24.0).clamp(140.0, 195.0);
            let anchor_pos = egui::pos2(rect.right() - 12.0, rect.top() + 12.0);
            egui::Area::new(egui::Id::new("layer_range_hud"))
                .fixed_pos(anchor_pos)
                .pivot(Align2::RIGHT_TOP)
                .constrain_to(rect)
                .show(ui.ctx(), |ui| {
                    theme::hud_frame(ui).show(ui, |ui| {
                        ui.set_width(hud_w);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Layers").strong().small());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("All").clicked() {
                                        ui_state.layer_min = 0;
                                        ui_state.layer_max = u32::MAX;
                                        active_min = 0;
                                        active_max = max_layer_idx;
                                    }
                                },
                            );
                        });
                        ui.spacing_mut().slider_width = (hud_w - 75.0).clamp(60.0, 120.0);
                        if ui
                            .add(
                                egui::Slider::new(&mut active_max, 0..=max_layer_idx)
                                    .text("Max"),
                            )
                            .changed()
                        {
                            ui_state.layer_max = if active_max == max_layer_idx {
                                u32::MAX
                            } else {
                                active_max
                            };
                            if active_min > active_max {
                                ui_state.layer_min = active_max;
                            }
                        }
                        if ui
                            .add(
                                egui::Slider::new(&mut active_min, 0..=active_max)
                                    .text("Min"),
                            )
                            .changed()
                        {
                            ui_state.layer_min = active_min;
                        }
                        let z_lo = prog.layers[active_min as usize].z_height;
                        let z_hi = prog.layers[active_max as usize].z_height;
                        ui.label(
                            RichText::new(format!("Z: {:.2} .. {:.2} mm", z_lo, z_hi))
                                .small()
                                .weak(),
                        );
                    });
                });
        }
    }

    // 4. Bottom-left HUD: Color Legend & 2D Cursor XY (skip if viewport too cramped to avoid overlap)
    let show_legend = program.is_some() && ui_state.color_mode != ColorMode::MoveType;
    let show_cursor = viewport.view_mode == ViewMode::View2D && ui_state.cursor_world_xy.is_some();
    let fits_without_overlap = rect.width() >= 200.0
        && rect.height() >= 110.0
        && (!showing_layer_hud || rect.width() >= 420.0 || rect.height() >= 250.0);

    if (show_legend || show_cursor) && fits_without_overlap {
        let bar_w = (rect.width() - 48.0).clamp(80.0, 150.0);
        let anchor_pos = egui::pos2(rect.left() + 12.0, rect.bottom() - 12.0);
        egui::Area::new(egui::Id::new("bottom_left_hud"))
            .fixed_pos(anchor_pos)
            .pivot(Align2::LEFT_BOTTOM)
            .constrain_to(rect)
            .show(ui.ctx(), |ui| {
                theme::hud_frame(ui).show(ui, |ui| {
                    if show_legend {
                        if let Some(prog) = program {
                            let (lo, hi) = match ui_state.color_mode {
                                ColorMode::HeightZ => (
                                    format!("{:.1} mm", prog.bounds.min_z),
                                    format!("{:.1} mm", prog.bounds.max_z),
                                ),
                                ColorMode::Feedrate => (
                                    format!("{:.0}", prog.stats.min_feedrate),
                                    format!("{:.0} mm/m", prog.stats.max_feedrate),
                                ),
                                ColorMode::Progress => {
                                    ("0%".to_string(), "100%".to_string())
                                }
                                ColorMode::MoveType => (String::new(), String::new()),
                            };
                            ui.label(RichText::new(ui_state.color_mode.label()).strong().small());
                            let (bar_rect, _) = ui.allocate_exact_size(
                                Vec2::new(bar_w, 8.0),
                                egui::Sense::hover(),
                            );
                            paint_legend_gradient(ui.painter(), bar_rect, ui_state.color_mode);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(lo).small().weak());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(RichText::new(hi).small().weak());
                                    },
                                );
                            });
                        }
                    }
                    if let Some([wx, wy]) = ui_state.cursor_world_xy {
                        if show_legend {
                            ui.add_space(4.0);
                        }
                        ui.label(
                            RichText::new(format!("X {:>7.2}   Y {:>7.2} mm", wx, wy))
                                .monospace()
                                .small(),
                        );
                    }
                });
            });
    }
}

fn paint_legend_gradient(painter: &egui::Painter, rect: egui::Rect, mode: ColorMode) {
    let steps = 24;
    let w = rect.width() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let col = match mode {
            ColorMode::Progress => Color32::from_rgb(
                ((0.20 + 0.05 * t) * 255.0) as u8,
                ((0.56 + 0.39 * t) * 255.0) as u8,
                ((0.98 - 0.33 * t) * 255.0) as u8,
            ),
            ColorMode::Feedrate | ColorMode::HeightZ | ColorMode::MoveType => {
                if t < 0.25 {
                    let u = t / 0.25;
                    lerp_col([46, 92, 235], [20, 199, 217], u)
                } else if t < 0.5 {
                    let u = (t - 0.25) / 0.25;
                    lerp_col([20, 199, 217], [56, 224, 107], u)
                } else if t < 0.75 {
                    let u = (t - 0.5) / 0.25;
                    lerp_col([56, 224, 107], [250, 199, 41], u)
                } else {
                    let u = (t - 0.75) / 0.25;
                    lerp_col([250, 199, 41], [242, 71, 61], u)
                }
            }
        };
        let r = egui::Rect::from_min_size(
            egui::pos2(rect.left() + i as f32 * w, rect.top()),
            egui::vec2(w + 0.5, rect.height()),
        );
        painter.rect_filled(r, 0.0, col);
    }
}

fn lerp_col(a: [u8; 3], b: [u8; 3], t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t) as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t) as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t) as u8,
    )
}

fn format_distance(mm: f64) -> String {
    if mm >= 1000.0 {
        format!("{:.2} m", mm / 1000.0)
    } else {
        format!("{:.1} mm", mm)
    }
}

fn format_duration(secs: f64) -> String {
    let total = secs.round().max(0.0) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{}h {}m {}s", h, m, s)
    } else if m > 0 {
        format!("{}m {}s", m, s)
    } else {
        format!("{}s", s)
    }
}
