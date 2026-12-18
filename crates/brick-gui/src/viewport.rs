use brick_core::{FitZone, TaggedMesh};
use egui::{Color32, ColorImage, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use glam::{Mat3, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    FitZones,
    PartColor,
    PlateLayout,
    Instructions,
}

#[derive(Debug, Clone)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: 0.65,
            pitch: 0.55,
            zoom: 1.0,
        }
    }
}

/// Interactive 3D mesh viewport using a pixel-exact CPU Z-buffer with smooth
/// crease-aware Gouraud shading uploaded as an `egui::TextureHandle`.
#[allow(clippy::too_many_arguments)]
pub fn draw_mesh_viewport(
    ui: &mut Ui,
    rect: Rect,
    mesh: &TaggedMesh,
    part_rgb: [f32; 3],
    mode: ViewMode,
    cam: &mut OrbitCamera,
    tex_cache: &mut Option<TextureHandle>,
    empty_hint: &str,
) {
    let response = ui.allocate_rect(rect, Sense::drag());
    if response.dragged() {
        let delta = response.drag_delta();
        cam.yaw += delta.x * 0.01;
        cam.pitch = (cam.pitch + delta.y * 0.01).clamp(-1.48, 1.48);
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.0 {
            cam.zoom = (cam.zoom * (1.0 + scroll * 0.0015)).clamp(0.25, 6.0);
        }
    }
    if response.double_clicked() {
        *cam = OrbitCamera::default();
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, Color32::from_rgb(20, 23, 30));

    if mesh.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            empty_hint,
            egui::FontId::proportional(15.0),
            Color32::from_gray(180),
        );
        return;
    }

    let w = (rect.width().round() as usize).clamp(160, 1280);
    let h = (rect.height().round() as usize).clamp(160, 960);

    let bg = Color32::from_rgb(20, 23, 30);
    let mut pixels = vec![bg; w * h];
    let mut zbuf = vec![f32::NEG_INFINITY; w * h];

    let (min, max) = mesh.bounds();
    let center = (min + max) * 0.5;
    let radius = ((max - min).length() * 0.5).max(1.0);
    let scale = (w.min(h) as f32 * 0.38 / radius) * cam.zoom;

    let rot_z = Mat3::from_rotation_z(cam.yaw);
    let rot_x = Mat3::from_rotation_x(cam.pitch - std::f32::consts::FRAC_PI_2);
    let view_rot = rot_x * rot_z;

    // Precompute transformed vertices and smooth vertex normals (for curved studs/cylinders)
    let mut t_verts = Vec::with_capacity(mesh.vertices.len());
    for &v in &mesh.vertices {
        t_verts.push(view_rot * (v - center));
    }

    let mut vert_normals = vec![Vec3::ZERO; t_verts.len()];
    let mut face_normals = Vec::with_capacity(mesh.triangles.len());
    for tri in &mesh.triangles {
        let a = t_verts[tri.indices[0] as usize];
        let b = t_verts[tri.indices[1] as usize];
        let c = t_verts[tri.indices[2] as usize];
        let n = (b - a).cross(c - a);
        let len = n.length();
        let unit = if len > 1e-8 { n / len } else { Vec3::Z };
        face_normals.push(unit);
        for &idx in &tri.indices {
            vert_normals[idx as usize] += n;
        }
    }
    for vn in &mut vert_normals {
        let len = vn.length();
        if len > 1e-8 {
            *vn /= len;
        } else {
            *vn = Vec3::Z;
        }
    }

    let key_light = Vec3::new(0.45, 0.55, 0.70).normalize();
    let fill_light = Vec3::new(-0.60, -0.25, 0.55).normalize();
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    // Crease angle cosine (~38 deg): smooths curved studs/tubes while keeping 90-deg walls crisp
    let crease_cos = 0.78_f32;

    for (ti, tri) in mesh.triangles.iter().enumerate() {
        let [i0, i1, i2] = tri.indices;
        let a = t_verts[i0 as usize];
        let b = t_verts[i1 as usize];
        let c = t_verts[i2 as usize];
        let fn_raw = face_normals[ti];

        let shade_for = |v_idx: u32| -> f32 {
            let vn = vert_normals[v_idx as usize];
            let mut n = if vn.dot(fn_raw) >= crease_cos { vn } else { fn_raw };
            if n.z < 0.0 {
                n = -n;
            }
            let key = n.dot(key_light).max(0.0);
            let fill = n.dot(fill_light).max(0.0);
            let spec = n.z.max(0.0).powi(16) * 0.12;
            (0.26 + 0.58 * key + 0.18 * fill + spec).min(1.05)
        };

        let s0 = shade_for(i0);
        let s1 = shade_for(i1);
        let s2 = shade_for(i2);

        let base_rgb = match mode {
            ViewMode::FitZones => tri.zone.debug_rgb(),
            ViewMode::PartColor | ViewMode::PlateLayout | ViewMode::Instructions => part_rgb,
        };

        let sx0 = cx + a.x * scale;
        let sy0 = cy - a.y * scale;
        let sx1 = cx + b.x * scale;
        let sy1 = cy - b.y * scale;
        let sx2 = cx + c.x * scale;
        let sy2 = cy - c.y * scale;

        rasterize_gouraud_triangle(
            w,
            h,
            (sx0, sy0, a.z, s0),
            (sx1, sy1, b.z, s1),
            (sx2, sy2, c.z, s2),
            base_rgb,
            &mut pixels,
            &mut zbuf,
        );
    }

    let image = ColorImage {
        size: [w, h],
        pixels,
    };
    let tex = match tex_cache {
        Some(handle) => {
            handle.set(image, TextureOptions::LINEAR);
            handle.id()
        }
        None => {
            let handle =
                ui.ctx()
                    .load_texture("brick_viewport_zbuf", image, TextureOptions::LINEAR);
            let id = handle.id();
            *tex_cache = Some(handle);
            id
        }
    };

    painter.image(
        tex,
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    painter.text(
        rect.left_bottom() + Vec2::new(10.0, -10.0),
        egui::Align2::LEFT_BOTTOM,
        "Drag to orbit | Scroll to zoom | Double-click to reset",
        egui::FontId::proportional(11.5),
        Color32::from_gray(165),
    );
}

