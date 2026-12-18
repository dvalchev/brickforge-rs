# BrickForge-RS — Antigravity Project Context

Welcome to **BrickForge-RS**, an unlimited, local-first, pure-Rust brick-to-3D-print
studio for educational use, tailored for the **Snapmaker U1** (`270 × 270 × 270 mm`,
4 independent SnapSwap™ toolheads) and **Snapmaker Orca**.

## Technical Stack & Portable Toolchain

- **Language**: Rust (2021 edition, portable toolchain in `.toolchain/`, no global PATH changes)
- **Activate Toolchain (PowerShell)**:
  ```powershell
  . .\use-portable-rust.ps1
  ```
- **Key Crates**:
  - `eframe` / `egui` (native desktop studio + pixel-exact Z-buffered 3D viewport)
  - `rusqlite` (`bundled` SQLite + FTS5 full-text search over Rebrickable bulk CSVs)
  - `reqwest` (`rustls-tls`, Rebrickable CSV/API v3 & official LDraw `complete.zip`)
  - `glam` (3D math/transforms), `zip` (3MF/STL/LDraw archives), `clap` (CLI)

## Workspace Architecture

```text
brickforge-rs/
├── Cargo.toml                         # 8-crate Rust workspace
├── use-portable-rust.ps1              # Activates portable .toolchain/ Rust
├── .toolchain/                        # Gitignored portable rustup + cargo
├── data/                              # Gitignored local DB, LDraw zip, profiles, exports
└── crates/
    ├── brick-core/                    # FitZone (13 zones), FitProfile, TaggedMesh, PrinterProfile
    ├── brick-catalog/                 # SQLite FTS5, Rebrickable CSV sync, API v3, XML/CSV/LDR import
    ├── brick-ldraw/                   # Recursive .dat parser, p/48 hi-res index, procedural starters
    ├── brick-fit/                     # Exact miter 13-zone offset, repair, 5-step 50um calibration, STL refit
    ├── brick-pack/                    # 270x270mm 2D shelf packer, 4-toolhead color grouping
    ├── brick-export/                  # Snapmaker Orca 4-col grid .3mf, STL .zip, Orca launcher
    ├── brick-cli/                     # Headless CLI (`brickforge.exe`)
    └── brick-gui/                     # Native 3D studio (`brickforge-gui.exe`)
```

## Engineering Guidelines

1. **High-Resolution LDraw Primitives**: Always prioritize `p/48/` 48-sided primitives
   over 16-sided `p/` and skip `p/8/` (redirecting explicit `8/` refs to `48/`) so studs
   and curved parts render and print smoothly.
2. **Snapmaker Orca `.3mf` Compatibility**:
   - Include `<metadata name="Application">BambuStudio-02.08.01.55</metadata>`,
     `<metadata name="OrcaSlicer">2.3.5</metadata>`, and
     `<metadata name="BambuStudio:3mfVersion">1</metadata>` in `3D/3dmodel.model`.
   - Lay out multi-plate coordinates using Orca's `compute_colum_count(plate_count)`
     (`sqrt(n)` rounded up when `sqrt(n) > round(sqrt(n))`), stride `1.2 × bed_size`
     (`+X` across columns, `-Y` down rows) with `8.0 mm` bed margin.
   - Emit `Metadata/project_settings.config` referencing Snapmaker Orca's real system
     `Snapmaker U1 (0.4 nozzle)` / `(0.2 nozzle)` presets with empty
     `different_settings_to_system` (`["" ; N+2]`) and `inherits_group` (`["" ; N+2]`),
     plus `filament_colour` / `filament_multi_colors` / `filament_diameter` for all
     unique project colors (up to 64) so Snapmaker Orca sets `is_project_file = true`,
     aligns all plates, updates filament colors, and preserves the real U1 presets without
     `G92 E0` errors.
3. **Fit Compensation**: Use exact miter-angle plane offsetting (`brick-fit/src/offset.rs`)
   for 90° brick corners and restrict stud/wall/pin offsets to horizontal XY so brick
   heights remain exact.
4. **Git Hygiene & Iteration Workflow**:
   - Keep `target/`, `.toolchain/`, `data/`, and exported `.3mf`/`.stl`/`.zip`
     files gitignored. Branch `main` tracks `https://github.com/dvalchev/brickforge-rs.git`.
   - **Commit after every verified iteration**: Once tests (`cargo test --workspace`) and
     release builds pass for an iteration, create a clear conventional git commit
     (`feat:`, `fix:`, `docs:`, `ci:`, `refactor:`).
   - **Maintain documentation**: Keep `README.md`, `CHANGELOG.md`, and
     `docs/ARCHITECTURE.md` up to date whenever user-facing features, UI workflows,
     CLI commands, or architectural details change.

## Verification Commands

```powershell
. .\use-portable-rust.ps1
cargo test --workspace
cargo build --release -p brick-cli -p brick-gui
```
