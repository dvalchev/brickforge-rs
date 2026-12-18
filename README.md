# BrickForge-RS

[![CI](https://github.com/dvalchev/brickforge-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/dvalchev/brickforge-rs/actions/workflows/ci.yml)

An unlimited, local-first, pure-Rust brick-to-3D-print studio for educational use,
tailored specifically for the **Snapmaker U1** (`270 × 270 × 270 mm`, 4 independent
SnapSwap™ toolheads) and **Snapmaker Orca**.

## Features

- **Unlimited Sets, Parts & Plates**: No 100-piece limit, no 2-plate limit, no part-picker cap.
- **Paginated Sets Gallery & Offline/Online Catalogs**:
  - One-click sync of Rebrickable's public bulk CSV dumps into a local SQLite FTS5 search index
    (no API key required) with a 2-column paginated gallery, Year/Size/Sort filters, and
    disk-cached set thumbnails (`data/thumbs/`).
  - Optional live Rebrickable API v3 lookup via `REBRICKABLE_API_KEY`.
  - Official LDraw parts library (`complete.zip`, CC BY 4.0) with high-resolution `p/48/`
    48-sided primitives prioritized over `p/` and `p/8/`, plus built-in procedural educational
    starter bricks. Parts missing 3D geometry are clearly highlighted in red (`[No 3D]`).
  - Import BrickLink XML, Rebrickable CSV, and LDraw `.ldr`/`.mpd` files (or drag-and-drop).
- **Embedded Build Instructions Viewer**:
  - Fetches official LEGO PDF building instruction booklets and renders them inside the app
    with continuous vertical scrolling, zoom, page jump, and lazy LRU caching (via Windows
    `Windows.Data.Pdf` WinRT API on Windows, with external open fallback on all platforms).
  - Supports a true multi-monitor OS pop-out window (`Pop Out`) alongside external PDF/browser links.
- **13-Zone Semantic Clutch-Fit Engine & Mesh Repair**:
  - Tags `Stud`, `UndersideTube`, `InnerWall`, `OuterWall`, `TechnicAxle`, `TechnicAxleHole`,
    `TechnicPin`, `TechnicPinHole`, `Bar`, `Clip`, `BallJoint`, and `Hinge` surfaces during LDraw
    primitive expansion.
  - Exact miter-angle plane offsetting (`brick-fit`), horizontal XY-constrained offsets for exact
    brick heights, automatic duplicate-triangle stripping and boundary-loop watertightness repair
    (0 non-manifold / open edges in Snapmaker Orca), elephant's-foot chamfer, 50%–1000% scale,
    shareable `BF1:...` fit codes, and custom STL Refit.
  - **20-Coupon Calibration Plate**: Generates 5 stepped tolerances (50 µm steps) across 4 part
    families (`3020` plate, `32123` bush, `18654` pin connector with supports, `43093` axle-pin)
    with raised 3D `1–5` number tabs.
- **Non-Destructive CIELAB Color Reduction**:
  - Click the `colors` badge in the Set Hero Banner to inspect all set colors, pin protected
    colors, and merge visually similar shades using CIELAB perceptual distance ($\Delta E$)
    with live plate-count previews and one-click reset.
- **First-Class Snapmaker U1 & Snapmaker Orca Export**:
  - **4-Toolhead Multi-Color Packing**: Groups up to 4 colors per `270 × 270 mm` build plate and
    assigns project-wide filament colors (up to 64) and local `extruder="1".."4"` metadata.
  - Emits Orca-compatible `Metadata/project_settings.config` referencing real
    `Snapmaker U1 (0.4 nozzle)` / `(0.2 nozzle)` presets and dynamic `compute_colum_count`
    multi-plate grid coordinates so plates align cleanly and filament colors update automatically.
  - Supports **1-color-per-plate** mode, binary `.stl` `.zip` bundles, and one-click
    **Open in Snapmaker Orca**.
- **Clean, Persistent Studio UI**:
  - Light & Dark themes, selectable typography presets (`Segoe UI Crisp`, `Segoe UI Bold`,
    `Compact Default`), and a collapsible right-side **Fit & Scale** drawer toggled from the
    Set Hero Banner. All UI and Fit preferences persist across restarts in `data/ui_settings.json`.

## Quickstart

### Pre-built Binaries (GitHub Releases / Actions)

Download the latest build from [GitHub Actions](https://github.com/dvalchev/brickforge-rs/actions)
or [Releases](https://github.com/dvalchev/brickforge-rs/releases):
- `brickforge-gui` — Native 3D desktop studio
- `brickforge` — Headless CLI

### Building from Source

#### Windows (Portable Rust Toolchain)

No global Rust installation is required when using the bundled portable toolchain in `.toolchain/`:

```powershell
cd C:\_Projects\brickforge-rs
. .\use-portable-rust.ps1

# Run unit tests
cargo test --workspace

# Run the native 3D desktop GUI
cargo run --release -p brick-gui

# Or use the headless CLI
cargo run --release -p brick-cli -- sync-catalog
cargo run --release -p brick-cli -- sync-ldraw
cargo run --release -p brick-cli -- search-sets "castle"
cargo run --release -p brick-cli -- export-set EDU-001 --out .\data\exports\starter_u1.3mf --open
cargo run --release -p brick-cli -- calibrate --out .\data\exports\u1_calibration.3mf --open
```

#### Standard Rust (`rustup` on Windows / Linux / macOS)

```bash
cargo test --workspace
cargo build --release -p brick-cli -p brick-gui
```

> **Linux build dependencies**: `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`,
> `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, `libgtk-3-dev`,
> `pkg-config`, `libssl-dev`.

## Roadmap / TODO

- [ ] **3Dconnexion 3D Mouse (SpaceMouse) Support**: Add 6-DOF SpaceMouse input for smooth
  orbiting, panning, and zooming in the 3D viewport.

## Documentation

- [Architecture & Technical Design](docs/ARCHITECTURE.md)
- [Changelog](CHANGELOG.md)
- [Project Context & Engineering Guidelines](GEMINI.md)

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
