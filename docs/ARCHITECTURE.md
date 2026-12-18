# BrickForge-RS Architecture

BrickForge-RS is an 8-crate Rust 2021 workspace structured cleanly from core domain types up to
headless CLI and native GUI frontends.

## Workspace Crates

```text
brickforge-rs/
├── Cargo.toml                   # Workspace manifest & shared dependencies
├── .github/workflows/           # CI (tests + artifacts) and tagged Releases
├── docs/ARCHITECTURE.md         # This document
└── crates/
    ├── brick-core/              # Core types: FitZone (13 zones), FitProfile, TaggedMesh,
    │                            # PrinterProfile, CIELAB perceptual color reducer
    ├── brick-catalog/           # SQLite FTS5 catalog, Rebrickable bulk CSV sync & API v3,
    │                            # BrickLink XML / CSV / LDR import, LEGO PDF instruction fetcher
    ├── brick-ldraw/             # Recursive .dat parser, p/48 hi-res primitive index,
    │                            # semantic zone tagging, procedural starter bricks
    ├── brick-fit/               # Exact miter-angle 13-zone offset, watertight mesh repair,
    │                            # 20-coupon 5-step calibration generator, custom STL refit
    ├── brick-pack/              # 270×270 mm 2D shelf packer, 4-toolhead color grouping
    ├── brick-export/            # Snapmaker Orca multi-plate .3mf exporter, STL .zip, launcher
    ├── brick-cli/               # Headless CLI (`brickforge`)
    └── brick-gui/               # Native egui/eframe 3D studio (`brickforge-gui`)
```

## Key Subsystems

### 1. High-Resolution LDraw Pipeline (`brick-ldraw`)
- Indexes official LDraw `complete.zip` in memory/disk, always prioritizing `p/48/` (48-sided)
  primitives over `p/` (16-sided) and redirecting explicit `8/` references to `48/`.
- Tags every emitted triangle with one of 13 semantic `FitZone` values during primitive expansion
  (`stud3`/`stud4` → `UndersideTube`, `axl2hole` → `TechnicAxleHole`, `confric4` → `TechnicPin`,
  etc.) so clutch-fit tolerances apply only to mating surfaces.

### 2. Fit Compensation & Watertight Mesh Repair (`brick-fit`)
- **Miter-angle plane offsetting** (`offset.rs`): Offsets vertices along exact miter normals at
  90° brick corners and restricts stud/wall/pin offsets to horizontal XY so brick heights stay
  exact.
- **Mesh repair** (`repair.rs`): Strips duplicate/degenerate triangles, detects open boundary
  loops, and closes them using 2D ear-clipping (guarded against creating non-manifold edges)
  with a fresh-centroid fan fallback for folded 3D loops.
- **Calibration plate** (`calibration.rs`): Generates 20 labeled coupons (5 steps × 50 µm across
  `3020`, `32123`, `18654`, and `43093`) with watertight raised 3D `1–5` number tabs.

### 3. Perceptual Color Reduction (`brick-core/src/color_reduce.rs`)
- Converts RGB brick colors to CIE $L^*a^*b^*$ and iteratively merges the closest unpinned shade
  pairs until the target color count is reached.
- Non-destructive: stores the original set inventory alongside the active color mapping so users
  can preview plate savings, pin key colors, or reset to original colors at any time.

### 4. Snapmaker U1 Packing & Orca `.3mf` Export (`brick-pack`, `brick-export`)
- **4-Toolhead Packing**: Groups up to 4 colors per `270 × 270 mm` bed (with `8.0 mm` margin)
  using 2D shelf packing, assigning a project-wide filament palette (1..=64) and local plate
  toolhead slots (`1..=4`).
- **Orca `.3mf` Compatibility**:
  - `3D/3dmodel.model` includes `Application=BambuStudio-02.08.01.55`, `OrcaSlicer=2.3.5`, and
    `BambuStudio:3mfVersion=1`.
  - Multi-plate grid coordinates follow Orca's `compute_colum_count(plate_count)`
    (`ceil(sqrt(n))` when `sqrt(n) > round(sqrt(n))`) with stride `1.2 × bed_size` (`+X` across
    columns, `-Y` down rows).
  - `Metadata/project_settings.config` references Snapmaker Orca's real system
    `Snapmaker U1 (0.4 nozzle)` / `(0.2 nozzle)` presets with empty `different_settings_to_system`
    and `inherits_group` arrays plus full `filament_colour`, `filament_multi_colors`, and
    `filament_diameter` arrays so Orca loads it as a project file without `G92 E0` errors.

### 5. Native 3D Studio GUI (`brick-gui`)
- Built on `eframe` / `egui` with a custom software Z-buffered 3D viewport (`viewport.rs`)
  supporting Fit Zone visualization and Part Color rendering.
- **Persistent UI & Fit Settings** (`theme.rs`): Stored in `<data_dir>/ui_settings.json` with
  `#[serde(default)]` backward compatibility, persisting theme, typography preset, Fit drawer
  open/closed state, manual/advanced section toggles, and active `FitProfile`.
- **Embedded PDF Build Instructions** (`pdf_viewer.rs`): Background worker thread fetches LEGO
  instruction PDFs and renders pages lazily via Windows `Windows.Data.Pdf` (24-page LRU cache)
  in a continuous-scroll viewer, with a native OS multi-monitor pop-out viewport
  (`ctx.show_viewport_immediate`).
- **Planned (`TODO`)**: Add **3Dconnexion SpaceMouse (3D mouse)** 6-DOF navigation support for
  the 3D viewport (`viewport.rs`).
