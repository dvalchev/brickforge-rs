use std::fs::File;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use brick_pack::PackedProject;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Computes OrcaSlicer / Snapmaker Orca's exact multi-plate column count
/// (`PartPlate.hpp: compute_colum_count`).
pub fn orca_plate_column_count(plate_count: usize) -> usize {
    let count = plate_count.max(1) as f32;
    let value = count.sqrt();
    let round_value = value.round();
    let cols = if value > round_value {
        round_value + 1.0
    } else {
        round_value
    };
    (cols as usize).max(1)
}

/// Exports a multi-plate, 4-toolhead `.3mf` project tailored for **Snapmaker Orca**
/// (and OrcaSlicer).
///
/// Key Snapmaker U1 design details:
/// - Writes valid 3MF Core 1.2 geometry (`3D/3dmodel.model`) in millimeters with
///   `BambuStudio:3mfVersion = 1` and modern `Application`/`OrcaSlicer` tags.
/// - Places multi-plate coordinates on Orca's `compute_colum_count(plate_count)` grid
///   with `1.2x` bed stride (`+X` across columns, `-Y` down rows).
/// - Emits `Metadata/model_settings.config` with 1-indexed project filament IDs
///   (`1..=64`), per-object support flags, and `<plate>` groupings.
/// - Emits `Metadata/project_settings.config` referencing Snapmaker Orca's built-in
///   `Snapmaker U1` system presets and exact project `filament_colour` swatches so
///   plates stay aligned and filament colors update automatically without overwriting
///   machine G-code.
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
  <metadata name="Application">BambuStudio-02.08.01.55</metadata>
  <metadata name="OrcaSlicer">2.3.5</metadata>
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

    // OrcaSlicer / Snapmaker Orca lays out multi-plate grids using compute_colum_count(N)
    // with 1.2x bed stride (+X across columns, -Y down rows).
    let cols = orca_plate_column_count(project.plates.len());
    let plate_stride_x = project.printer.bed_width_mm * 1.2;
    let plate_stride_y = project.printer.bed_depth_mm * 1.2;

    for (p_idx, plate) in project.plates.iter().enumerate() {
        let col = (p_idx % cols) as f32;
        let row = (p_idx / cols) as f32;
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
        let enable_support = project
            .mesh_enable_support
            .get(idx)
            .copied()
            .unwrap_or(false);
        model_settings.push_str(&format!("  <object id=\"{}\">\n", obj_id));
        model_settings.push_str(&format!(
            "    <metadata key=\"name\" value=\"{}\"/>\n",
            xml_escape(name)
        ));
        model_settings.push_str(&format!(
            "    <metadata key=\"extruder\" value=\"{}\"/>\n",
            extruder
        ));
        if enable_support {
            model_settings.push_str("    <metadata key=\"enable_support\" value=\"1\"/>\n");
            model_settings
                .push_str("    <metadata key=\"support_on_build_plate_only\" value=\"1\"/>\n");
        }
        model_settings.push_str("  </object>\n");
    }
    model_settings.push_str(&plates_xml);
    model_settings.push_str("</config>\n");

    zip.start_file("3D/3dmodel.model", opts)?;
    zip.write_all(model_xml.as_bytes())?;

    zip.start_file("Metadata/model_settings.config", opts)?;
    zip.write_all(model_settings.as_bytes())?;

    let project_settings_json = build_project_settings_json(project);
    zip.start_file("Metadata/project_settings.config", opts)?;
    zip.write_all(project_settings_json.as_bytes())?;

    zip.finish()?;
    Ok(())
}

fn normalize_hex_color(rgb: &str) -> String {
    let clean = rgb.trim().trim_start_matches('#');
    if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", clean.to_uppercase())
    } else {
        "#A0A5A9".to_string()
    }
}

