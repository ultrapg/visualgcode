use super::types::MachineMode;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleModel {
    SpiralVase,
    SteppedPyramid,
    PlotterSpirograph,
    PlotterMandala,
}

impl SampleModel {
    pub const ALL: [SampleModel; 4] = [
        SampleModel::SpiralVase,
        SampleModel::SteppedPyramid,
        SampleModel::PlotterSpirograph,
        SampleModel::PlotterMandala,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            SampleModel::SpiralVase => "3D Spiral Vase",
            SampleModel::SteppedPyramid => "3D Stepped Pyramid",
            SampleModel::PlotterSpirograph => "Plotter Spirograph",
            SampleModel::PlotterMandala => "Plotter Mandala",
        }
    }

    pub fn mode(&self) -> MachineMode {
        match self {
            SampleModel::SpiralVase | SampleModel::SteppedPyramid => MachineMode::Printer3D,
            SampleModel::PlotterSpirograph | SampleModel::PlotterMandala => MachineMode::Plotter,
        }
    }

    pub fn generate(&self) -> String {
        match self {
            SampleModel::SpiralVase => generate_spiral_vase(),
            SampleModel::SteppedPyramid => generate_stepped_pyramid(),
            SampleModel::PlotterSpirograph => generate_plotter_spirograph(),
            SampleModel::PlotterMandala => generate_plotter_mandala(),
        }
    }
}

fn generate_spiral_vase() -> String {
    let mut out = String::from("; Sample: 3D Spiral Vase (Printer Mode)\nG21\nG90\nM82\nG92 E0\nG0 Z0.2 F6000\n");
    let layers = 70;
    let pts_per_layer = 64;
    let cx = 100.0_f32;
    let cy = 100.0_f32;
    let mut e = 0.0_f32;

    let total = layers * pts_per_layer;
    for i in 0..=total {
        let t = i as f32 / total as f32;
        let angle = (i as f32 / pts_per_layer as f32) * std::f32::consts::TAU;
        let z = 0.2 + t * 56.0;
        let base_r = 28.0 + 10.0 * (t * std::f32::consts::PI * 1.4).sin();
        let ripple = 3.2 * (angle * 7.0 + t * 8.0).sin();
        let r = base_r + ripple;
        let x = cx + r * angle.cos();
        let y = cy + r * angle.sin();
        if i == 0 {
            let _ = writeln!(out, "G0 X{x:.3} Y{y:.3} Z{z:.3} F6000");
        } else {
            e += 0.14;
            let feed = 1800.0 + 900.0 * (t * std::f32::consts::PI).sin();
            let _ = writeln!(out, "G1 X{x:.3} Y{y:.3} Z{z:.3} E{e:.4} F{feed:.0}");
        }
    }
    out
}

fn generate_stepped_pyramid() -> String {
    let mut out = String::from("; Sample: 3D Stepped Pyramid (Printer Mode)\nG21\nG90\nM82\nG92 E0\n");
    let layers = 40;
    let cx = 100.0_f32;
    let cy = 100.0_f32;
    let mut e = 0.0_f32;

    for layer in 0..layers {
        let z = 0.25 + layer as f32 * 0.45;
        let half = 42.0 - (layer as f32 / layers as f32) * 32.0;
        let feed = if layer < 4 { 1200.0 } else { 2400.0 };

        // Move to corner (travel)
        let _ = writeln!(
            out,
            "G0 X{:.3} Y{:.3} Z{:.3} F6000",
            cx - half,
            cy - half,
            z
        );

        // Outer perimeter
        let corners = [
            (cx + half, cy - half),
            (cx + half, cy + half),
            (cx - half, cy + half),
            (cx - half, cy - half),
        ];
        for (px, py) in corners {
            e += half * 0.08;
            let _ = writeln!(out, "G1 X{px:.3} Y{py:.3} E{e:.4} F{feed:.0}");
        }

        // Inner infill zig-zag on every 2nd layer
        if layer % 2 == 0 && half > 8.0 {
            let inner = half - 3.5;
            let _ = writeln!(
                out,
                "G0 X{:.3} Y{:.3} F6000",
                cx - inner,
                cy - inner
            );
            let lines = 6;
            for j in 0..=lines {
                let fy = cy - inner + (j as f32 / lines as f32) * (inner * 2.0);
                let x_target = if j % 2 == 0 { cx + inner } else { cx - inner };
                e += inner * 0.06;
                let _ = writeln!(out, "G1 X{x_target:.3} Y{fy:.3} E{e:.4} F2800");
                if j < lines {
                    let ny = cy - inner + ((j + 1) as f32 / lines as f32) * (inner * 2.0);
                    e += 0.2;
                    let _ = writeln!(out, "G1 X{x_target:.3} Y{ny:.3} E{e:.4} F2800");
                }
            }
        }
    }
    out
}

