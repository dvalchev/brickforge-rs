# BrickForge-RS

An unlimited, local-first, pure-Rust brick-to-3D-print studio for educational use,
tailored specifically for the **Snapmaker U1** (`270 × 270 × 270 mm`, 4 independent
SnapSwap™ toolheads) and **Snapmaker Orca**.

## Features

- **Unlimited Sets, Parts & Plates**: No 100-piece limit, no 2-plate limit, no part-picker cap.
- **Online + Offline Parts & Sets Databases**:
  - One-click sync of Rebrickable's public bulk CSV dumps into a local SQLite FTS5 search index
    (no API key required).
  - Optional live Rebrickable API v3 lookup via `REBRICKABLE_API_KEY`.
  - Official LDraw parts library (`complete.zip`, CC BY 4.0) support plus built-in procedural
    educational starter bricks.
- **13-Zone Semantic Clutch-Fit Engine**:
  - Tags `Stud`, `UndersideTube`, `InnerWall`, `OuterWall`, `TechnicAxle`, `TechnicAxleHole`,
    `TechnicPin`, `TechnicPinHole`, `Bar`, `Clip`, `BallJoint`, and `Hinge` surfaces during LDraw
    primitive expansion.
  - Watertightness diagnostics, elephant's-foot chamfer, 50%–1000% scale, shareable `BF1:...`
    fit codes, 5-coupon calibration plate generator, and custom STL Refit tool.
- **First-Class Snapmaker U1 Export**:
  - **4-Toolhead Multi-Color Packing**: Groups up to 4 colors per 270 × 270 mm build plate and
    assigns `extruder="1".."4"` in Snapmaker Orca `.3mf` metadata without overwriting your U1
    printer calibration.
  - Supports **1-color-per-plate** mode, binary `.stl` `.zip` bundles, and one-click
    **Open in Snapmaker Orca**.

## Portable Toolchain Quickstart (Windows PowerShell)

No global Rust installation is required — the toolchain lives inside `.toolchain/`:

```powershell
cd C:\_Projects\brickforge-rs
. .\use-portable-rust.ps1

# Run the native 3D desktop GUI
cargo run --release -p brick-gui

# Or use the headless CLI
cargo run --release -p brick-cli -- sync-catalog
cargo run --release -p brick-cli -- sync-ldraw
cargo run --release -p brick-cli -- search-sets "castle"
cargo run --release -p brick-cli -- export-set EDU-001 --out .\data\exports\starter_u1.3mf --open
cargo run --release -p brick-cli -- calibrate --out .\data\exports\u1_calibration.3mf --open
```
