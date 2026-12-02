use gcode::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point3D {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub start: Point3D,
    pub end: Point3D,
    pub is_drawing: bool,
    pub layer_index: u32,
    pub segment_index: u32,
    pub feedrate: f32,
    pub source_line: u32,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Layer {
    pub segment_start: usize,
    pub segment_end: usize,
    pub z_height: f32,
}

#[derive(Clone, Debug)]
pub struct BoundingBox {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub min_z: f32,
    pub max_z: f32,
}

impl BoundingBox {
    pub fn new() -> Self {
        Self {
            min_x: f32::MAX,
            max_x: f32::MIN,
            min_y: f32::MAX,
            max_y: f32::MIN,
            min_z: f32::MAX,
            max_z: f32::MIN,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.min_x <= self.max_x && self.min_y <= self.max_y && self.min_z <= self.max_z
    }

    pub fn extend(&mut self, p: &Point3D) {
        self.min_x = self.min_x.min(p.x);
        self.max_x = self.max_x.max(p.x);
        self.min_y = self.min_y.min(p.y);
        self.max_y = self.max_y.max(p.y);
        self.min_z = self.min_z.min(p.z);
        self.max_z = self.max_z.max(p.z);
    }

    pub fn raw_size(&self) -> Point3D {
        if !self.is_valid() {
            return Point3D::default();
        }
        Point3D {
            x: (self.max_x - self.min_x).max(0.0),
            y: (self.max_y - self.min_y).max(0.0),
            z: (self.max_z - self.min_z).max(0.0),
        }
    }

    pub fn size(&self) -> Point3D {
        if !self.is_valid() {
            return Point3D {
                x: 1.0,
                y: 1.0,
                z: 1.0,
            };
        }
        Point3D {
            x: (self.max_x - self.min_x).max(1.0),
            y: (self.max_y - self.min_y).max(1.0),
            z: (self.max_z - self.min_z).max(1.0),
        }
    }

    pub fn center(&self) -> Point3D {
        if !self.is_valid() {
            return Point3D::default();
        }
        Point3D {
            x: (self.min_x + self.max_x) * 0.5,
            y: (self.min_y + self.max_y) * 0.5,
            z: (self.min_z + self.max_z) * 0.5,
        }
    }
}

impl Default for BoundingBox {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, Default)]
pub struct ProgramStats {
    pub total_segments: usize,
    pub draw_segments: usize,
    pub travel_segments: usize,
    pub draw_distance_mm: f64,
    pub travel_distance_mm: f64,
    pub estimated_time_secs: f64,
    pub min_feedrate: f32,
    pub max_feedrate: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParserOptions {
    pub machine_mode: MachineMode,
    pub plotter_pen_down_z: f32,
}

impl Default for ParserOptions {
    fn default() -> Self {
        Self {
            machine_mode: MachineMode::Printer3D,
            plotter_pen_down_z: 0.001,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    MoveType,
    HeightZ,
    Feedrate,
    Progress,
}

impl ColorMode {
    pub fn label(&self) -> &'static str {
        match self {
            ColorMode::MoveType => "Move Type",
            ColorMode::HeightZ => "Height (Z)",
            ColorMode::Feedrate => "Feedrate",
            ColorMode::Progress => "Progress",
        }
    }

    pub fn as_u32(&self) -> u32 {
        match self {
            ColorMode::MoveType => 0,
            ColorMode::HeightZ => 1,
            ColorMode::Feedrate => 2,
            ColorMode::Progress => 3,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GCodeProgram {
    pub segments: Vec<Segment>,
    pub layers: Vec<Layer>,
    pub bounds: BoundingBox,
    pub draw_bounds: BoundingBox,
    pub stats: ProgramStats,
    pub source_lines: Vec<String>,
}

impl Default for GCodeProgram {
    fn default() -> Self {
        Self {
            segments: Vec::new(),
            layers: Vec::new(),
            bounds: BoundingBox::new(),
            draw_bounds: BoundingBox::new(),
            stats: ProgramStats::default(),
            source_lines: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MachineMode {
    Plotter,
    Printer3D,
}

impl MachineMode {
    #[allow(dead_code)]
    pub fn label(&self) -> &'static str {
        match self {
            MachineMode::Plotter => "Pen Plotter",
            MachineMode::Printer3D => "3D Printer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    View2D,
    View3D,
}

impl ViewMode {
    #[allow(dead_code)]
    pub fn label(&self) -> &'static str {
        match self {
            ViewMode::View2D => "2D Top-Down",
            ViewMode::View3D => "3D View",
        }
    }
}

#[allow(dead_code)]
pub fn get_value(val: &Value) -> Option<f32> {
    match val {
        Value::Literal(n) => Some(*n),
        Value::Variable(_) => None,
        _ => None,
    }
}
