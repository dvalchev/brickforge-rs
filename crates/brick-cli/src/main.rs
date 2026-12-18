use std::path::PathBuf;

use anyhow::{Context, Result};
use brick_catalog::{sync_rebrickable_csvs, CatalogDb, RebrickableApiClient};
use brick_core::{AppPaths, BrickColor, ColorPackingMode, FitProfile, PrinterProfile};
use brick_export::{
    export_snapmaker_u1_3mf, export_stl_file, export_stl_zip, open_in_snapmaker_orca,
};
use brick_fit::{apply_fit_profile, generate_calibration_plate, import_and_classify_stl};
use brick_ldraw::{download_ldraw_library, LDrawLibrary};
use brick_pack::{pack_project, PackablePart};
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "brickforge",
    version,
    about = "BrickForge-RS: Unlimited educational LEGO-compatible brick generator for Snapmaker U1"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum PackModeArg {
    /// Group up to 4 colors per plate for Snapmaker U1's 4 SnapSwap toolheads
    MultiToolhead,
    /// Classic 1 color per plate
    SingleColor,
    /// Pack all parts onto minimum plates using Extruder 1
    Combined,
}

impl From<PackModeArg> for ColorPackingMode {
    fn from(m: PackModeArg) -> Self {
        match m {
            PackModeArg::MultiToolhead => ColorPackingMode::MultiToolhead,
            PackModeArg::SingleColor => ColorPackingMode::SingleColorPerPlate,
            PackModeArg::Combined => ColorPackingMode::CombinedSingleExtruder,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Download & index full Rebrickable bulk CSVs into local SQLite FTS5 DB (no API key needed)
    SyncCatalog,
    /// Download official LDraw parts library (complete.zip, CC BY 4.0)
    SyncLdraw,
    /// Search sets in the local FTS5 catalog (or online via REBRICKABLE_API_KEY)
    SearchSets {
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        online: bool,
    },
    /// Search parts in the local FTS5 catalog (or online via REBRICKABLE_API_KEY)
    SearchParts {
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        online: bool,
    },
    /// Export an unlimited set inventory to a Snapmaker U1 .3mf project (and optional STL .zip)
    ExportSet {
        set_num: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        stl_zip: Option<PathBuf>,
        #[arg(long, value_enum, default_value_t = PackModeArg::MultiToolhead)]
        mode: PackModeArg,
        #[arg(long, default_value_t = 0.4)]
        nozzle: f32,
        #[arg(long, default_value_t = 100.0)]
        scale: f32,
        #[arg(long)]
        open: bool,
    },
    /// Export a single fit-compensated part to binary .stl
    ExportPart {
        part_id: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 100.0)]
        scale: f32,
    },
    /// Generate a 5-coupon Snapmaker U1 clutch-fit calibration plate (.3mf)
    Calibrate {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        open: bool,
    },
    /// Refit a custom user-supplied STL brick using the active fit profile
    Refit {
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 100.0)]
        scale: f32,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = AppPaths::resolve();
    paths.ensure_dirs()?;

    match cli.command {
        Commands::SyncCatalog => {
            let mut db = CatalogDb::open(&paths.catalog_db)?;
            let stats = sync_rebrickable_csvs(&mut db, |p| {
                println!("[{:3.0}%] {}", p.fraction * 100.0, p.stage);
            })?;
            println!(
                "Catalog ready: {} sets, {} parts, {} colors, {} inventory rows.",
                stats.sets_count, stats.parts_count, stats.colors_count, stats.inventory_rows
            );
        }
        Commands::SyncLdraw => {
            let dest = download_ldraw_library(&paths.ldraw_dir, |msg, frac| {
                println!("[{:3.0}%] {}", frac * 100.0, msg);
            })?;
            println!("Saved official LDraw library to {}", dest.display());
        }
        Commands::SearchSets {
            query,
            limit,
            online,
        } => {
            let results = if online {
                let api = RebrickableApiClient::from_env()
                    .context("Set REBRICKABLE_API_KEY env var for --online API search")?;
                api.search_sets(&query, limit)?
            } else {
                let db = CatalogDb::open(&paths.catalog_db)?;
                db.search_sets(&query, limit)?
            };
            for s in results {
                println!("{:<12} ({}) {:>5} pcs  {}", s.set_num, s.year, s.num_parts, s.name);
            }
        }
        Commands::SearchParts {
            query,
            limit,
            online,
        } => {
            let results = if online {
                let api = RebrickableApiClient::from_env()
                    .context("Set REBRICKABLE_API_KEY env var for --online API search")?;
                api.search_parts(&query, limit)?
            } else {
                let db = CatalogDb::open(&paths.catalog_db)?;
                db.search_parts(&query, limit)?
            };
            for p in results {
                println!(
                    "{:<12} [LDraw: {:<10}] {}",
                    p.part_num,
                    p.ldraw_id.as_deref().unwrap_or("-"),
                    p.name
                );
            }
        }
        Commands::ExportSet {
            set_num,
            out,
            stl_zip,
            mode,
            nozzle,
            scale,
            open,
        } => {
            let db = CatalogDb::open(&paths.catalog_db)?;
            let mut ldraw = LDrawLibrary::open(&paths.ldraw_dir);
            let (set_info, inv) = db.get_set_inventory(&set_num)?;
            if inv.is_empty() {
                anyhow::bail!(
                    "Set '{}' not found in local catalog. Run `brickforge sync-catalog` first (or test with `EDU-001`).",
                    set_num
                );
            }

            let printer = if nozzle <= 0.25 {
                PrinterProfile::snapmaker_u1_02()
            } else {
                PrinterProfile::snapmaker_u1_04()
            };
            let mut fit = if nozzle <= 0.25 {
                FitProfile::snapmaker_u1_pla_02()
            } else {
                FitProfile::snapmaker_u1_pla_04()
            };
            fit.print_scale_percent = scale;

            let mut packable = Vec::new();
            let mut missing = 0usize;
            for item in inv.into_iter().filter(|i| !i.is_spare) {
                match ldraw.load_part_mesh(&item.ldraw_id) {
                    Ok(raw) => {
                        let fitted = apply_fit_profile(&raw, &fit);
                        packable.push(PackablePart {
                            part_num: item.part_num,
                            part_name: item.part_name,
                            ldraw_id: item.ldraw_id,
                            color: item.color,
                            quantity: item.quantity,
                            mesh: fitted,
                            enable_support: false,
                            object_name: None,
                        });
                    }
                    Err(_) => {
                        missing += 1;
                    }
                }
            }

            let title = set_info
                .map(|s| format!("{} - {}", s.set_num, s.name))
                .unwrap_or(set_num);
            let packed = pack_project(&title, &packable, &printer, mode.into());

            export_snapmaker_u1_3mf(&packed, &out)?;
            println!(
                "Exported {} ({} parts, {} colors, {} U1 plates, ~{:.1}g PLA, ~{:.0} min) -> {}",
                packed.title,
                packed.total_parts,
                packed.unique_colors,
                packed.plates.len(),
                packed.total_filament_g,
                packed.total_print_minutes,
                out.display()
            );
            if missing > 0 {
                println!(
                    "Note: {} part types had no local LDraw geometry. Run `brickforge sync-ldraw` for full library.",
                    missing
                );
            }
            for p in &packed.plates {
                println!("  - {} ({} parts, ~{:.1}g)", p.name, p.instances.len(), p.estimated_filament_g);
            }

            if let Some(zip_path) = stl_zip {
                export_stl_zip(&packed, &zip_path)?;
                println!("Exported STL bundle -> {}", zip_path.display());
            }
            if open {
                let exe = open_in_snapmaker_orca(&out)?;
                println!("Opened in {}", exe.display());
            }
        }
        Commands::ExportPart {
            part_id,
            out,
            scale,
        } => {
            let mut ldraw = LDrawLibrary::open(&paths.ldraw_dir);
            let raw = ldraw.load_part_mesh(&part_id)?;
            let mut fit = FitProfile::snapmaker_u1_pla_04();
            fit.print_scale_percent = scale;
            let fitted = apply_fit_profile(&raw, &fit);
            export_stl_file(&fitted, &out)?;
            let d = fitted.dimensions();
            println!(
                "Exported part {} ({:.2} x {:.2} x {:.2} mm, {} tris) -> {}",
                part_id,
                d.x,
                d.y,
                d.z,
                fitted.triangles.len(),
                out.display()
            );
        }
        Commands::Calibrate { out, open } => {
            let mut ldraw = LDrawLibrary::open(&paths.ldraw_dir);
            let fit = FitProfile::snapmaker_u1_pla_04();
            let coupons = generate_calibration_plate(&fit, Some(&mut ldraw));
            let color = BrickColor {
                id: 25,
                name: "Orange".into(),
                rgb: "F2754E".into(),
                is_trans: false,
            };
            let parts: Vec<PackablePart> = coupons
                .into_iter()
                .map(|c| PackablePart {
                    part_num: format!("FIT_{}_{}", c.part_id, c.index),
                    part_name: c.label.clone(),
                    ldraw_id: c.part_id,
                    color: color.clone(),
                    quantity: 1,
                    mesh: c.mesh,
                    enable_support: c.enable_support,
                    object_name: Some(c.label),
                })
                .collect();
            let packed = pack_project(
                "Fit test",
                &parts,
                &PrinterProfile::snapmaker_u1_04(),
                ColorPackingMode::SingleColorPerPlate,
            );
            export_snapmaker_u1_3mf(&packed, &out)?;
            println!("Exported 20-coupon numbered calibration plate -> {}", out.display());
            if open {
                let exe = open_in_snapmaker_orca(&out)?;
                println!("Opened in {}", exe.display());
            }
        }
        Commands::Refit { input, out, scale } => {
            let raw = import_and_classify_stl(&input)?;
            let mut fit = FitProfile::snapmaker_u1_pla_04();
            fit.print_scale_percent = scale;
            let fitted = apply_fit_profile(&raw, &fit);
            export_stl_file(&fitted, &out)?;
            println!("Refitted {} -> {}", input.display(), out.display());
        }
    }

    Ok(())
}
