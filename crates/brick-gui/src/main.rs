mod calibration_wizard;
mod viewport;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use brick_catalog::{
    download_instruction_pdf, fetch_lego_instruction_pdfs, import_parts_list,
    lego_instructions_url, rebrickable_set_url, sync_rebrickable_csvs, CatalogDb, CatalogStats,
    InstructionBooklet, RebrickableApiClient, SetSizeFilter, SetSortOrder,
};
use brick_core::{
    AppPaths, BrickColor, ColorPackingMode, FitProfile, FitZone, PartSummary, PrinterProfile,
    ProjectItem, SetSummary, TaggedMesh,
};
use brick_export::{
    export_snapmaker_u1_3mf, export_stl_file, export_stl_zip, find_snapmaker_orca,
    open_in_snapmaker_orca,
};
use brick_fit::{
    apply_fit_profile, generate_calibration_plate, import_and_classify_stl, repair_mesh, MeshHealth,
};
use brick_ldraw::{download_ldraw_library, LDrawLibrary};
use brick_pack::{pack_project, PackablePart, PackedProject};
use calibration_wizard::{CalibrationAction, CalibrationWizard};
use eframe::egui;
use viewport::{draw_mesh_viewport, draw_plate_layout, zone_color32, OrbitCamera, ViewMode};

#[derive(PartialEq, Eq)]
enum LeftTab {
    ColorTrays,
    SearchSets,
    PartPicker,
}

enum BgEvent {
    Progress(String, f32),
    CatalogDone(Result<CatalogStats, String>),
    LdrawDone(Result<String, String>),
}

struct BrickForgeApp {
    paths: AppPaths,
    db: CatalogDb,
    ldraw: LDrawLibrary,
    stats: CatalogStats,
    orca_found: bool,

    // Printer & Fit settings
    printers: Vec<PrinterProfile>,
    selected_printer_idx: usize,
    packing_mode: ColorPackingMode,
    saved_profiles: Vec<FitProfile>,
    selected_profile_idx: usize,
    fit_profile: FitProfile,
    fit_code_input: String,
    show_profiles_section: bool,
    show_manual_fit: bool,
    show_advanced_fit: bool,
    calibration_wizard: CalibrationWizard,

    // Search, Color Trays & Missing-Pieces Mode
    left_tab: LeftTab,
    set_query: String,
    part_query: String,
    api_key: String,
    use_online_api: bool,
    set_results: Vec<SetSummary>,
    set_years: Vec<i32>,
    set_year_filter: Option<i32>,
    set_size_filter: SetSizeFilter,
    set_sort: SetSortOrder,
    set_page: usize,
    set_total_matches: usize,
    part_results: Vec<PartSummary>,
    colors: Vec<BrickColor>,
    selected_picker_color_idx: usize,
    picker_qty: u32,
    missing_pieces_mode: bool,
    collapsed_trays: HashSet<i32>,

    current_set_num: Option<String>,
    project_title: String,
    queue: Vec<ProjectItem>,
    selected_queue_idx: Option<usize>,

    // Build Instructions modal
    instructions_open: bool,
    instructions_set_num: String,
    instructions_booklets: Vec<InstructionBooklet>,
    instructions_loading: bool,
    instructions_error: Option<String>,
    instructions_rx: Option<Receiver<Result<Vec<InstructionBooklet>, String>>>,
    pdf_download_rx: Option<Receiver<Result<PathBuf, String>>>,

    // 3D Preview & Packed Plates
    view_mode: ViewMode,
    camera: OrbitCamera,
    viewport_tex: Option<egui::TextureHandle>,
    preview_raw: Option<TaggedMesh>,
    preview_fitted: Option<TaggedMesh>,
    preview_health: Option<MeshHealth>,
    preview_color: BrickColor,
    preview_qty: u32,
    preview_label: String,
    preview_empty_hint: String,
    fit_dirty: bool,

    packed: Option<PackedProject>,
    selected_plate_idx: usize,

    // Background sync
    bg_rx: Option<Receiver<BgEvent>>,
    bg_progress: Option<(String, f32)>,
    status_msg: String,
}

impl BrickForgeApp {
    fn new() -> Self {
        let paths = AppPaths::resolve();
        let _ = paths.ensure_dirs();
        let db = CatalogDb::open(&paths.catalog_db).expect("Failed to open catalog SQLite DB");
        let stats = db.stats().unwrap_or_default();
        let ldraw = LDrawLibrary::open(&paths.ldraw_dir);
        let colors = db.list_colors().unwrap_or_default();
        let set_years = db.list_set_years().unwrap_or_default();
        let (set_results, set_total_matches) = db
            .browse_sets("", None, SetSizeFilter::All, SetSortOrder::NewestFirst, 100, 0)
            .unwrap_or_default();
        let part_results = db.search_parts("", 30).unwrap_or_default();
        let orca_found = find_snapmaker_orca().is_some();
        let api_key = std::env::var("REBRICKABLE_API_KEY").unwrap_or_default();
        let saved_profiles = FitProfile::load_all_profiles(&paths.profiles_dir);
        let fit_profile = saved_profiles
            .first()
            .cloned()
            .unwrap_or_else(FitProfile::snapmaker_u1_pla_04);

        let mut app = Self {
            paths,
            db,
            ldraw,
            stats,
            orca_found,
            printers: PrinterProfile::builtins(),
            selected_printer_idx: 0,
            packing_mode: ColorPackingMode::MultiToolhead,
            saved_profiles,
            selected_profile_idx: 0,
            fit_profile,
            fit_code_input: String::new(),
            show_profiles_section: false,
            show_manual_fit: true,
            show_advanced_fit: false,
            calibration_wizard: CalibrationWizard::default(),
            left_tab: LeftTab::ColorTrays,
            set_query: String::new(),
            part_query: String::new(),
            api_key,
            use_online_api: false,
            set_results,
            set_years,
            set_year_filter: None,
            set_size_filter: SetSizeFilter::All,
            set_sort: SetSortOrder::NewestFirst,
            set_page: 0,
            set_total_matches,
            part_results,
            colors,
            selected_picker_color_idx: 0,
            picker_qty: 1,
            missing_pieces_mode: false,
            collapsed_trays: HashSet::new(),
            current_set_num: Some("EDU-001".into()),
            project_title: "EDU-001 — Snapmaker U1 4-Color Starter Kit".into(),
            queue: Vec::new(),
            selected_queue_idx: None,
            instructions_open: false,
            instructions_set_num: String::new(),
            instructions_booklets: Vec::new(),
            instructions_loading: false,
            instructions_error: None,
            instructions_rx: None,
            pdf_download_rx: None,
            view_mode: ViewMode::FitZones,
            camera: OrbitCamera::default(),
            viewport_tex: None,
            preview_raw: None,
            preview_fitted: None,
            preview_health: None,
            preview_color: BrickColor {
                id: 4,
                name: "Red".into(),
                rgb: "C91A09".into(),
                is_trans: false,
            },
            preview_qty: 1,
            preview_label: "3001 — Brick 2 x 4".into(),
            preview_empty_hint: "Select a part to inspect its 3D geometry.".into(),
            fit_dirty: true,
            packed: None,
            selected_plate_idx: 0,
            bg_rx: None,
            bg_progress: None,
            status_msg: "Ready. Drop any .stl to Refit, import XML/CSV/LDR, or load any set (unlimited pieces)."
                .into(),
        };

        app.load_set("EDU-001");
        app
    }

