use gcode::{core::Number, parse, Code, Value};

use super::types::*;

struct GCodeParser {
    pos: Point3D,
    last_e: f32,
    relative: bool,
    e_relative: bool,
    unit_scale: f32,
    feedrate: f32,
    rapid_feedrate: f32,
    last_motion: Option<u32>,
    pen_active_mcode: Option<bool>,
    layer_start_z: Option<f32>,
    layer_index: u32,
    segment_index: u32,
    segments: Vec<Segment>,
    layers: Vec<Layer>,
    bounds: BoundingBox,
    draw_bounds: BoundingBox,
    stats: ProgramStats,
    current_layer_first_segment: usize,
    options: ParserOptions,
}

impl GCodeParser {
    fn new(options: ParserOptions) -> Self {
        Self {
            pos: Point3D::default(),
            last_e: 0.0,
            relative: false,
            e_relative: false,
            unit_scale: 1.0,
            feedrate: 1500.0,
            rapid_feedrate: 6000.0,
            last_motion: None,
            pen_active_mcode: None,
            layer_start_z: None,
            layer_index: 0,
            segment_index: 0,
            segments: Vec::new(),
            layers: Vec::new(),
            bounds: BoundingBox::new(),
            draw_bounds: BoundingBox::new(),
            stats: ProgramStats {
                min_feedrate: f32::MAX,
                max_feedrate: 0.0,
                ..Default::default()
            },
            current_layer_first_segment: 0,
            options,
        }
    }

    fn flush_layer(&mut self) {
        let start = self.current_layer_first_segment;
        let end = self.segments.len();
        if end > start {
            self.layers.push(Layer {
                segment_start: start,
                segment_end: end,
                z_height: self.layer_start_z.unwrap_or(0.0),
            });
        }
    }

    fn ensure_layer(&mut self, z: f32, is_drawing: bool) {
        if self.options.machine_mode == MachineMode::Printer3D
            && self.layer_start_z.is_some()
            && !is_drawing
        {
            return;
        }
        let eps = 0.001;
        match self.layer_start_z {
            None => {
                self.layer_start_z = Some(z);
            }
            Some(prev_z) if (prev_z - z).abs() > eps => {
                self.flush_layer();
                self.layer_index += 1;
                self.layer_start_z = Some(z);
                self.current_layer_first_segment = self.segments.len();
            }
            _ => {}
        }
    }

    fn is_extruding_or_drawing(&self, end_z: f32, e: Option<f32>) -> bool {
        match self.options.machine_mode {
            MachineMode::Plotter => {
                let z_down = end_z <= self.options.plotter_pen_down_z;
                match self.pen_active_mcode {
                    Some(true) => true,
                    Some(false) => z_down && end_z < -0.001,
                    None => z_down,
                }
            }
            MachineMode::Printer3D => {
                if let Some(e) = e {
                    if self.e_relative {
                        e > 0.0001
                    } else {
                        e > self.last_e + 0.0001
                    }
                } else {
                    false
                }
            }
        }
    }

    fn update_extruder(&mut self, e: Option<f32>) {
        if let Some(e) = e {
            if self.e_relative {
                self.last_e += e;
            } else {
                self.last_e = e;
            }
        }
    }

    fn record_move_between(
        &mut self,
        start: Point3D,
        end: Point3D,
        is_drawing: bool,
        feedrate: f32,
        source_line: u32,
    ) {
        let dx = (end.x - start.x) as f64;
        let dy = (end.y - start.y) as f64;
        let dz = (end.z - start.z) as f64;
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();

        let seg = Segment {
            start,
            end,
            is_drawing,
            layer_index: self.layer_index,
            segment_index: self.segment_index,
            feedrate,
            source_line,
        };
        self.segment_index += 1;
        self.bounds.extend(&start);
        self.bounds.extend(&end);
        if is_drawing {
            self.draw_bounds.extend(&start);
            self.draw_bounds.extend(&end);
            self.stats.draw_segments += 1;
            self.stats.draw_distance_mm += dist;
        } else {
            self.stats.travel_segments += 1;
            self.stats.travel_distance_mm += dist;
        }
        self.stats.total_segments += 1;
        if feedrate > 0.0 {
            self.stats.estimated_time_secs += dist / (feedrate as f64 / 60.0);
            self.stats.min_feedrate = self.stats.min_feedrate.min(feedrate);
            self.stats.max_feedrate = self.stats.max_feedrate.max(feedrate);
        }

        self.segments.push(seg);
        self.pos = end;
    }

