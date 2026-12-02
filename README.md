# visualgcode

An interactive G-code visualizer for pen plotters and 3D printers, built with Rust, egui, and wgpu.

Renders 100k+ toolpath segments at 60 FPS using GPU-instanced anti-aliased line rendering, depth testing, and shader-based filtering. Supports both 2D top-down and 3D orbit views with step-by-step playback, layer slicing, and a live G-code inspector.

## Features

**Machine modes**
- **Pen Plotter** — Configurable pen-down Z threshold (`Z ≤ threshold`) plus `M3`/`M4`/`M5` pen/laser state support
- **3D Printer** — Extrusion detection via `E` values (`M82` absolute and `M83` relative extrusion, `G92` resets)
- Supports `G0`/`G1` linear moves, `G2`/`G3` arcs (`I/J` and `R` modes, with linear `Z` interpolation), modal coordinates, `G20`/`G21` inch/mm units, and `G90`/`G91` absolute/relative XYZ

**Rendering & Visualization**
- **GPU-instanced anti-aliased lines** — Configurable line width, screen-space anti-aliasing, dashed travel moves with adjustable opacity, and active-frontier glow during playback
- **Offscreen `Depth32Float` pass** — Accurate 3D occlusion between drawing moves and dashed travel overlays
- **Build plate grid & RGB origin axes** — Studio dark and paper light themes with gradient backdrop
- **Color modes** — Color by **Move Type**, **Height (Z)**, **Feedrate**, or **Progress** with a floating color legend
- **Active toolhead marker** — Glowing indicator showing current position and draw/travel state
- **Layer range filter** — Floating Min/Max layer sliders with Z-height readout

**UI & Inspection**
- **Top toolbar** — Open file, built-in procedural **Samples** (3D Spiral Vase, Stepped Pyramid, Plotter Spirograph, Plotter Mandala), Machine Mode & View Mode toggles, camera presets (`Iso`, `Top`, `Front`, `Side`, `Fit`, `Reset`), and Light/Dark theme switch
- **Left sidebar** — Appearance settings, live **Model Stats** (dimensions, draw/travel distances, estimated time, feedrate range, layer count), and controls reference
- **G-Code Inspector** — Optional right panel showing G-code lines around the active segment; click any line to jump directly to it
- **Bottom playback bar** — Wide scrubber, transport controls, speed presets (`0.5x`–`10x`) + fine slider, loop toggle, and live layer/pen status
- **2D Cursor XY readout** — Real-time world coordinates under the pointer in 2D view

**File handling**
- Native file-open dialog via `rfd`
- Drag-and-drop `.gcode` / `.nc` / `.cnc` / `.ngc` files anywhere onto the window (with drop overlay)
- Optional CLI file argument: `cargo run --release -- path/to/file.gcode`

**Controls & Shortcuts**
| Action | 2D View | 3D View |
|---|---|---|
| Orbit | — | Left-click + drag |
| Pan | Click + drag | Right-click or Shift+Left + drag |
| Zoom | Scroll (toward cursor) | Scroll |

- `Space`: Play / Pause
- `←` / `→`: Step 1 segment (`Shift` for 25 segments)
- `Home` / `End`: Jump to start / end
- `F` / `R`: Fit model / Reset view
- `V`: Toggle 2D / 3D
- `T` / `G`: Toggle Travel moves / Build grid
- `1` / `2` / `3` / `4`: Isometric / Top / Front / Side camera presets

## Requirements

- Rust 2021 edition (MSRV: stable, tested on 1.80+)
- A GPU with Vulkan / Metal / DX12 / OpenGL (via GLES/EGL fallback) support
- Linux, macOS, or Windows

### Linux dependencies

```bash
# Ubuntu / Debian
sudo apt install pkg-config libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libwayland-dev libxkbcommon-dev

# Fedora
sudo dnf install pkgconfig libxcb-devel wayland-devel libxkbcommon-devel
```

## Installation & Usage

```bash
cargo run --release
# Or open a file directly:
cargo run --release -- path/to/model.gcode
```

## Testing

```bash
cargo test
```

## License

GNU General Public License v3.0
