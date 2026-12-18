use std::fs::File;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use brick_pack::PackedProject;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Exports a multi-plate, 4-toolhead `.3mf` project tailored for **Snapmaker Orca**
/// (and OrcaSlicer).
///
/// Key Snapmaker U1 design details:
/// - Writes valid 3MF Core 1.2 geometry (`3D/3dmodel.model`) in millimeters.
/// - Emits `Metadata/model_settings.config` with 1-indexed `extruder` (`1..=4`)
///   mappings and `<plate>` groupings so Snapmaker Orca maps colors directly to
///   the U1's 4 independent SnapSwap toolheads.
/// - Intentionally omits destructive machine G-code overrides so opening the `.3mf`
///   preserves the user's calibrated Snapmaker U1 profile in Snapmaker Orca.
pub fn export_snapmaker_u1_3mf(project: &PackedProject, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = File::create(path)
        .with_context(|| format!("Failed to create 3MF file {}", path.display()))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    // 1. [Content_Types].xml
    zip.start_file("[Content_Types].xml", opts)?;
    zip.write_all(CONTENT_TYPES_XML.as_bytes())?;

    // 2. _rels/.rels
    zip.start_file("_rels/.rels", opts)?;
    zip.write_all(ROOT_RELS_XML.as_bytes())?;

    // 3. 3D/3dmodel.model + Metadata/model_settings.config
    let mut model_xml = String::with_capacity(64 * 1024);
    model_xml.push_str(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:BambuStudio="http://schemas.bambulab.com/package/2021">
  <metadata name="Application">BrickForge-RS</metadata>
  <metadata name="BambuStudio:3mfVersion">1</metadata>
  <metadata name="Title">"#,
    );
    model_xml.push_str(&xml_escape(&project.title));
    model_xml.push_str(
        r#"</metadata>
  <metadata name="Designer">BrickForge-RS (Snapmaker U1 Educational)</metadata>
  <resources>
"#,
    );

    // Emit each unique mesh as an <object id="1..N">
    for (idx, (name, _color, mesh)) in project.meshes.iter().enumerate() {
        let obj_id = idx + 1;
        model_xml.push_str(&format!(
            "    <object id=\"{}\" name=\"{}\" type=\"model\">\n      <mesh>\n        <vertices>\n",
            obj_id,
            xml_escape(name)
        ));
        for v in &mesh.vertices {
            model_xml.push_str(&format!(
                "          <vertex x=\"{:.4}\" y=\"{:.4}\" z=\"{:.4}\" />\n",
                v.x, v.y, v.z
            ));
        }
        model_xml.push_str("        </vertices>\n        <triangles>\n");
        for tri in &mesh.triangles {
            model_xml.push_str(&format!(
                "          <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\" />\n",
                tri.indices[0], tri.indices[1], tri.indices[2]
            ));
        }
        model_xml.push_str("        </triangles>\n      </mesh>\n    </object>\n");
    }
    model_xml.push_str("  </resources>\n  <build>\n");

    // Track per-object extruder assignment and per-plate instances for Metadata/model_settings.config
    let mut object_extruder: Vec<usize> = vec![1; project.meshes.len()];
    let mut model_settings = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n");
    let mut plates_xml = String::new();
    let mut instance_counters: Vec<usize> = vec![0; project.meshes.len()];

    // OrcaSlicer / Snapmaker Orca lays out multi-plate grids in 4 columns per row
    // with 1.2x bed stride (+X across columns, -Y down rows).
    let plate_stride_x = project.printer.bed_width_mm * 1.2;
    let plate_stride_y = project.printer.bed_depth_mm * 1.2;

    for (p_idx, plate) in project.plates.iter().enumerate() {
        let col = (p_idx % 4) as f32;
        let row = (p_idx / 4) as f32;
        let x_offset = col * plate_stride_x;
        let y_offset = -row * plate_stride_y;
        plates_xml.push_str("  <plate>\n");
        plates_xml.push_str(&format!(
            "    <metadata key=\"plater_id\" value=\"{}\"/>\n",
            plate.plate_index
        ));
        plates_xml.push_str(&format!(
            "    <metadata key=\"plater_name\" value=\"{}\"/>\n",
            xml_escape(&plate.name)
        ));
        plates_xml.push_str("    <metadata key=\"locked\" value=\"false\"/>\n");

        for inst in &plate.instances {
            let obj_id = inst.mesh_index + 1;
            object_extruder[inst.mesh_index] = inst.extruder;
            let inst_id = instance_counters[inst.mesh_index];
            instance_counters[inst.mesh_index] += 1;

            let tx = inst.x_mm + x_offset;
            let ty = inst.y_mm + y_offset;
            let tz = 0.0_f32;
            let transform = if inst.rotated_90 {
                // 90 deg rotation around Z: [0 1 0, -1 0 0, 0 0 1, tx ty tz]
                format!("0 1 0 -1 0 0 0 0 1 {:.4} {:.4} {:.4}", tx, ty, tz)
            } else {
                format!("1 0 0 0 1 0 0 0 1 {:.4} {:.4} {:.4}", tx, ty, tz)
            };

            model_xml.push_str(&format!(
                "    <item objectid=\"{}\" transform=\"{}\" printable=\"1\" />\n",
                obj_id, transform
            ));

            plates_xml.push_str("    <model_instance>\n");
            plates_xml.push_str(&format!(
                "      <metadata key=\"object_id\" value=\"{}\"/>\n",
                obj_id
            ));
            plates_xml.push_str(&format!(
                "      <metadata key=\"instance_id\" value=\"{}\"/>\n",
                inst_id
            ));
            plates_xml.push_str(&format!(
                "      <metadata key=\"identify_id\" value=\"{}\"/>\n",
                obj_id * 1000 + inst_id
            ));
            plates_xml.push_str("    </model_instance>\n");
        }

        plates_xml.push_str("  </plate>\n");
    }

    model_xml.push_str("  </build>\n</model>\n");

    for (idx, (name, _color, _mesh)) in project.meshes.iter().enumerate() {
        let obj_id = idx + 1;
        let extruder = object_extruder[idx];
        model_settings.push_str(&format!("  <object id=\"{}\">\n", obj_id));
        model_settings.push_str(&format!(
            "    <metadata key=\"name\" value=\"{}\"/>\n",
            xml_escape(name)
        ));
        model_settings.push_str(&format!(
            "    <metadata key=\"extruder\" value=\"{}\"/>\n",
            extruder
        ));
        model_settings.push_str("  </object>\n");
    }
    model_settings.push_str(&plates_xml);
    model_settings.push_str("</config>\n");

    zip.start_file("3D/3dmodel.model", opts)?;
    zip.write_all(model_xml.as_bytes())?;

    zip.start_file("Metadata/model_settings.config", opts)?;
    zip.write_all(model_settings.as_bytes())?;

    // Note: Intentionally omit `Metadata/project_settings.config` so Snapmaker Orca
    // keeps the user's real `Snapmaker U1 (0.4 nozzle)` machine & filament presets intact
    // instead of replacing them with a partial custom preset or triggering G92 E0 errors.

    zip.finish()?;
    Ok(())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

const CONTENT_TYPES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml" />
  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml" />
  <Default Extension="config" ContentType="text/xml" />
</Types>
"#;

const ROOT_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Target="/3D/3dmodel.model" Id="rel-1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" />
</Relationships>
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::{BrickColor, ColorPackingMode, FitZone, PrinterProfile, TaggedMesh, Triangle};
    use brick_pack::{pack_project, PackablePart};
    use glam::Vec3;
    use std::io::Read;

    #[test]
    fn generates_valid_snapmaker_u1_3mf_archive() {
        let mesh = TaggedMesh {
            vertices: vec![
                Vec3::new(-4.0, -4.0, 0.0),
                Vec3::new(4.0, -4.0, 0.0),
                Vec3::new(4.0, 4.0, 9.6),
            ],
            triangles: vec![Triangle {
                indices: [0, 1, 2],
                zone: FitZone::Stud,
            }],
        };
        let parts = vec![PackablePart {
            part_num: "3005".into(),
            part_name: "Brick 1 x 1".into(),
            ldraw_id: "3005".into(),
            color: BrickColor {
                id: 4,
                name: "Red".into(),
                rgb: "C91A09".into(),
                is_trans: false,
            },
            quantity: 2,
            mesh,
        }];
        let project = pack_project(
            "Unit Test 3MF",
            &parts,
            &PrinterProfile::snapmaker_u1_04(),
            ColorPackingMode::MultiToolhead,
        );

        let out = std::env::temp_dir().join("brickforge_test_u1.3mf");
        export_snapmaker_u1_3mf(&project, &out).unwrap();

        let file = File::open(&out).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut model_xml = String::new();
        archive
            .by_name("3D/3dmodel.model")
            .unwrap()
            .read_to_string(&mut model_xml)
            .unwrap();
        assert!(model_xml.contains("<object id=\"1\""));
        assert!(model_xml.contains("<item objectid=\"1\""));

        let mut cfg_xml = String::new();
        archive
            .by_name("Metadata/model_settings.config")
            .unwrap()
            .read_to_string(&mut cfg_xml)
            .unwrap();
        assert!(cfg_xml.contains("key=\"extruder\" value=\"1\""));
        assert!(cfg_xml.contains("key=\"plater_id\" value=\"1\""));

        let _ = std::fs::remove_file(&out);
    }
}