    fn record_move(&mut self, end: Point3D, is_drawing: bool, feedrate: f32, source_line: u32) {
        self.record_move_between(self.pos, end, is_drawing, feedrate, source_line);
    }

    fn handle_g0(&mut self, end: Point3D, source_line: u32) {
        self.ensure_layer(end.z, false);
        self.record_move(end, false, self.rapid_feedrate, source_line);
    }

    fn handle_g1(&mut self, end: Point3D, e: Option<f32>, source_line: u32) {
        let is_drawing = self.is_extruding_or_drawing(end.z, e);
        self.ensure_layer(end.z, is_drawing);
        self.update_extruder(e);
        self.record_move(end, is_drawing, self.feedrate, source_line);
    }

    fn handle_arc(
        &mut self,
        end: Point3D,
        i: f32,
        j: f32,
        clockwise: bool,
        e: Option<f32>,
        source_line: u32,
    ) {
        let is_drawing = self.is_extruding_or_drawing(end.z, e);
        self.ensure_layer(end.z, is_drawing);
        self.update_extruder(e);

        let cx = self.pos.x + i;
        let cy = self.pos.y + j;
        let dx_start = self.pos.x - cx;
        let dy_start = self.pos.y - cy;
        let dx_end = end.x - cx;
        let dy_end = end.y - cy;

        let start_angle = dy_start.atan2(dx_start);
        let mut end_angle = dy_end.atan2(dx_end);

        let radius = (dx_start * dx_start + dy_start * dy_start).sqrt();
        if radius < 0.001 {
            self.record_move(end, is_drawing, self.feedrate, source_line);
            return;
        }

        if clockwise {
            while end_angle > start_angle - 1e-6 {
                end_angle -= std::f32::consts::TAU;
            }
        } else {
            while end_angle < start_angle + 1e-6 {
                end_angle += std::f32::consts::TAU;
            }
        }

        let angle_step = 0.05;
        let total_arc = end_angle - start_angle;
        let steps = (total_arc.abs() / angle_step).ceil() as usize;
        let steps = steps.max(1);

        let start_z = self.pos.z;
        let mut prev = self.pos;
        let feedrate = self.feedrate;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let angle = start_angle + total_arc * t;
            let x = cx + radius * angle.cos();
            let y = cy + radius * angle.sin();
            let z = start_z + (end.z - start_z) * t;
            let p = Point3D { x, y, z };
            self.record_move_between(prev, p, is_drawing, feedrate, source_line);
            prev = p;
        }
    }
}

#[allow(dead_code)]
pub fn parse_gcode(source: &str, mode: MachineMode) -> Result<GCodeProgram, String> {
    parse_gcode_with_options(
        source,
        ParserOptions {
            machine_mode: mode,
            ..Default::default()
        },
    )
}

