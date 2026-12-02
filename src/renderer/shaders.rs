pub const BG_SHADER: &str = "
struct BgUniforms {
    bg_top: vec4<f32>,
    bg_bottom: vec4<f32>,
};

@group(0) @binding(0) var<uniform> bg: BgUniforms;

struct BgOut {
    @builtin(position) position: vec4<f32>,
    @location(0) t: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> BgOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pos[idx];
    var out: BgOut;
    out.position = vec4<f32>(p, 0.9999, 1.0);
    out.t = (1.0 - p.y) * 0.5;
    return out;
}

@fragment
fn fs_main(input: BgOut) -> @location(0) vec4<f32> {
    let t = clamp(input.t, 0.0, 1.0);
    return mix(bg.bg_top, bg.bg_bottom, t);
}
";

pub const GRID_SHADER: &str = "
struct GridUniforms {
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: GridUniforms;

struct GridIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct GridOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(input: GridIn) -> GridOut {
    var out: GridOut;
    out.position = uniforms.view_proj * vec4<f32>(input.position, 1.0);
    out.color = input.color;
    return out;
}

@fragment
fn fs_main(input: GridOut) -> @location(0) vec4<f32> {
    return input.color;
}
";

pub const SEGMENT_SHADER: &str = "
struct SegmentUniforms {
    view_proj: mat4x4<f32>,
    viewport_and_width: vec4<f32>,
    filter_params: vec4<u32>,
    flags: vec4<u32>,
};

@group(0) @binding(0) var<uniform> uniforms: SegmentUniforms;

struct SegmentInstance {
    @location(0) start: vec3<f32>,
    @location(1) end: vec3<f32>,
    @location(2) seg_meta: vec4<u32>,
    @location(3) metrics: vec4<f32>,
};

struct SegmentOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) edge_dist: f32,
    @location(2) half_width: f32,
    @location(3) seg_dist_px: f32,
    @location(4) is_drawing: f32,
    @location(5) travel_opacity: f32,
};

fn turbo_ramp(t_in: f32) -> vec3<f32> {
    let t = clamp(t_in, 0.0, 1.0);
    let c0 = vec3<f32>(0.18, 0.36, 0.92);
    let c1 = vec3<f32>(0.08, 0.78, 0.85);
    let c2 = vec3<f32>(0.22, 0.88, 0.42);
    let c3 = vec3<f32>(0.98, 0.78, 0.16);
    let c4 = vec3<f32>(0.95, 0.28, 0.24);
    if (t < 0.25) {
        return mix(c0, c1, t / 0.25);
    } else if (t < 0.5) {
        return mix(c1, c2, (t - 0.25) / 0.25);
    } else if (t < 0.75) {
        return mix(c2, c3, (t - 0.5) / 0.25);
    }
    return mix(c3, c4, (t - 0.75) / 0.25);
}