    fn current_printer(&self) -> &PrinterProfile {
        &self.printers[self.selected_printer_idx]
    }

    fn load_set(&mut self, set_num: &str) {
        let mut loaded_items = Vec::new();
        let mut title = set_num.to_string();
        let mut resolved_set_num = set_num.to_string();

        if self.use_online_api && !self.api_key.trim().is_empty() {
            if let Ok(client) = RebrickableApiClient::new(self.api_key.clone()) {
                match client.fetch_set_inventory(set_num) {
                    Ok(inv) if !inv.is_empty() => {
                        loaded_items = inv;
                    }
                    Err(e) => {
                        self.status_msg = format!("Online API lookup failed: {e}");
                    }
                    _ => {}
                }
            }
        }

        if loaded_items.is_empty() {
            match self.db.get_set_inventory(set_num) {
                Ok((set_info, inv)) => {
                    if let Some(s) = set_info {
                        resolved_set_num = s.set_num.clone();
                        title = format!("{} — {}", s.set_num, s.name);
                    }
                    loaded_items = inv;
                }
                Err(e) => {
                    self.status_msg = format!("Error loading set: {e}");
                    return;
                }
            }
        }

        if loaded_items.is_empty() {
            self.status_msg = format!(
                "Set '{}' not found locally. Click 'Sync Rebrickable DB' to download all sets.",
                set_num
            );
            return;
        }

        self.current_set_num = Some(resolved_set_num);
        self.project_title = title;
        self.missing_pieces_mode = false;
        self.queue = loaded_items
            .into_iter()
            .map(|item| {
                let mut pi = ProjectItem::from(item);
                pi.has_geometry = self.ldraw.has_part(&pi.ldraw_id);
                pi
            })
            .collect();
        self.left_tab = LeftTab::ColorTrays;
        self.selected_queue_idx = self.queue.iter().position(|q| q.has_geometry);
        self.refresh_selected_preview();
        self.repack_project();
        self.status_msg = format!(
            "Loaded {} ({} unique parts, unlimited pieces).",
            self.project_title,
            self.queue.len()
        );
    }