pub fn parse_gcode_with_options(
    source: &str,
    options: ParserOptions,
) -> Result<GCodeProgram, String> {
    let program = parse(source).map_err(|e| format!("Parse error: {:?}", e))?;
    let source_lines: Vec<String> = source.lines().map(|l| l.to_string()).collect();

    let mut p = GCodeParser::new(options);

    for block in &program.blocks {
        let source_line = (block.span.line as u32) + 1;

        let mut target_x: Option<f32> = None;
        let mut target_y: Option<f32> = None;
        let mut target_z: Option<f32> = None;
        let mut target_e: Option<f32> = None;
        let mut target_i: Option<f32> = None;
        let mut target_j: Option<f32> = None;
        let mut target_r: Option<f32> = None;
        let mut target_f: Option<f32> = None;
        let mut block_motion: Option<u32> = None;
        let mut is_g92 = false;

        // Collect from code arguments (G0 X.. Y.. etc) and state-setting G/M codes
        for code in &block.codes {
            match code {
                Code::General(g) => {
                    for arg in &g.args {
                        if let Value::Literal(v) = arg.value {
                            match arg.letter.to_ascii_uppercase() {
                                'X' => target_x = Some(v),
                                'Y' => target_y = Some(v),
                                'Z' => target_z = Some(v),
                                'E' => target_e = Some(v),
                                'I' => target_i = Some(v),
                                'J' => target_j = Some(v),
                                'R' => target_r = Some(v),
                                'F' => target_f = Some(v),
                                _ => {}
                            }
                        }
                    }
                    match g.number {
                        num if num == Number::new(0) => block_motion = Some(0),
                        num if num == Number::new(1) => block_motion = Some(1),
                        num if num == Number::new(2) => block_motion = Some(2),
                        num if num == Number::new(3) => block_motion = Some(3),
                        num if num == Number::new(20) => p.unit_scale = 25.4,
                        num if num == Number::new(21) => p.unit_scale = 1.0,
                        num if num == Number::new(90) => p.relative = false,
                        num if num == Number::new(91) => p.relative = true,
                        num if num == Number::new(92) => is_g92 = true,
                        _ => {}
                    }
                }
                Code::Miscellaneous(m) => {
                    match m.number {
                        num if num == Number::new(82) => p.e_relative = false,
                        num if num == Number::new(83) => p.e_relative = true,
                        num if num == Number::new(3) || num == Number::new(4) => {
                            p.pen_active_mcode = Some(true);
                        }
                        num if num == Number::new(5) => {
                            p.pen_active_mcode = Some(false);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }

        // Collect from bare word addresses (modal coordinates or standalone F)
        for w in &block.word_addresses {
            if let Value::Literal(v) = w.value {
                match w.letter.to_ascii_uppercase() {
                    'X' => target_x = Some(v),
                    'Y' => target_y = Some(v),
                    'Z' => target_z = Some(v),
                    'E' => target_e = Some(v),
                    'I' => target_i = Some(v),
                    'J' => target_j = Some(v),
                    'R' => target_r = Some(v),
                    'F' => target_f = Some(v),
                    _ => {}
                }
            }
        }

        if let Some(f) = target_f {
            let scaled_f = f * p.unit_scale;
            if scaled_f > 0.0 {
                p.feedrate = scaled_f;
            }
        }

        if is_g92 {
            if let Some(x) = target_x {
                p.pos.x = x * p.unit_scale;
            }
            if let Some(y) = target_y {
                p.pos.y = y * p.unit_scale;
            }
            if let Some(z) = target_z {
                p.pos.z = z * p.unit_scale;
            }
            if let Some(e) = target_e {
                p.last_e = e;
            }
            continue;
        }

        let has_coords = target_x.is_some()
            || target_y.is_some()
            || target_z.is_some()
            || target_e.is_some()
            || target_i.is_some()
            || target_j.is_some()
            || target_r.is_some();

        let motion = if let Some(m) = block_motion {
            p.last_motion = Some(m);
            Some(m)
        } else if has_coords {
            p.last_motion
        } else {
            None
        };

        let Some(motion_code) = motion else {
            continue;
        };

        let scale = p.unit_scale;
        let end = if p.relative {
            Point3D {
                x: p.pos.x + target_x.unwrap_or(0.0) * scale,
                y: p.pos.y + target_y.unwrap_or(0.0) * scale,
                z: p.pos.z + target_z.unwrap_or(0.0) * scale,
            }
        } else {
            Point3D {
                x: target_x.map(|v| v * scale).unwrap_or(p.pos.x),
                y: target_y.map(|v| v * scale).unwrap_or(p.pos.y),
                z: target_z.map(|v| v * scale).unwrap_or(p.pos.z),
            }
        };

        match motion_code {
            0 => p.handle_g0(end, source_line),
            1 => p.handle_g1(end, target_e, source_line),
            2 | 3 => {
                let clockwise = motion_code == 2;
                let i = target_i.unwrap_or(0.0) * scale;
                let j = target_j.unwrap_or(0.0) * scale;
                if target_r.is_some() && i == 0.0 && j == 0.0 {
                    let r = target_r.unwrap() * scale;
                    let dx = end.x - p.pos.x;
                    let dy = end.y - p.pos.y;
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist > 0.0 && r.abs() >= dist * 0.5 {
                        let h = (r * r - (dist * 0.5) * (dist * 0.5)).sqrt();
                        let mx = (p.pos.x + end.x) * 0.5;
                        let my = (p.pos.y + end.y) * 0.5;
                        let perp_x = -dy / dist * h;
                        let perp_y = dx / dist * h;
                        let (ci, cj) = if clockwise {
                            (mx - p.pos.x + perp_x, my - p.pos.y + perp_y)
                        } else {
                            (mx - p.pos.x - perp_x, my - p.pos.y - perp_y)
                        };
                        p.handle_arc(end, ci, cj, clockwise, target_e, source_line);
                    } else {
                        p.handle_g1(end, target_e, source_line);
                    }
                } else {
                    p.handle_arc(end, i, j, clockwise, target_e, source_line);
                }
            }
            _ => {}
        }
    }

    p.flush_layer();

    if p.stats.total_segments == 0 {
        p.stats.min_feedrate = 0.0;
    }

    Ok(GCodeProgram {
        segments: p.segments,
        layers: p.layers,
        bounds: p.bounds,
        draw_bounds: p.draw_bounds,
        stats: p.stats,
        source_lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_plotter_square() {
        let source = "G21\nG90\nG00 Z1.0\nG00 X0 Y0\nG00 Z0.0\nG01 X10 Y0\nG01 X10 Y10\nG01 X0 Y10\nG01 X0 Y0\nG00 Z1.0\n";
        let program = parse_gcode(source, MachineMode::Plotter).unwrap();
        // 8 moves: 3 G0 travel, 4 G1 drawing, 1 G0 travel
        assert_eq!(program.segments.len(), 8);
        // 3 layers: Z=1 travel, Z=0 drawing, Z=1 travel
        assert!(program.layers.len() >= 2);
        // first 3 are travel moves (G0 rapid), rest are drawing (G1 with Z<=0)
        assert!(!program.segments[0].is_drawing);
        assert!(!program.segments[1].is_drawing);
        assert!(!program.segments[2].is_drawing);
        assert!(program.segments[3].is_drawing);
        assert!(program.segments[4].is_drawing);
        assert_eq!(program.segments[3].source_line, 6);
    }

    #[test]
    fn test_parse_printer_layers() {
        let source = "G21\nG90\nG1 Z0.2 E0.1\nG1 X10 Y0 E0.5\nG1 Z0.4 E0.6\nG1 X0 Y10 E1.0\n";
        let program = parse_gcode(source, MachineMode::Printer3D).unwrap();
        assert_eq!(program.segments.len(), 4);
        assert!(program.layers.len() >= 2);
        // Check E-based extrusion detection
        assert!(program.segments[0].is_drawing); // E 0.1 > 0
        assert!(program.segments[1].is_drawing); // E 0.5 > 0.1
        assert!(program.segments[2].is_drawing); // E 0.6 > 0.5 (new layer)
        assert!(program.segments[3].is_drawing); // E 1.0 > 0.6
    }

    #[test]
    fn test_parse_arc() {
        let source = "G21\nG90\nG00 X0 Y0\nG02 X10 Y0 I5 J0\n";
        let program = parse_gcode(source, MachineMode::Plotter).unwrap();
        // G02 should create ~ pi rad / 0.05 ~= 63 segments
        assert!(program.segments.len() > 10);
        assert!(!program.segments[0].is_drawing); // G00 travel
    }

    #[test]
    fn test_empty_program() {
        let program = parse_gcode("", MachineMode::Plotter).unwrap();
        assert_eq!(program.segments.len(), 0);
        assert_eq!(program.layers.len(), 0);
    }

    #[test]
    fn test_modal_motion_and_stats() {
        let source = "G21\nG90\nG1 F1200 X10 Y0 E1.0\nX10 Y10 E2.0\nX0 Y10 E3.0\n";
        let program = parse_gcode(source, MachineMode::Printer3D).unwrap();
        assert_eq!(program.segments.len(), 3);
        assert!(program.segments.iter().all(|s| s.is_drawing));
        assert!((program.stats.draw_distance_mm - 30.0).abs() < 1e-4);
        assert!((program.stats.estimated_time_secs - 1.5).abs() < 1e-4);
    }

    #[test]
    fn test_m83_relative_extrusion_and_g92() {
        let source = "G21\nG90\nM83\nG1 X10 Y0 E0.5\nG1 X10 Y10 E0.2\nG1 X0 Y10 E-0.1\nG92 E0\nM82\nG1 X0 Y0 E0.5\n";
        let program = parse_gcode(source, MachineMode::Printer3D).unwrap();
        assert_eq!(program.segments.len(), 4);
        assert!(program.segments[0].is_drawing);
        assert!(program.segments[1].is_drawing);
        assert!(!program.segments[2].is_drawing); // negative relative E = retract
        assert!(program.segments[3].is_drawing); // absolute E=0.5 after G92 E0
    }

    #[test]
    fn test_g20_inches_to_mm() {
        let source = "G20\nG90\nG0 X0 Y0 Z0\nG1 X1 Y0\n";
        let program = parse_gcode(source, MachineMode::Plotter).unwrap();
        assert_eq!(program.segments.len(), 2);
        assert!((program.segments[1].end.x - 25.4).abs() < 1e-3);
    }

    #[test]
    fn test_arc_z_linear_interpolation() {
        let source = "G21\nG90\nG0 X0 Y0 Z0\nG3 X10 Y0 Z10 I5 J0\n";
        let program = parse_gcode(source, MachineMode::Plotter).unwrap();
        let last = program.segments.last().unwrap();
        assert!((last.end.z - 10.0).abs() < 1e-3);
        let mid = &program.segments[program.segments.len() / 2];
        assert!(mid.end.z > 2.0 && mid.end.z < 8.0);
    }
}