fn feedrate_ramp(t_in: f32) -> vec3<f32> {
    let t = clamp(t_in, 0.0, 1.0);
    let c0 = vec3<f32>(0.24, 0.48, 0.96);
    let c1 = vec3<f32>(0.16, 0.84, 0.68);
    let c2 = vec3<f32>(0.98, 0.82, 0.22);
    let c3 = vec3<f32>(0.96, 0.30, 0.26);
    if (t < 0.33) {
        return mix(c0, c1, t / 0.33);
    } else if (t < 0.66) {
        return mix(c1, c2, (t - 0.33) / 0.33);
    }
    return mix(c2, c3, (t - 0.66) / 0.34);
}

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    inst: SegmentInstance,
) -> SegmentOut {
    var out: SegmentOut;
    out.color = vec3<f32>(0.0);
    out.edge_dist = 0.0;
    out.half_width = 1.0;
    out.seg_dist_px = 0.0;
    out.is_drawing = 0.0;
    out.travel_opacity = 0.0;

    let is_drawing = inst.seg_meta.x;
    let layer_index = inst.seg_meta.y;
    let segment_index = inst.seg_meta.z;

    let layer_min = uniforms.filter_params.x;
    let layer_max = uniforms.filter_params.y;
    let max_segment_index = uniforms.filter_params.z;
    let color_mode = uniforms.filter_params.w;

    let show_travel = uniforms.flags.x;
    let light_theme = uniforms.flags.y;
    let is_2d = uniforms.flags.z;
    let total_segments = uniforms.flags.w;

    if (layer_index < layer_min ||
        layer_index > layer_max ||
        segment_index > max_segment_index ||
        (is_drawing == 0u && show_travel == 0u)) {
        out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        return out;
    }

    var c0 = uniforms.view_proj * vec4<f32>(inst.start, 1.0);
    var c1 = uniforms.view_proj * vec4<f32>(inst.end, 1.0);

    if (is_2d == 0u) {
        let near_w = 0.01;
        if (c0.w < near_w && c1.w < near_w) {
            out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
            return out;
        }
        if (c0.w < near_w) {
            let t = (near_w - c0.w) / (c1.w - c0.w);
            c0 = mix(c0, c1, t);
        } else if (c1.w < near_w) {
            let t = (near_w - c1.w) / (c0.w - c1.w);
            c1 = mix(c1, c0, t);
        }
    }

    let vp = max(uniforms.viewport_and_width.xy, vec2<f32>(1.0, 1.0));
    let ndc0 = c0.xyz / c0.w;
    let ndc1 = c1.xyz / c1.w;

    let s0 = ndc0.xy * vp * 0.5;
    let s1 = ndc1.xy * vp * 0.5;
    let delta = s1 - s0;
    let len_px = length(delta);

    var dir = vec2<f32>(1.0, 0.0);
    if (len_px > 0.0001) {
        dir = delta / len_px;
    }
    let nrm = vec2<f32>(-dir.y, dir.x);

    var along = 0.0;
    var side = -1.0;
    if (vid == 1u || vid == 2u || vid == 4u) {
        along = 1.0;
    }
    if (vid == 2u || vid == 4u || vid == 5u) {
        side = 1.0;
    }

    let base_width = uniforms.viewport_and_width.z;
    var half_w = max(base_width * 0.5, 0.75);
    if (is_drawing == 0u) {
        half_w = max(base_width * 0.34, 0.55);
    }
    let aa_pad = 0.9;
    let total_half = half_w + aa_pad;
    let cap_ext = (along * 2.0 - 1.0) * half_w * 0.35;

    let center_s = mix(s0, s1, along);
    let final_s = center_s + dir * cap_ext + nrm * (side * total_half);
    let final_ndc_xy = (final_s * 2.0) / vp;
    var final_ndc_z = mix(ndc0.z, ndc1.z, along);
    if (is_drawing == 0u) {
        final_ndc_z = min(final_ndc_z + 0.00005, 0.99999);
    }

    out.position = vec4<f32>(final_ndc_xy, clamp(final_ndc_z, 0.0, 1.0), 1.0);
    out.edge_dist = side * total_half;
    out.half_width = half_w;
    out.seg_dist_px = along * len_px;
    out.is_drawing = f32(is_drawing);
    out.travel_opacity = uniforms.viewport_and_width.w;

    if (is_drawing == 0u) {
        if (light_theme == 1u) {
            out.color = vec3<f32>(0.85, 0.38, 0.25);
        } else {
            out.color = vec3<f32>(0.92, 0.45, 0.32);
        }
    } else {
        var col = vec3<f32>(0.20, 0.64, 1.0);
        if (color_mode == 0u) {
            if (light_theme == 1u) {
                col = vec3<f32>(0.08, 0.34, 0.78);
            } else {
                col = vec3<f32>(0.24, 0.68, 1.0);
            }
        } else if (color_mode == 1u) {
            col = turbo_ramp(inst.metrics.y);
        } else if (color_mode == 2u) {
            col = feedrate_ramp(inst.metrics.x);
        } else {
            let p = inst.metrics.z;
            col = mix(vec3<f32>(0.20, 0.56, 0.98), vec3<f32>(0.25, 0.95, 0.65), p);
        }

        // Highlight active frontier when stepping/playing before the end
        if (max_segment_index < total_segments && (max_segment_index + 1u) < total_segments) {
            let dist_from_head = max_segment_index - segment_index;
            if (dist_from_head < 24u) {
                let glow = 1.0 - f32(dist_from_head) / 24.0;
                col = mix(col, vec3<f32>(1.0, 0.96, 0.75), glow * 0.65);
            }
        }
        out.color = col;
    }

    return out;
}

