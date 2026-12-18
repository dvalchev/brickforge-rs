use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use anyhow::{Context, Result};
use brick_catalog::{
    download_instruction_pdf, fetch_lego_instruction_pdfs, lego_instructions_url,
    rebrickable_set_url, InstructionBooklet,
};
use eframe::egui::{self, Color32, ColorImage, Rounding, TextureHandle, TextureOptions, Vec2};

use crate::theme::{card_frame, primary_cta_button, StudioTheme};

struct RenderJob {
    generation: u64,
    set_num: String,
    booklet_idx: usize,
    pdf_path: PathBuf,
    page_index: u32,
    render_width: u32,
}

enum PdfWorkerMsg {
    BookletsLoaded {
        generation: u64,
        set_num: String,
        result: Result<Vec<InstructionBooklet>, String>,
    },
    BookletReady {
        generation: u64,
        set_num: String,
        booklet_idx: usize,
        result: Result<RenderedPdfPage, String>,
    },
    PageRendered {
        generation: u64,
        set_num: String,
        booklet_idx: usize,
        page_index: u32,
        result: Result<RenderedPdfPage, String>,
    },
}

struct RenderedPdfPage {
    pdf_path: PathBuf,
    page_count: u32,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

const MAX_CACHED_PAGE_TEXTURES: usize = 24;

/// Embedded continuous-scroll in-app PDF viewer for LEGO building instructions.
/// Uses Windows' built-in `Windows.Data.Pdf` WinRT renderer with lazy background
/// page rendering + LRU texture caching so users can scroll smoothly through
/// 200+ page manuals like a native PDF reader.
pub struct EmbeddedPdfViewer {
    pub set_num: String,
    pub booklets: Vec<InstructionBooklet>,
    pub active_booklet_idx: usize,
    pub cached_pdf_path: Option<PathBuf>,
    pub page_index: u32,
    pub page_count: u32,
    pub page_input: String,
    pub zoom: f32,
    pub popped_out: bool,
    pub loading_msg: Option<String>,
    pub error_msg: Option<String>,

    generation: u64,
    default_aspect: f32,
    scroll_to_page: Option<u32>,
    page_textures: HashMap<u32, (TextureHandle, Vec2)>,
    page_lru: VecDeque<u32>,
    in_flight_pages: HashSet<u32>,
    booklet_loading: bool,

