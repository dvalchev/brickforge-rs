use std::fs::File;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use brick_core::TaggedMesh;
use brick_pack::PackedProject;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Writes a single mesh as a standard binary `.stl` file.
pub fn export_stl_file(mesh: &TaggedMesh, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = File::create(path)
        .with_context(|| format!("Failed to create STL file {}", path.display()))?;
    write_binary_stl(mesh, &mut file)
}

pub fn write_binary_stl<W: Write>(mesh: &TaggedMesh, writer: &mut W) -> Result<()> {
    let mut header = [0u8; 80];
    let tag = b"BrickForge-RS Snapmaker U1 Fit-Compensated STL";
    header[..tag.len()].copy_from_slice(tag);
    writer.write_all(&header)?;

    let tri_count = mesh.triangles.len() as u32;
    writer.write_all(&tri_count.to_le_bytes())?;

    for tri in &mesh.triangles {
        let a = mesh.vertices[tri.indices[0] as usize];
        let b = mesh.vertices[tri.indices[1] as usize];
        let c = mesh.vertices[tri.indices[2] as usize];
        let cross = (b - a).cross(c - a);
        let n = if cross.length_squared() > 1e-12 {
            cross.normalize()
        } else {
            glam::Vec3::Z
        };

        for v in [n, a, b, c] {
            writer.write_all(&v.x.to_le_bytes())?;
            writer.write_all(&v.y.to_le_bytes())?;
            writer.write_all(&v.z.to_le_bytes())?;
        }
        writer.write_all(&0u16.to_le_bytes())?;
    }
    Ok(())
}

/// Exports all plates and parts of a packed project as an organized `.zip` of binary `.stl` files
/// plus a `manifest.txt` listing Snapmaker U1 toolhead assignments.
pub fn export_stl_zip(project: &PackedProject, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = File::create(path)
        .with_context(|| format!("Failed to create STL zip {}", path.display()))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut manifest = format!(
        "BrickForge-RS Export Manifest\nProject: {}\nPrinter: {}\nTotal Parts: {}\nPlates: {}\n\n",
        project.title,
        project.printer.display_name,
        project.total_parts,
        project.plates.len()
    );

    for plate in &project.plates {
        manifest.push_str(&format!("=== {} ===\n", plate.name));
        for th in &plate.toolheads {
            manifest.push_str(&format!(
                "  Toolhead T{} (Filament {}): {} ({}) - {} parts\n",
                th.toolhead,
                th.extruder,
                th.color.name,
                th.color.hex_with_hash(),
                th.part_count
            ));
        }

        // Count quantities per (mesh_index, toolhead) on this plate
        let mut counts: std::collections::BTreeMap<(usize, usize), usize> =
            std::collections::BTreeMap::new();
        for inst in &plate.instances {
            *counts.entry((inst.mesh_index, inst.toolhead)).or_insert(0) += 1;
        }

        for ((mesh_idx, toolhead), qty) in counts {
            let (label, color, mesh) = &project.meshes[mesh_idx];
            let entry_name = format!(
                "plate_{:02}/T{}_{}/{}_x{}.stl",
                plate.plate_index,
                toolhead,
                sanitize(&color.name),
                sanitize(label),
                qty
            );
            zip.start_file(&entry_name, opts)?;
            write_binary_stl(mesh, &mut zip)?;
        }
        manifest.push('\n');
    }

    zip.start_file("manifest.txt", opts)?;
    zip.write_all(manifest.as_bytes())?;
    zip.finish()?;
    Ok(())
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' })
        .collect()
}
