mod calibration_wizard;
mod pdf_viewer;
mod theme;
mod thumbs;
mod viewport;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{self, Receiver};

use brick_catalog::{
    import_parts_list, sync_rebrickable_csvs, CatalogDb, CatalogStats, RebrickableApiClient,
    SetSizeFilter, SetSortOrder,
};
use brick_core::{
    reduce_colors_by_similarity, AppPaths, BrickColor, ColorPackingMode, FitProfile, FitZone,
    PartSummary, PrinterProfile, ProjectItem, SetSummary, TaggedMesh,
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
use pdf_viewer::EmbeddedPdfViewer;
use theme::{
    apply_studio_fonts, apply_studio_theme, card_frame, chevron_button, clickable_stat_pill,
    fit_zone_slider, primary_cta_button, section_header, stat_pill, theme_icon_button,
    toggle_switch, yellow_calibrate_button, FontPreset, StudioTheme, UiSettings,
};
use thumbs::ThumbnailCache;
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
    show_fit_pane: bool,
    show_profiles_section: bool,
    show_manual_fit: bool,
    show_advanced_fit: bool,
    calibration_wizard: CalibrationWizard,

    // Search, Color Trays & Missing-Pieces Mode
    left_tab: LeftTab,
    quick_set_num: String,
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
    current_set_img_url: Option<String>,
    project_title: String,
    queue: Vec<ProjectItem>,
    selected_queue_idx: Option<usize>,

    // Theme, Typography, Thumbnails & Embedded PDF Instructions Viewer
    theme: StudioTheme,
    font_preset: FontPreset,
    theme_applied: bool,
    thumbs: ThumbnailCache,
    pdf_viewer: EmbeddedPdfViewer,

    // Non-destructive Color Palette & Similarity Reduction
    show_colors_panel: bool,
    color_remap: HashMap<i32, BrickColor>,
    locked_color_ids: HashSet<i32>,
    reduce_target_colors: usize,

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
        let ui_settings = UiSettings::load(&paths.data_dir.join("ui_settings.json"));
        let saved_profiles = FitProfile::load_all_profiles(&paths.profiles_dir);
        let fit_profile = ui_settings
            .active_fit_profile
            .clone()
            .or_else(|| saved_profiles.first().cloned())
            .unwrap_or_else(FitProfile::snapmaker_u1_pla_04);
        let selected_profile_idx = saved_profiles
            .iter()
            .position(|p| p.name == fit_profile.name)
            .unwrap_or(0);

        let thumbs = ThumbnailCache::new(paths.data_dir.join("thumbs"));
        let pdf_viewer = EmbeddedPdfViewer::new(paths.data_dir.join("instructions"));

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
            selected_profile_idx,
            fit_profile,
            fit_code_input: String::new(),
            show_fit_pane: ui_settings.show_fit_pane,
            show_profiles_section: ui_settings.show_profiles_section,
            show_manual_fit: ui_settings.show_manual_fit,
            show_advanced_fit: ui_settings.show_advanced_fit,
            calibration_wizard: CalibrationWizard::default(),
            left_tab: LeftTab::ColorTrays,
            quick_set_num: String::new(),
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
            current_set_img_url: None,
            project_title: "EDU-001 — Snapmaker U1 4-Color Starter Kit".into(),
            queue: Vec::new(),
            selected_queue_idx: None,
            theme: ui_settings.theme,
            font_preset: ui_settings.font_preset,
            theme_applied: false,
            thumbs,
            pdf_viewer,
            show_colors_panel: false,
            color_remap: HashMap::new(),
            locked_color_ids: HashSet::new(),
            reduce_target_colors: 4,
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
        let mut resolved_img_url: Option<String> = None;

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
                        resolved_img_url = s.img_url.clone();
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
        self.current_set_img_url = resolved_img_url;
        self.project_title = title;
        self.missing_pieces_mode = false;
        self.color_remap.clear();
        self.locked_color_ids.clear();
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
                self.current_set_img_url = None;
                self.project_title = format!("Imported: {}", title);
                self.missing_pieces_mode = false;
                self.color_remap.clear();
                self.locked_color_ids.clear();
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

    fn save_ui_settings(&self) {
        let s = UiSettings {
            theme: self.theme,
            font_preset: self.font_preset,
            show_fit_pane: self.show_fit_pane,
            show_manual_fit: self.show_manual_fit,
            show_advanced_fit: self.show_advanced_fit,
            show_profiles_section: self.show_profiles_section,
            active_fit_profile: Some(self.fit_profile.clone()),
        };
        s.save(&self.paths.data_dir.join("ui_settings.json"));
    }

    fn default_fit_for_current_printer(&self) -> FitProfile {
        if self.current_printer().nozzle_diameter_mm < 0.3 {
            FitProfile::snapmaker_u1_pla_02()
        } else {
            FitProfile::snapmaker_u1_pla_04()
        }
    }

    fn effective_color(&self, orig: &BrickColor) -> BrickColor {
        self.color_remap
            .get(&orig.id)
            .cloned()
            .unwrap_or_else(|| orig.clone())
    }

    fn original_enabled_color_counts(&self) -> Vec<(BrickColor, u32)> {
        let mut by_id: HashMap<i32, (BrickColor, u32)> = HashMap::new();
        for item in &self.queue {
            if !item.enabled || item.quantity == 0 {
                continue;
            }
            by_id
                .entry(item.color.id)
                .and_modify(|e| e.1 = e.1.saturating_add(item.quantity))
                .or_insert_with(|| (item.color.clone(), item.quantity));
        }
        let mut list: Vec<(BrickColor, u32)> = by_id.into_values().collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.name.cmp(&b.0.name)));
        list
    }

    fn refresh_selected_preview(&mut self) {
        let Some(idx) = self.selected_queue_idx else {
            return;
        };
        let Some(item) = self.queue.get(idx).cloned() else {
            return;
        };
        self.preview_label = format!("{} {}", item.part_num, item.part_name);
        self.preview_color = self.effective_color(&item.color);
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
                let eff_color = self.effective_color(&item.color);
                packable.push(PackablePart {
                    part_num: item.part_num.clone(),
                    part_name: item.part_name.clone(),
                    ldraw_id: item.ldraw_id.clone(),
                    color: eff_color,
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
        let sn = set_num.trim();
        if sn.is_empty() {
            return;
        }
        self.pdf_viewer.load_for_set(sn);
        if !self.pdf_viewer.popped_out {
            self.view_mode = ViewMode::Instructions;
        }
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
        if !self.theme_applied {
            apply_studio_fonts(ctx, self.font_preset);
            apply_studio_theme(ctx, self.theme, self.font_preset);
            self.theme_applied = true;
        }
        self.poll_background();
        let thumbs_updated = self.thumbs.poll(ctx);
        let pdf_updated = self.pdf_viewer.poll(ctx);
        self.handle_dropped_files(ctx);
        self.update_fitted_preview_if_dirty();
        if self.bg_rx.is_some()
            || self.thumbs.is_busy()
            || self.pdf_viewer.is_busy()
            || thumbs_updated
            || pdf_updated
        {
            ctx.request_repaint();
        }

        // --- POPPED-OUT NATIVE OS WINDOW FOR BUILD INSTRUCTIONS (MULTI-MONITOR & RESIZABLE) ---
        if self.pdf_viewer.popped_out {
            let title = if self.pdf_viewer.set_num.is_empty() {
                "BrickForge-RS — Build Instructions".to_string()
            } else {
                format!("BrickForge-RS — Build Instructions (Set {})", self.pdf_viewer.set_num)
            };
            let theme = self.theme;
            let font_preset = self.font_preset;
            let vp_id = egui::ViewportId::from_hash_of("brickforge_build_instructions_viewport");
            let builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([920.0, 800.0])
                .with_min_inner_size([460.0, 400.0])
                .with_resizable(true);
            ctx.show_viewport_immediate(vp_id, builder, |vp_ctx, _class| {
                apply_studio_theme(vp_ctx, theme, font_preset);
                egui::CentralPanel::default().show(vp_ctx, |ui| {
                    self.pdf_viewer.show_ui(ui, theme, &open_external_target);
                });
                if vp_ctx.input(|i| i.viewport().close_requested()) {
                    self.pdf_viewer.popped_out = false;
                }
            });
        }

        // --- PROJECT COLORS & SIMILARITY REDUCTION POPUP ---
        if self.show_colors_panel {
            let mut keep_open = self.show_colors_panel;
            let theme = self.theme;
            let orig_colors = self.original_enabled_color_counts();
            let orig_count = orig_colors.len();
            if orig_count > 0 && self.reduce_target_colors > orig_count {
                self.reduce_target_colors = orig_count;
            }
            if self.reduce_target_colors == 0 {
                self.reduce_target_colors = orig_count.min(4).max(1);
            }

            let mut apply_remap: Option<HashMap<i32, BrickColor>> = None;
            let mut reset_remap = false;

            egui::Window::new("Project Colors & Color Reduction")
                .open(&mut keep_open)
                .collapsible(false)
                .resizable(true)
                .default_size([560.0, 560.0])
                .show(ctx, |ui| {
                    let active_count = self
                        .packed
                        .as_ref()
                        .map(|p| p.unique_colors)
                        .unwrap_or(orig_count);
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(format!(
                            "Active: {} color(s)  •  Original set: {} color(s)",
                            active_count, orig_count
                        ));
                        if !self.color_remap.is_empty() {
                            if ui.button("Reset to Original Colors").clicked() {
                                reset_remap = true;
                            }
                        }
                    });
                    ui.separator();

                    // Active Project Colors List (with Lock/Pin toggle)
                    ui.strong("Current Set Colors (pin any color to keep it unmerged)");
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("active_colors_scroll")
                        .max_height(185.0)
                        .show(ui, |ui| {
                            for (c, qty) in &orig_colors {
                                let eff = self.effective_color(c);
                                let is_merged = eff.id != c.id;
                                let mut locked = self.locked_color_ids.contains(&c.id);
                                ui.horizontal(|ui| {
                                    let [r, g, b] = c.rgb_f32();
                                    let col = egui::Color32::from_rgb(
                                        (r * 255.0) as u8,
                                        (g * 255.0) as u8,
                                        (b * 255.0) as u8,
                                    );
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(14.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(rect, egui::Rounding::same(3.0), col);
                                    ui.painter().rect_stroke(
                                        rect,
                                        egui::Rounding::same(3.0),
                                        egui::Stroke::new(
                                            1.0_f32,
                                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 75),
                                        ),
                                    );
                                    ui.label(format!(
                                        "{} ({}) — {} pcs",
                                        c.name,
                                        c.hex_with_hash(),
                                        qty
                                    ));
                                    if is_merged {
                                        ui.colored_label(
                                            theme::ACCENT_ORANGE,
                                            format!("→ {}", eff.name),
                                        );
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.checkbox(&mut locked, "Pin").changed() {
                                                if locked {
                                                    self.locked_color_ids.insert(c.id);
                                                } else {
                                                    self.locked_color_ids.remove(&c.id);
                                                }
                                            }
                                        },
                                    );
                                });
                            }
                        });

                    if orig_count > 1 {
                        ui.separator();
                        ui.strong("Reduce Colors by Perceptual Similarity (CIELAB)");
                        ui.add_space(4.0);
                        let min_target = self.locked_color_ids.len().max(1).min(orig_count);
                        if self.reduce_target_colors < min_target {
                            self.reduce_target_colors = min_target;
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Presets:");
                            for (preset_n, lbl) in [
                                (4usize, "4 (1 U1 Pass)"),
                                (8, "8"),
                                (12, "12"),
                                (orig_count, "Original"),
                            ] {
                                let clamped = preset_n.clamp(min_target, orig_count);
                                if ui
                                    .selectable_label(self.reduce_target_colors == clamped, lbl)
                                    .clicked()
                                {
                                    self.reduce_target_colors = clamped;
                                }
                            }
                        });
                        ui.add(
                            egui::Slider::new(&mut self.reduce_target_colors, min_target..=orig_count)
                                .text("Target colors"),
                        );

                        let preview = reduce_colors_by_similarity(
                            &orig_colors,
                            self.reduce_target_colors,
                            &self.locked_color_ids,
                        );

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if primary_cta_button(
                                ui,
                                &format!("Apply ({} Colors)", preview.groups.len()),
                            )
                            .clicked()
                            {
                                if preview.groups.len() >= orig_count {
                                    reset_remap = true;
                                } else {
                                    apply_remap = Some(preview.remap.clone());
                                }
                            }
                            if !self.color_remap.is_empty()
                                && ui.button("Reset to Original").clicked()
                            {
                                reset_remap = true;
                            }
                        });

                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Merge Preview:")
                                .strong()
                                .size(12.0),
                        );
                        egui::ScrollArea::vertical()
                            .id_salt("color_reduce_preview_scroll")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                for g in &preview.groups {
                                    card_frame(theme).show(ui, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            let [r, gr, b] = g.representative.rgb_f32();
                                            let col = egui::Color32::from_rgb(
                                                (r * 255.0) as u8,
                                                (gr * 255.0) as u8,
                                                (b * 255.0) as u8,
                                            );
                                            let (rect, _) = ui.allocate_exact_size(
                                                egui::vec2(14.0, 14.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                rect,
                                                egui::Rounding::same(3.0),
                                                col,
                                            );
                                            ui.strong(format!(
                                                "{} ({} pcs)",
                                                g.representative.name, g.total_qty
                                            ));
                                            if g.members.len() > 1 {
                                                let merged_names: Vec<String> = g
                                                    .members
                                                    .iter()
                                                    .filter(|(m, _)| m.id != g.representative.id)
                                                    .map(|(m, q)| format!("{} ({})", m.name, q))
                                                    .collect();
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "← {}  [max ΔE {:.1}]",
                                                        merged_names.join(", "),
                                                        g.max_delta_e
                                                    ))
                                                    .weak()
                                                    .size(11.5),
                                                );
                                            }
                                        });
                                    });
                                    ui.add_space(3.0);
                                }
                            });
                    }
                });
            self.show_colors_panel = keep_open;

            if reset_remap {
                self.color_remap.clear();
                self.refresh_selected_preview();
                self.repack_project();
                self.status_msg = "Restored original set colors.".to_string();
            } else if let Some(remap) = apply_remap {
                self.color_remap = remap;
                self.refresh_selected_preview();
                self.repack_project();
                let new_n = self
                    .packed
                    .as_ref()
                    .map(|p| p.unique_colors)
                    .unwrap_or(self.reduce_target_colors);
                self.status_msg = format!(
                    "Reduced project colors from {} to {} by CIELAB similarity (non-destructive).",
                    orig_count, new_n
                );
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
                self.save_ui_settings();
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
            ui.horizontal(|ui| {
                ui.heading("BrickForge-RS");
                ui.label(egui::RichText::new("Snapmaker U1").weak());
                ui.separator();

                ui.label("Set #:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.quick_set_num)
                        .desired_width(110.0)
                        .hint_text("e.g. 10305"),
                );
                if ui.button("Load Set").clicked()
                    || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    let q = self.quick_set_num.clone();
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
                ui.label(
                    egui::RichText::new(format!(
                        "DB: {} sets • {} parts",
                        self.stats.sets_count, self.stats.parts_count
                    ))
                    .weak(),
                );

                // Right-aligned UI Font Preset selector + Lightbulb/Moon Theme icon at far right
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let tip = match self.theme {
                        StudioTheme::Light => "Switch to Dark Mode",
                        StudioTheme::Dark => "Switch to Light Mode",
                    };
                    if theme_icon_button(ui, self.theme)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        self.theme = self.theme.toggle();
                        apply_studio_theme(ctx, self.theme, self.font_preset);
                        self.save_ui_settings();
                    }

                    let mut font_changed = false;
                    egui::ComboBox::from_id_salt("ui_font_preset_combo")
                        .width(190.0)
                        .height(220.0)
                        .selected_text(self.font_preset.label())
                        .show_ui(ui, |ui| {
                            for preset in FontPreset::ALL {
                                if ui
                                    .selectable_value(
                                        &mut self.font_preset,
                                        preset,
                                        preset.label(),
                                    )
                                    .changed()
                                {
                                    font_changed = true;
                                }
                            }
                        });
                    if font_changed {
                        apply_studio_fonts(ctx, self.font_preset);
                        apply_studio_theme(ctx, self.theme, self.font_preset);
                        self.save_ui_settings();
                    }
                });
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

        // --- COLLAPSIBLE RIGHT DRAWER: BRICKLO-STYLE FIT & CALIBRATION ---
        if self.show_fit_pane {
            let mut ui_settings_dirty = false;
            egui::SidePanel::right("fit_panel")
                .default_width(305.0)
                .min_width(275.0)
                .show(ctx, |ui| {
                    let theme = self.theme;
                    let defaults = self.default_fit_for_current_printer();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.heading("Fit & Calibration");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button("Hide")
                                        .on_hover_text("Collapse Fit & Calibration drawer")
                                        .clicked()
                                    {
                                        self.show_fit_pane = false;
                                        ui_settings_dirty = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);

                        // Profile Dropdown + Yellow LEGO-brick Calibrate CTA side by side
                        let mut profile_picked = None;
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("fit_profile_combo")
                                .width(172.0)
                                .selected_text(&self.fit_profile.name)
                                .show_ui(ui, |ui| {
                                    for (i, prof) in self.saved_profiles.iter().enumerate() {
                                        if ui
                                            .selectable_value(
                                                &mut self.selected_profile_idx,
                                                i,
                                                &prof.name,
                                            )
                                            .changed()
                                        {
                                            profile_picked = Some(prof.clone());
                                        }
                                    }
                                });
                            if yellow_calibrate_button(ui, "Calibrate")
                                .on_hover_text(
                                    "Open 2-Step Clutch Calibration Wizard (20 labeled coupons)",
                                )
                                .clicked()
                            {
                                self.calibration_wizard.open = true;
                                self.calibration_wizard.step = 1;
                            }
                        });
                        if let Some(p) = profile_picked {
                            self.fit_profile = p;
                            self.fit_dirty = true;
                            ui_settings_dirty = true;
                            self.repack_project();
                        }

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if chevron_button(ui, self.show_profiles_section).clicked()
                                || ui.button("Profiles & Fit Codes").clicked()
                            {
                                self.show_profiles_section = !self.show_profiles_section;
                                ui_settings_dirty = true;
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

                        if self.show_profiles_section {
                            let code = self.fit_profile.to_fit_code();
                            card_frame(theme).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if ui.button("Copy Fit Code").clicked() {
                                        ui.output_mut(|o| o.copied_text = code.clone());
                                        self.status_msg = format!("Copied fit code: {code}");
                                    }
                                    if ui.button("Save Profile").clicked() {
                                        if let Ok(p) =
                                            self.fit_profile.save_to_dir(&self.paths.profiles_dir)
                                        {
                                            self.saved_profiles = FitProfile::load_all_profiles(
                                                &self.paths.profiles_dir,
                                            );
                                            self.status_msg =
                                                format!("Saved profile -> {}", p.display());
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.fit_code_input)
                                            .desired_width(165.0)
                                            .hint_text("Paste BF1:..."),
                                    );
                                    if ui.button("Apply").clicked() {
                                        if let Some(p) =
                                            FitProfile::from_fit_code(&self.fit_code_input)
                                        {
                                            self.fit_profile = p;
                                            self.fit_dirty = true;
                                            ui_settings_dirty = true;
                                            self.status_msg =
                                                "Applied imported fit code!".into();
                                        } else {
                                            self.status_msg = "Invalid BF1 fit code.".into();
                                        }
                                    }
                                });
                            });
                        }

                        ui.add_space(4.0);
                        ui.separator();
                        let mut changed = false;

                        // Print Scale (- 100% +) — triggers live plate repack
                        let mut repack_needed = false;
                        ui.horizontal(|ui| {
                            ui.strong("Print scale");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("+").clicked() {
                                        self.fit_profile.print_scale_percent =
                                            (self.fit_profile.print_scale_percent + 25.0)
                                                .min(1000.0);
                                        changed = true;
                                        repack_needed = true;
                                    }
                                    ui.strong(format!(
                                        "{:.0}%",
                                        self.fit_profile.print_scale_percent
                                    ));
                                    if ui.small_button("−").clicked() {
                                        self.fit_profile.print_scale_percent =
                                            (self.fit_profile.print_scale_percent - 25.0)
                                                .max(50.0);
                                        changed = true;
                                        repack_needed = true;
                                    }
                                    if (self.fit_profile.print_scale_percent - 100.0).abs() > 0.1
                                        && ui
                                            .small_button("↺")
                                            .on_hover_text("Reset scale to 100%")
                                            .clicked()
                                    {
                                        self.fit_profile.print_scale_percent = 100.0;
                                        changed = true;
                                        repack_needed = true;
                                    }
                                },
                            );
                        });
                        let scale_slider = ui.add(
                            egui::Slider::new(
                                &mut self.fit_profile.print_scale_percent,
                                50.0..=1000.0,
                            )
                            .show_value(false)
                            .step_by(5.0),
                        );
                        if scale_slider.changed() {
                            changed = true;
                        }
                        if scale_slider.drag_stopped() || scale_slider.lost_focus() {
                            repack_needed = true;
                            ui_settings_dirty = true;
                        }

                        ui.add_space(4.0);
                        ui.separator();

                        // Bricklo-style Adjust by hand toggle switch + subtitle
                        ui.horizontal_top(|ui| {
                            if toggle_switch(ui, &mut self.show_manual_fit).changed() {
                                ui_settings_dirty = true;
                            }
                            ui.vertical(|ui| {
                                ui.strong("Adjust by hand");
                                ui.label(
                                    egui::RichText::new(
                                        "13 settings for studs, tubes, walls, axles, pins, bars, clips, ball joints and hinges.",
                                    )
                                    .weak()
                                    .size(11.5),
                                );
                            });
                        });

                        if self.show_manual_fit {
                            ui.add_space(4.0);
                            ui.separator();
                            section_header(ui, theme, "STUDS");
                            changed |= fit_zone_slider(
                                ui,
                                theme,
                                "Studs",
                                zone_color32(FitZone::Stud),
                                &mut self.fit_profile.stud_offset_mm,
                                defaults.stud_offset_mm,
                                -0.25..=0.25,
                            );
                            changed |= fit_zone_slider(
                                ui,
                                theme,
                                "Underside tubes",
                                zone_color32(FitZone::UndersideTube),
                                &mut self.fit_profile.underside_tube_offset_mm,
                                defaults.underside_tube_offset_mm,
                                -0.25..=0.25,
                            );
                            changed |= fit_zone_slider(
                                ui,
                                theme,
                                "Inner walls",
                                zone_color32(FitZone::InnerWall),
                                &mut self.fit_profile.inner_wall_offset_mm,
                                defaults.inner_wall_offset_mm,
                                -0.25..=0.25,
                            );

                            ui.separator();
                            section_header(ui, theme, "AXLES AND PINS");
                            changed |= fit_zone_slider(
                                ui,
                                theme,
                                "Axles",
                                zone_color32(FitZone::TechnicAxle),
                                &mut self.fit_profile.technic_axle_offset_mm,
                                defaults.technic_axle_offset_mm,
                                -0.25..=0.25,
                            );
                            changed |= fit_zone_slider(
                                ui,
                                theme,
                                "Axle holes",
                                zone_color32(FitZone::TechnicAxleHole),
                                &mut self.fit_profile.technic_axle_hole_offset_mm,
                                defaults.technic_axle_hole_offset_mm,
                                -0.25..=0.25,
                            );
                            changed |= fit_zone_slider(
                                ui,
                                theme,
                                "Pins",
                                zone_color32(FitZone::TechnicPin),
                                &mut self.fit_profile.technic_pin_offset_mm,
                                defaults.technic_pin_offset_mm,
                                -0.25..=0.25,
                            );
                            changed |= fit_zone_slider(
                                ui,
                                theme,
                                "Pin holes",
                                zone_color32(FitZone::TechnicPinHole),
                                &mut self.fit_profile.technic_pin_hole_offset_mm,
                                defaults.technic_pin_hole_offset_mm,
                                -0.25..=0.25,
                            );

                            ui.add_space(4.0);
                            ui.separator();
                            ui.horizontal_top(|ui| {
                                if toggle_switch(ui, &mut self.show_advanced_fit).changed() {
                                    ui_settings_dirty = true;
                                }
                                ui.vertical(|ui| {
                                    ui.strong("Advanced");
                                    ui.label(
                                        egui::RichText::new(
                                            "Walls, bars, clips, ball joints, hinges and elephant's foot.",
                                        )
                                        .weak()
                                        .size(11.5),
                                    );
                                });
                            });

                            if self.show_advanced_fit {
                                ui.add_space(4.0);
                                changed |= fit_zone_slider(
                                    ui,
                                    theme,
                                    "Outer walls",
                                    zone_color32(FitZone::OuterWall),
                                    &mut self.fit_profile.outer_wall_offset_mm,
                                    defaults.outer_wall_offset_mm,
                                    -0.25..=0.25,
                                );
                                changed |= fit_zone_slider(
                                    ui,
                                    theme,
                                    "Bars",
                                    zone_color32(FitZone::Bar),
                                    &mut self.fit_profile.bar_offset_mm,
                                    defaults.bar_offset_mm,
                                    -0.25..=0.25,
                                );
                                changed |= fit_zone_slider(
                                    ui,
                                    theme,
                                    "Clips",
                                    zone_color32(FitZone::Clip),
                                    &mut self.fit_profile.clip_offset_mm,
                                    defaults.clip_offset_mm,
                                    -0.25..=0.25,
                                );
                                changed |= fit_zone_slider(
                                    ui,
                                    theme,
                                    "Ball joints",
                                    zone_color32(FitZone::BallJoint),
                                    &mut self.fit_profile.ball_joint_offset_mm,
                                    defaults.ball_joint_offset_mm,
                                    -0.25..=0.25,
                                );
                                changed |= fit_zone_slider(
                                    ui,
                                    theme,
                                    "Hinges",
                                    zone_color32(FitZone::Hinge),
                                    &mut self.fit_profile.hinge_offset_mm,
                                    defaults.hinge_offset_mm,
                                    -0.25..=0.25,
                                );
                                changed |= fit_zone_slider(
                                    ui,
                                    theme,
                                    "Elephant's foot",
                                    egui::Color32::from_rgb(130, 145, 165),
                                    &mut self.fit_profile.elephant_foot_chamfer_mm,
                                    defaults.elephant_foot_chamfer_mm,
                                    0.0..=0.5,
                                );
                            }

                            ui.add_space(8.0);
                            ui.separator();
                            if ui
                                .button("↺ Reset all to defaults")
                                .on_hover_text(
                                    "Reset all 13 fit zones & scale to the printer's default profile",
                                )
                                .clicked()
                            {
                                self.fit_profile = defaults;
                                changed = true;
                                repack_needed = true;
                                self.status_msg =
                                    "Reset all fit settings to printer defaults.".into();
                            }
                        }

                        if changed {
                            self.fit_dirty = true;
                            ui_settings_dirty = true;
                        }
                        if repack_needed {
                            self.repack_project();
                        }
                    });
                });
            if ui_settings_dirty {
                self.save_ui_settings();
            }
        }

        // --- LEFT PANEL: COLOR TRAYS / SETS DB / PART PICKER ---
        egui::SidePanel::left("catalog_panel")
            .default_width(380.0)
            .min_width(280.0)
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

                                card_frame(self.theme).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if chevron_button(ui, !is_collapsed)
                                            .on_hover_text(if is_collapsed {
                                                "Expand color tray"
                                            } else {
                                                "Collapse color tray"
                                            })
                                            .clicked()
                                        {
                                            if is_collapsed {
                                                self.collapsed_trays.remove(&color_id);
                                            } else {
                                                self.collapsed_trays.insert(color_id);
                                            }
                                        }
                                        let (swatch_rect, _) = ui.allocate_exact_size(
                                            egui::vec2(14.0, 14.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            swatch_rect,
                                            egui::Rounding::same(3.0),
                                            accent,
                                        );
                                        ui.painter().rect_stroke(
                                            swatch_rect,
                                            egui::Rounding::same(3.0),
                                            egui::Stroke::new(
                                                1.0_f32,
                                                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 70),
                                            ),
                                        );
                                        let remapped_to = self
                                            .color_remap
                                            .get(&color_id)
                                            .filter(|c| c.id != color_id)
                                            .map(|c| c.name.clone());
                                        let tray_title = match remapped_to {
                                            Some(ref target_name) => format!(
                                                "{color_name} → {target_name} · {total_qty} pcs"
                                            ),
                                            None => format!("{color_name} · {total_qty} pcs"),
                                        };
                                        if ui
                                            .selectable_label(
                                                false,
                                                egui::RichText::new(tray_title).strong(),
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
                                                let missing_red = match self.theme {
                                                    StudioTheme::Light => {
                                                        egui::Color32::from_rgb(205, 42, 42)
                                                    }
                                                    StudioTheme::Dark => {
                                                        egui::Color32::from_rgb(255, 105, 105)
                                                    }
                                                };
                                                let label_text = if item.has_geometry {
                                                    egui::RichText::new(format!(
                                                        "{} {}",
                                                        item.part_num, item.part_name
                                                    ))
                                                } else {
                                                    egui::RichText::new(format!(
                                                        "{} {} [No 3D]",
                                                        item.part_num, item.part_name
                                                    ))
                                                    .color(missing_red)
                                                    .strong()
                                                };
                                                if ui.selectable_label(selected, label_text).clicked()
                                                {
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

                        // Filter & Sort row (clean aligned horizontal row)
                        ui.horizontal(|ui| {
                            let year_lbl = self
                                .set_year_filter
                                .map(|y| y.to_string())
                                .unwrap_or_else(|| "All years".to_string());
                            egui::ComboBox::from_id_salt("sets_year_filter")
                                .width(92.0)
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
                                .width(126.0)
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
                                .width(114.0)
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
                                .add_enabled(self.set_page > 0, egui::Button::new("< Prev"))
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
                                .size(12.0),
                            );
                            if ui
                                .add_enabled(
                                    self.set_page + 1 < total_pages,
                                    egui::Button::new("Next >"),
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
                        let theme = self.theme;
                        let results_snapshot = self.set_results.clone();
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            let avail_w = ui.available_width().max(280.0);
                            let cols = if avail_w >= 330.0 { 2 } else { 1 };
                            let card_w = ((avail_w - 10.0 * (cols as f32 - 1.0)) / cols as f32)
                                .max(140.0);

                            for row_chunk in results_snapshot.chunks(cols) {
                                ui.horizontal_top(|ui| {
                                    for s in row_chunk {
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(card_w, 0.0),
                                            egui::Layout::top_down(egui::Align::LEFT),
                                            |ui| {
                                                card_frame(theme).show(ui, |ui| {
                                                    ui.set_min_width(card_w - 22.0);
                                                    // Thumbnail preview box
                                                    let thumb_h = 84.0;
                                                    let thumb_w = (card_w - 24.0).max(80.0);
                                                    let thumb_bg = egui::Color32::WHITE;
                                                    egui::Frame::none()
                                                        .fill(thumb_bg)
                                                        .rounding(egui::Rounding::same(6.0))
                                                        .stroke(egui::Stroke::new(
                                                            1.0_f32,
                                                            egui::Color32::from_rgb(228, 232, 240),
                                                        ))
                                                        .show(ui, |ui| {
                                                            let (rect, _) = ui.allocate_exact_size(
                                                                egui::vec2(thumb_w, thumb_h),
                                                                egui::Sense::hover(),
                                                            );
                                                            if let Some(tex) = self
                                                                .thumbs
                                                                .get_or_fetch(
                                                                    &s.set_num,
                                                                    s.img_url.as_deref(),
                                                                )
                                                            {
                                                                let tsz = tex.size_vec2();
                                                                let scale = (rect.width()
                                                                    / tsz.x.max(1.0))
                                                                    .min(
                                                                        rect.height()
                                                                            / tsz.y.max(1.0),
                                                                    );
                                                                let draw_sz = tsz * scale * 0.92;
                                                                let draw_rect =
                                                                    egui::Rect::from_center_size(
                                                                        rect.center(),
                                                                        draw_sz,
                                                                    );
                                                                ui.painter().image(
                                                                    tex.id(),
                                                                    draw_rect,
                                                                    egui::Rect::from_min_max(
                                                                        egui::pos2(0.0, 0.0),
                                                                        egui::pos2(1.0, 1.0),
                                                                    ),
                                                                    egui::Color32::WHITE,
                                                                );
                                                            } else {
                                                                ui.painter().text(
                                                                    rect.center(),
                                                                    egui::Align2::CENTER_CENTER,
                                                                    &s.set_num,
                                                                    egui::FontId::proportional(13.0),
                                                                    egui::Color32::from_gray(145),
                                                                );
                                                            }
                                                        });

                                                    ui.add_space(4.0);
                                                    let short_name = if s.name.chars().count() > 28 {
                                                        format!(
                                                            "{}…",
                                                            s.name
                                                                .chars()
                                                                .take(27)
                                                                .collect::<String>()
                                                        )
                                                    } else {
                                                        s.name.clone()
                                                    };
                                                    ui.label(
                                                        egui::RichText::new(short_name)
                                                            .strong()
                                                            .size(12.5),
                                                    )
                                                    .on_hover_text(&s.name);
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{} · {} · {} pcs",
                                                            s.set_num, s.year, s.num_parts
                                                        ))
                                                        .weak()
                                                        .size(11.0),
                                                    );
                                                    ui.add_space(4.0);
                                                    ui.horizontal(|ui| {
                                                        if ui.button("Load").clicked() {
                                                            to_load = Some(s.set_num.clone());
                                                        }
                                                        if ui
                                                            .small_button("Manual")
                                                            .on_hover_text(
                                                                "View embedded build instructions",
                                                            )
                                                            .clicked()
                                                        {
                                                            to_manual = Some(s.set_num.clone());
                                                        }
                                                    });
                                                });
                                            },
                                        );
                                    }
                                });
                                ui.add_space(6.0);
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

        // --- MAIN RIGHT PANE: SET HERO BANNER + 3D VIEWPORT / EMBEDDED INSTRUCTIONS ---
        egui::CentralPanel::default().show(ctx, |ui| {
            let theme = self.theme;
            let central_w = ui.available_width().max(200.0);
            ui.set_max_width(central_w);

            // Bricklo-style Set Hero Card
            card_frame(theme).show(ui, |ui| {
                let card_inner_w = ui.available_width().max(180.0);
                ui.set_max_width(card_inner_w);
                let thumb_side = if card_inner_w < 460.0 { 58.0 } else { 74.0 };
                let has_thumb = self.current_set_num.is_some();

                ui.horizontal_top(|ui| {
                    // Live Set Thumbnail
                    if let Some(sn) = self.current_set_num.clone() {
                        let url = self.current_set_img_url.clone();
                        egui::Frame::none()
                            .fill(egui::Color32::WHITE)
                            .rounding(egui::Rounding::same(8.0))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(220, 226, 236),
                            ))
                            .show(ui, |ui| {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(thumb_side, thumb_side),
                                    egui::Sense::hover(),
                                );
                                if let Some(tex) = self.thumbs.get_or_fetch(&sn, url.as_deref()) {
                                    let tsz = tex.size_vec2();
                                    let scale = (rect.width() / tsz.x.max(1.0))
                                        .min(rect.height() / tsz.y.max(1.0));
                                    let draw_sz = tsz * scale * 0.92;
                                    let draw_rect =
                                        egui::Rect::from_center_size(rect.center(), draw_sz);
                                    ui.painter().image(
                                        tex.id(),
                                        draw_rect,
                                        egui::Rect::from_min_max(
                                            egui::pos2(0.0, 0.0),
                                            egui::pos2(1.0, 1.0),
                                        ),
                                        egui::Color32::WHITE,
                                    );
                                } else {
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        &sn,
                                        egui::FontId::proportional(12.5),
                                        egui::Color32::from_gray(135),
                                    );
                                }
                            });
                        ui.add_space(6.0);
                    }

                    let title_col_w = if has_thumb {
                        (card_inner_w - thumb_side - 18.0).max(120.0)
                    } else {
                        card_inner_w
                    };
                    ui.vertical(|ui| {
                        ui.set_max_width(title_col_w);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&self.project_title)
                                    .strong()
                                    .size(if card_inner_w < 460.0 { 16.0 } else { 18.0 }),
                            )
                            .wrap(),
                        );
                        ui.add_space(4.0);
                        if let Some(p) = &self.packed {
                            let orig_c = self.original_enabled_color_counts().len();
                            let colors_label = if !self.color_remap.is_empty() && orig_c > p.unique_colors {
                                format!("{} colors (from {})", p.unique_colors, orig_c)
                            } else {
                                format!("{} colors", p.unique_colors)
                            };
                            let mut toggle_colors = false;
                            let mut toggle_fit = false;
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
                                stat_pill(ui, theme, &format!("{} pieces", p.total_parts));
                                if clickable_stat_pill(
                                    ui,
                                    theme,
                                    &colors_label,
                                    !self.color_remap.is_empty() || self.show_colors_panel,
                                )
                                .on_hover_text(
                                    "Click to view active colors or reduce colors by similarity",
                                )
                                .clicked()
                                {
                                    toggle_colors = true;
                                }
                                stat_pill(ui, theme, &format!("{} plates", p.plates.len()));
                                stat_pill(ui, theme, &format!("{:.1} g PLA", p.total_filament_g));
                                stat_pill(ui, theme, &format!("~{:.0} min", p.total_print_minutes));
                                if clickable_stat_pill(
                                    ui,
                                    theme,
                                    &format!("Fit & Scale ({:.0}%)", self.fit_profile.print_scale_percent),
                                    self.show_fit_pane,
                                )
                                .on_hover_text(format!(
                                    "Toggle Fit & Calibration drawer (Active: {})",
                                    self.fit_profile.name
                                ))
                                .clicked()
                                {
                                    toggle_fit = true;
                                }
                            });
                            if toggle_colors {
                                self.show_colors_panel = !self.show_colors_panel;
                            }
                            if toggle_fit {
                                self.show_fit_pane = !self.show_fit_pane;
                                self.save_ui_settings();
                            }
                        }
                    });
                });

                ui.add_space(6.0);

                // Full-width responsive Printer + Packing Mode + Primary Export Actions
                let combo_max_w = (card_inner_w - 12.0).clamp(140.0, 215.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    let mut printer_changed = false;
                    let selected_printer_name =
                        self.printers[self.selected_printer_idx].display_name.clone();
                    egui::ComboBox::from_id_salt("banner_printer_combo")
                        .width(combo_max_w)
                        .selected_text(selected_printer_name)
                        .show_ui(ui, |ui| {
                            for (i, p) in self.printers.iter().enumerate() {
                                if ui
                                    .selectable_value(
                                        &mut self.selected_printer_idx,
                                        i,
                                        &p.display_name,
                                    )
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
                        .width(combo_max_w.min(195.0))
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

                    let open_label = if self.orca_found {
                        "Open in Snapmaker Orca"
                    } else {
                        "Export & Open Slicer"
                    };
                    if primary_cta_button(ui, open_label).clicked() {
                        self.export_3mf(true);
                    }
                    if ui.button("Download .3mf").clicked() {
                        self.export_3mf(false);
                    }
                    if ui.button("STL .zip").clicked() {
                        self.export_stl_bundle();
                    }
                    if let Some(sn) = self.current_set_num.clone() {
                        if !sn.eq_ignore_ascii_case("EDU-001") {
                            if ui
                                .button("Build Instructions")
                                .on_hover_text("View official PDF instructions embedded in the app")
                                .clicked()
                            {
                                self.open_instructions_for(&sn);
                            }
                        }
                    }
                });
            });
            ui.add_space(6.0);

            // View Mode Tabs (including embedded Build Instructions tab)
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.view_mode, ViewMode::FitZones, "Fit zones");
                ui.selectable_value(&mut self.view_mode, ViewMode::PartColor, "Part color");
                ui.selectable_value(
                    &mut self.view_mode,
                    ViewMode::PlateLayout,
                    "U1 Plate Layout",
                );
                let instr_clicked = ui
                    .selectable_value(
                        &mut self.view_mode,
                        ViewMode::Instructions,
                        "Build Instructions",
                    )
                    .clicked();
                if instr_clicked {
                    if let Some(sn) = self.current_set_num.clone() {
                        if !sn.eq_ignore_ascii_case("EDU-001") {
                            self.pdf_viewer.load_for_set(&sn);
                        }
                    }
                }
            });
            ui.separator();

            if self.view_mode == ViewMode::Instructions {
                if self.pdf_viewer.popped_out {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.label("Build Instructions are currently popped out in a floating window.");
                            ui.add_space(8.0);
                            if ui.button("Dock Back Here").clicked() {
                                self.pdf_viewer.popped_out = false;
                            }
                        });
                    });
                } else {
                    self.pdf_viewer.show_ui(ui, theme, &open_external_target);
                }
                return;
            }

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
                        ui.label(egui::RichText::new("·").weak());
                        ui.label(format!("{:.2} x {:.2} x {:.2} mm", d.x, d.y, d.z));
                    }
                    if let Some(h) = &self.preview_health {
                        ui.label(egui::RichText::new("·").weak());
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