#[allow(clippy::too_many_arguments)]
fn rasterize_gouraud_triangle(
    w: usize,
    h: usize,
    v0: (f32, f32, f32, f32),
    v1: (f32, f32, f32, f32),
    v2: (f32, f32, f32, f32),
    base_rgb: [f32; 3],
    pixels: &mut [Color32],
    zbuf: &mut [f32],
) {
    let min_x = v0.0.min(v1.0).min(v2.0).floor().max(0.0) as i32;
    let max_x = v0.0.max(v1.0).max(v2.0).ceil().min((w - 1) as f32) as i32;
    let min_y = v0.1.min(v1.1).min(v2.1).floor().max(0.0) as i32;
    let max_y = v0.1.max(v1.1).max(v2.1).ceil().min((h - 1) as f32) as i32;
    if min_x > max_x || min_y > max_y {
        return;
    }

    let area = edge_fn(v0.0, v0.1, v1.0, v1.1, v2.0, v2.1);
    if area.abs() < 1e-4 {
        return;
    }
    let inv_area = 1.0 / area;
    let r_base = base_rgb[0] * 255.0;
    let g_base = base_rgb[1] * 255.0;
    let b_base = base_rgb[2] * 255.0;

    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = y as usize * w;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = edge_fn(v1.0, v1.1, v2.0, v2.1, px, py) * inv_area;
            let w1 = edge_fn(v2.0, v2.1, v0.0, v0.1, px, py) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                let z = w0 * v0.2 + w1 * v1.2 + w2 * v2.2;
                let idx = row + x as usize;
                if z > zbuf[idx] {
                    zbuf[idx] = z;
                    let shade = w0 * v0.3 + w1 * v1.3 + w2 * v2.3;
                    pixels[idx] = Color32::from_rgb(
                        (r_base * shade).clamp(0.0, 255.0) as u8,
                        (g_base * shade).clamp(0.0, 255.0) as u8,
                        (b_base * shade).clamp(0.0, 255.0) as u8,
                    );
                }
            }
        }
    }
}

