# BrickForge-RS — Session Handoff Summary

- **Origin Conversation**: [Original BrickForge-RS Thread](conversation://a5d0fb25-f23d-420f-8d9b-46511421f1ac)
- **Repository**: `C:\_Projects\brickforge-rs` (`main` branch → `https://github.com/dvalchev/brickforge-rs.git`)
- **Date**: 2026-12-18

---

## 1. Core Requirements & Architectural Decisions

| Decision Area | Agreed Choice |
| :--- | :--- |
| **Scope & Ethics** | Clean-room Rust educational variant of `bricklo.app` built strictly on open standards (LDraw CC BY 4.0, Rebrickable public CSV/API v3, 3MF Core/OrcaSlicer). **No limits** on pieces, plates, or Part Picker entries. |
| **Target Printer** | **Snapmaker U1** (`270 × 270 × 270 mm`, 4 independent SnapSwap™ toolheads, `0.4 mm` & `0.2 mm` nozzles, Klipper/Moonraker, **Snapmaker Orca** installed at `C:\Program Files\Snapmaker_Orca\snapmaker-orca.exe`). |
| **GUI & Stack** | Pure Rust native (`eframe` / `egui` + pixel-exact CPU Z-buffered 3D viewport with crease-aware Gouraud shading). No Node.js/Electron/WebView. |
| **Portable Toolchain** | `rustc 1.100.1` / `cargo 1.100.1` installed portably in `C:\_Projects\brickforge-rs\.toolchain` (uses existing VS 2022 Build Tools; zero global `PATH` changes). Activate via `. .\use-portable-rust.ps1`. |
| **Catalog Strategy** | Local SQLite + FTS5 synced from Rebrickable bulk CSVs (no API key needed) + optional live Rebrickable API v3 (`REBRICKABLE_API_KEY`) + BrickLink `.xml`, Rebrickable `.csv`, and LDraw `.ldr`/`.mpd` importers. |
| **Geometry Strategy** | Recursive LDraw `.dat` parser with BFC winding, semantic Fit-Zone tagging during primitive expansion, **48-sided `p/48/` hi-res primitive priority** (skipping `p/8/` and redirecting `8/` → `48/`), plus 12 built-in 48-segment procedural starter bricks. |

---

## 2. UI & Workflow Specifications Implemented

1. **Top Bar & 6-Badge Set Banner**:
   - Set `#` lookup + `Load Set`, `Import List / Model...` (`.xml`, `.csv`, `.ldr`, `.mpd`), `Sync Rebrickable DB`, `Download LDraw Library`.
   - 6 high-contrast stat pills (`pieces`, `colors`, `plates`, `g PLA`, `~min`, `% scale`), Snapmaker U1 nozzle selector, Packing Mode (`4-Toolhead Multi-Color (U1)`, `1 Color / Plate`, `Combined (T1)`), and `Open in Snapmaker Orca` / `Download .3mf` / `Download STL .zip`.
2. **Fit Sidebar & 2-Step Interactive Calibration Wizard**:
   - Saved local JSON profiles (`data/profiles/*.json`), `Profiles and fit codes` (`BF1:...` copy/import), `- / 100% / +` Print Scale (50%–1000%, live plate repack on change), and collapsible `Adjust by hand (13 zones)`.
   - **2-Step Calibration Wizard**: Step 1 exports 5 numbered coupons (`1` loosest → `5` tightest, `3` default, `0.050 mm` increments) to Snapmaker Orca / `.3mf` / `.stl` `.zip`. Step 2 presents 6 physical-test rows (`Studs`, `Inner walls`, `Axle holes`, `Pin holes`, `Axles`, `Pins`) with `1–5` buttons saving directly into a named profile.
3. **Color Trays & Missing-Pieces Mode**:
   - Per-color trays with color swatches, `[+]` / `[-]` collapse/expand controls, `Collapse All` / `Expand All`, per-tray `Print` toggle, `Print only missing pieces` toggle, and `Export Parts List` (`.csv`).
4. **Unlimited Part Picker & Drag-and-Drop STL Refit**:
   - Search and add unlimited parts with color + quantity; drag-and-drop `.stl` (or `.xml`/`.csv`/`.ldr`) directly onto the window.
5. **3D Viewport & U1 Plate Layout**:
   - Dedicated wrapping rows for View Mode tabs (`Fit zones | Part color | U1 Plate Layout`) and part/plate metadata.
   - Dynamic bottom Fit-Zone legend showing **only fit zones present on the selected part** and their active mm offsets.

---

## 3. Technical Pitfalls Solved (Keep in Mind)

- **Snapmaker Orca Preset Warning / `G92 E0` Error**: Do **not** emit a partial `Metadata/project_settings.config`; keep `3D/3dmodel.model` + `Metadata/model_settings.config` only so Snapmaker Orca preserves the user's real `Snapmaker U1 (0.4 nozzle)` profile.
- **Snapmaker Orca Multi-Plate Grid**: Include `<metadata name="BambuStudio:3mfVersion">1</metadata>` in `3D/3dmodel.model` and place plates on Orca's 4-column grid (`col = p % 4`, `row = p / 4`, `stride = 1.2 × bed_size`, `+X` across columns, `-Y` down rows) with `8.0 mm` bed margin to avoid the 3.5 mm spiral-lift boundary warning.
- **LDraw 8-Sided Studs**: `ldraw/p/8/stud*.dat` sorted alphabetically before `ldraw/p/stud*.dat` in `complete.zip`. Always skip `p/8/` during ZIP indexing and redirect explicit `8/` references to `48/`.
- **Exact Corner Offsetting**: `brick-fit/src/offset.rs` uses deduplicated miter-angle plane projection (`avg_off / cos_theta`) so 90° brick corners shrink/expand by the exact mm offset on both axes without altering Z height.
- **3D Rendering**: Uses a pixel-exact CPU Z-buffer (`egui::ColorImage` → `TextureHandle`) with 38° crease-aware Gouraud shading instead of `egui::Shape::convex_polygon` (which caused stroke miter spikes and centroid depth-sorting bugs).
- **Local Data Location**: When `brickforge-gui.exe` is launched outside the repo root, `AppPaths::resolve()` stores runtime data in `%LOCALAPPDATA%\brickforge\BrickForgeRS\data\` (where the 75.6 MB Rebrickable `catalog.sqlite` and `ldraw\complete.zip` are cached).

---

## 4. Git Changelog (`main`)

- `f9d7a33` — Initial 8-crate workspace, Snapmaker U1 `.3mf` & STL `.zip` export, Z-buffer 3D studio, XML/CSV/LDR import, 2-step Calibration Wizard, hi-res `p/48/` support, and `0 pcs` set count backfill.
- `d4b08f9` — Fixed LDraw `p/8/` stud shadowing (`8/` → `48/`), fixed Snapmaker Orca 4-column multi-plate grid + `BambuStudio:3mfVersion` + `8 mm` bed margin, added collapsible Color Trays, live Print Scale repacking, and normalized `.gitignore`.
- `d8cd64b` — Added standalone Antigravity project `GEMINI.md` and rebuilt `target/release/brickforge-gui.exe`.

---

## 5. Recommended Next Enhancements

- Verify the updated 4-column multi-plate `.3mf` layout and 48-sided studs live in **Snapmaker Orca** on a multi-plate set (e.g., `21065-1 Sagrada Família`).
- Optional: Add a Snapmaker U1 **Moonraker LAN** panel to query loaded toolheads/temperatures on the local network.
- Optional: Unify `AppPaths::resolve()` if you prefer `brickforge-gui.exe` and `brickforge.exe` to always share the exact same `data/` directory regardless of working directory.
