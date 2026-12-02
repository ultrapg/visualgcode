use egui::{Color32, CornerRadius, Margin, Stroke, Visuals};

pub fn apply_theme(ctx: &egui::Context, light: bool) {
    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.slider_width = 140.0;
    style.spacing.combo_width = 130.0;

    let mut visuals = if light {
        Visuals::light()
    } else {
        Visuals::dark()
    };

    if light {
        visuals.panel_fill = Color32::from_rgb(242, 245, 250);
        visuals.window_fill = Color32::from_rgb(255, 255, 255);
        visuals.faint_bg_color = Color32::from_rgb(233, 238, 246);
        visuals.extreme_bg_color = Color32::from_rgb(255, 255, 255);
        visuals.selection.bg_fill = Color32::from_rgb(37, 99, 235);
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(228, 233, 242);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(232, 236, 244);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(203, 213, 225));
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(214, 223, 238);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(214, 223, 238);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(37, 99, 235));
        visuals.widgets.active.bg_fill = Color32::from_rgb(196, 210, 235);
    } else {
        visuals.panel_fill = Color32::from_rgb(18, 21, 28);
        visuals.window_fill = Color32::from_rgb(24, 28, 37);
        visuals.faint_bg_color = Color32::from_rgb(27, 32, 43);
        visuals.extreme_bg_color = Color32::from_rgb(13, 16, 22);
        visuals.selection.bg_fill = Color32::from_rgb(56, 130, 246);
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(42, 49, 64));
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(33, 39, 52);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(30, 35, 47);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(48, 56, 74));
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(44, 53, 72);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(44, 53, 72);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(96, 165, 250));
        visuals.widgets.active.bg_fill = Color32::from_rgb(56, 70, 96);
    }

    let r = CornerRadius::same(6);
    visuals.widgets.noninteractive.corner_radius = r;
    visuals.widgets.inactive.corner_radius = r;
    visuals.widgets.hovered.corner_radius = r;
    visuals.widgets.active.corner_radius = r;
    visuals.widgets.open.corner_radius = r;
    visuals.window_corner_radius = CornerRadius::same(10);

    style.visuals = visuals;
    ctx.set_global_style(style);
}

pub fn card_frame(ui: &egui::Ui) -> egui::Frame {
    let light = ui.visuals().dark_mode == false;
    let fill = if light {
        Color32::from_rgb(255, 255, 255)
    } else {
        Color32::from_rgb(25, 30, 40)
    };
    let stroke = if light {
        Stroke::new(1.0_f32, Color32::from_rgb(214, 222, 234))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(42, 49, 66))
    };
    egui::Frame::NONE
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
}

pub fn hud_frame(ui: &egui::Ui) -> egui::Frame {
    let light = ui.visuals().dark_mode == false;
    let fill = if light {
        Color32::from_rgba_unmultiplied(255, 255, 255, 232)
    } else {
        Color32::from_rgba_unmultiplied(18, 22, 30, 224)
    };
    let stroke = if light {
        Stroke::new(1.0_f32, Color32::from_rgb(200, 210, 224))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(52, 61, 80))
    };
    egui::Frame::NONE
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
}