    fn import_list_or_model_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Parts List or Model", &["xml", "csv", "ldr", "mpd"])
            .pick_file()
        {
            self.import_list_or_model_path(&path);
        }
    }

    fn import_list_or_model_path(&mut self, path: &Path) {
        match import_parts_list(path, &self.db) {
            Ok((title, mut items)) => {
                for item in &mut items {
                    item.has_geometry = self.ldraw.has_part(&item.ldraw_id);
                }
                self.current_set_num = None;
                self.project_title = format!("Imported: {}", title);
                self.missing_pieces_mode = false;
                self.queue = items;
                self.left_tab = LeftTab::ColorTrays;
                self.selected_queue_idx = self.queue.iter().position(|q| q.has_geometry);
                self.refresh_selected_preview();
                self.repack_project();
                self.status_msg = format!(
                    "Imported {} ({} part lines) from {}",
                    title,
                    self.queue.len(),
                    path.display()
                );
            }
            Err(e) => self.status_msg = format!("Import failed: {e}"),
        }
    }

    fn export_parts_list_csv(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("parts_list.csv")
            .add_filter("CSV Parts List", &["csv"])
            .save_file()
        {
            let mut out = String::from("Part,Name,Color,ColorID,Quantity,Enabled\n");
            for item in &self.queue {
                out.push_str(&format!(
                    "\"{}\",\"{}\",\"{}\",{},{},{}\n",
                    item.part_num,
                    item.part_name.replace('"', "'"),
                    item.color.name.replace('"', "'"),
                    item.color.id,
                    item.quantity,
                    item.enabled
                ));
            }
            match std::fs::write(&path, out) {
                Ok(()) => self.status_msg = format!("Saved parts list -> {}", path.display()),
                Err(e) => self.status_msg = format!("Failed to save parts list: {e}"),
            }
        }
    }

    fn refresh_selected_preview(&mut self) {
        let Some(idx) = self.selected_queue_idx else {
            return;
        };
        let Some(item) = self.queue.get(idx).cloned() else {
            return;
        };
        self.preview_label = format!("{} {}", item.part_num, item.part_name);
        self.preview_color = item.color;
        self.preview_qty = item.quantity;

        match self.ldraw.load_part_mesh(&item.ldraw_id) {
            Ok(raw) => {
                self.preview_raw = Some(raw);
                self.preview_empty_hint.clear();
                self.fit_dirty = true;
            }
            Err(e) => {
                self.preview_raw = None;
                self.preview_fitted = None;
                self.preview_health = None;
                self.fit_dirty = false;
                self.preview_empty_hint = format!(
                    "No 3D geometry loaded for {} ({}).\nClick 'Download LDraw Library' in the top bar to unlock 20,000+ official LDraw parts.",
                    item.part_num, item.part_name
                );
                self.status_msg = format!("{e}");
            }
        }
    }

    fn update_fitted_preview_if_dirty(&mut self) {
        if !self.fit_dirty {
            return;
        }
        self.fit_dirty = false;
        if let Some(raw) = &self.preview_raw {
            let fitted = apply_fit_profile(raw, &self.fit_profile);
            let (_, health) = repair_mesh(&fitted, 1e-4);
            self.preview_fitted = Some(fitted);
            self.preview_health = Some(health);
        }
    }

    fn repack_project(&mut self) {
        let mut packable = Vec::new();
        for item in &self.queue {
            if !item.enabled || item.quantity == 0 {
                continue;
            }
            if let Ok(raw) = self.ldraw.load_part_mesh(&item.ldraw_id) {
                let fitted = apply_fit_profile(&raw, &self.fit_profile);
                packable.push(PackablePart {
                    part_num: item.part_num.clone(),
                    part_name: item.part_name.clone(),
                    ldraw_id: item.ldraw_id.clone(),
                    color: item.color.clone(),
                    quantity: item.quantity,
                    mesh: fitted,
                    enable_support: false,
                    object_name: None,
                });
            }
        }
        let packed = pack_project(
            &self.project_title,
            &packable,
            self.current_printer(),
            self.packing_mode,
        );
        self.selected_plate_idx = 0;
        self.packed = Some(packed);
    }

    fn start_catalog_sync(&mut self) {
        if self.bg_rx.is_some() {
            return;
        }
        let db_path = self.paths.catalog_db.clone();
        let (tx, rx) = mpsc::channel();
        self.bg_rx = Some(rx);
        self.bg_progress = Some(("Starting Rebrickable catalog sync...".into(), 0.02));

        std::thread::spawn(move || {
            let res = CatalogDb::open(&db_path).and_then(|mut db| {
                sync_rebrickable_csvs(&mut db, |p| {
                    let _ = tx.send(BgEvent::Progress(p.stage, p.fraction));
                })
            });
            let _ = tx.send(BgEvent::CatalogDone(res.map_err(|e| e.to_string())));
        });
    }

    fn start_ldraw_sync(&mut self) {
        if self.bg_rx.is_some() {
            return;
        }
        let ldraw_dir = self.paths.ldraw_dir.clone();
        let (tx, rx) = mpsc::channel();
        self.bg_rx = Some(rx);
        self.bg_progress = Some(("Downloading LDraw complete.zip (~80 MB)...".into(), 0.05));

        std::thread::spawn(move || {
            let res = download_ldraw_library(&ldraw_dir, |msg, frac| {
                let _ = tx.send(BgEvent::Progress(msg.to_string(), frac));
            })
            .map(|p| p.display().to_string());
            let _ = tx.send(BgEvent::LdrawDone(res.map_err(|e| e.to_string())));
        });
    }

    fn poll_background(&mut self) {
        let mut events = Vec::new();
        if let Some(rx) = &self.bg_rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        let mut done = false;
        for ev in events {
            match ev {
                BgEvent::Progress(stage, frac) => {
                    self.bg_progress = Some((stage, frac));
                }
                BgEvent::CatalogDone(res) => {
                    done = true;
                    match res {
                        Ok(stats) => {
                            self.stats = stats.clone();
                            self.colors = self.db.list_colors().unwrap_or_default();
                            self.set_years = self.db.list_set_years().unwrap_or_default();
                            self.set_page = 0;
                            self.refresh_set_browse();
                            self.part_results =
                                self.db.search_parts(&self.part_query, 50).unwrap_or_default();
                            self.status_msg = format!(
                                "Catalog synced: {} sets, {} parts, {} colors!",
                                stats.sets_count, stats.parts_count, stats.colors_count
                            );
                        }
                        Err(e) => {
                            self.status_msg = format!("Catalog sync failed: {e}");
                        }
                    }
                }
                BgEvent::LdrawDone(res) => {
                    done = true;
                    match res {
                        Ok(path) => {
                            self.ldraw = LDrawLibrary::open(&self.paths.ldraw_dir);
                            for item in &mut self.queue {
                                item.has_geometry = self.ldraw.has_part(&item.ldraw_id);
                            }
                            self.repack_project();
                            self.status_msg = format!("LDraw library installed at {path}");
                        }
                        Err(e) => {
                            self.status_msg = format!("LDraw download failed: {e}");
                        }
                    }
                }
            }
        }
        if done {
            self.bg_rx = None;
            self.bg_progress = None;
        }

        if let Some(rx) = &self.instructions_rx {
            if let Ok(res) = rx.try_recv() {
                self.instructions_loading = false;
                match res {
                    Ok(booklets) => {
                        self.instructions_booklets = booklets;
                        self.instructions_error = None;
                    }
                    Err(e) => {
                        self.instructions_booklets.clear();
                        self.instructions_error = Some(e);
                    }
                }
                self.instructions_rx = None;
            }
        }

        if let Some(rx) = &self.pdf_download_rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(path) => {
                        open_external_target(&path.to_string_lossy());
                        self.status_msg = format!("Opened local manual PDF: {}", path.display());
                    }
                    Err(e) => {
                        self.status_msg = format!("Failed to download PDF: {e}");
                    }
                }
                self.pdf_download_rx = None;
            }
        }
    }

    fn refresh_set_browse(&mut self) {
        const PAGE_SIZE: usize = 100;
        if self.use_online_api && !self.api_key.trim().is_empty() && !self.set_query.trim().is_empty() {
            let results = RebrickableApiClient::new(self.api_key.clone())
                .and_then(|c| c.search_sets(&self.set_query, 50))
                .unwrap_or_default();
            self.set_total_matches = results.len();
            self.set_results = results;
            self.set_page = 0;
            return;
        }
        let offset = self.set_page * PAGE_SIZE;
        match self.db.browse_sets(
            &self.set_query,
            self.set_year_filter,
            self.set_size_filter,
            self.set_sort,
            PAGE_SIZE,
            offset,
        ) {
            Ok((rows, total)) => {
                self.set_total_matches = total;
                self.set_results = rows;
            }
            Err(e) => {
                self.status_msg = format!("Failed to browse sets: {e}");
            }
        }
    }

    fn open_instructions_for(&mut self, set_num: &str) {
        let sn = set_num.trim().to_string();
        if sn.is_empty() {
            return;
        }
        self.instructions_open = true;
        self.instructions_set_num = sn.clone();
        self.instructions_booklets.clear();
        self.instructions_error = None;
        self.instructions_loading = true;

        let (tx, rx) = mpsc::channel();
        self.instructions_rx = Some(rx);
        std::thread::spawn(move || {
            let res = fetch_lego_instruction_pdfs(&sn).map_err(|e| format!("{e:#}"));
            let _ = tx.send(res);
        });
    }

    fn download_and_open_booklet(&mut self, booklet: &InstructionBooklet) {
        let url = booklet.pdf_url.clone();
        let filename = booklet.filename.clone();
        let dest_dir = self
            .paths
            .data_dir
            .join("instructions")
            .join(&self.instructions_set_num);
        self.status_msg = format!("Downloading {}...", booklet.title);
        let (tx, rx) = mpsc::channel();
        self.pdf_download_rx = Some(rx);
        std::thread::spawn(move || {
            let res = download_instruction_pdf(&url, &dest_dir, &filename).map_err(|e| format!("{e:#}"));
            let _ = tx.send(res);
        });
    }

    fn export_3mf(&mut self, launch_orca: bool) {
        self.repack_project();
        let Some(packed) = &self.packed else {
            return;
        };
        let target = if launch_orca {
            self.paths.exports_dir.join("snapmaker_u1_project.3mf")
        } else if let Some(path) = rfd::FileDialog::new()
            .set_file_name("snapmaker_u1_project.3mf")
            .add_filter("3MF Project", &["3mf"])
            .save_file()
        {
            path
        } else {
            return;
        };

        match export_snapmaker_u1_3mf(packed, &target) {
            Ok(()) => {
                if launch_orca {
                    match open_in_snapmaker_orca(&target) {
                        Ok(exe) => {
                            self.status_msg =
                                format!("Opened {} in {}", target.display(), exe.display());
                        }
                        Err(e) => {
                            self.status_msg = format!("Saved {} ({e})", target.display());
                        }
                    }
                } else {
                    self.status_msg = format!("Exported Snapmaker U1 .3mf -> {}", target.display());
                }
            }
            Err(e) => self.status_msg = format!("3MF export failed: {e}"),
        }
    }

    fn export_stl_bundle(&mut self) {
        self.repack_project();
        let Some(packed) = &self.packed else {
            return;
        };
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("snapmaker_u1_parts.zip")
            .add_filter("ZIP Archive", &["zip"])
            .save_file()
        {
            match export_stl_zip(packed, &path) {
                Ok(()) => self.status_msg = format!("Exported STL zip -> {}", path.display()),
                Err(e) => self.status_msg = format!("STL zip export failed: {e}"),
            }
        }
    }

    fn build_calibration_packed(&mut self) -> PackedProject {
        let coupons = generate_calibration_plate(&self.fit_profile, Some(&mut self.ldraw));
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
        pack_project(
            "Fit test",
            &parts,
            self.current_printer(),
            ColorPackingMode::SingleColorPerPlate,
        )
    }

    fn refit_stl_path(&mut self, input: &Path) {
        match import_and_classify_stl(input) {
            Ok(raw) => {
                self.preview_label = format!(
                    "Refit STL: {}",
                    input.file_name().unwrap_or_default().to_string_lossy()
                );
                self.preview_qty = 1;
                self.preview_raw = Some(raw.clone());
                self.fit_dirty = true;
                let fitted = apply_fit_profile(&raw, &self.fit_profile);
                if let Some(out) = rfd::FileDialog::new()
                    .set_file_name("refitted_brick.stl")
                    .add_filter("STL Mesh", &["stl"])
                    .save_file()
                {
                    match export_stl_file(&fitted, &out) {
                        Ok(()) => {
                            self.status_msg = format!("Refitted STL saved -> {}", out.display())
                        }
                        Err(e) => self.status_msg = format!("Failed to save refitted STL: {e}"),
                    }
                } else {
                    self.status_msg =
                        "Loaded custom STL into 3D viewport (adjust fit sliders & re-export).".into();
                }
            }
            Err(e) => self.status_msg = format!("Failed to import STL: {e}"),
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(path) = file.path {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if ext == "stl" {
                    self.refit_stl_path(&path);
                } else if matches!(ext.as_str(), "xml" | "csv" | "ldr" | "mpd") {
                    self.import_list_or_model_path(&path);
                }
            }
        }
    }
}

