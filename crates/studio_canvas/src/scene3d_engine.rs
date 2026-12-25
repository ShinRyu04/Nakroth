//! Clean-Room Pure-Rust 3D Parametric Mesh, Viewport Rasterizer & UV Texture Paint Engine
//! (Nakroth Creative Studio v1.1.4 — SolidCraft + TextureCraft clean-room architecture).
//! Supports Cube/Sphere/Cylinder/Plane/Torus primitives, G/R/S transforms, orbit/pan/zoom camera,
//! Wireframe/Shaded/Textured modes, UV texture painting, `.obj` & `.gltf` export, and Blender bridge.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Primitive3DKind {
    Cube,
    Sphere,
    Cylinder,
    Plane,
    Torus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransformMode3D {
    Grab,
    Rotate,
    Scale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RenderShading3D {
    Shaded,
    Wireframe,
    Textured,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene3DObject {
    pub id: String,
    pub name: String,
    pub kind: Primitive3DKind,
    pub pos: [f32; 3],
    pub rot_deg: [f32; 3],
    pub scale: [f32; 3],
    pub base_color: [u8; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub segments: u32,
    pub visible: bool,
    /// Optional 32x32 RGBA paintable UV texture map (32 * 32 * 4 = 4096 bytes)
    #[serde(skip)]
    pub uv_texture: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ProjectedTri {
    pub pts: [(f32, f32); 3],
    pub depth: f32,
    pub color: [u8; 3],
    pub obj_idx: usize,
}

#[derive(Debug, Clone)]
pub struct ProjectedLine {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub color: [u8; 3],
}

#[derive(Debug, Clone, Default)]
pub struct ProjectedFrame3D {
    pub grid_lines: Vec<ProjectedLine>,
    pub tris: Vec<ProjectedTri>,
    pub wireframe_edges: Vec<ProjectedLine>,
}

#[derive(Debug, Clone)]
pub struct Scene3DDocument {
    pub name: String,
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    pub camera_dist: f32,
    pub camera_target: [f32; 3],
    pub shading: RenderShading3D,
    pub transform_mode: TransformMode3D,
    pub objects: Vec<Scene3DObject>,
    pub selected_idx: usize,
    pub paint_color: [u8; 3],
}

fn make_default_uv_texture(base: [u8; 3]) -> Vec<u8> {
    let mut buf = vec![0u8; 32 * 32 * 4];
    for y in 0..32 {
        for x in 0..32 {
            let idx = (y * 32 + x) * 4;
            let checker = ((x / 4) + (y / 4)) % 2 == 0;
            let mul = if checker { 1.0 } else { 0.82 };
            buf[idx] = (base[0] as f32 * mul) as u8;
            buf[idx + 1] = (base[1] as f32 * mul) as u8;
            buf[idx + 2] = (base[2] as f32 * mul) as u8;
            buf[idx + 3] = 255;
        }
    }
    buf
}

impl Default for Scene3DDocument {
    fn default() -> Self {
        Self {
            name: "Abyssal Forge 3D Scene".to_string(),
            camera_yaw: 0.68,
            camera_pitch: 0.42,
            camera_dist: 6.2,
            camera_target: [0.0, 0.3, 0.0],
            shading: RenderShading3D::Shaded,
            transform_mode: TransformMode3D::Grab,
            objects: vec![
                Scene3DObject {
                    id: "obj-1".into(),
                    name: "Crimson Core Cube".into(),
                    kind: Primitive3DKind::Cube,
                    pos: [-1.1, 0.55, 0.0],
                    rot_deg: [0.0, 24.0, 0.0],
                    scale: [1.1, 1.1, 1.1],
                    base_color: [225, 29, 72],
                    roughness: 0.35,
                    metallic: 0.65,
                    segments: 16,
                    visible: true,
                    uv_texture: make_default_uv_texture([225, 29, 72]),
                },
                Scene3DObject {
                    id: "obj-2".into(),
                    name: "Amber Sphere".into(),
                    kind: Primitive3DKind::Sphere,
                    pos: [1.2, 0.75, 0.25],
                    rot_deg: [0.0, 0.0, 0.0],
                    scale: [0.85, 0.85, 0.85],
                    base_color: [245, 158, 11],
                    roughness: 0.25,
                    metallic: 0.8,
                    segments: 14,
                    visible: true,
                    uv_texture: make_default_uv_texture([245, 158, 11]),
                },
                Scene3DObject {
                    id: "obj-3".into(),
                    name: "Obsidian Pedestal".into(),
                    kind: Primitive3DKind::Cylinder,
                    pos: [0.0, -0.1, 0.0],
                    rot_deg: [0.0, 0.0, 0.0],
                    scale: [2.4, 0.2, 2.4],
                    base_color: [68, 68, 82],
                    roughness: 0.75,
                    metallic: 0.25,
                    segments: 18,
                    visible: true,
                    uv_texture: make_default_uv_texture([68, 68, 82]),
                },
            ],
            selected_idx: 0,
            paint_color: [245, 158, 11],
        }
    }
}

impl Scene3DDocument {
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.camera_yaw += dx * 0.012;
        self.camera_pitch = (self.camera_pitch + dy * 0.012).clamp(-1.35, 1.35);
    }

    pub fn zoom(&mut self, delta: f32) {
        self.camera_dist = (self.camera_dist + delta).clamp(2.2, 24.0);
    }

    pub fn add_primitive(&mut self, kind: Primitive3DKind) -> String {
        let n = self.objects.len() + 1;
        let id = format!("obj-{n}");
        let color = match n % 4 {
            0 => [225, 29, 72],
            1 => [245, 158, 11],
            2 => [168, 85, 247],
            _ => [16, 185, 129],
        };
        let x_off = ((n as f32 - 1.0) * 0.9 - 1.2).clamp(-3.0, 3.0);
        self.objects.push(Scene3DObject {
            id: id.clone(),
            name: format!("{kind:?} #{n}"),
            kind,
            pos: [x_off, 0.6, 0.0],
            rot_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            base_color: color,
            roughness: 0.4,
            metallic: 0.5,
            segments: 14,
            visible: true,
            uv_texture: make_default_uv_texture(color),
        });
        self.selected_idx = self.objects.len() - 1;
        id
    }

    pub fn nudge_selected(&mut self, axis: usize, delta: f32) {
        let Some(obj) = self.objects.get_mut(self.selected_idx) else {
            return;
        };
        if axis > 2 {
            return;
        }
        match self.transform_mode {
            TransformMode3D::Grab => obj.pos[axis] += delta * 0.25,
            TransformMode3D::Rotate => obj.rot_deg[axis] = (obj.rot_deg[axis] + delta * 15.0) % 360.0,
            TransformMode3D::Scale => obj.scale[axis] = (obj.scale[axis] + delta * 0.15).clamp(0.1, 8.0),
        }
    }

    /// TextureCraft-style UV layer painting directly onto the selected 3D object's 32x32 albedo map.
    pub fn paint_selected_uv(&mut self, u: f32, v: f32) {
        let paint_col = self.paint_color;
        let Some(obj) = self.objects.get_mut(self.selected_idx) else {
            return;
        };
        if obj.uv_texture.len() != 32 * 32 * 4 {
            obj.uv_texture = make_default_uv_texture(obj.base_color);
        }
        let cx = (u.clamp(0.0, 0.999) * 32.0) as i32;
        let cy = (v.clamp(0.0, 0.999) * 32.0) as i32;
        for dy in -2..=2 {
            for dx in -2..=2 {
                let x = cx + dx;
                let y = cy + dy;
                if (0..32).contains(&x) && (0..32).contains(&y) {
                    let idx = (y as usize * 32 + x as usize) * 4;
                    obj.uv_texture[idx..idx + 3].copy_from_slice(&paint_col);
                    obj.uv_texture[idx + 3] = 255;
                }
            }
        }
    }

    pub fn build_mesh(obj: &Scene3DObject) -> (Vec<[f32; 3]>, Vec<[usize; 3]>) {
        let (mut verts, faces) = match obj.kind {
            Primitive3DKind::Cube => cube_mesh(),
            Primitive3DKind::Plane => plane_mesh(),
            Primitive3DKind::Sphere => sphere_mesh(obj.segments.clamp(6, 20) as usize),
            Primitive3DKind::Cylinder => cylinder_mesh(obj.segments.clamp(6, 24) as usize),
            Primitive3DKind::Torus => torus_mesh(obj.segments.clamp(8, 20) as usize),
        };
        let rx = obj.rot_deg[0].to_radians();
        let ry = obj.rot_deg[1].to_radians();
        let rz = obj.rot_deg[2].to_radians();
        let (sx, cx) = rx.sin_cos();
        let (sy, cy) = ry.sin_cos();
        let (sz, cz) = rz.sin_cos();
        for v in &mut verts {
            let mut x = v[0] * obj.scale[0];
            let mut y = v[1] * obj.scale[1];
            let mut z = v[2] * obj.scale[2];
            // Rotate X
            let y1 = y * cx - z * sx;
            let z1 = y * sx + z * cx;
            y = y1;
            z = z1;
            // Rotate Y
            let x2 = x * cy + z * sy;
            let z2 = -x * sy + z * cy;
            x = x2;
            z = z2;
            // Rotate Z
            let x3 = x * cz - y * sz;
            let y3 = x * sz + y * cz;
            *v = [x3 + obj.pos[0], y3 + obj.pos[1], z + obj.pos[2]];
        }
        (verts, faces)
    }

    pub fn project_scene(&self, view_w: f32, view_h: f32) -> ProjectedFrame3D {
        let mut frame = ProjectedFrame3D::default();
        let cam_pos = [
            self.camera_target[0] + self.camera_dist * self.camera_pitch.cos() * self.camera_yaw.sin(),
            self.camera_target[1] + self.camera_dist * self.camera_pitch.sin(),
            self.camera_target[2] + self.camera_dist * self.camera_pitch.cos() * self.camera_yaw.cos(),
        ];
        let fwd = normalize(sub(self.camera_target, cam_pos));
        let right = normalize(cross(fwd, [0.0, 1.0, 0.0]));
        let up = cross(right, fwd);
        let focal = view_w.min(view_h) * 0.92;
        let hw = view_w * 0.5;
        let hh = view_h * 0.5;

        let project = |p: [f32; 3]| -> Option<(f32, f32, f32)> {
            let rel = sub(p, cam_pos);
            let cz = dot(rel, fwd);
            if cz < 0.15 {
                return None;
            }
            let cx = dot(rel, right);
            let cy = dot(rel, up);
            let sx = hw + (cx / cz) * focal;
            let sy = hh - (cy / cz) * focal;
            Some((sx, sy, cz))
        };

        // Floor grid (-4..4)
        for i in -4..=4 {
            let fi = i as f32;
            if let (Some((x0, y0, _)), Some((x1, y1, _))) =
                (project([fi, 0.0, -4.0]), project([fi, 0.0, 4.0]))
            {
                let col = if i == 0 { [160, 42, 68] } else { [42, 42, 54] };
                frame.grid_lines.push(ProjectedLine { a: (x0, y0), b: (x1, y1), color: col });
            }
            if let (Some((x0, y0, _)), Some((x1, y1, _))) =
                (project([-4.0, 0.0, fi]), project([4.0, 0.0, fi]))
            {
                let col = if i == 0 { [180, 118, 32] } else { [42, 42, 54] };
                frame.grid_lines.push(ProjectedLine { a: (x0, y0), b: (x1, y1), color: col });
            }
        }

        let light_dir = normalize([0.45, 0.82, 0.55]);
        for (obj_idx, obj) in self.objects.iter().enumerate() {
            if !obj.visible {
                continue;
            }
            let (verts, faces) = Self::build_mesh(obj);
            let proj_v: Vec<Option<(f32, f32, f32)>> = verts.iter().map(|&v| project(v)).collect();
            for (fi, f) in faces.iter().enumerate() {
                let (Some(p0), Some(p1), Some(p2)) = (proj_v[f[0]], proj_v[f[1]], proj_v[f[2]]) else {
                    continue;
                };
                let v0 = verts[f[0]];
                let v1 = verts[f[1]];
                let v2 = verts[f[2]];
                let normal = normalize(cross(sub(v1, v0), sub(v2, v0)));
                let ndotl = dot(normal, light_dir).abs();
                let intensity = (0.28 + 0.72 * ndotl * (1.0 - obj.roughness * 0.25)).clamp(0.15, 1.0);
                let base_rgb = if self.shading == RenderShading3D::Textured && obj.uv_texture.len() == 32 * 32 * 4 {
                    let tx = (fi * 5) % 32;
                    let ty = (fi * 3) % 32;
                    let idx = (ty * 32 + tx) * 4;
                    [obj.uv_texture[idx], obj.uv_texture[idx + 1], obj.uv_texture[idx + 2]]
                } else {
                    obj.base_color
                };
                let lit = [
                    (base_rgb[0] as f32 * intensity) as u8,
                    (base_rgb[1] as f32 * intensity) as u8,
                    (base_rgb[2] as f32 * intensity) as u8,
                ];
                let depth = (p0.2 + p1.2 + p2.2) / 3.0;
                if self.shading == RenderShading3D::Wireframe || obj_idx == self.selected_idx {
                    let ecol = if obj_idx == self.selected_idx { [245, 158, 11] } else { base_rgb };
                    frame.wireframe_edges.push(ProjectedLine { a: (p0.0, p0.1), b: (p1.0, p1.1), color: ecol });
                    frame.wireframe_edges.push(ProjectedLine { a: (p1.0, p1.1), b: (p2.0, p2.1), color: ecol });
                    frame.wireframe_edges.push(ProjectedLine { a: (p2.0, p2.1), b: (p0.0, p0.1), color: ecol });
                }
                if self.shading != RenderShading3D::Wireframe {
                    frame.tris.push(ProjectedTri {
                        pts: [(p0.0, p0.1), (p1.0, p1.1), (p2.0, p2.1)],
                        depth,
                        color: lit,
                        obj_idx,
                    });
                }
            }
        }
        // Painter's algorithm: farthest triangles first
        frame.tris.sort_by(|a, b| b.depth.partial_cmp(&a.depth).unwrap_or(std::cmp::Ordering::Equal));
        frame
    }

    pub fn export_obj(&self) -> String {
        let mut out = format!("# Nakroth 3D Studio Export — {}\n", self.name);
        let mut v_offset = 1usize;
        for obj in &self.objects {
            if !obj.visible {
                continue;
            }
            out.push_str(&format!("o {}\n", obj.name.replace(' ', "_")));
            let (verts, faces) = Self::build_mesh(obj);
            for v in &verts {
                out.push_str(&format!("v {:.4} {:.4} {:.4}\n", v[0], v[1], v[2]));
            }
            for f in &faces {
                out.push_str(&format!(
                    "f {} {} {}\n",
                    f[0] + v_offset,
                    f[1] + v_offset,
                    f[2] + v_offset
                ));
            }
            v_offset += verts.len();
        }
        out
    }

    pub fn export_obj_file(&self, path: &Path) -> Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(path, self.export_obj())?;
        Ok(())
    }

    pub fn export_gltf_json(&self) -> String {
        let nodes: Vec<serde_json::Value> = self
            .objects
            .iter()
            .filter(|o| o.visible)
            .map(|o| {
                serde_json::json!({
                    "name": o.name,
                    "translation": o.pos,
                    "scale": o.scale,
                    "extras": {
                        "primitive": format!("{:?}", o.kind),
                        "rotation_deg": o.rot_deg,
                        "base_color_rgb": o.base_color,
                        "roughness": o.roughness,
                        "metallic": o.metallic,
                    }
                })
            })
            .collect();
        serde_json::to_string_pretty(&serde_json::json!({
            "asset": { "version": "2.0", "generator": "Nakroth 3D Studio v1.1.4" },
            "scene": 0,
            "scenes": [{ "name": self.name, "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
            "nodes": nodes
        }))
        .unwrap_or_else(|_| "{}".into())
    }

    pub fn generate_blender_bridge_script(&self, obj_path: &Path) -> String {
        let escaped = obj_path.to_string_lossy().replace('\\', "/");
        format!(
            "import bpy\nbpy.ops.wm.obj_import(filepath=\"{escaped}\")\nprint(\"Nakroth 3D scene imported into Blender!\")\n"
        )
    }

    pub fn to_ai_prompt(&self) -> String {
        let items: Vec<String> = self
            .objects
            .iter()
            .map(|o| {
                format!(
                    "- {} ({:?}) pos={:?} rot={:?} scale={:?} rgb={:?}",
                    o.name, o.kind, o.pos, o.rot_deg, o.scale, o.base_color
                )
            })
            .collect();
        format!(
            "@studio:3d `{}` ({} objects, shading={:?}):\n{}",
            self.name,
            self.objects.len(),
            self.shading,
            items.join("\n")
        )
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn cube_mesh() -> (Vec<[f32; 3]>, Vec<[usize; 3]>) {
    let v = vec![
        [-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5],
        [-0.5, -0.5, 0.5],  [0.5, -0.5, 0.5],  [0.5, 0.5, 0.5],  [-0.5, 0.5, 0.5],
    ];
    let f = vec![
        [0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7],
        [0, 1, 5], [0, 5, 4], [2, 3, 7], [2, 7, 6],
        [0, 4, 7], [0, 7, 3], [1, 2, 6], [1, 6, 5],
    ];
    (v, f)
}

fn plane_mesh() -> (Vec<[f32; 3]>, Vec<[usize; 3]>) {
    (
        vec![[-0.8, 0.0, -0.8], [0.8, 0.0, -0.8], [0.8, 0.0, 0.8], [-0.8, 0.0, 0.8]],
        vec![[0, 1, 2], [0, 2, 3]],
    )
}

fn sphere_mesh(segs: usize) -> (Vec<[f32; 3]>, Vec<[usize; 3]>) {
    let rings = (segs / 2).max(5);
    let mut v = Vec::new();
    let mut f = Vec::new();
    for r in 0..=rings {
        let phi = std::f32::consts::PI * (r as f32 / rings as f32);
        for s in 0..segs {
            let theta = std::f32::consts::TAU * (s as f32 / segs as f32);
            v.push([
                0.55 * phi.sin() * theta.cos(),
                0.55 * phi.cos(),
                0.55 * phi.sin() * theta.sin(),
            ]);
        }
    }
    for r in 0..rings {
        for s in 0..segs {
            let next_s = (s + 1) % segs;
            let a = r * segs + s;
            let b = r * segs + next_s;
            let c = (r + 1) * segs + s;
            let d = (r + 1) * segs + next_s;
            f.push([a, c, b]);
            f.push([b, c, d]);
        }
    }
    (v, f)
}

fn cylinder_mesh(segs: usize) -> (Vec<[f32; 3]>, Vec<[usize; 3]>) {
    let mut v = vec![[0.0, 0.5, 0.0], [0.0, -0.5, 0.0]];
    for s in 0..segs {
        let a = std::f32::consts::TAU * (s as f32 / segs as f32);
        v.push([0.5 * a.cos(), 0.5, 0.5 * a.sin()]);
        v.push([0.5 * a.cos(), -0.5, 0.5 * a.sin()]);
    }
    let mut f = Vec::new();
    for s in 0..segs {
        let ns = (s + 1) % segs;
        let t0 = 2 + s * 2;
        let b0 = t0 + 1;
        let t1 = 2 + ns * 2;
        let b1 = t1 + 1;
        f.push([0, t1, t0]);
        f.push([1, b0, b1]);
        f.push([t0, b0, t1]);
        f.push([t1, b0, b1]);
    }
    (v, f)
}

fn torus_mesh(segs: usize) -> (Vec<[f32; 3]>, Vec<[usize; 3]>) {
    let tube = (segs / 2).max(6);
    let r_maj = 0.55;
    let r_min = 0.2;
    let mut v = Vec::new();
    let mut f = Vec::new();
    for i in 0..segs {
        let u = std::f32::consts::TAU * (i as f32 / segs as f32);
        for j in 0..tube {
            let w = std::f32::consts::TAU * (j as f32 / tube as f32);
            let x = (r_maj + r_min * w.cos()) * u.cos();
            let y = r_min * w.sin();
            let z = (r_maj + r_min * w.cos()) * u.sin();
            v.push([x, y, z]);
        }
    }
    for i in 0..segs {
        let ni = (i + 1) % segs;
        for j in 0..tube {
            let nj = (j + 1) % tube;
            let a = i * tube + j;
            let b = ni * tube + j;
            let c = ni * tube + nj;
            let d = i * tube + nj;
            f.push([a, b, c]);
            f.push([a, c, d]);
        }
    }
    (v, f)
}