    msg_tx: Sender<PdfWorkerMsg>,
    msg_rx: Receiver<PdfWorkerMsg>,
    render_tx: Sender<RenderJob>,
    instructions_root: PathBuf,
}

impl EmbeddedPdfViewer {
    pub fn new(instructions_root: PathBuf) -> Self {
        let (msg_tx, msg_rx) = mpsc::channel::<PdfWorkerMsg>();
        let (render_tx, render_rx) = mpsc::channel::<RenderJob>();

        // Dedicated background render worker thread so continuous scrolling never spawns thread storms
        let worker_msg_tx = msg_tx.clone();
        std::thread::spawn(move || {
            while let Ok(job) = render_rx.recv() {
                let res = render_pdf_page_rgba(&job.pdf_path, job.page_index, job.render_width)
                    .map(|(page_count, width, height, rgba)| RenderedPdfPage {
                        pdf_path: job.pdf_path.clone(),
                        page_count,
                        width,
                        height,
                        rgba,
                    })
                    .map_err(|e| format!("{e:#}"));
                let _ = worker_msg_tx.send(PdfWorkerMsg::PageRendered {
                    generation: job.generation,
                    set_num: job.set_num,
                    booklet_idx: job.booklet_idx,
                    page_index: job.page_index,
                    result: res,
                });
            }
        });

        Self {
            set_num: String::new(),
            booklets: Vec::new(),
            active_booklet_idx: 0,
            cached_pdf_path: None,
            page_index: 0,
            page_count: 0,
            page_input: "1".to_string(),
            zoom: 1.0,
            popped_out: false,
            loading_msg: None,
            error_msg: None,
            generation: 0,
            default_aspect: 0.78,
            scroll_to_page: None,
            page_textures: HashMap::new(),
            page_lru: VecDeque::new(),
            in_flight_pages: HashSet::new(),
            booklet_loading: false,
            msg_tx,
            msg_rx,
            render_tx,
            instructions_root,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.booklet_loading || !self.in_flight_pages.is_empty()
    }

    /// Loads official LEGO instruction booklets for `set_num`, downloads Booklet 1,
    /// and prepares continuous scrolling embedded inside the app.
    pub fn load_for_set(&mut self, set_num: &str) {
        let sn = set_num.trim().to_string();
        if sn.is_empty() {
            return;
        }
        if self.set_num == sn && !self.booklets.is_empty() && self.page_count > 0 {
            return;
        }

        self.generation = self.generation.wrapping_add(1);
        let gen = self.generation;
        self.set_num = sn.clone();
        self.booklets.clear();
        self.active_booklet_idx = 0;
        self.cached_pdf_path = None;
        self.page_index = 0;
        self.page_count = 0;
        self.page_input = "1".to_string();
        self.scroll_to_page = Some(0);
        self.page_textures.clear();
        self.page_lru.clear();
        self.in_flight_pages.clear();
        self.error_msg = None;
        self.booklet_loading = true;
        self.loading_msg = Some(format!("Finding official PDF booklets for set {sn}..."));

        let tx = self.msg_tx.clone();
        std::thread::spawn(move || {
            let result = fetch_lego_instruction_pdfs(&sn).map_err(|e| format!("{e:#}"));
            let _ = tx.send(PdfWorkerMsg::BookletsLoaded {
                generation: gen,
                set_num: sn,
                result,
            });
        });
    }

    pub fn select_booklet(&mut self, booklet_idx: usize) {
        let Some(booklet) = self.booklets.get(booklet_idx).cloned() else {
            return;
        };
        self.generation = self.generation.wrapping_add(1);
        let gen = self.generation;
        self.active_booklet_idx = booklet_idx;
        self.cached_pdf_path = None;
        self.page_index = 0;
        self.page_count = 0;
        self.page_input = "1".to_string();
        self.scroll_to_page = Some(0);
        self.page_textures.clear();
        self.page_lru.clear();
        self.in_flight_pages.clear();
        self.error_msg = None;
        self.booklet_loading = true;
        self.loading_msg = Some(format!("Loading {}...", booklet.title));

        let set_num = self.set_num.clone();
        let dest_dir = self.instructions_root.join(&set_num);
        let render_width = self.target_render_width();
        let tx = self.msg_tx.clone();

        std::thread::spawn(move || {
            let res = (|| -> Result<RenderedPdfPage> {
                let pdf_path =
                    download_instruction_pdf(&booklet.pdf_url, &dest_dir, &booklet.filename)?;
                let (page_count, width, height, rgba) =
                    render_pdf_page_rgba(&pdf_path, 0, render_width)?;
                Ok(RenderedPdfPage {
                    pdf_path,
                    page_count,
                    width,
                    height,
                    rgba,
                })
            })()
            .map_err(|e| format!("{e:#}"));

            let _ = tx.send(PdfWorkerMsg::BookletReady {
                generation: gen,
                set_num,
                booklet_idx,
                result: res,
            });
        });
    }

    fn target_render_width(&self) -> u32 {
        ((1100.0 * self.zoom).clamp(720.0, 2400.0)) as u32
    }

    fn request_page_render(&mut self, page_idx: u32) {
        if page_idx >= self.page_count
            || self.page_textures.contains_key(&page_idx)
            || self.in_flight_pages.contains(&page_idx)
            || self.in_flight_pages.len() >= 6
        {
            return;
        }
        let Some(pdf_path) = self.cached_pdf_path.clone() else {
            return;
        };
        self.in_flight_pages.insert(page_idx);
        let _ = self.render_tx.send(RenderJob {
            generation: self.generation,
            set_num: self.set_num.clone(),
            booklet_idx: self.active_booklet_idx,
            pdf_path,
            page_index: page_idx,
            render_width: self.target_render_width(),
        });
    }

    fn store_page_texture(
        &mut self,
        ctx: &egui::Context,
        page_idx: u32,
        page: RenderedPdfPage,
    ) {
        let size = Vec2::new(page.width as f32, page.height as f32);
        if size.x > 1.0 && page_idx == 0 {
            self.default_aspect = size.y / size.x;
        }
        let img = ColorImage::from_rgba_unmultiplied([page.width, page.height], &page.rgba);
        let tex = ctx.load_texture(
            format!("pdf_{}_{}_{}", self.generation, self.active_booklet_idx, page_idx),
            img,
            TextureOptions::LINEAR,
        );
        self.page_textures.insert(page_idx, (tex, size));
        self.page_lru.retain(|&p| p != page_idx);
        self.page_lru.push_back(page_idx);
        while self.page_lru.len() > MAX_CACHED_PAGE_TEXTURES {
            if let Some(evict) = self.page_lru.pop_front() {
                self.page_textures.remove(&evict);
            }
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let mut updated = false;
        while let Ok(msg) = self.msg_rx.try_recv() {
            updated = true;
            match msg {
                PdfWorkerMsg::BookletsLoaded {
                    generation,
                    set_num,
                    result,
                } => {
                    if generation != self.generation || set_num != self.set_num {
                        continue;
                    }
                    match result {
                        Ok(booklets) => {
                            self.booklets = booklets;
                            if self.booklets.is_empty() {
                                self.booklet_loading = false;
                                self.loading_msg = None;
                                self.error_msg = Some(
                                    "No direct PDF booklets were found on LEGO.com for this set. Use 'LEGO.com' or 'Rebrickable' above."
                                        .to_string(),
                                );
                            } else {
                                self.select_booklet(0);
                            }
                        }
                        Err(e) => {
                            self.booklet_loading = false;
                            self.loading_msg = None;
                            self.error_msg = Some(format!(
                                "Could not load booklets automatically: {e}"
                            ));
                        }
                    }
                }
                PdfWorkerMsg::BookletReady {
                    generation,
                    set_num,
                    booklet_idx,
                    result,
                } => {
                    if generation != self.generation
                        || set_num != self.set_num
                        || booklet_idx != self.active_booklet_idx
                    {
                        continue;
                    }
                    self.booklet_loading = false;
                    self.loading_msg = None;
                    match result {
                        Ok(page0) => {
                            self.cached_pdf_path = Some(page0.pdf_path.clone());
                            self.page_count = page0.page_count;
                            self.page_index = 0;
                            self.page_input = "1".to_string();
                            self.store_page_texture(ctx, 0, page0);
                            self.error_msg = None;
                        }
                        Err(e) => {
                            self.error_msg = Some(format!("Failed to render PDF: {e}"));
                        }
                    }
                }
                PdfWorkerMsg::PageRendered {
                    generation,
                    set_num,
                    booklet_idx,
                    page_index,
                    result,
                } => {
                    self.in_flight_pages.remove(&page_index);
                    if generation != self.generation
                        || set_num != self.set_num
                        || booklet_idx != self.active_booklet_idx
                    {
                        continue;
                    }
                    if let Ok(page) = result {
                        self.store_page_texture(ctx, page_index, page);
                    }
                }
            }
        }
        updated
    }

    fn clear_cache_for_zoom(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.page_textures.clear();
        self.page_lru.clear();
        self.in_flight_pages.clear();
        self.scroll_to_page = Some(self.page_index);
    }

    /// Renders the continuous-scroll embedded PDF viewer UI (either in the main tab or a popped-out OS window).
    pub fn show_ui(
        &mut self,
        ui: &mut egui::Ui,
        theme: StudioTheme,
        open_external: &dyn Fn(&str),
    ) {
        if self.set_num.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label("Load any LEGO set to view its official building instructions right here.");
            });
            return;
        }