#[inline]
fn edge_fn(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (px - ax) * (by - ay) - (py - ay) * (bx - ax)
}

/// Interactive 2D top-down visualizer for a Snapmaker U1 270×270 mm build plate,
/// showing each packed part and its Toolhead T1..T4 assignment.
pub fn draw_plate_layout(
    ui: &mut Ui,
    rect: Rect,
    plate: Option<&brick_pack::BuildPlate>,
    printer: &brick_core::PrinterProfile,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, Color32::from_rgb(20, 23, 30));

    let pad = 32.0;
    let avail = (rect.width() - pad * 2.0)
        .min(rect.height() - pad * 2.0)
        .max(40.0);
    let bed_rect = Rect::from_center_size(rect.center(), Vec2::splat(avail));

    painter.rect_filled(bed_rect, 4.0, Color32::from_rgb(36, 41, 52));
    painter.rect_stroke(
        bed_rect,
        4.0,
        Stroke::new(1.5_f32, Color32::from_rgb(100, 125, 165)),
    );

    let mm_to_px = avail / printer.bed_width_mm;
    let grid_step_mm = 27.0;
    for i in 1..10 {
        let off = i as f32 * grid_step_mm * mm_to_px;
        let grid_c = Color32::from_rgba_unmultiplied(255, 255, 255, 24);
        painter.line_segment(
            [
                Pos2::new(bed_rect.left() + off, bed_rect.top()),
                Pos2::new(bed_rect.left() + off, bed_rect.bottom()),
            ],
            Stroke::new(1.0_f32, grid_c),
        );
        painter.line_segment(
            [
                Pos2::new(bed_rect.left(), bed_rect.top() + off),
                Pos2::new(bed_rect.right(), bed_rect.top() + off),
            ],
            Stroke::new(1.0_f32, grid_c),
        );
    }

    let Some(plate) = plate else {
        painter.text(
            bed_rect.center(),
            egui::Align2::CENTER_CENTER,
            "No printable 3D parts packed yet.\nClick 'Download LDraw Library' in the top bar to unlock 20,000+ parts.",
            egui::FontId::proportional(14.0),
            Color32::from_gray(190),
        );
        return;
    };

    for inst in &plate.instances {
        let local_x = inst.x_mm - printer.bed_origin_x_mm;
        let local_y = inst.y_mm - printer.bed_origin_y_mm;
        let px = bed_rect.left() + local_x * mm_to_px;
        let py = bed_rect.bottom() - local_y * mm_to_px;
        let w = (inst.footprint_x_mm * mm_to_px).max(6.0);
        let h = (inst.footprint_y_mm * mm_to_px).max(6.0);
        let r = Rect::from_center_size(Pos2::new(px, py), Vec2::new(w, h));

        let rgb = inst.color.rgb_f32();
        let fill = Color32::from_rgb(
            (rgb[0] * 255.0) as u8,
            (rgb[1] * 255.0) as u8,
            (rgb[2] * 255.0) as u8,
        );
        painter.rect_filled(r, 2.0, fill);
        painter.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::from_gray(230)));
        if w > 18.0 && h > 12.0 {
            let luma = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
            let text_c = if luma > 0.55 {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            painter.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                format!("T{}", inst.toolhead),
                egui::FontId::proportional(10.0),
                text_c,
            );
        }
    }

    painter.text(
        bed_rect.left_top() + Vec2::new(6.0, -16.0),
        egui::Align2::LEFT_CENTER,
        format!(
            "{} — {:.0}×{:.0} mm Snapmaker U1 Bed ({} parts)",
            plate.name,
            printer.bed_width_mm,
            printer.bed_depth_mm,
            plate.instances.len()
        ),
        egui::FontId::proportional(12.0),
        Color32::from_gray(210),
    );
}

pub fn zone_color32(zone: FitZone) -> Color32 {
    let [r, g, b] = zone.debug_rgb();
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}