@fragment
fn fs_main(input: SegmentOut) -> @location(0) vec4<f32> {
    var alpha = 1.0 - smoothstep(
        max(input.half_width - 0.6, 0.0),
        input.half_width + 0.75,
        abs(input.edge_dist)
    );
    if (input.is_drawing < 0.5) {
        let dash_phase = fract(input.seg_dist_px / 11.0);
        let dash = 1.0 - smoothstep(0.48, 0.56, dash_phase);
        alpha = alpha * dash * input.travel_opacity;
    }
    if (alpha < 0.02) {
        discard;
    }
    return vec4<f32>(input.color, alpha);
}
";

pub const HEAD_SHADER: &str = "
struct HeadUniforms {
    view_proj: mat4x4<f32>,
    head_pos: vec4<f32>,
    viewport_and_radius: vec4<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: HeadUniforms;

struct HeadOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> HeadOut {
    var out: HeadOut;
    out.local_uv = vec2<f32>(0.0, 0.0);

    if (uniforms.viewport_and_radius.w < 0.5) {
        out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        return out;
    }

    let c = uniforms.view_proj * vec4<f32>(uniforms.head_pos.xyz, 1.0);
    if (c.w <= 0.001) {
        out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        return out;
    }

    var uv = vec2<f32>(-1.0, -1.0);
    if (vid == 1u || vid == 2u || vid == 4u) {
        uv.x = 1.0;
    }
    if (vid == 2u || vid == 4u || vid == 5u) {
        uv.y = 1.0;
    }

    let vp = max(uniforms.viewport_and_radius.xy, vec2<f32>(1.0, 1.0));
    let radius = uniforms.viewport_and_radius.z;
    let ndc = c.xyz / c.w;
    let offset_ndc = (uv * radius * 2.0) / vp;
    out.position = vec4<f32>(ndc.xy + offset_ndc, clamp(ndc.z, 0.0, 1.0), 1.0);
    out.local_uv = uv;
    return out;
}

@fragment
fn fs_main(input: HeadOut) -> @location(0) vec4<f32> {
    let r = length(input.local_uv);
    if (r > 1.0) {
        discard;
    }
    let is_drawing = uniforms.head_pos.w > 0.5;
    let base_col = select(
        vec3<f32>(1.0, 0.62, 0.20),
        vec3<f32>(0.22, 0.96, 0.56),
        is_drawing
    );

    let ring = 1.0 - smoothstep(0.06, 0.16, abs(r - 0.62));
    let center_dot = 1.0 - smoothstep(0.16, 0.28, r);
    let glow = exp(-r * r * 3.5) * 0.45;
    let alpha = clamp(max(max(ring, center_dot), glow), 0.0, 1.0);
    if (alpha < 0.02) {
        discard;
    }
    let col = mix(base_col, vec3<f32>(1.0, 1.0, 1.0), center_dot * 0.55);
    return vec4<f32>(col, alpha);
}
";

pub const BLIT_SHADER: &str = "
@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;

struct BlitOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> BlitOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pos[idx];
    var out: BlitOut;
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

@fragment
fn fs_main(input: BlitOut) -> @location(0) vec4<f32> {
    return textureSample(src_tex, src_sampler, input.uv);
}
";