        // Top Toolbar: Booklets + Page Jump + Zoom + Pop Out / External
        let mut page_input_has_focus = false;
        card_frame(theme).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("Set {} Instructions", self.set_num));

                if !self.booklets.is_empty() {
                    ui.separator();
                    let mut picked_booklet = None;
                    for (i, b) in self.booklets.iter().enumerate() {
                        let label = format!("Booklet {}", b.index);
                        if ui
                            .selectable_label(self.active_booklet_idx == i, label)
                            .on_hover_text(&b.title)
                            .clicked()
                        {
                            picked_booklet = Some(i);
                        }
                    }
                    if let Some(idx) = picked_booklet {
                        if idx != self.active_booklet_idx {
                            self.select_booklet(idx);
                        }
                    }
                }

                ui.separator();
                let can_prev = self.page_index > 0;
                let can_next = self.page_count > 0 && self.page_index + 1 < self.page_count;

                if ui.add_enabled(can_prev, egui::Button::new("< Prev")).clicked() {
                    let target = self.page_index.saturating_sub(1);
                    self.page_index = target;
                    self.page_input = (target + 1).to_string();
                    self.scroll_to_page = Some(target);
                }
                ui.label("Page");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.page_input)
                        .desired_width(44.0)
                        .horizontal_align(egui::Align::Center),
                );
                page_input_has_focus = resp.has_focus();
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if let Ok(p) = self.page_input.trim().parse::<u32>() {
                        if p >= 1 && self.page_count > 0 {
                            let target = (p - 1).min(self.page_count - 1);
                            self.page_index = target;
                            self.page_input = (target + 1).to_string();
                            self.scroll_to_page = Some(target);
                        }
                    }
                }
                ui.label(format!("/ {}", self.page_count.max(1)));
                if ui.add_enabled(can_next, egui::Button::new("Next >")).clicked() {
                    let target = (self.page_index + 1).min(self.page_count - 1);
                    self.page_index = target;
                    self.page_input = (target + 1).to_string();
                    self.scroll_to_page = Some(target);
                }

                ui.separator();
                if ui.small_button("−").clicked() && self.zoom > 0.6 {
                    self.zoom = ((self.zoom - 0.2) * 10.0).round() / 10.0;
                    self.zoom = self.zoom.max(0.6);
                    self.clear_cache_for_zoom();
                }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                if ui.small_button("+").clicked() && self.zoom < 2.2 {
                    self.zoom = ((self.zoom + 0.2) * 10.0).round() / 10.0;
                    self.zoom = self.zoom.min(2.2);
                    self.clear_cache_for_zoom();
                }

                ui.separator();
                let pop_label = if self.popped_out {
                    "Dock in Tab"
                } else {
                    "Pop Out Window"
                };
                if ui.button(pop_label).clicked() {
                    self.popped_out = !self.popped_out;
                }

                if let Some(pdf_path) = &self.cached_pdf_path {
                    if ui
                        .button("Open PDF Externally")
                        .on_hover_text("Open the cached PDF in your default system PDF viewer")
                        .clicked()
                    {
                        open_external(&pdf_path.to_string_lossy());
                    }
                }
                if ui.button("LEGO.com").clicked() {
                    open_external(&lego_instructions_url(&self.set_num));
                }
                if ui.button("Rebrickable").clicked() {
                    open_external(&rebrickable_set_url(&self.set_num));
                }
            });
        });

        ui.add_space(6.0);

        // Keyboard PageUp/PageDown/Arrow navigation
        if !ui.ctx().wants_keyboard_input() && self.page_count > 0 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::PageDown))
                && self.page_index + 1 < self.page_count
            {
                let target = self.page_index + 1;
                self.page_index = target;
                self.page_input = (target + 1).to_string();
                self.scroll_to_page = Some(target);
            } else if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::PageUp))
                && self.page_index > 0
            {
                let target = self.page_index - 1;
                self.page_index = target;
                self.page_input = (target + 1).to_string();
                self.scroll_to_page = Some(target);
            }
        }

        // Continuous Scrollable PDF Page Canvas
        let canvas_bg = match theme {
            StudioTheme::Light => Color32::from_rgb(226, 231, 240),
            StudioTheme::Dark => Color32::from_rgb(16, 20, 28),
        };
        egui::Frame::none()
            .fill(canvas_bg)
            .rounding(Rounding::same(8.0))
            .inner_margin(egui::Margin::same(10.0))
            .show(ui, |ui| {
                if let Some(msg) = &self.loading_msg {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(msg);
                    });
                }

                if let Some(err) = &self.error_msg {
                    ui.colored_label(Color32::from_rgb(215, 95, 55), err);
                    ui.add_space(6.0);
                    if primary_cta_button(ui, "Open Official LEGO Instructions in Browser").clicked() {
                        open_external(&lego_instructions_url(&self.set_num));
                    }
                    return;
                }

                if self.page_count == 0 {
                    return;
                }

                let avail_w = (ui.available_width() - 28.0).max(320.0);
                let mut pages_to_request: Vec<u32> = Vec::new();
                let mut first_visible_page: Option<u32> = None;
                let scroll_target = self.scroll_to_page.take();

                egui::ScrollArea::both()
                    .id_salt(("pdf_continuous_scroll", &self.set_num, self.active_booklet_idx))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            for p in 0..self.page_count {
                                let cached = self.page_textures.get(&p);
                                let aspect = cached
                                    .map(|(_, sz)| if sz.x > 1.0 { sz.y / sz.x } else { self.default_aspect })
                                    .unwrap_or(self.default_aspect);
                                let display_w = avail_w * self.zoom;
                                let display_h = display_w * aspect;

                                let frame_resp = egui::Frame::none()
                                    .fill(Color32::WHITE)
                                    .rounding(Rounding::same(4.0))
                                    .stroke(egui::Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgb(180, 188, 202),
                                    ))
                                    .show(ui, |ui| {
                                        let (rect, _) = ui.allocate_exact_size(
                                            Vec2::new(display_w, display_h),
                                            egui::Sense::hover(),
                                        );
                                        if let Some((tex, _)) = cached {
                                            ui.painter().image(
                                                tex.id(),
                                                rect,
                                                egui::Rect::from_min_max(
                                                    egui::pos2(0.0, 0.0),
                                                    egui::pos2(1.0, 1.0),
                                                ),
                                                Color32::WHITE,
                                            );
                                        } else {
                                            ui.painter().text(
                                                rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                format!("Loading page {} / {}...", p + 1, self.page_count),
                                                egui::FontId::proportional(14.0),
                                                Color32::from_gray(130),
                                            );
                                        }
                                    });

                                let page_rect = frame_resp.response.rect;
                                if scroll_target == Some(p) {
                                    ui.scroll_to_rect(page_rect, Some(egui::Align::TOP));
                                }
                                if first_visible_page.is_none() && ui.is_rect_visible(page_rect) {
                                    first_visible_page = Some(p);
                                }
                                // Lazy-render visible pages plus 1-page lookahead above & below
                                if ui.is_rect_visible(page_rect.expand2(Vec2::new(0.0, display_h * 1.1)))
                                    && cached.is_none()
                                {
                                    pages_to_request.push(p);
                                }

                                ui.label(
                                    egui::RichText::new(format!("Page {} of {}", p + 1, self.page_count))
                                        .weak()
                                        .size(11.5),
                                );
                                ui.add_space(10.0);
                            }
                        });
                    });

                if let Some(vis_p) = first_visible_page {
                    if scroll_target.is_none() && vis_p != self.page_index {
                        self.page_index = vis_p;
                        if !page_input_has_focus {
                            self.page_input = (vis_p + 1).to_string();
                        }
                    }
                }
                for p in pages_to_request {
                    self.request_page_render(p);
                }
            });
    }
}

