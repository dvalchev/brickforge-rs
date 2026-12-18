# Changelog

All notable changes to **BrickForge-RS** are documented in this file.

## [0.1.0] — 2026-12-18

### Added
- **8-Crate Pure-Rust Workspace**: `brick-core`, `brick-catalog`, `brick-ldraw`, `brick-fit`,
  `brick-pack`, `brick-export`, `brick-cli`, and `brick-gui` with portable Windows Rust
  toolchain support, Rebrickable FTS5 catalog, LDraw `p/48/` high-res primitives, 13-zone
  clutch-fit engine, Snapmaker U1 4-toolhead packer, and native Z-buffered 3D studio.
- **Collapsible Fit & Scale Drawer & Persistence**: Moved the Fit panel out of the permanent
  left sidebar into a collapsible right-side drawer toggled by the clickable `Fit & Scale` pill
  in the Set Hero Banner. All Fit options (drawer state, collapsed-by-default `Adjust by hand`,
  `Advanced`, `Profiles & Fit Codes`, and active `FitProfile`) now persist across restarts in
  `data/ui_settings.json`.
- **Embedded Build Instructions Viewer**: Continuous-scroll PDF viewer powered by Windows
  `Windows.Data.Pdf` with lazy rendering, 24-page LRU cache, zoom/page jump, and a true
  multi-monitor native OS pop-out window.
- **Perceptual Color Reduction (CIELAB)**: Clickable `colors` badge in the Set Hero Banner opens
  a non-destructive color manager with color pinning, target-color slider, and live merge preview.
- **Paginated Sets Gallery**: 2-column Sets DB browser (100 sets/page) with Year/Size/Sort
  filters, async disk-cached thumbnails (`data/thumbs/`), and quick `Load` + `Manual` actions.
- **20-Coupon Labeled Calibration Plate**: Generates 5 tolerance steps (50 µm) across 4 part
  families (`3020`, `32123`, `18654` with supports, `43093`) with watertight raised 3D `1–5`
  number tabs.
- **Bricklo-Inspired Theme & Typography**: Light/Dark theme toggle icon, selectable typography
  presets (`Segoe UI Crisp 14px`, `Segoe UI Bold 15px`, `Compact Default 13px`), square
  checkboxes, vector collapse/expand arrows, red `[No 3D]` highlights, and colorful Fit Zone
  sliders with per-zone reset buttons.
- **GitHub Actions CI & Release Workflows**: Automated workspace tests, cross-platform builds,
  and tagged GitHub Release packaging.

### Fixed
- **Responsive Central Pane & Stat Pill Wrapping**: Rewrote `stat_pill` to paint atomically
  with a fixed `24 px` height (preventing vertical character-by-character wrapping inside
  `horizontal_wrapped`), clamped `CentralPanel` and Set Hero Card widths, moved Printer/Packing
  dropdowns and Export CTAs to a full-width wrapped row below the thumbnail, and replaced
  vertical separators in the part info bar with `·` separators so narrow windows wrap cleanly
  without clipping behind the Fit drawer.
- **Snapmaker Orca `.3mf` Plate Alignment & Filament Colors**: Added Orca-compatible
  `Metadata/project_settings.config`, `compute_colum_count` multi-plate grid layout, and
  project-wide filament color palette (up to 64 colors) so plates align and filament colors
  update cleanly in Snapmaker Orca.
- **Non-Manifold & Open Boundary Edges**: Upgraded `brick-fit/src/repair.rs` with duplicate
  triangle stripping, edge-guarded 2D ear-clipping, and centroid-fan fallback for folded 3D loops
  (0 open / 0 non-manifold edges on `11203`, `3023`, `3660`).
- **LDraw Calibration Zone Tagging**: Mapped `stud3`/`stud4` → `UndersideTube`, `axl2hole` →
  `TechnicAxleHole`, and `confric4` → `TechnicPin`.