fn build_project_settings_json(project: &PackedProject) -> String {
    let (printer_settings_id, print_settings_id, filament_preset, nozzle_str) =
        if project.printer.nozzle_diameter_mm < 0.3 {
            (
                "Snapmaker U1 (0.2 nozzle)",
                "0.10 High Quality @Snapmaker U1 (0.2 nozzle)",
                "Generic PLA @U1 0.2 nozzle",
                "0.2",
            )
        } else {
            (
                "Snapmaker U1 (0.4 nozzle)",
                "0.16 High Quality @Snapmaker U1 (0.4 nozzle)",
                "Generic PLA @U1 0.4 nozzle",
                "0.4",
            )
        };

    let mut filament_colors: Vec<String> = project
        .filaments
        .iter()
        .map(|c| normalize_hex_color(&c.rgb))
        .collect();
    if filament_colors.is_empty() {
        filament_colors.push("#A0A5A9".to_string());
    }
    let n = filament_colors.len();

    let empty_group = vec![""; n + 2];
    let payload = serde_json::json!({
        "from": "project",
        "name": "project_settings",
        "version": "02.08.01.55",
        "printer_model": "Snapmaker U1",
        "printer_technology": "FFF",
        "printer_variant": nozzle_str,
        "printer_settings_id": printer_settings_id,
        "print_settings_id": print_settings_id,
        "printable_area": ["0.5x1", "270.5x1", "270.5x271", "0.5x271"],
        "curr_bed_type": "Textured PEI Plate",
        "nozzle_diameter": [nozzle_str, nozzle_str, nozzle_str, nozzle_str],
        "filament_colour": filament_colors,
        "filament_multi_colors": filament_colors,
        "filament_colour_mode": vec!["0"; n],
        "filament_diameter": vec!["1.75"; n],
        "filament_type": vec!["PLA"; n],
        "filament_vendor": vec!["Snapmaker"; n],
        "filament_settings_id": vec![filament_preset; n],
        "inherits_group": empty_group,
        "different_settings_to_system": empty_group,
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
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
                rgb: "c91a09".into(),
                is_trans: false,
            },
            quantity: 2,
            mesh,
            enable_support: true,
            object_name: Some("Unit Brick 1x1".into()),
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
        assert!(model_xml.contains("BambuStudio-02.08.01.55"));
        assert!(model_xml.contains("<metadata name=\"OrcaSlicer\">2.3.5</metadata>"));

        let mut cfg_xml = String::new();
        archive
            .by_name("Metadata/model_settings.config")
            .unwrap()
            .read_to_string(&mut cfg_xml)
            .unwrap();
        assert!(cfg_xml.contains("key=\"extruder\" value=\"1\""));
        assert!(cfg_xml.contains("key=\"plater_id\" value=\"1\""));
        assert!(cfg_xml.contains("key=\"enable_support\" value=\"1\""));
        assert!(cfg_xml.contains("Unit Brick 1x1"));

        let mut proj_json = String::new();
        archive
            .by_name("Metadata/project_settings.config")
            .unwrap()
            .read_to_string(&mut proj_json)
            .unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&proj_json).unwrap();
        assert_eq!(parsed["filament_colour"], serde_json::json!(["#C91A09"]));
        assert_eq!(
            parsed["filament_multi_colors"],
            serde_json::json!(["#C91A09"])
        );
        assert_eq!(parsed["filament_diameter"], serde_json::json!(["1.75"]));
        assert_eq!(
            parsed["different_settings_to_system"],
            serde_json::json!(["", "", ""])
        );

        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn orca_plate_grid_matches_compute_colum_count_and_stride() {
        let cases = [
            (1, 1),
            (2, 2),
            (4, 2),
            (5, 3),
            (9, 3),
            (10, 4),
            (16, 4),
            (17, 5),
            (25, 5),
        ];
        for (plates, expected_cols) in cases {
            assert_eq!(
                orca_plate_column_count(plates),
                expected_cols,
                "plate_count={plates}"
            );
        }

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
        let parts: Vec<PackablePart> = (1..=6)
            .map(|id| PackablePart {
                part_num: "3005".into(),
                part_name: "Brick 1 x 1".into(),
                ldraw_id: "3005".into(),
                color: BrickColor {
                    id,
                    name: format!("Color {id}"),
                    rgb: format!("{id:02X}{id:02X}{id:02X}"),
                    is_trans: false,
                },
                quantity: 1,
                mesh: mesh.clone(),
                enable_support: false,
                object_name: None,
            })
            .collect();
        let project = pack_project(
            "Multi Plate Grid Test",
            &parts,
            &PrinterProfile::snapmaker_u1_04(),
            ColorPackingMode::SingleColorPerPlate,
        );
        assert_eq!(project.plates.len(), 6);

        let out = std::env::temp_dir().join("brickforge_test_grid_6plates.3mf");
        export_snapmaker_u1_3mf(&project, &out).unwrap();
        let file = File::open(&out).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut model_xml = String::new();
        archive
            .by_name("3D/3dmodel.model")
            .unwrap()
            .read_to_string(&mut model_xml)
            .unwrap();

        // 6 plates -> 3 cols x 2 rows, stride = 270 * 1.2 = 324.0
        // Plate index 3 (4th plate): col = 0, row = 1 -> x_offset = 0, y_offset = -324.0
        // Plate index 5 (6th plate): col = 2, row = 1 -> x_offset = 648.0, y_offset = -324.0
        let inst3 = &project.plates[3].instances[0];
        let inst5 = &project.plates[5].instances[0];
        assert!(model_xml.contains(&format!("{:.4} {:.4} 0.0000", inst3.x_mm, inst3.y_mm - 324.0)));
        assert!(model_xml.contains(&format!(
            "{:.4} {:.4} 0.0000",
            inst5.x_mm + 648.0,
            inst5.y_mm - 324.0
        )));

        let _ = std::fs::remove_file(&out);
    }
}