/// Renders a single PDF page to RGBA pixels using Windows' built-in `Windows.Data.Pdf` API.
#[cfg(windows)]
fn render_pdf_page_rgba(
    pdf_path: &Path,
    page_index: u32,
    target_width: u32,
) -> Result<(u32, usize, usize, Vec<u8>)> {
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

    let abs_path = pdf_path
        .canonicalize()
        .unwrap_or_else(|_| pdf_path.to_path_buf());
    // Strip Windows extended-length prefix `\\?\` because StorageFile::GetFileFromPathAsync rejects it
    let path_str = abs_path
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();

    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(&path_str))
        .context("StorageFile::GetFileFromPathAsync failed")?
        .get()
        .context("Failed to open PDF StorageFile")?;

    let doc = PdfDocument::LoadFromFileAsync(&file)
        .context("PdfDocument::LoadFromFileAsync failed")?
        .get()
        .context("Failed to load PDF document")?;

    let page_count = doc.PageCount().context("Failed to read PDF page count")?;
    if page_count == 0 {
        anyhow::bail!("PDF contains 0 pages");
    }
    let clamped_idx = page_index.min(page_count - 1);
    let page = doc
        .GetPage(clamped_idx)
        .with_context(|| format!("Failed to get PDF page {}", clamped_idx + 1))?;

    let opts = PdfPageRenderOptions::new()?;
    opts.SetDestinationWidth(target_width)?;

    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&stream, &opts)?
        .get()
        .context("Failed to render PDF page to stream")?;

    let size = stream.Size()? as usize;
    stream.Seek(0)?;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size as u32)?.get()?;
    let mut png_bytes = vec![0u8; size];
    reader.ReadBytes(&mut png_bytes)?;

    let decoded = image::load_from_memory(&png_bytes)
        .context("Failed to decode rendered PDF page image")?
        .to_rgba8();
    let (w, h) = decoded.dimensions();
    Ok((page_count, w as usize, h as usize, decoded.into_raw()))
}

#[cfg(not(windows))]
fn render_pdf_page_rgba(
    _pdf_path: &Path,
    _page_index: u32,
    _target_width: u32,
) -> Result<(u32, usize, usize, Vec<u8>)> {
    anyhow::bail!("Embedded PDF rendering is currently implemented for Windows; use 'Open PDF Externally'.")
}