fn generate_plotter_spirograph() -> String {
    let mut out = String::from("; Sample: Plotter Spirograph (Pen Plotter Mode)\nG21\nG90\nG0 Z5.0 F5000\n");
    let cx = 105.0_f32;
    let cy = 105.0_f32;
    let steps = 1600;
    let r_big = 52.0_f32;
    let r_small = 19.0_f32;
    let d = 32.0_f32;

    for i in 0..=steps {
        let t = (i as f32 / steps as f32) * std::f32::consts::TAU * 19.0;
        let k = (r_big - r_small) / r_small;
        let x = cx + (r_big - r_small) * t.cos() + d * (k * t).cos();
        let y = cy + (r_big - r_small) * t.sin() - d * (k * t).sin();
        if i == 0 {
            let _ = writeln!(out, "G0 X{x:.3} Y{y:.3} Z5.0 F5000");
            let _ = writeln!(out, "G1 Z0.0 F1200");
        } else {
            let _ = writeln!(out, "G1 X{x:.3} Y{y:.3} F2200");
        }
    }
    let _ = writeln!(out, "G0 Z5.0 F5000");
    out
}

fn generate_plotter_mandala() -> String {
    let mut out = String::from("; Sample: Plotter Mandala (Pen Plotter Mode)\nG21\nG90\nG0 Z5.0 F5000\n");
    let cx = 105.0_f32;
    let cy = 105.0_f32;

    // Concentric flower rings
    for ring in 1..=5 {
        let base_r = ring as f32 * 13.5;
        let petals = (ring * 6) as f32;
        let amp = 3.5 + ring as f32 * 0.8;
        let pts = 240;
        for i in 0..=pts {
            let a = (i as f32 / pts as f32) * std::f32::consts::TAU;
            let r = base_r + amp * (a * petals).cos();
            let x = cx + r * a.cos();
            let y = cy + r * a.sin();
            if i == 0 {
                let _ = writeln!(out, "G0 X{x:.3} Y{y:.3} Z5.0 F5000");
                let _ = writeln!(out, "G1 Z0.0 F1000");
            } else {
                let _ = writeln!(out, "G1 X{x:.3} Y{y:.3} F1800");
            }
        }
        let _ = writeln!(out, "G0 Z5.0 F5000");
    }

    // Outer frame circle via G2 arc
    let _ = writeln!(out, "G0 X{:.3} Y{:.3} Z5.0 F5000", cx + 78.0, cy);
    let _ = writeln!(out, "G1 Z0.0 F1000");
    let _ = writeln!(out, "G2 X{:.3} Y{:.3} I-78.0 J0.0 F1800", cx - 78.0, cy);
    let _ = writeln!(out, "G2 X{:.3} Y{:.3} I78.0 J0.0 F1800", cx + 78.0, cy);
    let _ = writeln!(out, "G0 Z5.0 F5000");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_gcode;

    #[test]
    fn test_all_samples_parse_cleanly() {
        for sample in SampleModel::ALL {
            let src = sample.generate();
            let prog = parse_gcode(&src, sample.mode()).expect("sample should parse");
            assert!(prog.stats.draw_segments > 0, "{} has no draw segments", sample.name());
            assert!(prog.draw_bounds.is_valid(), "{} has invalid draw bounds", sample.name());
        }
    }
}

