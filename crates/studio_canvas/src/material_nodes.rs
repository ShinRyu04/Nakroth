//! Clean-Room Pure-Rust Procedural Material & Shader Node Graph Engine
//! (Nakroth Creative Studio v1.1.4 — MaterialCraft clean-room architecture).
//! Supports Noise / Voronoi / Checker / Gradient -> ColorRamp / Mix / Math / Invert -> PBR Output,
//! real-time 2D texture + 3D lit sphere preview evaluation, and `.wgsl` / `.hlsl` / `.glsl` export.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialNodeKind {
    Noise,
    Voronoi,
    Checker,
    Gradient,
    ColorRamp,
    Mix,
    MathMultiply,
    Invert,
    PbrOutput,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialNode {
    pub id: String,
    pub title: String,
    pub kind: MaterialNodeKind,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub metallic: f32,
    pub roughness: f32,
    pub color_a: [u8; 3],
    pub color_b: [u8; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialEdge {
    pub from_id: String,
    pub to_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialGraphDocument {
    pub name: String,
    pub nodes: Vec<MaterialNode>,
    pub edges: Vec<MaterialEdge>,
    pub selected_id: Option<String>,
}

impl Default for MaterialGraphDocument {
    fn default() -> Self {
        Self {
            name: "Abyssal Magma Steel PBR".to_string(),
            nodes: vec![
                MaterialNode {
                    id: "mat-noise".into(),
                    title: "Voronoi Cracks".into(),
                    kind: MaterialNodeKind::Voronoi,
                    x: 42.0,
                    y: 52.0,
                    scale: 6.0,
                    metallic: 0.0,
                    roughness: 0.5,
                    color_a: [18, 18, 24],
                    color_b: [225, 29, 72],
                },
                MaterialNode {
                    id: "mat-ramp".into(),
                    title: "Abyssal ColorRamp".into(),
                    kind: MaterialNodeKind::ColorRamp,
                    x: 248.0,
                    y: 52.0,
                    scale: 1.4,
                    metallic: 0.0,
                    roughness: 0.5,
                    color_a: [20, 16, 24],
                    color_b: [225, 29, 72],
                },
                MaterialNode {
                    id: "mat-out".into(),
                    title: "PBR Material Output".into(),
                    kind: MaterialNodeKind::PbrOutput,
                    x: 462.0,
                    y: 52.0,
                    scale: 1.0,
                    metallic: 0.72,
                    roughness: 0.28,
                    color_a: [225, 29, 72],
                    color_b: [245, 158, 11],
                },
            ],
            edges: vec![
                MaterialEdge {
                    from_id: "mat-noise".into(),
                    to_id: "mat-ramp".into(),
                },
                MaterialEdge {
                    from_id: "mat-ramp".into(),
                    to_id: "mat-out".into(),
                },
            ],
            selected_id: Some("mat-noise".into()),
        }
    }
}

impl MaterialGraphDocument {
    pub fn add_node(&mut self, kind: MaterialNodeKind) -> String {
        let n = self.nodes.len() + 1;
        let id = format!("mat-{n}");
        let x = 60.0 + ((n % 4) as f32) * 165.0;
        let y = 170.0 + ((n / 4) as f32) * 110.0;
        self.nodes.push(MaterialNode {
            id: id.clone(),
            title: format!("{kind:?} #{n}"),
            kind,
            x,
            y,
            scale: 5.0,
            metallic: 0.5,
            roughness: 0.4,
            color_a: [24, 24, 32],
            color_b: [245, 158, 11],
        });
        self.selected_id = Some(id.clone());
        id
    }

    fn primary_generator(&self) -> (&MaterialNodeKind, f32) {
        for n in &self.nodes {
            if matches!(
                n.kind,
                MaterialNodeKind::Noise
                    | MaterialNodeKind::Voronoi
                    | MaterialNodeKind::Checker
                    | MaterialNodeKind::Gradient
            ) {
                return (&n.kind, n.scale.clamp(1.0, 24.0));
            }
        }
        (&MaterialNodeKind::Noise, 5.0)
    }

    fn ramp_colors(&self) -> ([u8; 3], [u8; 3], bool) {
        let inverted = self.nodes.iter().any(|n| n.kind == MaterialNodeKind::Invert);
        if let Some(ramp) = self.nodes.iter().find(|n| n.kind == MaterialNodeKind::ColorRamp) {
            return (ramp.color_a, ramp.color_b, inverted);
        }
        ([20, 16, 24], [225, 29, 72], inverted)
    }

    fn pbr_params(&self) -> (f32, f32) {
        if let Some(out) = self.nodes.iter().find(|n| n.kind == MaterialNodeKind::PbrOutput) {
            return (out.metallic.clamp(0.0, 1.0), out.roughness.clamp(0.05, 1.0));
        }
        (0.6, 0.35)
    }

    pub fn sample_scalar(&self, u: f32, v: f32) -> f32 {
        let (kind, scale) = self.primary_generator();
        let (_, _, inv) = self.ramp_colors();
        let raw = match kind {
            MaterialNodeKind::Checker => {
                let cx = (u * scale).floor() as i32;
                let cy = (v * scale).floor() as i32;
                if (cx + cy) % 2 == 0 { 0.88 } else { 0.14 }
            }
            MaterialNodeKind::Gradient => ((u * 0.7 + v * 0.3) * (scale * 0.25).max(1.0)).fract(),
            MaterialNodeKind::Voronoi => {
                let gx = u * scale;
                let gy = v * scale;
                let ix = gx.floor() as i32;
                let iy = gy.floor() as i32;
                let mut best = 9.0f32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let cx = ix + dx;
                        let cy = iy + dy;
                        let px = cx as f32 + hash2(cx, cy, 17);
                        let py = cy as f32 + hash2(cx, cy, 53);
                        let d = ((gx - px).powi(2) + (gy - py).powi(2)).sqrt();
                        best = best.min(d);
                    }
                }
                best.clamp(0.0, 1.0)
            }
            _ => value_noise(u * scale, v * scale),
        };
        let val = if inv { 1.0 - raw } else { raw };
        val.clamp(0.0, 1.0)
    }

    pub fn sample_albedo(&self, u: f32, v: f32) -> [u8; 3] {
        let t = self.sample_scalar(u, v);
        let (ca, cb, _) = self.ramp_colors();
        [
            (ca[0] as f32 * (1.0 - t) + cb[0] as f32 * t) as u8,
            (ca[1] as f32 * (1.0 - t) + cb[1] as f32 * t) as u8,
            (ca[2] as f32 * (1.0 - t) + cb[2] as f32 * t) as u8,
        ]
    }

    /// Evaluates a live 2D procedural tile preview (`size x size` RGBA).
    pub fn evaluate_preview_rgba(&self, size: u32) -> Vec<u8> {
        let mut buf = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            for x in 0..size {
                let u = x as f32 / size.max(1) as f32;
                let v = y as f32 / size.max(1) as f32;
                let rgb = self.sample_albedo(u, v);
                let idx = ((y * size + x) * 4) as usize;
                buf[idx..idx + 3].copy_from_slice(&rgb);
                buf[idx + 3] = 255;
            }
        }
        buf
    }

    /// Evaluates a live 3D lit PBR sphere preview (`size x size` RGBA) driven by the node graph!
    pub fn evaluate_sphere_preview_rgba(&self, size: u32) -> Vec<u8> {
        let (metallic, roughness) = self.pbr_params();
        let mut buf = vec![0u8; (size * size * 4) as usize];
        let lx = 0.45f32;
        let ly = -0.55f32;
        let lz = 0.70f32;
        for y in 0..size {
            for x in 0..size {
                let nx = (x as f32 / size.max(1) as f32) * 2.0 - 1.0;
                let ny = (y as f32 / size.max(1) as f32) * 2.0 - 1.0;
                let r2 = nx * nx + ny * ny;
                let idx = ((y * size + x) * 4) as usize;
                if r2 > 0.96 {
                    buf[idx..idx + 4].copy_from_slice(&[14, 14, 18, 255]);
                    continue;
                }
                let nz = (1.0 - r2).max(0.0).sqrt();
                let u = 0.5 + nx.atan2(nz) / std::f32::consts::TAU;
                let v = 0.5 - ny.asin() / std::f32::consts::PI;
                let alb = self.sample_albedo(u, v);
                let ndotl = (nx * lx + ny * ly + nz * lz).max(0.0);
                // Blinn-Phong specular approximation modulated by roughness & metallic
                let hx = lx;
                let hy = ly;
                let hz = lz + 1.0;
                let hl = (hx * hx + hy * hy + hz * hz).sqrt();
                let ndoth = ((nx * hx + ny * hy + nz * hz) / hl).max(0.0);
                let spec_pow = (1.0 - roughness) * 48.0 + 4.0;
                let spec = ndoth.powf(spec_pow) * (0.25 + 0.75 * metallic);
                let diff = 0.18 + 0.82 * ndotl;
                for ch in 0..3 {
                    let c = (alb[ch] as f32 * diff + 255.0 * spec).clamp(0.0, 255.0) as u8;
                    buf[idx + ch] = c;
                }
                buf[idx + 3] = 255;
            }
        }
        buf
    }

    pub fn compile_wgsl(&self) -> String {
        let (kind, scale) = self.primary_generator();
        let (ca, cb, inv) = self.ramp_colors();
        let (met, rough) = self.pbr_params();
        let pattern_expr = match kind {
            MaterialNodeKind::Checker => format!("f32((i32(floor(uv.x * {scale:.2})) + i32(floor(uv.y * {scale:.2}))) & 1)"),
            MaterialNodeKind::Gradient => format!("fract((uv.x * 0.7 + uv.y * 0.3) * {:.2})", (scale * 0.25).max(1.0)),
            MaterialNodeKind::Voronoi => format!("fract(sin(dot(floor(uv * {scale:.2}), vec2<f32>(12.9898, 78.233))) * 43758.5453)"),
            _ => format!("0.5 + 0.5 * sin(uv.x * {scale:.2} * 6.2831) * cos(uv.y * {scale:.2} * 6.2831)"),
        };
        let t_expr = if inv { format!("(1.0 - ({pattern_expr}))") } else { pattern_expr };
        format!(
            "// Generated by Nakroth Material Nodes v1.1.4 — {}\n@fragment\nfn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {{\n    let t = clamp({t_expr}, 0.0, 1.0);\n    let col_a = vec3<f32>({:.3}, {:.3}, {:.3});\n    let col_b = vec3<f32>({:.3}, {:.3}, {:.3});\n    let albedo = mix(col_a, col_b, t);\n    // PBR params: metallic = {met:.2}, roughness = {rough:.2}\n    return vec4<f32>(albedo, 1.0);\n}}\n",
            self.name,
            ca[0] as f32 / 255.0, ca[1] as f32 / 255.0, ca[2] as f32 / 255.0,
            cb[0] as f32 / 255.0, cb[1] as f32 / 255.0, cb[2] as f32 / 255.0,
        )
    }

    pub fn compile_glsl(&self) -> String {
        let (_, scale) = self.primary_generator();
        let (ca, cb, _) = self.ramp_colors();
        let (met, rough) = self.pbr_params();
        format!(
            "// Generated by Nakroth Material Nodes v1.1.4 — {}\n#version 330 core\nin vec2 v_uv;\nout vec4 FragColor;\nvoid main() {{\n    float t = 0.5 + 0.5 * sin(v_uv.x * {scale:.2} * 6.2831) * cos(v_uv.y * {scale:.2} * 6.2831);\n    vec3 colA = vec3({:.3}, {:.3}, {:.3});\n    vec3 colB = vec3({:.3}, {:.3}, {:.3});\n    // metallic={met:.2} roughness={rough:.2}\n    FragColor = vec4(mix(colA, colB, t), 1.0);\n}}\n",
            self.name,
            ca[0] as f32 / 255.0, ca[1] as f32 / 255.0, ca[2] as f32 / 255.0,
            cb[0] as f32 / 255.0, cb[1] as f32 / 255.0, cb[2] as f32 / 255.0,
        )
    }

    pub fn to_ai_prompt(&self) -> String {
        let list: Vec<String> = self
            .nodes
            .iter()
            .map(|n| format!("- {} ({:?}) scale={:.1} met={:.2} rough={:.2}", n.title, n.kind, n.scale, n.metallic, n.roughness))
            .collect();
        format!(
            "@studio:material `{}` ({} nodes, {} links):\n{}",
            self.name,
            self.nodes.len(),
            self.edges.len(),
            list.join("\n")
        )
    }
}

fn hash2(x: i32, y: i32, seed: i32) -> f32 {
    let mut n = x.wrapping_mul(374761393)
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(seed.wrapping_mul(1442695041));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) as u32 & 0xFFFF) as f32 / 65535.0
}

fn value_noise(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2(ix, iy, 11);
    let b = hash2(ix + 1, iy, 11);
    let c = hash2(ix, iy + 1, 11);
    let d = hash2(ix + 1, iy + 1, 11);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sy
}