impl eframe::App for BrickForgeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background();
        self.handle_dropped_files(ctx);
        self.update_fitted_preview_if_dirty();
        if self.bg_rx.is_some()
            || self.instructions_rx.is_some()
            || self.pdf_download_rx.is_some()
        {
            ctx.request_repaint();
        }

        // --- BUILD INSTRUCTIONS MODAL ---
        if self.instructions_open {
            let mut keep_open = self.instructions_open;
            let sn = self.instructions_set_num.clone();
            let lego_url = lego_instructions_url(&sn);
            let rb_url = rebrickable_set_url(&sn);
            let mut booklet_to_download: Option<InstructionBooklet> = None;

            egui::Window::new(format!("Build Instructions — Set {}", sn))
                .open(&mut keep_open)
                .collapsible(false)
                .resizable(true)
                .default_width(540.0)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Open Official LEGO Instructions Page").clicked() {
                            open_external_target(&lego_url);
                        }
                        if ui.button("Open on Rebrickable").clicked() {
                            open_external_target(&rb_url);
                        }
                    });
                    ui.label(egui::RichText::new(&lego_url).weak().size(11.0));
                    ui.separator();

                    ui.strong("Official PDF Booklets");
                    ui.add_space(4.0);
                    if self.instructions_loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Fetching official PDF booklets from LEGO.com...");
                        });
                    } else if let Some(err) = &self.instructions_error {
                        ui.colored_label(
                            egui::Color32::from_rgb(240, 180, 90),
                            format!("Could not fetch PDF list automatically: {err}"),
                        );
                        ui.label("Use 'Open Official LEGO Instructions Page' above to view/download manuals in your browser.");
                    } else if self.instructions_booklets.is_empty() {
                        ui.label("No direct PDF booklets detected on LEGO.com for this set number. Use the links above to check LEGO.com or Rebrickable.");
                    } else {
                        egui::ScrollArea::vertical()
                            .max_height(260.0)
                            .show(ui, |ui| {
                                for b in &self.instructions_booklets {
                                    ui.horizontal(|ui| {
                                        ui.label(&b.title);
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add_enabled(
                                                        self.pdf_download_rx.is_none(),
                                                        egui::Button::new("Download & Open PDF"),
                                                    )
                                                    .clicked()
                                                {
                                                    booklet_to_download = Some(b.clone());
                                                }
                                                if ui.button("Open in Browser").clicked() {
                                                    open_external_target(&b.pdf_url);
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                    }
                });
            self.instructions_open = keep_open;
            if let Some(b) = booklet_to_download {
                self.download_and_open_booklet(&b);
            }
        }

        // --- 2-STEP CALIBRATION WIZARD MODAL ---
        match self.calibration_wizard.show(ctx, &self.fit_profile) {
            CalibrationAction::None => {}
            CalibrationAction::ExportOrca => {
                let packed = self.build_calibration_packed();
                let out = self.paths.exports_dir.join("snapmaker_u1_calibration.3mf");
                if export_snapmaker_u1_3mf(&packed, &out).is_ok() {
                    let _ = open_in_snapmaker_orca(&out);
                    self.status_msg = format!("Opened calibration plate in Snapmaker Orca: {}", out.display());
                }
            }
            CalibrationAction::Export3mf => {
                let packed = self.build_calibration_packed();
                if let Some(out) = rfd::FileDialog::new()
                    .set_file_name("snapmaker_u1_calibration.3mf")
                    .add_filter("3MF Project", &["3mf"])
                    .save_file()
                {
                    if export_snapmaker_u1_3mf(&packed, &out).is_ok() {
                        self.status_msg = format!("Saved calibration plate -> {}", out.display());
                    }
                }
            }
            CalibrationAction::ExportStlZip => {
                let packed = self.build_calibration_packed();
                if let Some(out) = rfd::FileDialog::new()
                    .set_file_name("snapmaker_u1_calibration_stl.zip")
                    .add_filter("ZIP Archive", &["zip"])
                    .save_file()
                {
                    if export_stl_zip(&packed, &out).is_ok() {
                        self.status_msg = format!("Saved calibration STLs -> {}", out.display());
                    }
                }
            }
            CalibrationAction::SaveAndApply(new_prof) => {
                let _ = new_prof.save_to_dir(&self.paths.profiles_dir);
                self.fit_profile = new_prof;
                self.saved_profiles = FitProfile::load_all_profiles(&self.paths.profiles_dir);
                self.selected_profile_idx = self.saved_profiles.len().saturating_sub(1);
                self.fit_dirty = true;
                self.repack_project();
                self.status_msg = format!(
                    "Saved & applied calibrated profile '{}'",
                    self.fit_profile.name
                );
            }
        }

        // --- TOP BAR ---
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading("BrickForge-RS");
                ui.label(egui::RichText::new("Unlimited Educational • Snapmaker U1").weak());
                ui.separator();

                ui.label("Set #:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.set_query)
                        .desired_width(115.0)
                        .hint_text("e.g. 10305 or EDU-001"),
                );
                if ui.button("Load Set").clicked()
                    || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    let q = self.set_query.clone();
                    self.load_set(&q);
                }
                if ui.button("Import List / Model...").clicked() {
                    self.import_list_or_model_dialog();
                }

                ui.separator();
                let busy = self.bg_rx.is_some();
                if ui
                    .add_enabled(!busy, egui::Button::new("Sync Rebrickable DB"))
                    .clicked()
                {
                    self.start_catalog_sync();
                }
                let ldraw_label = if self.ldraw.is_installed() {
                    "LDraw Ready (OK)"
                } else {
                    "Download LDraw Library"
                };
                if ui
                    .add_enabled(!busy, egui::Button::new(ldraw_label))
                    .clicked()
                {
                    self.start_ldraw_sync();
                }

                ui.separator();
                ui.label(format!(
                    "DB: {} sets • {} parts",
                    self.stats.sets_count, self.stats.parts_count
                ));
            });

            if let Some((stage, frac)) = &self.bg_progress {
                ui.add(egui::ProgressBar::new(*frac).text(stage));
            }
            ui.add_space(4.0);
        });

        // --- BOTTOM STATUS BAR ---
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status_msg);
            });
        });

        // --- LEFT SIDEBAR: FIT & CALIBRATION ---
        egui::SidePanel::left("fit_panel")
            .default_width(275.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.heading("Fit");
                    ui.separator();

                    // Saved Profile Dropdown + Calibrate button
                    let mut profile_picked = None;
                    egui::ComboBox::from_id_salt("fit_profile_combo")
                        .width(245.0)
                        .selected_text(&self.fit_profile.name)
                        .show_ui(ui, |ui| {
                            for (i, prof) in self.saved_profiles.iter().enumerate() {
                                if ui
                                    .selectable_value(&mut self.selected_profile_idx, i, &prof.name)
                                    .changed()
                                {
                                    profile_picked = Some(prof.clone());
                                }
                            }
                        });
                    if let Some(p) = profile_picked {
                        self.fit_profile = p;
                        self.fit_dirty = true;
                        self.repack_project();
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button("Calibrate (2-Step Wizard)").clicked() {
                            self.calibration_wizard.open = true;
                            self.calibration_wizard.step = 1;
                        }
                        if ui.button("Refit STL...").clicked() {
                            if let Some(input) = rfd::FileDialog::new()
                                .add_filter("STL Mesh", &["stl"])
                                .pick_file()
                            {
                                self.refit_stl_path(&input);
                            }
                        }
                    });
                    ui.label(
                        egui::RichText::new("Tip: Drag & drop any .stl, .xml, .csv, or .ldr file onto this window")
                            .weak()
                            .size(11.0),
                    );

                    ui.add_space(4.0);
                    ui.checkbox(&mut self.show_profiles_section, "Profiles and fit codes");
                    if self.show_profiles_section {
                        let code = self.fit_profile.to_fit_code();
                        ui.horizontal(|ui| {
                            if ui.button("Copy Fit Code").clicked() {
                                ui.output_mut(|o| o.copied_text = code.clone());
                                self.status_msg = format!("Copied fit code: {code}");
                            }
                            if ui.button("Save Profile").clicked() {
                                if let Ok(p) = self.fit_profile.save_to_dir(&self.paths.profiles_dir) {
                                    self.saved_profiles =
                                        FitProfile::load_all_profiles(&self.paths.profiles_dir);
                                    self.status_msg = format!("Saved profile -> {}", p.display());
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.fit_code_input)
                                    .desired_width(155.0)
                                    .hint_text("Paste BF1:..."),
                            );
                            if ui.button("Apply").clicked() {
                                if let Some(p) = FitProfile::from_fit_code(&self.fit_code_input) {
                                    self.fit_profile = p;
                                    self.fit_dirty = true;
                                    self.status_msg = "Applied imported fit code!".into();
                                } else {
                                    self.status_msg = "Invalid BF1 fit code.".into();
                                }
                            }
                        });
                    }

                    ui.separator();
                    let mut changed = false;

                    // Print Scale (- 100% +) — triggers live plate repack!
                    let mut repack_needed = false;
                    ui.horizontal(|ui| {
                        ui.strong("Print scale:");
                        if ui.button("-").clicked() {
                            self.fit_profile.print_scale_percent =
                                (self.fit_profile.print_scale_percent - 25.0).max(50.0);
                            changed = true;
                            repack_needed = true;
                        }
                        ui.label(format!("{:.0}%", self.fit_profile.print_scale_percent));
                        if ui.button("+").clicked() {
                            self.fit_profile.print_scale_percent =
                                (self.fit_profile.print_scale_percent + 25.0).min(1000.0);
                            changed = true;
                            repack_needed = true;
                        }
                        if self.fit_profile.print_scale_percent != 100.0 && ui.button("100%").clicked() {
                            self.fit_profile.print_scale_percent = 100.0;
                            changed = true;
                            repack_needed = true;
                        }
                    });
                    let scale_slider = ui.add(
                        egui::Slider::new(&mut self.fit_profile.print_scale_percent, 50.0..=1000.0)
                            .show_value(false)
                            .step_by(5.0),
                    );
                    if scale_slider.changed() {
                        changed = true;
                    }
                    if scale_slider.drag_stopped() || scale_slider.lost_focus() {
                        repack_needed = true;
                    }

                    ui.separator();
                    ui.checkbox(&mut self.show_manual_fit, "Adjust by hand (13 zones)");
                    if self.show_manual_fit {
                        ui.strong("Studs (mm)");
                        changed |= ui
                            .add(egui::Slider::new(&mut self.fit_profile.stud_offset_mm, -0.25..=0.25).text("Studs"))
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.fit_profile.underside_tube_offset_mm, -0.25..=0.25)
                                    .text("Underside tubes"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.fit_profile.inner_wall_offset_mm, -0.25..=0.25)
                                    .text("Inner walls"),
                            )
                            .changed();

                        ui.add_space(4.0);
                        ui.strong("Technic (mm)");
                        changed |= ui
                            .add(egui::Slider::new(&mut self.fit_profile.technic_axle_offset_mm, -0.25..=0.25).text("Axles"))
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.fit_profile.technic_axle_hole_offset_mm, -0.25..=0.25)
                                    .text("Axle holes"),
                            )
                            .changed();
                        changed |= ui
                            .add(egui::Slider::new(&mut self.fit_profile.technic_pin_offset_mm, -0.25..=0.25).text("Pins"))
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.fit_profile.technic_pin_hole_offset_mm, -0.25..=0.25)
                                    .text("Pin holes"),
                            )
                            .changed();

                        ui.add_space(4.0);
                        ui.checkbox(&mut self.show_advanced_fit, "Advanced (walls, bars, clips, chamfer)");
                        if self.show_advanced_fit {
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut self.fit_profile.outer_wall_offset_mm, -0.25..=0.25)
                                        .text("Outer walls"),
                                )
                                .changed();
                            changed |= ui
                                .add(egui::Slider::new(&mut self.fit_profile.bar_offset_mm, -0.25..=0.25).text("Bars"))
                                .changed();
                            changed |= ui
                                .add(egui::Slider::new(&mut self.fit_profile.clip_offset_mm, -0.25..=0.25).text("Clips"))
                                .changed();
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut self.fit_profile.ball_joint_offset_mm, -0.25..=0.25)
                                        .text("Ball joints"),
                                )
                                .changed();
                            changed |= ui
                                .add(egui::Slider::new(&mut self.fit_profile.hinge_offset_mm, -0.25..=0.25).text("Hinges"))
                                .changed();
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut self.fit_profile.elephant_foot_chamfer_mm, 0.0..=0.5)
                                        .text("Elephant foot"),
                                )
                                .changed();
                        }
                    }

                    if changed {
                        self.fit_dirty = true;
                    }
                    if repack_needed {
                        self.repack_project();
                    }
                });
            });

        // --- MIDDLE PANEL: COLOR TRAYS / SETS DB / PART PICKER ---
        egui::SidePanel::left("catalog_panel")
            .default_width(325.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.left_tab, LeftTab::ColorTrays, "Color Trays");
                    ui.selectable_value(&mut self.left_tab, LeftTab::SearchSets, "Sets DB");
                    ui.selectable_value(&mut self.left_tab, LeftTab::PartPicker, "Part Picker");
                });
                ui.separator();

                match self.left_tab {
                    LeftTab::ColorTrays => {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .checkbox(&mut self.missing_pieces_mode, "Print only missing pieces")
                                .changed()
                            {
                                let enable = !self.missing_pieces_mode;
                                for q in &mut self.queue {
                                    q.enabled = enable;
                                }
                                self.repack_project();
                            }
                            if ui.button("Export Parts List").clicked() {
                                self.export_parts_list_csv();
                            }
                            if ui.button("Collapse All").clicked() {
                                for item in &self.queue {
                                    self.collapsed_trays.insert(item.color.id);
                                }
                            }
                            if ui.button("Expand All").clicked() {
                                self.collapsed_trays.clear();
                            }
                        });
                        ui.separator();

                        // Group queue indices by (color.name, color.id) for Color Trays
                        let mut trays: BTreeMap<(String, i32), Vec<usize>> = BTreeMap::new();
                        for (idx, item) in self.queue.iter().enumerate() {
                            trays
                                .entry((item.color.name.clone(), item.color.id))
                                .or_default()
                                .push(idx);
                        }

                        let mut clicked_idx = None;
                        let mut changed = false;
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for ((color_name, color_id), indices) in trays {
                                let sample_color = self.queue[indices[0]].color.clone();
                                let [r, g, b] = sample_color.rgb_f32();
                                let accent = egui::Color32::from_rgb(
                                    (r * 255.0) as u8,
                                    (g * 255.0) as u8,
                                    (b * 255.0) as u8,
                                );
                                let total_qty: u32 =
                                    indices.iter().map(|&i| self.queue[i].quantity).sum();
                                let mut tray_enabled =
                                    indices.iter().any(|&i| self.queue[i].enabled);
                                let is_collapsed = self.collapsed_trays.contains(&color_id);

                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let toggle_lbl = if is_collapsed { "[+]" } else { "[-]" };
                                        if ui.small_button(toggle_lbl).clicked() {
                                            if is_collapsed {
                                                self.collapsed_trays.remove(&color_id);
                                            } else {
                                                self.collapsed_trays.insert(color_id);
                                            }
                                        }
                                        ui.colored_label(accent, "■");
                                        if ui
                                            .selectable_label(
                                                false,
                                                egui::RichText::new(format!(
                                                    "{color_name} · {total_qty} pcs"
                                                ))
                                                .strong(),
                                            )
                                            .clicked()
                                        {
                                            if is_collapsed {
                                                self.collapsed_trays.remove(&color_id);
                                            } else {
                                                self.collapsed_trays.insert(color_id);
                                            }
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .checkbox(&mut tray_enabled, "Print")
                                                    .changed()
                                                {
                                                    for &i in &indices {
                                                        self.queue[i].enabled = tray_enabled;
                                                    }
                                                    changed = true;
                                                }
                                            },
                                        );
                                    });

                                    if !is_collapsed {
                                        for &i in &indices {
                                            let item = &mut self.queue[i];
                                            ui.horizontal(|ui| {
                                                if ui.checkbox(&mut item.enabled, "").changed() {
                                                    changed = true;
                                                }
                                                let selected = self.selected_queue_idx == Some(i);
                                                let label = format!(
                                                    "{} {}{}",
                                                    item.part_num,
                                                    item.part_name,
                                                    if item.has_geometry { "" } else { " (no 3D)" }
                                                );
                                                if ui.selectable_label(selected, label).clicked() {
                                                    clicked_idx = Some(i);
                                                }
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if ui
                                                            .add(
                                                                egui::DragValue::new(&mut item.quantity)
                                                                    .prefix("x")
                                                                    .range(0..=9999),
                                                            )
                                                            .changed()
                                                        {
                                                            changed = true;
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                            }
                        });

                        if let Some(idx) = clicked_idx {
                            self.selected_queue_idx = Some(idx);
                            if self.view_mode == ViewMode::PlateLayout {
                                self.view_mode = ViewMode::FitZones;
                            }
                            self.refresh_selected_preview();
                        }
                        if changed {
                            self.repack_project();
                        }
                    }
                    LeftTab::SearchSets => {
                        let mut query_changed = false;
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.set_query)
                                    .desired_width(175.0)
                                    .hint_text("Filter by set # or name..."),
                            );
                            if ui.button("Search").clicked() || r.changed() {
                                query_changed = true;
                            }
                            if !self.set_query.is_empty() && ui.button("Clear").clicked() {
                                self.set_query.clear();
                                query_changed = true;
                            }
                        });

                        // Filter & Sort row (browse all sets without relying on search)
                        ui.horizontal_wrapped(|ui| {
                            let year_lbl = self
                                .set_year_filter
                                .map(|y| y.to_string())
                                .unwrap_or_else(|| "All years".to_string());
                            egui::ComboBox::from_id_salt("sets_year_filter")
                                .width(82.0)
                                .selected_text(year_lbl)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(&mut self.set_year_filter, None, "All years")
                                        .changed()
                                    {
                                        query_changed = true;
                                    }
                                    for &y in &self.set_years {
                                        if ui
                                            .selectable_value(
                                                &mut self.set_year_filter,
                                                Some(y),
                                                y.to_string(),
                                            )
                                            .changed()
                                        {
                                            query_changed = true;
                                        }
                                    }
                                });

                            egui::ComboBox::from_id_salt("sets_size_filter")
                                .width(110.0)
                                .selected_text(self.set_size_filter.label())
                                .show_ui(ui, |ui| {
                                    for f in SetSizeFilter::ALL {
                                        if ui
                                            .selectable_value(&mut self.set_size_filter, f, f.label())
                                            .changed()
                                        {
                                            query_changed = true;
                                        }
                                    }
                                });

                            egui::ComboBox::from_id_salt("sets_sort_order")
                                .width(100.0)
                                .selected_text(self.set_sort.label())
                                .show_ui(ui, |ui| {
                                    for s in SetSortOrder::ALL {
                                        if ui
                                            .selectable_value(&mut self.set_sort, s, s.label())
                                            .changed()
                                        {
                                            query_changed = true;
                                        }
                                    }
                                });
                        });

                        ui.checkbox(&mut self.use_online_api, "Live Rebrickable API (optional key)");
                        if self.use_online_api {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.api_key)
                                    .password(true)
                                    .hint_text("REBRICKABLE_API_KEY"),
                            );
                        }

                        if query_changed {
                            self.set_page = 0;
                            self.refresh_set_browse();
                        }

                        // Pagination bar across the entire local DB
                        const PAGE_SIZE: usize = 100;
                        let total_pages = self.set_total_matches.div_ceil(PAGE_SIZE).max(1);
                        let mut page_changed = false;
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(self.set_page > 0, egui::Button::new("◀ Prev"))
                                .clicked()
                            {
                                self.set_page = self.set_page.saturating_sub(1);
                                page_changed = true;
                            }
                            ui.label(
                                egui::RichText::new(format!(
                                    "Page {} / {} ({} sets)",
                                    self.set_page + 1,
                                    total_pages,
                                    self.set_total_matches
                                ))
                                .size(11.5),
                            );
                            if ui
                                .add_enabled(
                                    self.set_page + 1 < total_pages,
                                    egui::Button::new("Next ▶"),
                                )
                                .clicked()
                            {
                                self.set_page += 1;
                                page_changed = true;
                            }
                        });
                        if page_changed {
                            self.refresh_set_browse();
                        }

                        ui.separator();
                        let mut to_load = None;
                        let mut to_manual = None;
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for s in &self.set_results {
                                ui.horizontal(|ui| {
                                    if ui.button("Load").clicked() {
                                        to_load = Some(s.set_num.clone());
                                    }
                                    if ui
                                        .small_button("Manual")
                                        .on_hover_text("View/open build instructions for this set")
                                        .clicked()
                                    {
                                        to_manual = Some(s.set_num.clone());
                                    }
                                    ui.label(format!(
                                        "{} ({}) — {} [{} pcs]",
                                        s.set_num, s.year, s.name, s.num_parts
                                    ));
                                });
                            }
                        });
                        if let Some(sn) = to_load {
                            self.load_set(&sn);
                        }
                        if let Some(sn) = to_manual {
                            self.open_instructions_for(&sn);
                        }
                    }
                    LeftTab::PartPicker => {
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.part_query)
                                    .desired_width(190.0)
                                    .hint_text("Part ID or name (unlimited)..."),
                            );
                            if ui.button("Search").clicked() || r.changed() {
                                self.part_results = if self.use_online_api && !self.api_key.is_empty() {
                                    RebrickableApiClient::new(self.api_key.clone())
                                        .and_then(|c| c.search_parts(&self.part_query, 30))
                                        .unwrap_or_default()
                                } else {
                                    self.db.search_parts(&self.part_query, 50).unwrap_or_default()
                                };
                            }
                        });
                        ui.horizontal(|ui| {
                            if !self.colors.is_empty() {
                                let cur_name =
                                    self.colors[self.selected_picker_color_idx].name.clone();
                                egui::ComboBox::from_id_salt("picker_color_combo")
                                    .selected_text(cur_name)
                                    .show_ui(ui, |ui| {
                                        for (i, c) in self.colors.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut self.selected_picker_color_idx,
                                                i,
                                                &c.name,
                                            );
                                        }
                                    });
                            }
                            ui.add(
                                egui::DragValue::new(&mut self.picker_qty)
                                    .prefix("Qty: ")
                                    .range(1..=999),
                            );
                        });
                        ui.separator();
                        let mut add_part: Option<PartSummary> = None;
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for p in &self.part_results {
                                ui.horizontal(|ui| {
                                    if ui.button("+ Add").clicked() {
                                        add_part = Some(p.clone());
                                    }
                                    ui.label(format!("{} — {}", p.part_num, p.name));
                                });
                            }
                        });
                        if let Some(p) = add_part {
                            let color = self
                                .colors
                                .get(self.selected_picker_color_idx)
                                .cloned()
                                .unwrap_or_else(|| self.db.get_color(4));
                            let ldraw_id = p.ldraw_id.unwrap_or_else(|| p.part_num.clone());
                            let has_geo = self.ldraw.has_part(&ldraw_id);
                            self.queue.push(ProjectItem {
                                part_num: p.part_num,
                                part_name: p.name,
                                ldraw_id,
                                color,
                                quantity: self.picker_qty.max(1),
                                enabled: true,
                                has_geometry: has_geo,
                            });
                            self.selected_queue_idx = Some(self.queue.len() - 1);
                            self.refresh_selected_preview();
                            self.repack_project();
                        }
                    }
                }
            });

        // --- MAIN RIGHT PANE: 6-BADGE SET BANNER + 3D VIEWPORT ---
        egui::CentralPanel::default().show(ctx, |ui| {
            // Set Banner: Title + 6 stat badges
            ui.horizontal_wrapped(|ui| {
                ui.heading(&self.project_title);
            });
            if let Some(p) = &self.packed {
                ui.horizontal_wrapped(|ui| {
                    stat_badge(ui, &format!("{} pieces", p.total_parts));
                    stat_badge(ui, &format!("{} colors", p.unique_colors));
                    stat_badge(ui, &format!("{} plates", p.plates.len()));
                    stat_badge(ui, &format!("{:.1} g PLA", p.total_filament_g));
                    stat_badge(ui, &format!("~{:.0} min", p.total_print_minutes));
                    stat_badge(ui, &format!("{:.0}% scale", self.fit_profile.print_scale_percent));
                });
            }
            ui.add_space(4.0);

            // Printer + Packing Mode + Export Actions
            ui.horizontal_wrapped(|ui| {
                let mut printer_changed = false;
                let selected_printer_name =
                    self.printers[self.selected_printer_idx].display_name.clone();
                egui::ComboBox::from_id_salt("banner_printer_combo")
                    .selected_text(selected_printer_name)
                    .show_ui(ui, |ui| {
                        for (i, p) in self.printers.iter().enumerate() {
                            if ui
                                .selectable_value(&mut self.selected_printer_idx, i, &p.display_name)
                                .changed()
                            {
                                printer_changed = true;
                            }
                        }
                    });
                if printer_changed {
                    self.repack_project();
                }

                let mode_label = match self.packing_mode {
                    ColorPackingMode::MultiToolhead => "4-Toolhead Multi-Color (U1)",
                    ColorPackingMode::SingleColorPerPlate => "1 Color / Plate",
                    ColorPackingMode::CombinedSingleExtruder => "Combined (T1)",
                };
                egui::ComboBox::from_id_salt("banner_mode_combo")
                    .selected_text(mode_label)
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        changed |= ui
                            .selectable_value(
                                &mut self.packing_mode,
                                ColorPackingMode::MultiToolhead,
                                "4-Toolhead Multi-Color (U1)",
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut self.packing_mode,
                                ColorPackingMode::SingleColorPerPlate,
                                "1 Color / Plate",
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut self.packing_mode,
                                ColorPackingMode::CombinedSingleExtruder,
                                "Combined (T1)",
                            )
                            .changed();
                        if changed {
                            self.repack_project();
                        }
                    });

                ui.separator();
                let open_label = if self.orca_found {
                    "Open in Snapmaker Orca"
                } else {
                    "Export & Open Slicer"
                };
                if ui.button(open_label).clicked() {
                    self.export_3mf(true);
                }
                if ui.button("Download .3mf").clicked() {
                    self.export_3mf(false);
                }
                if ui.button("Download STL .zip").clicked() {
                    self.export_stl_bundle();
                }
                if let Some(sn) = self.current_set_num.clone() {
                    if !sn.eq_ignore_ascii_case("EDU-001") {
                        ui.separator();
                        if ui
                            .button("Build Instructions")
                            .on_hover_text("Open official LEGO PDF booklets & Rebrickable links")
                            .clicked()
                        {
                            self.open_instructions_for(&sn);
                        }
                    }
                }
            });
            ui.separator();

            // View Mode Tabs (dedicated row so resizing never overlaps part/plate metadata)
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.view_mode, ViewMode::FitZones, "Fit zones");
                ui.selectable_value(&mut self.view_mode, ViewMode::PartColor, "Part color");
                ui.selectable_value(
                    &mut self.view_mode,
                    ViewMode::PlateLayout,
                    "U1 Plate Layout",
                );
            });

            // Active Part Info OR Plate Selector (dedicated wrapping row)
            ui.horizontal_wrapped(|ui| {
                if self.view_mode == ViewMode::PlateLayout {
                    if let Some(packed) = &self.packed {
                        for (i, plate) in packed.plates.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.selected_plate_idx,
                                i,
                                format!("Plate {} ({} pcs)", plate.plate_index, plate.instances.len()),
                            );
                        }
                    }
                } else {
                    ui.strong(&self.preview_label);
                    ui.label(
                        egui::RichText::new(format!(
                            "{}, x{}",
                            self.preview_color.name, self.preview_qty
                        ))
                        .weak(),
                    );
                    if let Some(m) = &self.preview_fitted {
                        let d = m.dimensions();
                        ui.separator();
                        ui.label(format!("{:.2} x {:.2} x {:.2} mm", d.x, d.y, d.z));
                    }
                    if let Some(h) = &self.preview_health {
                        ui.separator();
                        let badge = if h.is_watertight {
                            format!("Watertight OK ({} tris)", h.triangle_count)
                        } else {
                            format!("{} tris ({} open)", h.triangle_count, h.open_boundary_edges)
                        };
                        ui.label(badge);
                    }
                }
            });

            // Warn prominently if set has parts missing 3D geometry because LDraw isn't downloaded yet
            let missing_geo_count = self.queue.iter().filter(|q| q.enabled && !q.has_geometry).count();
            if missing_geo_count > 0 && !self.ldraw.is_installed() {
                egui::Frame::none()
                    .fill(egui::Color32::from_rgb(72, 52, 18))
                    .rounding(4.0)
                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(
                                egui::Color32::from_rgb(255, 215, 110),
                                format!(
                                    "⚠ {} part types in this set need the official LDraw 3D library (currently using 12 built-in starter bricks).",
                                    missing_geo_count
                                ),
                            );
                            if ui
                                .add_enabled(
                                    self.bg_rx.is_none(),
                                    egui::Button::new("Download LDraw Library (~80 MB)"),
                                )
                                .clicked()
                            {
                                self.start_ldraw_sync();
                            }
                        });
                    });
                ui.add_space(4.0);
            }

            // Viewport canvas
            let legend_h = if self.view_mode == ViewMode::FitZones {
                36.0
            } else {
                6.0
            };
            let avail = ui.available_size();
            let vp_size = egui::vec2(avail.x.max(200.0), (avail.y - legend_h).max(200.0));
            let (rect, _) = ui.allocate_exact_size(vp_size, egui::Sense::hover());

            if self.view_mode == ViewMode::PlateLayout {
                let active_plate = self
                    .packed
                    .as_ref()
                    .and_then(|p| p.plates.get(self.selected_plate_idx));
                draw_plate_layout(ui, rect, active_plate, self.current_printer());
            } else {
                let empty_mesh = TaggedMesh::new();
                let mesh_ref = self.preview_fitted.as_ref().unwrap_or(&empty_mesh);
                draw_mesh_viewport(
                    ui,
                    rect,
                    mesh_ref,
                    self.preview_color.rgb_f32(),
                    self.view_mode,
                    &mut self.camera,
                    &mut self.viewport_tex,
                    &self.preview_empty_hint,
                );
            }

            // Dynamic bottom Fit-Zone Legend: ONLY shows fit zones actually present on this part!
            if self.view_mode == ViewMode::FitZones {
                if let Some(mesh) = &self.preview_fitted {
                    let counts = mesh.zone_counts();
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for zone in FitZone::ALL {
                            if zone == FitZone::Neutral || counts[zone as usize] == 0 {
                                continue;
                            }
                            ui.colored_label(zone_color32(zone), "■");
                            ui.label(format!(
                                "{} ({:+.3} mm)",
                                zone.label(),
                                self.fit_profile.offset_for(zone)
                            ));
                        }
                    });
                }
            }
        });
    }
}

fn open_external_target(target: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", target])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(target).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}

fn stat_badge(ui: &mut egui::Ui, text: &str) {
    egui::Frame::none()
        .fill(egui::Color32::from_rgb(38, 46, 62))
        .rounding(4.0)
        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .strong()
                    .size(12.0)
                    .color(egui::Color32::from_rgb(240, 245, 252)),
            );
        });
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 860.0])
            .with_drag_and_drop(true)
            .with_title("BrickForge-RS — Unlimited Brick 3D Print Studio for Snapmaker U1"),
        ..Default::default()
    };
    eframe::run_native(
        "BrickForge-RS",
        options,
        Box::new(|_cc| Ok(Box::new(BrickForgeApp::new()))),
    )
}
