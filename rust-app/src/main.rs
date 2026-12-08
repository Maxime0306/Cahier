#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use cahier_core::audio::{play_audio_file, AudioRecorder};
use cahier_core::backup::{export_full_backup_zip, git_snapshot_data_dir, sync_to_folder};
use cahier_core::doc_import::{import_docx_to_markdown, import_pdf_to_markdown};
use cahier_core::exporter::{
    export_docx, export_html, export_markdown, export_pdf, export_subject_polycopie_docx,
    export_subject_polycopie_pdf, export_txt,
};
use cahier_core::grammar::check_grammar;
use cahier_core::importer::extract_revision_decks;
use cahier_core::models::{
    AppSettings, DeckType, DetailLevel, NoteCreate, NoteDetail, NoteKind, NoteMeta, NoteUpdate,
    PromptAction, PromptRequest, RevisionDeck,
};
use cahier_core::prompt_builder::{
    build_document_conversion_prompt, build_prompt, detect_preset_id, prompt_preset_by_id,
    DEFAULT_GEMINI_BASE_PROMPT,
};
use cahier_core::srs::{
    export_deck_anki_apkg, export_deck_anki_csv, format_interval_label, preview_next_interval_days,
    sm2_review,
};
use cahier_core::storage::{extract_wikilinks, slugify_filename, Storage};
use cahier_core::syntax::{highlight_code_lines, HighlightSpan};
use cahier_core::templates::template_by_index;
use chrono::Utc;
use image::{ImageFormat, Rgba, RgbaImage};
use regex::{Regex, RegexBuilder};
use slint::{
    Color, ComponentHandle, Image as SlintImage, Model, ModelRc, SharedPixelBuffer, SharedString,
    Timer, TimerMode, VecModel,
};

slint::include_modules!();

const CANVAS_W: u32 = 860;
const CANVAS_H: u32 = 440;

#[derive(Clone)]
struct SymbolSpec {
    sym: &'static str,
    latex: &'static str,
    name: &'static str,
}

fn symbol_catalog(cat: usize) -> Vec<SymbolSpec> {
    match cat {
        0 => vec![
            SymbolSpec { sym: "∀", latex: "\\forall", name: "pour tout quantificateur universel" },
            SymbolSpec { sym: "∃", latex: "\\exists", name: "il existe quantificateur existentiel" },
            SymbolSpec { sym: "∄", latex: "\\nexists", name: "il n'existe pas" },
            SymbolSpec { sym: "¬", latex: "\\neg", name: "non negation logique" },
            SymbolSpec { sym: "∧", latex: "\\land", name: "et logique conjonction" },
            SymbolSpec { sym: "∨", latex: "\\lor", name: "ou logique disjonction" },
            SymbolSpec { sym: "⊕", latex: "\\oplus", name: "ou exclusif xor" },
            SymbolSpec { sym: "⇒", latex: "\\Rightarrow", name: "implique implication" },
            SymbolSpec { sym: "⇔", latex: "\\Leftrightarrow", name: "equivalent si et seulement si" },
            SymbolSpec { sym: "⊢", latex: "\\vdash", name: "deduction syntaxique prouve" },
            SymbolSpec { sym: "⊨", latex: "\\models", name: "satisfaction semantique modele" },
            SymbolSpec { sym: "⊤", latex: "\\top", name: "vrai tautologie top" },
            SymbolSpec { sym: "⊥", latex: "\\bot", name: "faux contradiction bottom" },
            SymbolSpec { sym: "≡", latex: "\\equiv", name: "equivalent congru" },
            SymbolSpec { sym: "∴", latex: "\\therefore", name: "donc par consequent" },
            SymbolSpec { sym: "∵", latex: "\\because", name: "car parce que" },
        ],
        1 => vec![
            SymbolSpec { sym: "∈", latex: "\\in", name: "appartient element" },
            SymbolSpec { sym: "∉", latex: "\\notin", name: "n'appartient pas" },
            SymbolSpec { sym: "⊂", latex: "\\subset", name: "inclus strictement" },
            SymbolSpec { sym: "⊆", latex: "\\subseteq", name: "inclus ou egal" },
            SymbolSpec { sym: "∪", latex: "\\cup", name: "union" },
            SymbolSpec { sym: "∩", latex: "\\cap", name: "intersection" },
            SymbolSpec { sym: "∅", latex: "\\emptyset", name: "ensemble vide" },
            SymbolSpec { sym: "∖", latex: "\\setminus", name: "difference prive de" },
            SymbolSpec { sym: "×", latex: "\\times", name: "produit cartesien" },
            SymbolSpec { sym: "ℕ", latex: "\\mathbb{N}", name: "entiers naturels N" },
            SymbolSpec { sym: "ℤ", latex: "\\mathbb{Z}", name: "entiers relatifs Z" },
            SymbolSpec { sym: "ℚ", latex: "\\mathbb{Q}", name: "rationnels Q" },
            SymbolSpec { sym: "ℝ", latex: "\\mathbb{R}", name: "reels R" },
            SymbolSpec { sym: "ℂ", latex: "\\mathbb{C}", name: "complexes C" },
            SymbolSpec { sym: "≤", latex: "\\leq", name: "inferieur ou egal" },
            SymbolSpec { sym: "≥", latex: "\\geq", name: "superieur ou egal" },
            SymbolSpec { sym: "≠", latex: "\\neq", name: "different" },
            SymbolSpec { sym: "≈", latex: "\\approx", name: "environ egal" },
        ],
        2 => vec![
            SymbolSpec { sym: "∑", latex: "\\sum_{i=1}^{n}", name: "somme sigma" },
            SymbolSpec { sym: "∏", latex: "\\prod_{i=1}^{n}", name: "produit pi" },
            SymbolSpec { sym: "∫", latex: "\\int_{a}^{b}", name: "integrale" },
            SymbolSpec { sym: "∂", latex: "\\partial", name: "derivee partielle" },
            SymbolSpec { sym: "∇", latex: "\\nabla", name: "gradient nabla" },
            SymbolSpec { sym: "√", latex: "\\sqrt{x}", name: "racine carree sqrt" },
            SymbolSpec { sym: "∞", latex: "\\infty", name: "infini" },
            SymbolSpec { sym: "±", latex: "\\pm", name: "plus ou moins" },
            SymbolSpec { sym: "·", latex: "\\cdot", name: "point multiplication" },
            SymbolSpec { sym: "÷", latex: "\\div", name: "division" },
            SymbolSpec { sym: "a/b", latex: "\\frac{a}{b}", name: "fraction" },
            SymbolSpec { sym: "lim", latex: "\\lim_{n \\to \\infty}", name: "limite" },
            SymbolSpec { sym: "→", latex: "\\to", name: "tend vers" },
            SymbolSpec { sym: "↦", latex: "\\mapsto", name: "associe fonction" },
            SymbolSpec { sym: "°", latex: "^\\circ", name: "degre" },
        ],
        3 => vec![
            SymbolSpec { sym: "α", latex: "\\alpha", name: "alpha" },
            SymbolSpec { sym: "β", latex: "\\beta", name: "beta" },
            SymbolSpec { sym: "γ", latex: "\\gamma", name: "gamma" },
            SymbolSpec { sym: "δ", latex: "\\delta", name: "delta" },
            SymbolSpec { sym: "ε", latex: "\\varepsilon", name: "epsilon" },
            SymbolSpec { sym: "θ", latex: "\\theta", name: "theta" },
            SymbolSpec { sym: "λ", latex: "\\lambda", name: "lambda" },
            SymbolSpec { sym: "μ", latex: "\\mu", name: "mu" },
            SymbolSpec { sym: "π", latex: "\\pi", name: "pi" },
            SymbolSpec { sym: "ρ", latex: "\\rho", name: "rho" },
            SymbolSpec { sym: "σ", latex: "\\sigma", name: "sigma" },
            SymbolSpec { sym: "τ", latex: "\\tau", name: "tau" },
            SymbolSpec { sym: "φ", latex: "\\varphi", name: "phi" },
            SymbolSpec { sym: "ω", latex: "\\omega", name: "omega" },
            SymbolSpec { sym: "Δ", latex: "\\Delta", name: "Delta" },
            SymbolSpec { sym: "Θ", latex: "\\Theta", name: "Theta" },
            SymbolSpec { sym: "Σ", latex: "\\Sigma", name: "Sigma" },
            SymbolSpec { sym: "Ω", latex: "\\Omega", name: "Omega" },
        ],
        _ => vec![
            SymbolSpec { sym: "O(n)", latex: "O(n)", name: "grand O complexite" },
            SymbolSpec { sym: "O(log n)", latex: "O(\\log n)", name: "complexite logarithmique" },
            SymbolSpec { sym: "O(n log n)", latex: "O(n \\log n)", name: "complexite quasi-lineaire" },
            SymbolSpec { sym: "Θ(n)", latex: "\\Theta(n)", name: "theta complexite" },
            SymbolSpec { sym: "Ω(n)", latex: "\\Omega(n)", name: "omega complexite" },
            SymbolSpec { sym: "←", latex: "\\leftarrow", name: "affectation" },
            SymbolSpec { sym: "→", latex: "\\rightarrow", name: "transition pointeur" },
            SymbolSpec { sym: "↔", latex: "\\leftrightarrow", name: "bidirectionnel" },
            SymbolSpec { sym: "≪", latex: "\\ll", name: "decalage gauche bitshift" },
            SymbolSpec { sym: "≫", latex: "\\gg", name: "decalage droite bitshift" },
            SymbolSpec { sym: "⌊x⌋", latex: "\\lfloor x \\rfloor", name: "floor partie entiere" },
            SymbolSpec { sym: "⌈x⌉", latex: "\\lceil x \\rceil", name: "ceil partie entiere" },
            SymbolSpec { sym: "⋈", latex: "\\bowtie", name: "jointure sql join" },
            SymbolSpec { sym: "⟕", latex: "\\mathbin{\\text{⟕}}", name: "left join sql" },
            SymbolSpec { sym: "⟖", latex: "\\mathbin{\\text{⟖}}", name: "right join sql" },
            SymbolSpec { sym: "Σ*", latex: "\\Sigma^*", name: "etoile kleene automate" },
            SymbolSpec { sym: "∘", latex: "\\circ", name: "composition" },
            SymbolSpec { sym: "∥", latex: "\\parallel", name: "parallele" },
        ],
    }
}

struct SelectionBox {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    base: RgbaImage,
    patch: RgbaImage,
    dragging: bool,
    drag_start_x: i32,
    drag_start_y: i32,
    orig_x: i32,
    orig_y: i32,
}

#[derive(Clone)]
enum DrawOp {
    Polyline { pts: Vec<(i32, i32)>, color: String, width: i32 },
    Line { x0: i32, y0: i32, x1: i32, y1: i32, color: String, width: i32 },
    Arrow { x0: i32, y0: i32, x1: i32, y1: i32, color: String, width: i32 },
    Rect { x0: i32, y0: i32, x1: i32, y1: i32, color: String, width: i32 },
    Ellipse { x0: i32, y0: i32, x1: i32, y1: i32, color: String, width: i32 },
    Text { x: i32, y: i32, text: String, color: String, size: f32 },
}

struct DrawEngine {
    canvas: RgbaImage,
    snapshot: Option<RgbaImage>,
    history: Vec<RgbaImage>,
    history_idx: usize,
    tool: String,
    color: Rgba<u8>,
    color_hex: String,
    width: i32,
    grid: bool,
    drawing: bool,
    selecting: bool,
    start_x: i32,
    start_y: i32,
    last_x: i32,
    last_y: i32,
    active_stroke: Vec<(i32, i32)>,
    ops: Vec<DrawOp>,
    selection: Option<SelectionBox>,
    editing_filename: Option<String>,
}

impl DrawEngine {
    fn new(color_hex: &str, width: i32, grid: bool) -> Self {
        let mut engine = Self {
            canvas: RgbaImage::new(CANVAS_W, CANVAS_H),
            snapshot: None,
            history: Vec::new(),
            history_idx: 0,
            tool: "pen".to_string(),
            color: parse_hex_color(color_hex),
            color_hex: color_hex.to_string(),
            width: width.clamp(1, 24),
            grid,
            drawing: false,
            selecting: false,
            start_x: 0,
            start_y: 0,
            last_x: 0,
            last_y: 0,
            active_stroke: Vec::new(),
            ops: Vec::new(),
            selection: None,
            editing_filename: None,
        };
        engine.reset();
        engine
    }

    fn reset(&mut self) {
        self.selection = None;
        self.selecting = false;
        self.drawing = false;
        self.active_stroke.clear();
        self.ops.clear();
        fill_background(&mut self.canvas, 0, 0, CANVAS_W, CANVAS_H, self.grid);
        self.history.clear();
        self.history.push(self.canvas.clone());
        self.history_idx = 0;
    }

    fn export_svg(&self) -> String {
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {CANVAS_W} {CANVAS_H}\" width=\"{CANVAS_W}\" height=\"{CANVAS_H}\">\n\
             <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n"
        );
        if self.grid {
            for x in (24..CANVAS_W).step_by(24) {
                svg.push_str(&format!("<line x1=\"{x}\" y1=\"0\" x2=\"{x}\" y2=\"{CANVAS_H}\" stroke=\"#ecebe8\" stroke-width=\"1\"/>\n"));
            }
            for y in (24..CANVAS_H).step_by(24) {
                svg.push_str(&format!("<line x1=\"0\" y1=\"{y}\" x2=\"{CANVAS_W}\" y2=\"{y}\" stroke=\"#ecebe8\" stroke-width=\"1\"/>\n"));
            }
        }
        for op in &self.ops {
            match op {
                DrawOp::Polyline { pts, color, width } if !pts.is_empty() => {
                    let pts_str: String = pts.iter().map(|(x, y)| format!("{x},{y}")).collect::<Vec<_>>().join(" ");
                    svg.push_str(&format!(
                        "<polyline fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" points=\"{pts_str}\"/>\n"
                    ));
                }
                DrawOp::Line { x0, y0, x1, y1, color, width } => {
                    svg.push_str(&format!(
                        "<line x1=\"{x0}\" y1=\"{y0}\" x2=\"{x1}\" y2=\"{y1}\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-linecap=\"round\"/>\n"
                    ));
                }
                DrawOp::Arrow { x0, y0, x1, y1, color, width } => {
                    let angle = ((*y1 - *y0) as f32).atan2((*x1 - *x0) as f32);
                    let head = (*width as f32 * 3.5).max(10.0);
                    let a1 = angle - std::f32::consts::FRAC_PI_6;
                    let a2 = angle + std::f32::consts::FRAC_PI_6;
                    let ax1 = (*x1 as f32 - head * a1.cos()).round() as i32;
                    let ay1 = (*y1 as f32 - head * a1.sin()).round() as i32;
                    let ax2 = (*x1 as f32 - head * a2.cos()).round() as i32;
                    let ay2 = (*y1 as f32 - head * a2.sin()).round() as i32;
                    svg.push_str(&format!(
                        "<line x1=\"{x0}\" y1=\"{y0}\" x2=\"{x1}\" y2=\"{y1}\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-linecap=\"round\"/>\n\
                         <polyline fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-linecap=\"round\" points=\"{ax1},{ay1} {x1},{y1} {ax2},{ay2}\"/>\n"
                    ));
                }
                DrawOp::Rect { x0, y0, x1, y1, color, width } => {
                    let rx = x0.min(x1);
                    let ry = y0.min(y1);
                    let rw = (x1 - x0).abs();
                    let rh = (y1 - y0).abs();
                    svg.push_str(&format!(
                        "<rect x=\"{rx}\" y=\"{ry}\" width=\"{rw}\" height=\"{rh}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\"/>\n"
                    ));
                }
                DrawOp::Ellipse { x0, y0, x1, y1, color, width } => {
                    let cx = (x0 + x1) as f32 / 2.0;
                    let cy = (y0 + y1) as f32 / 2.0;
                    let rx = ((x1 - x0).abs() as f32 / 2.0).max(1.0);
                    let ry = ((y1 - y0).abs() as f32 / 2.0).max(1.0);
                    svg.push_str(&format!(
                        "<ellipse cx=\"{cx:.1}\" cy=\"{cy:.1}\" rx=\"{rx:.1}\" ry=\"{ry:.1}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\"/>\n"
                    ));
                }
                DrawOp::Text { x, y, text, color, size } => {
                    let esc = text
                        .replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;");
                    svg.push_str(&format!(
                        "<text x=\"{x}\" y=\"{y}\" fill=\"{color}\" font-family=\"sans-serif\" font-size=\"{size:.0}\">{esc}</text>\n"
                    ));
                }
                _ => {}
            }
        }
        svg.push_str("</svg>\n");
        svg
    }

    fn push_history(&mut self) {
        self.history.truncate(self.history_idx + 1);
        self.history.push(self.canvas.clone());
        if self.history.len() > 35 {
            self.history.remove(0);
        }
        self.history_idx = self.history.len() - 1;
    }

    fn undo(&mut self) {
        self.commit_selection(false);
        if self.history_idx > 0 {
            self.history_idx -= 1;
            self.canvas = self.history[self.history_idx].clone();
        }
    }

    fn redo(&mut self) {
        self.commit_selection(false);
        if self.history_idx + 1 < self.history.len() {
            self.history_idx += 1;
            self.canvas = self.history[self.history_idx].clone();
        }
    }

    fn commit_selection(&mut self, push_hist: bool) {
        if let Some(sel) = self.selection.take() {
            self.canvas = sel.base;
            blit_alpha(&mut self.canvas, &sel.patch, sel.x, sel.y);
            if push_hist {
                self.push_history();
            }
        }
    }

    fn to_slint_image(&self) -> SlintImage {
        let mut buf = SharedPixelBuffer::<slint::Rgba8Pixel>::new(CANVAS_W, CANVAS_H);
        if let Some(ref sel) = self.selection {
            let mut display = sel.base.clone();
            blit_alpha(&mut display, &sel.patch, sel.x, sel.y);
            draw_dashed_rect(&mut display, sel.x, sel.y, sel.w as i32, sel.h as i32);
            buf.make_mut_bytes().copy_from_slice(display.as_raw());
        } else {
            buf.make_mut_bytes().copy_from_slice(self.canvas.as_raw());
        }
        SlintImage::from_rgba8(buf)
    }

    fn encode_png(&mut self) -> Result<Vec<u8>, String> {
        self.commit_selection(true);
        let mut bytes = Vec::new();
        let dyn_img = image::DynamicImage::ImageRgba8(self.canvas.clone());
        dyn_img
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .map_err(|e| format!("Erreur encodage PNG: {e}"))?;
        Ok(bytes)
    }
}

fn parse_hex_color(hex: &str) -> Rgba<u8> {
    let h = hex.trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Rgba([r, g, b, 255]);
        }
    }
    Rgba([47, 47, 47, 255])
}

fn fill_background(img: &mut RgbaImage, rx: u32, ry: u32, rw: u32, rh: u32, grid: bool) {
    let x_end = (rx + rw).min(img.width());
    let y_end = (ry + rh).min(img.height());
    for y in ry..y_end {
        for x in rx..x_end {
            let is_grid = grid && ((x > 0 && x % 24 == 0) || (y > 0 && y % 24 == 0));
            let px = if is_grid {
                Rgba([236, 235, 232, 255])
            } else {
                Rgba([255, 255, 255, 255])
            };
            img.put_pixel(x, y, px);
        }
    }
}

fn erase_disc_preserving_grid(img: &mut RgbaImage, cx: i32, cy: i32, radius: i32, grid: bool) {
    let r2 = radius * radius;
    let w = img.width() as i32;
    let h = img.height() as i32;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy <= r2 {
                let x = cx + dx;
                let y = cy + dy;
                if x >= 0 && x < w && y >= 0 && y < h {
                    let xu = x as u32;
                    let yu = y as u32;
                    let is_grid = grid && ((xu > 0 && xu % 24 == 0) || (yu > 0 && yu % 24 == 0));
                    let bg = if is_grid {
                        Rgba([236, 235, 232, 255])
                    } else {
                        Rgba([255, 255, 255, 255])
                    };
                    img.put_pixel(xu, yu, bg);
                }
            }
        }
    }
}

fn erase_thick_line(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, width: i32, grid: bool) {
    let radius = (width / 2).max(4);
    let dx = (x1 - x0) as f32;
    let dy = (y1 - y0) as f32;
    let steps = dx.abs().max(dy.abs()).max(1.0) as i32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = (x0 as f32 + dx * t).round() as i32;
        let y = (y0 as f32 + dy * t).round() as i32;
        erase_disc_preserving_grid(img, x, y, radius, grid);
    }
}

fn put_disc(img: &mut RgbaImage, cx: i32, cy: i32, radius: i32, color: Rgba<u8>) {
    let r2 = radius * radius;
    let w = img.width() as i32;
    let h = img.height() as i32;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy <= r2 {
                let x = cx + dx;
                let y = cy + dy;
                if x >= 0 && x < w && y >= 0 && y < h {
                    img.put_pixel(x as u32, y as u32, color);
                }
            }
        }
    }
}

fn draw_thick_line(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, width: i32, color: Rgba<u8>) {
    let radius = (width / 2).max(1);
    let dx = (x1 - x0) as f32;
    let dy = (y1 - y0) as f32;
    let steps = dx.abs().max(dy.abs()).max(1.0) as i32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = (x0 as f32 + dx * t).round() as i32;
        let y = (y0 as f32 + dy * t).round() as i32;
        put_disc(img, x, y, radius, color);
    }
}

fn draw_arrow(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, width: i32, color: Rgba<u8>) {
    draw_thick_line(img, x0, y0, x1, y1, width, color);
    let angle = ((y1 - y0) as f32).atan2((x1 - x0) as f32);
    let head = (width as f32 * 3.5).max(10.0);
    let a1 = angle - std::f32::consts::FRAC_PI_6;
    let a2 = angle + std::f32::consts::FRAC_PI_6;
    draw_thick_line(
        img,
        x1,
        y1,
        (x1 as f32 - head * a1.cos()).round() as i32,
        (y1 as f32 - head * a1.sin()).round() as i32,
        width,
        color,
    );
    draw_thick_line(
        img,
        x1,
        y1,
        (x1 as f32 - head * a2.cos()).round() as i32,
        (y1 as f32 - head * a2.sin()).round() as i32,
        width,
        color,
    );
}

fn draw_rect_outline(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, width: i32, color: Rgba<u8>) {
    let lx = x0.min(x1);
    let rx = x0.max(x1);
    let ty = y0.min(y1);
    let by = y0.max(y1);
    draw_thick_line(img, lx, ty, rx, ty, width, color);
    draw_thick_line(img, rx, ty, rx, by, width, color);
    draw_thick_line(img, rx, by, lx, by, width, color);
    draw_thick_line(img, lx, by, lx, ty, width, color);
}

fn draw_ellipse_outline(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, width: i32, color: Rgba<u8>) {
    let cx = (x0 + x1) as f32 / 2.0;
    let cy = (y0 + y1) as f32 / 2.0;
    let rx = ((x1 - x0).abs() as f32 / 2.0).max(1.0);
    let ry = ((y1 - y0).abs() as f32 / 2.0).max(1.0);
    let steps = ((rx + ry) * 2.5).max(40.0) as i32;
    let radius = (width / 2).max(1);
    for i in 0..=steps {
        let theta = (i as f32 / steps as f32) * std::f32::consts::TAU;
        let px = (cx + rx * theta.cos()).round() as i32;
        let py = (cy + ry * theta.sin()).round() as i32;
        put_disc(img, px, py, radius, color);
    }
}

fn draw_dashed_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32) {
    let accent = Rgba([35, 131, 226, 255]);
    let iw = img.width() as i32;
    let ih = img.height() as i32;
    let mut plot = |px: i32, py: i32, step: i32| {
        if (step / 5) % 2 == 0 && px >= 0 && px < iw && py >= 0 && py < ih {
            img.put_pixel(px as u32, py as u32, accent);
        }
    };
    for i in 0..=w {
        plot(x + i, y, i);
        plot(x + i, y + h, i);
    }
    for j in 0..=h {
        plot(x, y + j, j);
        plot(x + w, y + j, j);
    }
}

fn blit_alpha(dst: &mut RgbaImage, src: &RgbaImage, ox: i32, oy: i32) {
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    for y in 0..src.height() as i32 {
        for x in 0..src.width() as i32 {
            let px = src.get_pixel(x as u32, y as u32);
            if px[3] == 0 {
                continue;
            }
            let tx = ox + x;
            let ty = oy + y;
            if tx >= 0 && tx < dw && ty >= 0 && ty < dh {
                dst.put_pixel(tx as u32, ty as u32, *px);
            }
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '*' => [0x00, 0x15, 0x0E, 0x1F, 0x0E, 0x15, 0x00],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '?' => [0x0E, 0x11, 0x01, 0x06, 0x04, 0x00, 0x04],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        ' ' => [0x00; 7],
        _ => [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F],
    }
}

fn system_ui_font() -> Option<FontArc> {
    for candidate in [
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    ] {
        if let Ok(bytes) = fs::read(candidate) {
            if let Ok(f) = FontArc::try_from_vec(bytes) {
                return Some(f);
            }
        }
    }
    None
}

fn draw_vector_text(img: &mut RgbaImage, start_x: i32, start_y: i32, text: &str, px_size: f32, color: Rgba<u8>) {
    let Some(font) = system_ui_font() else {
        draw_bitmap_text(img, start_x, start_y, text, ((px_size / 6.0).round() as i32).max(2), color);
        return;
    };
    let scale = PxScale::from(px_size.max(14.0));
    let scaled = font.as_scaled(scale);
    let mut caret_x = start_x as f32;
    let baseline_y = (start_y as f32) + scaled.ascent();
    let iw = img.width() as i32;
    let ih = img.height() as i32;
    let mut prev_glyph: Option<ab_glyph::GlyphId> = None;

    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(prev) = prev_glyph {
            caret_x += scaled.kern(prev, gid);
        }
        let glyph = gid.with_scale_and_position(scale, ab_glyph::point(caret_x, baseline_y));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px >= 0 && px < iw && py >= 0 && py < ih && cov > 0.02 {
                    let dst = img.get_pixel(px as u32, py as u32);
                    let a = cov.clamp(0.0, 1.0);
                    let inv = 1.0 - a;
                    let r = ((color[0] as f32) * a + (dst[0] as f32) * inv).round() as u8;
                    let g = ((color[1] as f32) * a + (dst[1] as f32) * inv).round() as u8;
                    let b = ((color[2] as f32) * a + (dst[2] as f32) * inv).round() as u8;
                    img.put_pixel(px as u32, py as u32, Rgba([r, g, b, 255]));
                }
            });
        }
        caret_x += scaled.h_advance(gid);
        prev_glyph = Some(gid);
    }
}

fn draw_bitmap_text(img: &mut RgbaImage, start_x: i32, start_y: i32, text: &str, scale: i32, color: Rgba<u8>) {
    let sc = scale.clamp(2, 5);
    let mut cx = start_x;
    let iw = img.width() as i32;
    let ih = img.height() as i32;
    for ch in text.chars() {
        let ascii = match ch {
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' => 'E',
            'à' | 'â' | 'ä' | 'À' | 'Â' => 'A',
            'ù' | 'û' | 'ü' | 'Ù' => 'U',
            'ô' | 'ö' | 'Ô' => 'O',
            'î' | 'ï' | 'Î' => 'I',
            'ç' | 'Ç' => 'C',
            other => other,
        };
        let rows = glyph_5x7(ascii);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    for sy in 0..sc {
                        for sx in 0..sc {
                            let px = cx + (rx as i32) * sc + sx;
                            let py = start_y + (ry as i32) * sc + sy;
                            if px >= 0 && px < iw && py >= 0 && py < ih {
                                img.put_pixel(px as u32, py as u32, color);
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * sc;
    }
}

fn format_mm_ss(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn load_png_as_slint_image(path: &std::path::Path) -> Option<SlintImage> {
    let dyn_img = image::open(path).ok()?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut buf = SharedPixelBuffer::<slint::Rgba8Pixel>::new(w, h);
    buf.make_mut_bytes().copy_from_slice(rgba.as_raw());
    Some(SlintImage::from_rgba8(buf))
}

fn empty_preview_block() -> PreviewBlock {
    PreviewBlock {
        kind: "".into(),
        text: "".into(),
        bold_prefix: "".into(),
        italic: false,
        indent: 0,
        lang: "".into(),
        image: SlintImage::default(),
        image_filename: "".into(),
        image_alt: "".into(),
        checked: false,
        source_line: -1,
        callout_type: "".into(),
        callout_title: "".into(),
        code_lines: ModelRc::default(),
        table_header: ModelRc::default(),
        table_rows: ModelRc::default(),
        math_lines: ModelRc::default(),
        audio_filename: "".into(),
        audio_label: "".into(),
    }
}

fn to_superscript(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let mapped = match ch {
            '0' | '⁰' => '⁰', '1' | '¹' => '¹', '2' | '²' => '²', '3' | '³' => '³',
            '4' | '⁴' => '⁴', '5' | '⁵' => '⁵', '6' | '⁶' => '⁶', '7' | '⁷' => '⁷',
            '8' | '⁸' => '⁸', '9' | '⁹' => '⁹',
            '+' | '⁺' => '⁺', '-' | '⁻' => '⁻', '=' | '⁼' => '⁼', '(' | '⁽' => '⁽', ')' | '⁾' => '⁾',
            'n' | 'ⁿ' => 'ⁿ', 'i' | 'ⁱ' => 'ⁱ', 'm' | 'ᵐ' => 'ᵐ', 'k' | 'ᵏ' => 'ᵏ',
            'T' | 'ᵀ' => 'ᵀ', 't' | 'ᵗ' => 'ᵗ', 'x' | 'ˣ' => 'ˣ', 'p' | 'ᵖ' => 'ᵖ',
            ' ' => ' ',
            _ => return format!("^({s})"),
        };
        out.push(mapped);
    }
    out
}

fn to_subscript(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let mapped = match ch {
            '0' => '₀', '1' => '₁', '2' => '₂', '3' => '₃', '4' => '₄',
            '5' => '₅', '6' => '₆', '7' => '₇', '8' => '₈', '9' => '₉',
            '+' => '₊', '-' => '₋', '=' => '₌', '(' => '₍', ')' => '₎',
            'i' => 'ᵢ', 'j' => 'ⱼ', 'k' => 'ₖ', 'n' => 'ₙ', 'm' => 'ₘ',
            'a' => 'ₐ', 'e' => 'ₑ', 'o' => 'ₒ', 'x' => 'ₓ', 'p' => 'ₚ',
            'r' => 'ᵣ', 's' => 'ₛ', 't' => 'ₜ', 'u' => 'ᵤ', 'v' => 'ᵥ',
            _ => return format!("_{s}"),
        };
        out.push(mapped);
    }
    out
}

/// Remplace une commande LaTeX à argument entre accolades imbriquées (ex: `\substack{...}`, `\xrightarrow{...}`).
fn replace_balanced_cmd<F>(input: &str, cmd: &str, mut transform: F) -> String
where
    F: FnMut(&str) -> String,
{
    let needle = format!("{cmd}{{");
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(&needle) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + needle.len()..];
        let mut depth = 1usize;
        let mut end_idx = None;
        for (i, ch) in after.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end_idx = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(end) = end_idx {
            out.push_str(&transform(&after[..end]));
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[pos..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

fn parse_braced_arg(input: &str) -> Option<(&str, &str)> {
    let trimmed = input.trim_start();
    if !trimmed.starts_with('{') {
        return None;
    }
    let after = &trimmed[1..];
    let mut depth = 1usize;
    for (i, ch) in after.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&after[..i], &after[i + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// Remplace une commande LaTeX à deux arguments entre accolades imbriquées (ex: `\frac{a}{b}`, `\stackrel{?}{=}`).
fn replace_balanced_cmd2<F>(input: &str, cmd: &str, mut transform: F) -> String
where
    F: FnMut(&str, &str) -> String,
{
    let needle = format!("{cmd}{{");
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(&needle) {
        out.push_str(&rest[..pos]);
        let after_cmd = &rest[pos + cmd.len()..];
        if let Some((arg1, rem1)) = parse_braced_arg(after_cmd) {
            if let Some((arg2, rem2)) = parse_braced_arg(rem1) {
                out.push_str(&transform(arg1, arg2));
                rest = rem2;
                continue;
            }
        }
        out.push_str(&rest[pos..pos + needle.len()]);
        rest = &rest[pos + needle.len()..];
    }
    out.push_str(rest);
    out
}

macro_rules! cached_regex {
    ($name:ident, $pat:expr) => {
        fn $name() -> &'static Regex {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new($pat).expect("valid static regex"))
        }
    };
}

cached_regex!(rx_latex_matrix, r"(?s)\\begin\{([pbvV]?)matrix\}(.*?)\\end\{[pbvV]?matrix\}");
cached_regex!(rx_latex_array, r"(?s)\\begin\{array\}\{[^{}]*\}(.*?)\\end\{array\}");
cached_regex!(rx_latex_cases, r"(?s)\\begin\{(?:cases|aligned|align\*?)\}(.*?)\\end\{(?:cases|aligned|align\*?)\}");
cached_regex!(rx_latex_text, r"\\(?:text|mathrm|operatorname|mathbf|textbf|mathit)\{([^{}]*)\}");
cached_regex!(rx_latex_mathbb, r"\\mathbb\{([A-Za-z])\}");
cached_regex!(rx_latex_mathcal, r"\\mathcal\{([A-Za-z])\}");
cached_regex!(rx_latex_vec, r"\\vec\{([^{}]+)\}");
cached_regex!(rx_latex_overline, r"\\overline\{([^{}]+)\}");
cached_regex!(rx_latex_sqrt, r"\\sqrt\{([^{}]+)\}");
cached_regex!(rx_latex_frac, r"\\frac\{([^{}]+)\}\{([^{}]+)\}");
cached_regex!(rx_latex_hat, r"\\hat\{([^{}]+)\}");
cached_regex!(rx_latex_tilde, r"\\tilde\{([^{}]+)\}");
cached_regex!(rx_latex_dot, r"\\dot\{([^{}]+)\}");
cached_regex!(rx_latex_boxed, r"\\boxed\{([^{}]+)\}");
cached_regex!(rx_latex_sup_braced, r"\^\{([^{}]+)\}");
cached_regex!(rx_latex_sup_single, r"\^([0-9a-zA-Z])");
cached_regex!(rx_latex_sub_braced, r"_\{([^{}]+)\}");
cached_regex!(rx_latex_sub_single, r"_([0-9a-z])");
cached_regex!(rx_latex_sub_cal, r"_([ℬ𝒞ℰℱℒℳ𝒫])");
cached_regex!(rx_multi_space, r"[ \t]{2,}");
cached_regex!(
    rx_math_env,
    r"(?s)(?:\\left\s*\\?([(\[|{])\s*)?\\begin\{(pmatrix|bmatrix|vmatrix|Vmatrix|matrix|array|cases)\}(?:\{([^{}]*)\})?(.*?)\\end\{(?:pmatrix|bmatrix|vmatrix|Vmatrix|matrix|array|cases)\}(?:\s*\\right\s*\\?([)\]|.}]))?"
);
cached_regex!(rx_md_display_math, r"\$\$([^$\n]+?)\$\$");
cached_regex!(rx_md_inline_math, r"\$([^$\n]+?)\$");
cached_regex!(rx_md_bold, r"\*\*(.+?)\*\*");
cached_regex!(rx_md_italic, r"\*([^*\n]+?)\*");
cached_regex!(rx_md_code, r"`([^`\n]+?)`");
cached_regex!(rx_preview_img, r"^!\[([^\]]*)\]\(/api/assets/([a-zA-Z0-9._-]+\.(?i:png|jpg|jpeg|webp|svg))(?:\?[^)]*)?\)$");
cached_regex!(rx_preview_audio, r"^\[([^\]]*)\]\(/api/assets/([a-zA-Z0-9._-]+\.(?i:wav|ogg|mp3|m4a|webm))(?:\?[^)]*)?\)$");
cached_regex!(rx_preview_chk, r"^[-*+]\s+\[([ xX])\]\s+(.*)$");
cached_regex!(rx_preview_ord_list, r"^(\d+\.)\s+(.*)$");
cached_regex!(rx_preview_hr, r"^(?:-{3,}|\*{3,}|_{3,})$");
cached_regex!(rx_preview_tbl_sep, r"^\|[\s:\-|]+\|$");
cached_regex!(rx_preview_callout, r"^\[!([A-Za-zÀ-ÖØ-öø-ÿ_]+)\]\s*(.*)$");
cached_regex!(rx_schema_asset, r"!\[[^\]]*\]\(/api/assets/([a-zA-Z0-9._-]+\.(?i:png|jpg|jpeg|webp))(?:\?[^)]*)?\)");

fn load_cached_slint_image(st: &AppState, filename: &str) -> (SlintImage, u128) {
    let Some(path) = st.storage.get_asset_path(filename) else {
        return (SlintImage::default(), 0);
    };
    let meta = fs::metadata(&path).ok();
    let mtime = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let file_len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let stamp = mtime
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        ^ (file_len as u128);
    {
        let cache = st.image_cache.borrow();
        if let Some((cached_mtime, img)) = cache.get(filename) {
            if *cached_mtime == mtime {
                return (img.clone(), stamp);
            }
        }
    }
    let img = load_png_as_slint_image(&path).unwrap_or_default();
    let mut cache = st.image_cache.borrow_mut();
    if cache.len() > 64 {
        cache.clear();
    }
    cache.insert(filename.to_string(), (mtime, img.clone()));
    (img, stamp)
}

fn highlight_code_cached(
    st: &AppState,
    code: &str,
    lang: &str,
    dark: bool,
) -> Vec<Vec<HighlightSpan>> {
    let key = (code.to_string(), lang.to_string(), dark);
    if let Some(hit) = st.code_highlight_cache.borrow().get(&key) {
        return hit.clone();
    }
    let res = highlight_code_lines(code, lang, dark);
    let mut cache = st.code_highlight_cache.borrow_mut();
    if cache.len() > 128 {
        cache.clear();
    }
    cache.insert(key, res.clone());
    res
}

fn prettify_latex(expr: &str) -> String {
    let mut s = expr.trim().to_string();
    if s.is_empty() {
        return s;
    }

    if s.contains('\\') {
        if s.contains(r"\phantom{") {
            s = replace_balanced_cmd(&s, r"\phantom", |_| String::new());
        }
        if s.contains(r"\substack{") {
            s = replace_balanced_cmd(&s, r"\substack", |inner| {
                inner
                    .split(r"\\")
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ; ")
            });
        }
        if s.contains(r"\xrightarrow{") {
            s = replace_balanced_cmd(&s, r"\xrightarrow", |inner| {
                format!(" ──({})──▶ ", prettify_latex(inner))
            });
        }
        if s.contains(r"\xleftarrow{") {
            s = replace_balanced_cmd(&s, r"\xleftarrow", |inner| {
                format!(" ◀──({})── ", prettify_latex(inner))
            });
        }

        if s.contains(r"\begin{") {
            s = rx_latex_matrix()
                .replace_all(&s, |caps: &regex::Captures<'_>| {
                    let kind = caps.get(1).map_or("", |m| m.as_str());
                    let body = caps.get(2).map_or("", |m| m.as_str()).trim();
                    let (l, r) = match kind {
                        "v" => ("|", "|"),
                        "V" => ("‖", "‖"),
                        "b" => ("[", "]"),
                        _ => ("(", ")"),
                    };
                    let rows: Vec<String> = body
                        .split(r"\\")
                        .map(|row| {
                            row.split('&')
                                .map(|cell| cell.trim())
                                .filter(|c| !c.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .filter(|r| !r.is_empty())
                        .collect();
                    if rows.len() <= 1 {
                        format!("{l} {} {r}", rows.join(" ; "))
                    } else {
                        format!("{l} {} {r}", rows.join("  |  "))
                    }
                })
                .into_owned();

            s = rx_latex_array()
                .replace_all(&s, |caps: &regex::Captures<'_>| {
                    let body = caps.get(1).map_or("", |m| m.as_str()).trim();
                    let rows: Vec<String> = body
                        .split(r"\\")
                        .map(|row| {
                            row.split('&')
                                .map(|cell| cell.trim())
                                .filter(|c| !c.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .filter(|r| !r.is_empty())
                        .collect();
                    format!("{{ {} }}", rows.join("  ;  "))
                })
                .into_owned();

            s = rx_latex_cases()
                .replace_all(&s, |caps: &regex::Captures<'_>| {
                    let body = caps.get(1).map_or("", |m| m.as_str()).trim();
                    let rows: Vec<String> = body
                        .split(r"\\")
                        .map(|row| {
                            row.split('&')
                                .map(|cell| cell.trim())
                                .filter(|c| !c.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .filter(|r| !r.is_empty())
                        .collect();
                    rows.join("\n")
                })
                .into_owned();
        }

        s = rx_latex_text().replace_all(&s, "$1").into_owned();

        if s.contains(r"\mathbb{") {
            s = rx_latex_mathbb()
                .replace_all(&s, |c: &regex::Captures<'_>| match c.get(1).map_or("", |m| m.as_str()) {
                    "R" => "ℝ".to_string(),
                    "N" => "ℕ".to_string(),
                    "Z" => "ℤ".to_string(),
                    "Q" => "ℚ".to_string(),
                    "C" => "ℂ".to_string(),
                    "K" => "𝕂".to_string(),
                    other => other.to_string(),
                })
                .into_owned();
        }

        if s.contains(r"\mathcal{") {
            s = rx_latex_mathcal()
                .replace_all(&s, |c: &regex::Captures<'_>| match c.get(1).map_or("", |m| m.as_str()) {
                    "B" => "ℬ".to_string(),
                    "C" => "𝒞".to_string(),
                    "E" => "ℰ".to_string(),
                    "F" => "ℱ".to_string(),
                    "L" => "ℒ".to_string(),
                    "M" => "ℳ".to_string(),
                    "P" => "𝒫".to_string(),
                    other => other.to_string(),
                })
                .into_owned();
        }

        if s.contains(r"\stackrel{") {
            s = replace_balanced_cmd2(&s, r"\stackrel", |top, bot| {
                let t = top.trim();
                let b = bot.trim();
                if t == "?" && b == "=" {
                    "≟".to_string()
                } else {
                    format!("{} ({})", prettify_latex(b), prettify_latex(t))
                }
            });
        }
        if s.contains(r"\binom{") {
            s = replace_balanced_cmd2(&s, r"\binom", |n, k| {
                format!("C({},{})", prettify_latex(n), prettify_latex(k))
            });
        }
        if s.contains(r"\boxed{") {
            s = replace_balanced_cmd(&s, r"\boxed", |inner| {
                format!("[ {} ]", prettify_latex(inner))
            });
            s = rx_latex_boxed().replace_all(&s, "[ $1 ]").into_owned();
        }
        if s.contains(r"\vec{") {
            s = rx_latex_vec().replace_all(&s, "$1⃗").into_owned();
        }
        if s.contains(r"\overline{") {
            s = rx_latex_overline().replace_all(&s, "$1̄").into_owned();
        }
        if s.contains(r"\hat{") {
            s = rx_latex_hat().replace_all(&s, "$1̂").into_owned();
        }
        if s.contains(r"\tilde{") {
            s = rx_latex_tilde().replace_all(&s, "$1̃").into_owned();
        }
        if s.contains(r"\dot{") {
            s = rx_latex_dot().replace_all(&s, "$1̇").into_owned();
        }
        if s.contains(r"\sqrt{") {
            s = replace_balanced_cmd(&s, r"\sqrt", |inner| {
                format!("√({})", prettify_latex(inner))
            });
            if s.contains(r"\sqrt{") {
                s = rx_latex_sqrt().replace_all(&s, "√($1)").into_owned();
            }
        }
        for _ in 0..2 {
            if !s.contains(r"\frac{") {
                break;
            }
            s = replace_balanced_cmd2(&s, r"\frac", |num, den| {
                format!("({})/({})", prettify_latex(num), prettify_latex(den))
            });
            if s.contains(r"\frac{") {
                s = rx_latex_frac().replace_all(&s, "($1)/($2)").into_owned();
            }
        }

        if s.contains('\\') {
            // Ordre strict des plus longues chaînes aux plus courtes pour éviter toute collision de préfixe
            let replacements: &[(&str, &str)] = &[
                (r"\Longleftrightarrow", "⇔"),
                (r"\Leftrightarrow", "⇔"),
                (r"\leftrightarrow", "↔"),
                (r"\Longrightarrow", "⇒"),
                (r"\Longleftarrow", "⇐"),
                (r"\longrightarrow", "⟶"),
                (r"\longleftarrow", "⟵"),
                (r"\longmapsto", "⟼"),
                (r"\Rightarrow", "⇒"),
                (r"\Leftarrow", "⇐"),
                (r"\rightarrow", "→"),
                (r"\leftarrow", "←"),
                (r"\implies", "⇒"),
                (r"\impliedby", "⇐"),
                (r"\mapsto", "↦"),
                (r"\displaystyle", ""),
                (r"\textstyle", ""),
                (r"\subseteq", "⊆"),
                (r"\supseteq", "⊇"),
                (r"\subset", "⊂"),
                (r"\supset", "⊃"),
                (r"\emptyset", "∅"),
                (r"\varnothing", "∅"),
                (r"\setminus", "∖"),
                (r"\backslash", "∖"),
                (r"\parallel", "∥"),
                (r"\varepsilon", "ε"),
                (r"\epsilon", "ε"),
                (r"\varphi", "φ"),
                (r"\heartsuit", "♥"),
                (r"\spadesuit", "♠"),
                (r"\diamondsuit", "♦"),
                (r"\clubsuit", "♣"),
                (r"\leqslant", "≤"),
                (r"\geqslant", "≥"),
                (r"\forall", "∀"),
                (r"\exists", "∃"),
                (r"\nexists", "∄"),
                (r"\notin", "∉"),
                (r"\approx", "≈"),
                (r"\equiv", "≡"),
                (r"\simeq", "≃"),
                (r"\cong", "≅"),
                (r"\propto", "∝"),
                (r"\times", "×"),
                (r"\oplus", "⊕"),
                (r"\otimes", "⊗"),
                (r"\cdots", "⋯"),
                (r"\cdot", "·"),
                (r"\infty", "∞"),
                (r"\partial", "∂"),
                (r"\nabla", "∇"),
                (r"\alpha", "α"),
                (r"\beta", "β"),
                (r"\gamma", "γ"),
                (r"\delta", "δ"),
                (r"\theta", "θ"),
                (r"\lambda", "λ"),
                (r"\sigma", "σ"),
                (r"\omega", "ω"),
                (r"\kappa", "κ"),
                (r"\zeta", "ζ"),
                (r"\Delta", "Δ"),
                (r"\Sigma", "Σ"),
                (r"\Omega", "Ω"),
                (r"\Theta", "Θ"),
                (r"\Gamma", "Γ"),
                (r"\Lambda", "Λ"),
                (r"\Phi", "Φ"),
                (r"\Psi", "Ψ"),
                (r"\Pi", "Π"),
                (r"\lfloor", "⌊"),
                (r"\rfloor", "⌋"),
                (r"\lceil", "⌈"),
                (r"\rceil", "⌉"),
                (r"\langle", "⟨"),
                (r"\rangle", "⟩"),
                (r"\ldots", "…"),
                (r"\vdots", "⋮"),
                (r"\ddots", "⋱"),
                (r"\dots", "…"),
                (r"\qquad", "   "),
                (r"\quad", "  "),
                (r"\left\{", ""),
                (r"\right\}", ""),
                (r"\left.", ""),
                (r"\right.", ""),
                (r"\left", ""),
                (r"\right", ""),
                (r"\Big", ""),
                (r"\big", ""),
                (r"\Vert", "‖"),
                (r"\vert", "|"),
                (r"\neq", "≠"),
                (r"\leq", "≤"),
                (r"\geq", "≥"),
                (r"\iff", "⇔"),
                (r"\neg", "¬"),
                (r"\land", "∧"),
                (r"\lor", "∨"),
                (r"\cup", "∪"),
                (r"\cap", "∩"),
                (r"\sum", "∑"),
                (r"\prod", "∏"),
                (r"\int", "∫"),
                (r"\det", "det"),
                (r"\ker", "Ker"),
                (r"\dim", "dim"),
                (r"\lim", "lim"),
                (r"\log", "log"),
                (r"\ln", "ln"),
                (r"\lg", "lg"),
                (r"\exp", "exp"),
                (r"\max", "max"),
                (r"\min", "min"),
                (r"\sup", "sup"),
                (r"\inf", "inf"),
                (r"\arg", "arg"),
                (r"\deg", "deg"),
                (r"\gcd", "pgcd"),
                (r"\Pr", "P"),
                (r"\sin", "sin"),
                (r"\cos", "cos"),
                (r"\tan", "tan"),
                (r"\perp", "⊥"),
                (r"\star", "⋆"),
                (r"\circ", "∘"),
                (r"\sim", "∼"),
                (r"\mid", "∣"),
                (r"\ell", "ℓ"),
                (r"\chi", "χ"),
                (r"\psi", "ψ"),
                (r"\eta", "η"),
                (r"\xi", "ξ"),
                (r"\nu", "ν"),
                (r"\pm", "±"),
                (r"\to", "→"),
                (r"\in", "∈"),
                (r"\le", "≤"),
                (r"\ge", "≥"),
                (r"\mu", "μ"),
                (r"\pi", "π"),
                (r"\rho", "ρ"),
                (r"\tau", "τ"),
                (r"\phi", "φ"),
                (r"\,", " "),
                (r"\;", " "),
                (r"\:", " "),
                (r"\!", ""),
                (r"\{", "{"),
                (r"\}", "}"),
            ];
            for (pat, rep) in replacements {
                if s.contains(pat) {
                    s = s.replace(pat, rep);
                }
            }
        }
    }

    if s.contains('^') {
        s = rx_latex_sup_braced()
            .replace_all(&s, |c: &regex::Captures<'_>| {
                let inner = if c[1].contains('^') {
                    rx_latex_sup_single()
                        .replace_all(&c[1], |c2: &regex::Captures<'_>| to_superscript(&c2[1]))
                        .into_owned()
                } else {
                    c[1].to_string()
                };
                to_superscript(&inner)
            })
            .into_owned();
        if s.contains('^') {
            s = rx_latex_sup_single()
                .replace_all(&s, |c: &regex::Captures<'_>| to_superscript(&c[1]))
                .into_owned();
        }
    }
    if s.contains('_') {
        s = rx_latex_sub_braced()
            .replace_all(&s, |c: &regex::Captures<'_>| to_subscript(&c[1]))
            .into_owned();
        if s.contains('_') {
            s = rx_latex_sub_single()
                .replace_all(&s, |c: &regex::Captures<'_>| to_subscript(&c[1]))
                .into_owned();
        }
        if s.contains('_') {
            s = rx_latex_sub_cal().replace_all(&s, "$1").into_owned();
        }
    }

    if s.contains("  ") || s.contains('\t') {
        s = rx_multi_space().replace_all(&s, " ").into_owned();
    }
    s.trim().to_string()
}

fn parse_array_split_col(spec: &str) -> i32 {
    let mut cols_before = 0i32;
    for ch in spec.chars() {
        if ch == '|' {
            return cols_before;
        }
        if matches!(ch, 'l' | 'c' | 'r') {
            cols_before += 1;
        }
    }
    0
}

fn build_matrix_part(body: &str, delim: &str, split_col: i32) -> MathPart {
    let mut raw_rows: Vec<Vec<String>> = Vec::new();
    for raw_row in body.trim().split(r"\\") {
        let trimmed = raw_row.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cells: Vec<String> = trimmed
            .split('&')
            .map(|c| prettify_latex(c.trim()))
            .collect();
        if !cells.is_empty() {
            raw_rows.push(cells);
        }
    }
    let max_cols = raw_rows.iter().map(|r| r.len()).max().unwrap_or(1);
    let mut col_widths = vec![24i32; max_cols];
    for row in &raw_rows {
        for (c, cell) in row.iter().enumerate() {
            let w = (cell.chars().count() as i32 * 8 + 12).clamp(22, 180);
            if w > col_widths[c] {
                col_widths[c] = w;
            }
        }
    }

    let rows_ui: Vec<MatrixRow> = raw_rows
        .into_iter()
        .map(|mut r| {
            r.resize(max_cols, String::new());
            let cells: Vec<MatrixCell> = r
                .into_iter()
                .enumerate()
                .map(|(c, txt)| MatrixCell {
                    text: txt.into(),
                    min_w: col_widths[c],
                })
                .collect();
            MatrixRow {
                cells: ModelRc::new(VecModel::from(cells)),
            }
        })
        .collect();

    MathPart {
        is_matrix: true,
        text: "".into(),
        delim: delim.into(),
        split_col,
        rows: ModelRc::new(VecModel::from(rows_ui)),
    }
}

fn parse_math_line_parts(line_expr: &str) -> Vec<MathPart> {
    let env_re = rx_math_env();

    let mut parts = Vec::new();
    let mut last = 0usize;
    for caps in env_re.captures_iter(line_expr) {
        let m = caps.get(0).unwrap();
        if m.start() > last {
            let txt = prettify_latex(&line_expr[last..m.start()]);
            if !txt.is_empty() {
                parts.push(MathPart {
                    is_matrix: false,
                    text: txt.into(),
                    delim: "".into(),
                    split_col: 0,
                    rows: ModelRc::default(),
                });
            }
        }
        let left_d = caps.get(1).map_or("", |x| x.as_str());
        let env = caps.get(2).map_or("pmatrix", |x| x.as_str());
        let spec = caps.get(3).map_or("", |x| x.as_str());
        let body = caps.get(4).map_or("", |x| x.as_str());

        let delim = if !left_d.is_empty() {
            left_d
        } else {
            match env {
                "bmatrix" => "[",
                "vmatrix" | "Vmatrix" => "|",
                "cases" => "{",
                _ => "(",
            }
        };
        let split_col = if env == "array" {
            parse_array_split_col(spec)
        } else {
            0
        };
        parts.push(build_matrix_part(body, delim, split_col));
        last = m.end();
    }

    if last < line_expr.len() {
        let txt = prettify_latex(&line_expr[last..]);
        if !txt.is_empty() {
            parts.push(MathPart {
                is_matrix: false,
                text: txt.into(),
                delim: "".into(),
                split_col: 0,
                rows: ModelRc::default(),
            });
        }
    }
    parts
}

/// Déplie `\begin{aligned}...\end{aligned}` ou `\begin{align*}...\end{align*}` en lignes séparées.
fn unfold_aligned_envs(input: &str) -> String {
    let mut s = input.to_string();
    for (open, close) in [
        (r"\begin{aligned}", r"\end{aligned}"),
        (r"\begin{align*}", r"\end{align*}"),
        (r"\begin{align}", r"\end{align}"),
    ] {
        while let Some(start) = s.find(open) {
            let after_open = start + open.len();
            let Some(rel_end) = s[after_open..].find(close) else {
                break;
            };
            let body = &s[after_open..after_open + rel_end];
            let unfolded: String = body
                .split(r"\\")
                .map(|row| row.replace('&', " ").trim().to_string())
                .filter(|r| !r.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            s = format!("{}\n{}\n{}", &s[..start], unfolded, &s[after_open + rel_end + close.len()..]);
        }
    }
    s
}

fn split_long_matrix_chain(segment: &str) -> Vec<String> {
    if segment.len() <= 85 || !segment.contains(r"\begin{") {
        return vec![segment.to_string()];
    }
    let has_arrow = segment.contains(r"\Rightarrow")
        || segment.contains(r"\implies")
        || segment.contains(r"\Leftrightarrow");
    if !has_arrow {
        return vec![segment.to_string()];
    }
    let with_breaks = segment
        .replace(r"\Rightarrow", "\n⇒ ")
        .replace(r"\implies", "\n⇒ ")
        .replace(r"\Leftrightarrow", "\n⇔ ");
    with_breaks
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_display_math_lines(raw_expr: &str) -> Vec<MathLine> {
    // 1. Déplier \substack{...} et \begin{aligned}...\end{aligned}, puis découper sur \xrightarrow / \xleftarrow
    let mut expr = unfold_aligned_envs(raw_expr.trim());
    expr = replace_balanced_cmd(&expr, r"\substack", |inner| {
        inner
            .split(r"\\")
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("  ;  ")
    });
    expr = replace_balanced_cmd(&expr, r"\xrightarrow", |inner| {
        format!("\n§ARROW§──( {} )──▶§END§\n", prettify_latex(inner))
    });
    expr = replace_balanced_cmd(&expr, r"\xleftarrow", |inner| {
        format!("\n§ARROW§◀──( {} )──§END§\n", prettify_latex(inner))
    });

    // Garder ensemble les lignes faisant partie d'un même \begin{matrix/array/cases}...\end{...}
    let mut grouped_segments: Vec<String> = Vec::new();
    let mut in_env_depth = 0usize;
    let mut env_buf = Vec::new();
    for raw_line in expr.split('\n') {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.contains(r"\begin{") {
            in_env_depth += trimmed.matches(r"\begin{").count();
        }
        if in_env_depth > 0 {
            env_buf.push(trimmed.to_string());
            let closes = trimmed.matches(r"\end{").count();
            in_env_depth = in_env_depth.saturating_sub(closes);
            if in_env_depth == 0 {
                grouped_segments.push(env_buf.join(" "));
                env_buf.clear();
            }
        } else {
            grouped_segments.push(trimmed.to_string());
        }
    }
    if !env_buf.is_empty() {
        grouped_segments.push(env_buf.join(" "));
    }

    let mut lines = Vec::new();
    for seg in grouped_segments {
        for trimmed in split_long_matrix_chain(&seg) {
            if let Some(arrow_inner) = trimmed
                .strip_prefix("§ARROW§")
                .and_then(|s| s.strip_suffix("§END§"))
            {
                lines.push(MathLine {
                    parts: ModelRc::new(VecModel::from(vec![MathPart {
                        is_matrix: false,
                        text: arrow_inner.into(),
                        delim: "".into(),
                        split_col: 0,
                        rows: ModelRc::default(),
                    }])),
                });
            } else {
                let parts = parse_math_line_parts(&trimmed);
                if !parts.is_empty() {
                    lines.push(MathLine {
                        parts: ModelRc::new(VecModel::from(parts)),
                    });
                }
            }
        }
    }
    lines
}

fn format_md_inline(raw: &str) -> String {
    let mut s = raw.to_string();
    if s.contains("$$") {
        s = rx_md_display_math()
            .replace_all(&s, |c: &regex::Captures<'_>| prettify_latex(&c[1]))
            .into_owned();
    }
    if s.contains('$') {
        s = rx_md_inline_math()
            .replace_all(&s, |c: &regex::Captures<'_>| prettify_latex(&c[1]))
            .into_owned();
    }
    if s.contains('*') {
        s = rx_md_bold().replace_all(&s, "$1").into_owned();
        if s.contains('*') {
            s = rx_md_italic().replace_all(&s, "$1").into_owned();
        }
    }
    if s.contains('`') {
        s = rx_md_code().replace_all(&s, "$1").into_owned();
    }
    s.trim().to_string()
}

fn split_bold_lead(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("**") {
        if let Some(end) = rest.find("**") {
            let lead = format_md_inline(&rest[..end]);
            let tail = format_md_inline(&rest[end + 2..]);
            return (lead, tail);
        }
    }
    (String::new(), format_md_inline(trimmed))
}

fn parse_table_row_cells(line: &str) -> Vec<(String, bool)> {
    line.trim_matches('|')
        .split('|')
        .map(|c| {
            let tr = c.trim();
            let bold = tr.starts_with("**") && tr.ends_with("**") && tr.len() > 4;
            (format_md_inline(tr), bold)
        })
        .collect()
}

fn compute_table_col_weights(
    header: &[(String, bool)],
    rows: &[Vec<(String, bool)>],
) -> Vec<i32> {
    let n = header.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![1000];
    }
    let mut max_lens = vec![8usize; n];
    for (c, (txt, _)) in header.iter().enumerate() {
        let l = txt.lines().map(|ln| ln.chars().count()).max().unwrap_or(0);
        max_lens[c] = max_lens[c].max(l);
    }
    for row in rows {
        for (c, (txt, _)) in row.iter().enumerate().take(n) {
            let l = txt.lines().map(|ln| ln.chars().count()).max().unwrap_or(0);
            max_lens[c] = max_lens[c].max(l);
        }
    }
    let raw_weights: Vec<f32> = max_lens
        .iter()
        .map(|&l| (l.clamp(8, 65) as f32).powf(0.7))
        .collect();
    let sum_raw: f32 = raw_weights.iter().sum::<f32>().max(1.0);
    let floor = ((1000 / n) as i32).min(140);
    let mut weights: Vec<i32> = raw_weights
        .iter()
        .map(|w| ((w / sum_raw) * 1000.0).round() as i32)
        .map(|w| w.max(floor))
        .collect();

    let mut diff = 1000 - weights.iter().sum::<i32>();
    if diff != 0 {
        let mut widest = 0usize;
        for (idx, &w) in weights.iter().enumerate() {
            if w > weights[widest] {
                widest = idx;
            }
        }
        if weights[widest] + diff >= floor {
            weights[widest] += diff;
        } else {
            for w in weights.iter_mut() {
                if diff == 0 {
                    break;
                }
                let take = (*w - floor).min(-diff);
                if take > 0 {
                    *w -= take;
                    diff += take;
                }
            }
        }
    }
    weights
}

fn hash_val<T: Hash>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

fn can_continue_plain_paragraph(line: &str) -> bool {
    if line.is_empty()
        || rx_preview_hr().is_match(line)
        || line.starts_with("```")
        || line.starts_with("$$")
        || line.starts_with('|')
        || line.starts_with('>')
        || line.starts_with("# ")
        || line.starts_with("## ")
        || line.starts_with("### ")
        || line.starts_with("#### ")
        || line.starts_with("- ")
        || line.starts_with("* ")
        || line.starts_with("**")
        || rx_preview_chk().is_match(line)
        || rx_preview_ord_list().is_match(line)
        || rx_preview_img().is_match(line)
        || rx_preview_audio().is_match(line)
    {
        return false;
    }
    let pure_italic = line.starts_with('*')
        && line.ends_with('*')
        && !line.starts_with("**")
        && line.len() > 2;
    !pure_italic
}

fn sync_preview(ui: &AppWindow, st: &AppState) {
    sync_preview_inner(ui, st, true);
}

fn sync_preview_inner(ui: &AppWindow, st: &AppState, refresh_backlinks: bool) {
    let raw = ui.get_note_content().to_string();
    let dark = ui.get_theme_mode() == 1;
    let img_re = rx_preview_img();
    let audio_re = rx_preview_audio();
    let chk_re = rx_preview_chk();
    let ord_list_re = rx_preview_ord_list();
    let hr_re = rx_preview_hr();
    let tbl_sep_re = rx_preview_tbl_sep();
    let callout_re = rx_preview_callout();

    let lines: Vec<&str> = raw.lines().collect();
    let mut blocks: Vec<PreviewBlock> = Vec::new();
    let mut new_hashes: Vec<u64> = Vec::new();
    let mut outline: Vec<OutlineItem> = Vec::new();
    let mut outline_hasher = DefaultHasher::new();
    let mut schema_count: i32 = 0;
    let mut code_count: i32 = 0;
    let mut i = 0usize;

    while i < lines.len() {
        let raw_line = lines[i];
        let leading_spaces = raw_line.len() - raw_line.trim_start().len();
        let indent_level = (leading_spaces / 2).min(4) as i32;
        let line = raw_line.trim();
        if line.is_empty() {
            i += 1;
            continue;
        }

        // Séparateur horizontal --- / *** / ___
        if hr_re.is_match(line) {
            let mut blk = empty_preview_block();
            blk.kind = "hr".into();
            new_hashes.push(hash_val(&"hr"));
            blocks.push(blk);
            i += 1;
            continue;
        }

        // Bloc de code ``` (coloration syntaxique syntect)
        if let Some(rest) = line.strip_prefix("```") {
            let lang = rest.trim().to_string();
            let mut code_lines_raw = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines_raw.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            code_count += 1;
            let code_joined = code_lines_raw.join("\n");
            let sig = hash_val(&("code", dark, &lang, &code_joined));
            let highlighted = highlight_code_cached(st, &code_joined, &lang, dark);
            let slint_lines: Vec<CodeLine> = highlighted
                .into_iter()
                .map(|spans| {
                    let tokens: Vec<CodeToken> = spans
                        .into_iter()
                        .map(|sp| CodeToken {
                            text: sp.text.into(),
                            color: Color::from_rgb_u8(sp.r, sp.g, sp.b),
                        })
                        .collect();
                    CodeLine {
                        tokens: ModelRc::new(VecModel::from(tokens)),
                    }
                })
                .collect();

            let mut blk = empty_preview_block();
            blk.kind = "code".into();
            blk.text = code_joined.into();
            blk.lang = lang.into();
            blk.code_lines = ModelRc::new(VecModel::from(slint_lines));
            new_hashes.push(sig);
            blocks.push(blk);
            continue;
        }

        // Bloc maths $$ (gère $$...$$ sur 1 ligne, multiligne et fermeture en fin de ligne ex: \end{aligned}$$)
        if let Some(after_open) = line.strip_prefix("$$") {
            let math_text = if let Some(end_pos) = after_open.find("$$") {
                i += 1;
                after_open[..end_pos].trim().to_string()
            } else {
                let mut mlines = Vec::new();
                let first_trimmed = after_open.trim();
                if !first_trimmed.is_empty() {
                    mlines.push(first_trimmed.to_string());
                }
                i += 1;
                while i < lines.len() {
                    let l = lines[i].trim();
                    if let Some(end_pos) = l.find("$$") {
                        let before = l[..end_pos].trim();
                        if !before.is_empty() {
                            mlines.push(before.to_string());
                        }
                        i += 1;
                        break;
                    }
                    if !l.is_empty() {
                        mlines.push(l.to_string());
                    }
                    i += 1;
                }
                mlines.join("\n")
            };
            let sig = hash_val(&("math", &math_text));
            let mut blk = empty_preview_block();
            blk.kind = "math".into();
            let math_lines = parse_display_math_lines(&math_text);
            blk.text = prettify_latex(&math_text).into();
            blk.math_lines = ModelRc::new(VecModel::from(math_lines));
            new_hashes.push(sig);
            blocks.push(blk);
            continue;
        }

        // Tableau Markdown | col | col |
        if line.starts_with('|') && i + 1 < lines.len() && tbl_sep_re.is_match(lines[i + 1].trim()) {
            let mut tbl_hasher = DefaultHasher::new();
            "table".hash(&mut tbl_hasher);
            line.hash(&mut tbl_hasher);
            let raw_header = parse_table_row_cells(line);
            i += 2;
            let mut raw_rows = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('|') {
                let row_trimmed = lines[i].trim();
                row_trimmed.hash(&mut tbl_hasher);
                let mut cells = parse_table_row_cells(row_trimmed);
                cells.resize(raw_header.len(), (String::new(), false));
                raw_rows.push(cells);
                i += 1;
            }
            let weights = compute_table_col_weights(&raw_header, &raw_rows);
            let header_ui: Vec<TableCellData> = raw_header
                .into_iter()
                .enumerate()
                .map(|(c, (txt, _))| TableCellData {
                    text: txt.into(),
                    weight: weights.get(c).copied().unwrap_or(200),
                    bold: true,
                })
                .collect();
            let rows_ui: Vec<TableRowData> = raw_rows
                .into_iter()
                .map(|row| {
                    let cells: Vec<TableCellData> = row
                        .into_iter()
                        .enumerate()
                        .map(|(c, (txt, bold))| TableCellData {
                            text: txt.into(),
                            weight: weights.get(c).copied().unwrap_or(200),
                            bold,
                        })
                        .collect();
                    TableRowData {
                        cells: ModelRc::new(VecModel::from(cells)),
                    }
                })
                .collect();
            let mut blk = empty_preview_block();
            blk.kind = "table".into();
            blk.table_header = ModelRc::new(VecModel::from(header_ui));
            blk.table_rows = ModelRc::new(VecModel::from(rows_ui));
            new_hashes.push(tbl_hasher.finish());
            blocks.push(blk);
            continue;
        }

        // Mémo vocal audio
        if let Some(caps) = audio_re.captures(line) {
            let label = caps.get(1).map_or("Mémo vocal", |m| m.as_str()).trim();
            let fname = caps.get(2).map_or("", |m| m.as_str());
            let final_label = if label.is_empty() { fname } else { label };
            let mut blk = empty_preview_block();
            blk.kind = "audio".into();
            blk.audio_filename = fname.into();
            blk.audio_label = final_label.into();
            new_hashes.push(hash_val(&("audio", fname, final_label)));
            blocks.push(blk);
            i += 1;
            continue;
        }

        // Image schéma PNG / JPG / WEBP
        if let Some(caps) = img_re.captures(line) {
            let alt = caps.get(1).map(|m| m.as_str()).unwrap_or("Schéma");
            let filename = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let (img, stamp) = load_cached_slint_image(st, filename);
            let sz = img.size();
            let final_alt = if alt.is_empty() { "Schéma" } else { alt };
            schema_count += 1;
            let mut blk = empty_preview_block();
            blk.kind = "image".into();
            blk.image = img;
            blk.image_filename = filename.into();
            blk.image_alt = final_alt.into();
            new_hashes.push(hash_val(&("image", filename, final_alt, sz.width, sz.height, stamp)));
            blocks.push(blk);
            i += 1;
            continue;
        }

        // Titres #, ##, ###, ####
        if let Some((kind_str, level, raw_title)) = line
            .strip_prefix("#### ")
            .map(|t| ("h4", 3i32, t))
            .or_else(|| line.strip_prefix("### ").map(|t| ("h3", 3i32, t)))
            .or_else(|| line.strip_prefix("## ").map(|t| ("h2", 2i32, t)))
            .or_else(|| line.strip_prefix("# ").map(|t| ("h1", 1i32, t)))
        {
            let clean = format_md_inline(raw_title);
            level.hash(&mut outline_hasher);
            clean.hash(&mut outline_hasher);
            outline.push(OutlineItem {
                level,
                title: clean.as_str().into(),
            });
            let sig = hash_val(&(kind_str, &clean));
            let mut blk = empty_preview_block();
            blk.kind = kind_str.into();
            blk.text = clean.into();
            new_hashes.push(sig);
            blocks.push(blk);
            i += 1;
            continue;
        }

        // Callout > [!TYPE] ou Citation >
        if line.starts_with('>') {
            let mut q_lines = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('>') {
                q_lines.push(lines[i].trim().trim_start_matches('>').trim());
                i += 1;
            }
            while q_lines.first().is_some_and(|l| l.is_empty()) {
                q_lines.remove(0);
            }
            while q_lines.last().is_some_and(|l| l.is_empty()) {
                q_lines.pop();
            }
            let q_formatted: Vec<String> = q_lines
                .iter()
                .map(|l| {
                    if let Some(rest) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
                        format!("• {rest}")
                    } else {
                        (*l).to_string()
                    }
                })
                .collect();
            if let Some(first) = q_lines.first() {
                if let Some(cap) = callout_re.captures(first) {
                    let ctype_raw = cap.get(1).map_or("NOTE", |m| m.as_str()).to_uppercase();
                    let norm_type = if ctype_raw.contains("ATTENTION") || ctype_raw.contains("WARNING") {
                        "ATTENTION"
                    } else if ctype_raw.contains("TH") {
                        "THEOREME"
                    } else if ctype_raw.contains("IMPORTANT") {
                        "IMPORTANT"
                    } else {
                        "NOTE"
                    };
                    let title = cap.get(2).map_or("", |m| m.as_str()).trim();
                    let c_title = if title.is_empty() {
                        norm_type.to_string()
                    } else {
                        format_md_inline(title)
                    };
                    let c_body = format_md_inline(&q_formatted[1..].join("\n"));
                    let sig = hash_val(&("callout", norm_type, &c_title, &c_body));
                    let mut blk = empty_preview_block();
                    blk.kind = "callout".into();
                    blk.callout_type = norm_type.into();
                    blk.callout_title = c_title.into();
                    blk.text = c_body.into();
                    new_hashes.push(sig);
                    blocks.push(blk);
                    continue;
                }
            }
            let q_body = format_md_inline(&q_formatted.join("\n"));
            let sig = hash_val(&("quote", &q_body));
            let mut blk = empty_preview_block();
            blk.kind = "quote".into();
            blk.text = q_body.into();
            new_hashes.push(sig);
            blocks.push(blk);
            continue;
        }

        // Cases à cocher interactives - [ ] / - [x]
        if let Some(caps) = chk_re.captures(line) {
            let checked = caps.get(1).map_or(" ", |m| m.as_str()).eq_ignore_ascii_case("x");
            let txt = format_md_inline(caps.get(2).map_or("", |m| m.as_str()));
            let src_line = i as i32;
            let sig = hash_val(&("checkbox", checked, src_line, indent_level, &txt));
            let mut blk = empty_preview_block();
            blk.kind = "checkbox".into();
            blk.checked = checked;
            blk.indent = indent_level;
            blk.source_line = src_line;
            blk.text = txt.into();
            new_hashes.push(sig);
            blocks.push(blk);
            i += 1;
            continue;
        }

        // Liste numérotée 1. / 2.
        if let Some(caps) = ord_list_re.captures(line) {
            let num = caps.get(1).map_or("•", |m| m.as_str());
            let body = caps.get(2).map_or("", |m| m.as_str());
            let (lead, tail) = split_bold_lead(body);
            let sig = hash_val(&("ord_list", indent_level, num, &lead, &tail));
            let mut blk = empty_preview_block();
            blk.kind = "list".into();
            blk.indent = indent_level;
            blk.lang = num.into();
            blk.bold_prefix = lead.into();
            blk.text = tail.into();
            new_hashes.push(sig);
            blocks.push(blk);
            i += 1;
            continue;
        }

        // Liste à puces - / *
        if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            let (lead, tail) = split_bold_lead(item);
            let sig = hash_val(&("list", indent_level, &lead, &tail));
            let mut blk = empty_preview_block();
            blk.kind = "list".into();
            blk.indent = indent_level;
            blk.bold_prefix = lead.into();
            blk.text = tail.into();
            new_hashes.push(sig);
            blocks.push(blk);
            i += 1;
            continue;
        }

        // Paragraphe (italique pur, gras en tête **...**, ou lignes consécutives regroupées)
        let is_pure_italic = line.starts_with('*')
            && line.ends_with('*')
            && !line.starts_with("**")
            && line.len() > 2;
        if is_pure_italic || line.starts_with("**") {
            let (lead, tail) = if is_pure_italic {
                (String::new(), format_md_inline(&line[1..line.len() - 1]))
            } else {
                split_bold_lead(line)
            };
            let sig = hash_val(&("para_styled", is_pure_italic, &lead, &tail));
            let mut blk = empty_preview_block();
            blk.kind = "paragraph".into();
            blk.italic = is_pure_italic;
            blk.bold_prefix = lead.into();
            blk.text = tail.into();
            new_hashes.push(sig);
            blocks.push(blk);
            i += 1;
        } else {
            let mut para_lines = vec![format_md_inline(line)];
            i += 1;
            while i < lines.len() {
                let next_t = lines[i].trim();
                if !can_continue_plain_paragraph(next_t) {
                    break;
                }
                para_lines.push(format_md_inline(next_t));
                i += 1;
            }
            let joined = para_lines.join("\n");
            let sig = hash_val(&("para", &joined));
            let mut blk = empty_preview_block();
            blk.kind = "paragraph".into();
            blk.text = joined.into();
            new_hashes.push(sig);
            blocks.push(blk);
        }
    }

    let words = raw.split_whitespace().count() as i32;
    let read_mins = ((words as f32) / 200.0).ceil().max(1.0) as i32;
    ui.set_stat_words(words);
    ui.set_stat_read_minutes(read_mins);
    ui.set_stat_schemas(schema_count);
    ui.set_stat_code_blocks(code_count);

    let outline_hash = outline_hasher.finish();
    if *st.last_outline_hash.borrow() != outline_hash {
        *st.last_outline_hash.borrow_mut() = outline_hash;
        ui.set_outline_items(ModelRc::new(VecModel::from(outline)));
    }

    let note_id = st
        .current_note
        .as_ref()
        .map(|n| n.id.as_str())
        .unwrap_or("");
    let same_note = *st.preview_note_id.borrow() == note_id
        && st.preview_model.row_count() == st.preview_hashes.borrow().len();

    if !same_note {
        st.preview_model.set_vec(blocks);
        *st.preview_hashes.borrow_mut() = new_hashes;
        *st.preview_note_id.borrow_mut() = note_id.to_string();
        ui.set_preview_scroll_y(0.0);
    } else {
        let mut old_hashes = st.preview_hashes.borrow_mut();
        let old_len = old_hashes.len();
        let new_len = new_hashes.len();
        let mut p = 0usize;
        while p < old_len && p < new_len && old_hashes[p] == new_hashes[p] {
            p += 1;
        }
        let mut s = 0usize;
        while p + s < old_len
            && p + s < new_len
            && old_hashes[old_len - 1 - s] == new_hashes[new_len - 1 - s]
        {
            s += 1;
        }
        if p != old_len || old_len != new_len {
            let old_mid_len = (old_len - s) - p;
            let new_mid_len = (new_len - s) - p;
            let common = old_mid_len.min(new_mid_len);
            for (offset, blk) in blocks.into_iter().enumerate().skip(p).take(new_mid_len) {
                let rel = offset - p;
                if rel < common {
                    st.preview_model.set_row_data(offset, blk);
                } else {
                    st.preview_model.insert(offset, blk);
                }
            }
            for _ in new_mid_len..old_mid_len {
                st.preview_model.remove(p + new_mid_len);
            }
            *old_hashes = new_hashes;
        }
    }

    // Liens internes [[...]] résolus en mémoire (0 accès disque)
    let out_links: Vec<LinkItem> = extract_wikilinks(&raw)
        .into_iter()
        .map(|target| {
            let key = target.trim().to_lowercase();
            let resolved = st.notes.iter().find(|n| {
                let slug = n.id.split('/').nth(1).unwrap_or("").to_lowercase();
                n.id.to_lowercase() == key
                    || n.title.trim().to_lowercase() == key
                    || slug == key
            });
            if let Some(meta) = resolved {
                LinkItem {
                    id: meta.id.as_str().into(),
                    title: meta.title.as_str().into(),
                    subject: meta.subject.as_str().into(),
                    exists: true,
                }
            } else {
                LinkItem {
                    id: format!("new:{target}").into(),
                    title: target.into(),
                    subject: "".into(),
                    exists: false,
                }
            }
        })
        .collect();
    ui.set_outgoing_links(ModelRc::new(VecModel::from(out_links)));

    if refresh_backlinks {
        let backlinks: Vec<LinkItem> = st
            .current_note
            .as_ref()
            .map(|curr| {
                st.storage
                    .find_backlinks(curr)
                    .into_iter()
                    .map(|m| LinkItem {
                        id: m.id.into(),
                        title: m.title.into(),
                        subject: m.subject.into(),
                        exists: true,
                    })
                    .collect()
            })
            .unwrap_or_default();
        ui.set_backlinks(ModelRc::new(VecModel::from(backlinks)));
    }

    let tags_list: Vec<SharedString> = ui
        .get_note_tags()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(SharedString::from)
        .collect();
    ui.set_current_note_tags_list(ModelRc::new(VecModel::from(tags_list)));
}

struct AppState {
    storage: Storage,
    notes: Vec<NoteMeta>,
    subjects: Vec<String>,
    decks: Vec<RevisionDeck>,
    current_note: Option<NoteDetail>,
    collapsed_subjects: HashSet<String>,
    selected_note_ids: HashSet<String>,
    selected_excerpt: String,
    selected_excerpt_source: String,
    grammar_matches: Vec<cahier_core::models::GrammarMatch>,
    active_deck: Option<RevisionDeck>,
    active_rev_idx: usize,
    active_rev_score: usize,
    draw_engine: DrawEngine,
    draw_zoom_pct: i32,
    settings: AppSettings,
    dirty_note: bool,
    pomodoro_remaining_secs: u32,
    pomodoro_running: bool,
    pomodoro_is_break: bool,
    pinned_note_ids: Vec<String>,
    open_tab_ids: Vec<String>,
    filter_kind: Option<NoteKind>,
    filter_tag: String,
    find_matches: Vec<(usize, usize)>,
    find_current: usize,
    audio_recorder: AudioRecorder,
    image_cache: RefCell<HashMap<String, (SystemTime, SlintImage)>>,
    code_highlight_cache: RefCell<HashMap<(String, String, bool), Vec<Vec<HighlightSpan>>>>,
    preview_model: Rc<VecModel<PreviewBlock>>,
    preview_hashes: RefCell<Vec<u64>>,
    preview_note_id: RefCell<String>,
    last_outline_hash: RefCell<u64>,
}

fn resolve_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("COURSNOTE_DATA_DIR") {
        return PathBuf::from(custom);
    }
    // 1. Mode portable / développement : dossier `data/` dans le répertoire courant, parent ou à côté du binaire
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.join("data").exists() {
            return cwd.join("data");
        }
        if let Some(parent) = cwd.parent() {
            if parent.join("data").exists() {
                return parent.join("data");
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if exe_dir.join("data").exists() {
                return exe_dir.join("data");
            }
        }
    }
    // 2. Mode application installée (Linux: ~/.local/share/cahier, Windows: %APPDATA%\cahier\Cahier\data)
    if let Some(proj) = directories::ProjectDirs::from("fr", "cahier", "Cahier") {
        return proj.data_dir().to_path_buf();
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("data")
}

fn default_export_dir(data_dir: &std::path::Path) -> PathBuf {
    if let Some(user_dirs) = directories::UserDirs::new() {
        if let Some(dl) = user_dirs.download_dir() {
            return dl.to_path_buf();
        }
        return user_dirs.home_dir().join("Downloads");
    }
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        return PathBuf::from(home).join("Downloads");
    }
    data_dir.join("exports")
}

fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    let home = directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .or_else(|| {
            std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .ok()
                .map(PathBuf::from)
        });
    if trimmed == "~" {
        if let Some(h) = home {
            return h;
        }
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(h) = home {
            return h.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

fn resolve_export_dir(settings: &AppSettings, data_dir: &std::path::Path) -> PathBuf {
    if let Some(ref custom) = settings.export_dir {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return expand_tilde(trimmed);
        }
    }
    default_export_dir(data_dir)
}

fn shorten_home_path(path: &std::path::Path) -> String {
    let home = directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .or_else(|| {
            std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .ok()
                .map(PathBuf::from)
        });
    if let Some(home_path) = home {
        if let Ok(rel) = path.strip_prefix(&home_path) {
            if rel.as_os_str().is_empty() {
                return "~".to_string();
            }
            return format!("~/{}", rel.display());
        }
    }
    path.display().to_string()
}

fn theme_name_to_mode(name: &str) -> i32 {
    match name.trim().to_lowercase().as_str() {
        "dark" | "sombre" => 1,
        "color" | "couleur" => 2,
        _ => 0,
    }
}

fn mode_to_theme_name(mode: i32) -> &'static str {
    match mode {
        1 => "dark",
        2 => "color",
        _ => "light",
    }
}

fn mode_to_theme_label(mode: i32) -> &'static str {
    match mode {
        1 => "Sombre",
        2 => "Couleur macOS",
        _ => "Clair",
    }
}

fn apply_theme(ui: &AppWindow, mode: i32) {
    let clamped = if (0..=2).contains(&mode) { mode } else { 0 };
    ui.set_theme_mode(clamped);
    let scheme = if clamped == 1 {
        slint::private_unstable_api::re_exports::ColorScheme::Dark
    } else {
        slint::private_unstable_api::re_exports::ColorScheme::Light
    };
    ui.global::<Palette>().set_color_scheme(scheme);
}

#[allow(dead_code)]
enum NativeDirPick {
    Selected(PathBuf),
    Cancelled,
    Unavailable,
}

fn pick_directory_native(initial: &std::path::Path) -> NativeDirPick {
    let mut dialog = rfd::FileDialog::new().set_title("Choisir le dossier");
    if initial.is_dir() {
        dialog = dialog.set_directory(initial);
    }
    match dialog.pick_folder() {
        Some(path) => NativeDirPick::Selected(path),
        None => NativeDirPick::Cancelled,
    }
}

fn collect_selected_schema_files(st: &AppState) -> Vec<PathBuf> {
    let img_re = rx_schema_asset();
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for id in &st.selected_note_ids {
        if let Ok(Some(note)) = st.storage.get_note(id) {
            for cap in img_re.captures_iter(&note.content) {
                let fname = cap.get(1).map_or("", |m| m.as_str());
                if seen.insert(fname.to_string()) {
                    if let Some(p) = st.storage.get_asset_path(fname) {
                        files.push(p);
                    }
                }
            }
        }
    }
    files
}

fn kind_to_index(kind: &NoteKind) -> i32 {
    match kind {
        NoteKind::Cours => 0,
        NoteKind::Fiche => 1,
        NoteKind::Exercices => 2,
        NoteKind::Autre => 3,
    }
}

fn index_to_kind(idx: i32) -> NoteKind {
    match idx {
        1 => NoteKind::Fiche,
        2 => NoteKind::Exercices,
        3 => NoteKind::Autre,
        _ => NoteKind::Cours,
    }
}

fn str_to_kind(label: &str) -> NoteKind {
    let low = label.to_lowercase();
    if low.contains("fiche") {
        NoteKind::Fiche
    } else if low.contains("exercice") {
        NoteKind::Exercices
    } else if low.contains("autre") {
        NoteKind::Autre
    } else {
        NoteKind::Cours
    }
}

fn show_toast(ui: &AppWindow, toast_timer: &Timer, msg: &str) {
    ui.set_toast_message(msg.into());
    ui.set_show_toast(true);
    let weak = ui.as_weak();
    toast_timer.start(TimerMode::SingleShot, Duration::from_millis(2600), move || {
        if let Some(w) = weak.upgrade() {
            w.set_show_toast(false);
        }
    });
}

/// Met à jour uniquement la sélection active (sidebar, onglets, favori) depuis le cache mémoire (0 accès disque/SQLite).
fn sync_sidebar_selection_only(ui: &AppWindow, st: &AppState) {
    let active_id = st
        .current_note
        .as_ref()
        .map(|n| n.id.as_str())
        .unwrap_or("");
    let pinned_set: HashSet<&str> = st.pinned_note_ids.iter().map(|s| s.as_str()).collect();

    let mut by_subject: HashMap<&str, Vec<&NoteMeta>> = HashMap::new();
    for s in &st.subjects {
        by_subject.insert(s.as_str(), Vec::new());
    }
    for n in &st.notes {
        if let Some(fk) = st.filter_kind {
            if n.kind != fk {
                continue;
            }
        }
        if !st.filter_tag.is_empty()
            && !n
                .tags
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&st.filter_tag))
        {
            continue;
        }
        by_subject.entry(n.subject.as_str()).or_default().push(n);
    }

    let mut entries: Vec<SidebarEntry> = Vec::new();
    for s in &st.subjects {
        let list = by_subject.get(s.as_str()).map(|v| v.as_slice()).unwrap_or(&[]);
        if (st.filter_kind.is_some() || !st.filter_tag.is_empty()) && list.is_empty() {
            continue;
        }
        let collapsed = st.collapsed_subjects.contains(s);
        entries.push(SidebarEntry {
            is_subject: true,
            subject: s.as_str().into(),
            note_id: "".into(),
            title: s.as_str().into(),
            kind: "".into(),
            active: false,
            collapsed,
            pinned: false,
        });
        if !collapsed {
            for n in list {
                entries.push(SidebarEntry {
                    is_subject: false,
                    subject: n.subject.as_str().into(),
                    note_id: n.id.as_str().into(),
                    title: n.title.as_str().into(),
                    kind: n.kind.as_str().into(),
                    active: n.id == active_id,
                    collapsed: false,
                    pinned: pinned_set.contains(n.id.as_str()),
                });
            }
        }
    }
    ui.set_sidebar_entries(ModelRc::new(VecModel::from(entries)));

    let note_map: HashMap<&str, &NoteMeta> = st.notes.iter().map(|n| (n.id.as_str(), n)).collect();
    let tab_items: Vec<OpenTabItem> = st
        .open_tab_ids
        .iter()
        .filter_map(|id| {
            note_map.get(id.as_str()).map(|n| OpenTabItem {
                id: n.id.as_str().into(),
                title: n.title.as_str().into(),
                active: n.id == active_id,
            })
        })
        .collect();
    ui.set_open_tabs(ModelRc::new(VecModel::from(tab_items)));
    ui.set_current_note_pinned(!active_id.is_empty() && pinned_set.contains(active_id));
}

fn sync_sidebar_and_subjects(ui: &AppWindow, st: &mut AppState) {
    let subs = st.storage.list_subjects().unwrap_or_default();
    let notes = st.storage.list_notes(None).unwrap_or_default();
    let decks = st.storage.list_decks().unwrap_or_default();

    let mut sub_names: Vec<String> = subs.iter().map(|s| s.name.clone()).collect();
    if sub_names.is_empty() {
        sub_names.push("Général".to_string());
    }
    st.subjects = sub_names.clone();
    st.notes = notes;
    st.decks = decks;

    let valid_ids: HashSet<String> = st.notes.iter().map(|n| n.id.clone()).collect();
    st.selected_note_ids.retain(|id| valid_ids.contains(id));
    st.pinned_note_ids.retain(|id| valid_ids.contains(id));
    st.open_tab_ids.retain(|id| valid_ids.contains(id));

    let sub_model: Vec<SharedString> = sub_names.iter().map(|s| s.as_str().into()).collect();
    ui.set_subject_options(ModelRc::new(VecModel::from(sub_model)));

    sync_sidebar_selection_only(ui, st);

    let (total_due, due_per_deck) = st.storage.count_due_cards_by_deck(&st.decks);
    ui.set_revisions_count(total_due as i32);

    let trash_list = st.storage.list_trash().unwrap_or_default();
    ui.set_trash_count(trash_list.len() as i32);
    let trash_ui: Vec<TrashEntry> = trash_list
        .into_iter()
        .map(|tr| TrashEntry {
            id: tr.id.into(),
            item_type: tr.item_type.into(),
            title: tr.title.into(),
            subject: tr.subject.into(),
            deleted_at: tr.deleted_at.chars().take(10).collect::<String>().into(),
        })
        .collect();
    ui.set_trash_items(ModelRc::new(VecModel::from(trash_ui)));

    let stats_ui: Vec<SubjectStatItem> = st
        .storage
        .compute_subject_progress(&subs, &st.decks)
        .into_iter()
        .map(|sp| SubjectStatItem {
            subject: sp.subject.into(),
            note_count: sp.note_count as i32,
            focus_minutes: sp.focus_minutes as i32,
            due_cards: sp.due_cards as i32,
            mastery_pct: sp.mastery_pct as i32,
            readiness_pct: sp.readiness_pct as i32,
        })
        .collect();
    ui.set_subject_stats(ModelRc::new(VecModel::from(stats_ui)));

    let pinned_set: HashSet<&str> = st.pinned_note_ids.iter().map(|s| s.as_str()).collect();
    let note_map: HashMap<&str, &NoteMeta> = st.notes.iter().map(|n| (n.id.as_str(), n)).collect();

    // Favoris épinglés & 3 récents pour l'Accueil minimaliste
    let pinned_cards: Vec<RecentNoteCard> = st
        .pinned_note_ids
        .iter()
        .filter_map(|id| {
            note_map.get(id.as_str()).map(|n| RecentNoteCard {
                id: n.id.as_str().into(),
                title: n.title.as_str().into(),
                subject: n.subject.as_str().into(),
                kind: n.kind.as_str().into(),
                excerpt: n.excerpt.as_str().into(),
                pinned: true,
            })
        })
        .collect();
    ui.set_pinned_notes(ModelRc::new(VecModel::from(pinned_cards)));

    let recent: Vec<RecentNoteCard> = st
        .notes
        .iter()
        .take(3)
        .map(|n| RecentNoteCard {
            id: n.id.as_str().into(),
            title: n.title.as_str().into(),
            subject: n.subject.as_str().into(),
            kind: n.kind.as_str().into(),
            excerpt: n.excerpt.as_str().into(),
            pinned: pinned_set.contains(n.id.as_str()),
        })
        .collect();
    ui.set_recent_notes(ModelRc::new(VecModel::from(recent)));

    let deck_items: Vec<DeckSummaryItem> = st
        .decks
        .iter()
        .map(|d| DeckSummaryItem {
            id: d.id.as_str().into(),
            title: d.title.as_str().into(),
            subject: d.subject.as_str().into(),
            deck_type: d.deck_type.as_str().into(),
            count: d.items.len() as i32,
            due_count: due_per_deck.get(&d.id).copied().unwrap_or(0) as i32,
        })
        .collect();
    ui.set_decks(ModelRc::new(VecModel::from(deck_items)));
    sync_picker(ui, st, true);
}

fn sync_picker(ui: &AppWindow, st: &AppState, refresh_schemas: bool) {
    let filter = ui.get_picker_filter().to_string().trim().to_lowercase();
    let mut items = Vec::new();
    for n in &st.notes {
        if !filter.is_empty()
            && !n.title.to_lowercase().contains(&filter)
            && !n.subject.to_lowercase().contains(&filter)
        {
            continue;
        }
        items.push(PickerNoteItem {
            id: n.id.as_str().into(),
            title: n.title.as_str().into(),
            subject: n.subject.as_str().into(),
            selected: st.selected_note_ids.contains(&n.id),
        });
    }
    ui.set_picker_notes(ModelRc::new(VecModel::from(items)));
    ui.set_picker_selected_count(st.selected_note_ids.len() as i32);
    if refresh_schemas {
        ui.set_prompt_schemas_count(collect_selected_schema_files(st).len() as i32);
    }
    if st.selected_excerpt.is_empty() {
        ui.set_excerpt_label("".into());
    } else {
        ui.set_excerpt_label(format!("Extrait surligné ({} car.)", st.selected_excerpt.len()).into());
    }
}

fn sync_symbols(ui: &AppWindow) {
    let cat = ui.get_symbols_category_index().max(0) as usize;
    let query = ui.get_symbols_search().to_string().trim().to_lowercase();
    let mut out = Vec::new();

    if query.is_empty() {
        for s in symbol_catalog(cat) {
            out.push(SymbolItem {
                sym: s.sym.into(),
                latex: s.latex.into(),
                name: s.name.into(),
            });
        }
    } else {
        let mut seen = HashSet::new();
        for c in 0..5 {
            for s in symbol_catalog(c) {
                let hay = format!("{} {} {}", s.sym, s.latex, s.name).to_lowercase();
                if hay.contains(&query) && seen.insert(s.sym) {
                    out.push(SymbolItem {
                        sym: s.sym.into(),
                        latex: s.latex.into(),
                        name: s.name.into(),
                    });
                }
            }
        }
    }
    ui.set_symbols_list(ModelRc::new(VecModel::from(out)));
}

fn open_note_in_ui(ui: &AppWindow, st: &mut AppState, note_id: &str) {
    if let Ok(Some(note)) = st.storage.get_note(note_id) {
        if !st.open_tab_ids.iter().any(|id| id == &note.id) {
            st.open_tab_ids.push(note.id.clone());
            if st.open_tab_ids.len() > 8 {
                st.open_tab_ids.remove(0);
            }
        }
        ui.set_has_current_note(true);
        ui.set_active_screen(1);
        ui.set_current_subject(note.subject.as_str().into());
        ui.set_current_title(note.title.as_str().into());
        ui.set_note_title(note.title.as_str().into());
        ui.set_note_content(note.content.as_str().into());
        ui.set_note_tags(note.tags.join(", ").into());
        ui.set_note_kind_index(kind_to_index(&note.kind));

        if let Some(pos) = st.subjects.iter().position(|s| s == &note.subject) {
            ui.set_note_subject_index(pos as i32);
            ui.set_import_subject_index(pos as i32);
            ui.set_convert_note_subject_index(pos as i32);
        }
        ui.set_save_status("Enregistré".into());
        let tabs_changed = st.settings.open_tab_ids != st.open_tab_ids;
        let last_changed = st.settings.last_note_id.as_deref() != Some(note.id.as_str());
        if tabs_changed || last_changed {
            st.settings.last_note_id = Some(note.id.clone());
            st.settings.open_tab_ids = st.open_tab_ids.clone();
            st.settings.pinned_note_ids = st.pinned_note_ids.clone();
            let _ = st.storage.save_settings(&st.settings);
        }
        st.current_note = Some(note);
        st.dirty_note = false;
        sync_sidebar_selection_only(ui, st);
        sync_preview(ui, st);
    } else {
        st.current_note = None;
        ui.set_has_current_note(false);
        ui.set_current_subject("Cahier".into());
        ui.set_current_title("Aucune page".into());
        ui.set_save_status("".into());
    }
}

fn save_current_note(ui: &AppWindow, st: &mut AppState) {
    let Some(curr) = st.current_note.clone() else {
        return;
    };
    let sub_idx = ui.get_note_subject_index().max(0) as usize;
    let subject = st.subjects.get(sub_idx).cloned().unwrap_or(curr.subject.clone());
    let title = ui.get_note_title().to_string();
    let tags: Vec<String> = ui
        .get_note_tags()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let kind = index_to_kind(ui.get_note_kind_index());
    let content = ui.get_note_content().to_string();

    let payload = NoteUpdate {
        title: Some(if title.trim().is_empty() {
            "Sans titre".to_string()
        } else {
            title
        }),
        subject: Some(subject),
        content: Some(content),
        tags: Some(tags),
        kind: Some(kind),
    };

    if let Ok(Some(updated)) = st.storage.update_note(&curr.id, &payload) {
        let meta_changed = curr.id != updated.id
            || curr.title != updated.title
            || curr.subject != updated.subject
            || curr.kind != updated.kind
            || curr.tags != updated.tags;

        if curr.id != updated.id {
            if st.selected_note_ids.remove(&curr.id) {
                st.selected_note_ids.insert(updated.id.clone());
            }
            for id in &mut st.open_tab_ids {
                if id == &curr.id {
                    *id = updated.id.clone();
                }
            }
            for id in &mut st.pinned_note_ids {
                if id == &curr.id {
                    *id = updated.id.clone();
                }
            }
        }
        ui.set_current_subject(updated.subject.as_str().into());
        ui.set_current_title(updated.title.as_str().into());
        ui.set_save_status("Enregistré".into());
        if meta_changed || st.settings.last_note_id.as_deref() != Some(updated.id.as_str()) {
            st.settings.last_note_id = Some(updated.id.clone());
            st.settings.open_tab_ids = st.open_tab_ids.clone();
            st.settings.pinned_note_ids = st.pinned_note_ids.clone();
            let _ = st.storage.save_settings(&st.settings);
        }
        if !meta_changed {
            let new_meta = updated.to_meta();
            if let Some(slot) = st.notes.iter_mut().find(|n| n.id == updated.id) {
                *slot = new_meta;
            }
        }
        st.current_note = Some(updated);
        st.dirty_note = false;
        if meta_changed {
            sync_sidebar_and_subjects(ui, st);
        }
    }
}

fn preset_index_to_id(idx: i32) -> &'static str {
    match idx {
        1 => "pedagogique",
        2 => "synthetique",
        3 => "academique",
        _ => "examen",
    }
}

fn preset_id_to_index(id: &str) -> i32 {
    match id {
        "pedagogique" => 1,
        "synthetique" => 2,
        "academique" => 3,
        "custom" => 4,
        _ => 0,
    }
}

fn effective_base_prompt(settings: &AppSettings) -> String {
    if !settings.gemini_base_prompt.trim().is_empty() {
        settings.gemini_base_prompt.clone()
    } else {
        prompt_preset_by_id(&settings.gemini_prompt_preset).to_string()
    }
}

fn persist_ui_settings(ui: &AppWindow, st: &mut AppState) {
    st.settings.theme = mode_to_theme_name(ui.get_theme_mode()).to_string();
    st.settings.view_mode = match ui.get_view_mode() {
        0 => "edit",
        2 => "preview",
        _ => "split",
    }
    .to_string();
    st.settings.sidebar_collapsed = ui.get_sidebar_collapsed();
    st.settings.collapsed_subjects = st.collapsed_subjects.iter().cloned().collect();
    st.settings.last_note_id = st.current_note.as_ref().map(|n| n.id.clone());
    st.settings.grammar_lang = if ui.get_grammar_lang_index() == 1 {
        "en".to_string()
    } else {
        "fr".to_string()
    };
    st.settings.symbol_mode = if ui.get_symbols_latex_mode() {
        "latex".to_string()
    } else {
        "unicode".to_string()
    };
    st.settings.symbol_cat = match ui.get_symbols_category_index() {
        1 => "ensembles",
        2 => "maths",
        3 => "grec",
        4 => "info",
        _ => "logique",
    }
    .to_string();
    st.settings.ai_detail = match ui.get_ai_detail_index() {
        0 => DetailLevel::Concis,
        2 => DetailLevel::Approfondi,
        _ => DetailLevel::Standard,
    };
    st.settings.ai_level = ui.get_ai_level().to_string();
    st.settings.ai_strict_only = ui.get_ai_strict_only();
    st.settings.convert_fidelity = if ui.get_convert_fidelity_index() == 1 {
        "clean".to_string()
    } else {
        "exact".to_string()
    };
    st.settings.draw_color = st.draw_engine.color_hex.clone();
    st.settings.draw_width = st.draw_engine.width as u32;
    st.settings.draw_grid = st.draw_engine.grid;
    st.settings.show_outline = ui.get_show_outline_panel();
    st.settings.focus_mode = ui.get_focus_mode();
    st.settings.pinned_note_ids = st.pinned_note_ids.clone();
    st.settings.open_tab_ids = st.open_tab_ids.clone();
    st.settings.editor_font_size = ui.get_editor_font_size().clamp(12, 22) as u32;
    st.settings.reading_width = ui.get_reading_width().clamp(580, 1200) as u32;
    st.settings.high_contrast = ui.get_high_contrast();
    st.settings.dyslexia_mode = ui.get_dyslexia_mode();
    let raw_prompt = ui.get_gemini_base_prompt().to_string();
    let trimmed_prompt = raw_prompt.trim();
    let detected = detect_preset_id(trimmed_prompt);
    st.settings.gemini_prompt_preset = detected.to_string();
    st.settings.gemini_base_prompt = if detected == "custom" {
        trimmed_prompt.to_string()
    } else {
        String::new()
    };
    ui.set_gemini_preset_index(preset_id_to_index(detected));
    let prev_work_mins = st.settings.pomodoro_work_mins.clamp(1, 120);
    let prev_break_mins = st.settings.pomodoro_break_mins.clamp(1, 60);
    let work_mins = ui.get_pomodoro_work_mins().clamp(1, 120) as u32;
    let break_mins = ui.get_pomodoro_break_mins().clamp(1, 60) as u32;
    st.settings.pomodoro_work_mins = work_mins;
    st.settings.pomodoro_break_mins = break_mins;
    st.settings.default_flashcards_count = ui.get_default_flashcards_count().clamp(1, 50) as u32;
    st.settings.default_qcm_count = ui.get_default_qcm_count().clamp(1, 50) as u32;
    if !st.pomodoro_running {
        if !st.pomodoro_is_break && work_mins != prev_work_mins {
            st.pomodoro_remaining_secs = work_mins * 60;
            ui.set_pomodoro_display(format_mm_ss(st.pomodoro_remaining_secs).into());
        } else if st.pomodoro_is_break && break_mins != prev_break_mins {
            st.pomodoro_remaining_secs = break_mins * 60;
            ui.set_pomodoro_display(format_mm_ss(st.pomodoro_remaining_secs).into());
        }
        ui.set_pomodoro_can_reset(
            st.pomodoro_is_break || st.pomodoro_remaining_secs != work_mins * 60,
        );
    }
    let _ = st.storage.save_settings(&st.settings);
}

fn sync_command_palette(ui: &AppWindow, st: &AppState, query: &str) {
    let q = query.trim().to_lowercase();
    let static_cmds = [
        ("cmd:new_note", "Nouveau cours", "Créer une nouvelle page Markdown", "Action", ""),
        ("cmd:home", "Accueil · Hub d'étude", "Afficher le tableau de bord Bento", "Navigation", ""),
        ("cmd:prompt", "Prompt Gemini multi-cours", "Combiner plusieurs cours pour Gemini Hydrogen Low", "IA", ""),
        ("cmd:convert", "Convertir un PDF / DOCX", "Générer le prompt de conversion Markdown", "IA", ""),
        ("cmd:drawing", "Dessiner un schéma", "Ouvrir le tableau de dessin à la souris", "Outil", ""),
        ("cmd:revisions", "Ouvrir mes Révisions", "Lancer Flashcards ou QCM", "Étude", ""),
        ("cmd:focus", "Basculer le Mode Focus / Zen", "Masquer les panneaux annexes", "Vue", "Esc"),
        ("cmd:outline", "Afficher / masquer le Plan (Outline)", "Table des matières et statistiques du cours", "Vue", ""),
        ("cmd:pomodoro", "Démarrer / Pause Pomodoro", "Cycle d'étude 25 min / 5 min", "Focus", ""),
        ("cmd:theme", "Changer d'apparence (Clair / Sombre / Couleur)", "Basculer entre Clair, Sombre et Couleur macOS", "Apparence", ""),
        ("cmd:import_local", "Importer un PDF / DOCX local", "Extraire le texte directement en Markdown", "Import", ""),
        ("cmd:backup", "Sauvegarde & Sync (.zip / Cloud / Git)", "Exporter une archive complète ou synchroniser", "Système", ""),
        ("cmd:trash", "Ouvrir la Corbeille locale", "Restaurer des cours ou matières supprimés", "Système", ""),
        ("cmd:prefs", "Paramètres (Gemini, Apparence, Pomodoro)", "Prompt de base Gemini, police, thème, minuteur", "Système", ""),
        ("cmd:export_pdf", "Exporter le cours en PDF", "Enregistrer dans le dossier d'export", "Export", ""),
        ("cmd:export_docx", "Exporter le cours en Word (.docx)", "Enregistrer dans le dossier d'export", "Export", ""),
        ("cmd:export_dir", "Choisir le dossier d'export", "Modifier la destination des exports (défaut ~/Downloads)", "Export", ""),
    ];

    let mut items: Vec<CommandItem> = Vec::new();

    // 1. Résultats de cours FTS5 si requête non vide
    if !q.is_empty() {
        for hit in st.storage.search_notes(query.trim(), 8).unwrap_or_default() {
            items.push(CommandItem {
                id: format!("note:{}", hit.id).into(),
                title: hit.title.into(),
                subtitle: format!("{} · {}", hit.subject, hit.snippet.replace("<mark>", "").replace("</mark>", "")).into(),
                category: "Cours".into(),
                shortcut: "↵".into(),
            });
        }
    }

    // 2. Commandes filtrées
    for (id, title, sub, cat, sc) in static_cmds {
        if q.is_empty()
            || title.to_lowercase().contains(&q)
            || sub.to_lowercase().contains(&q)
            || cat.to_lowercase().contains(&q)
        {
            items.push(CommandItem {
                id: id.into(),
                title: title.into(),
                subtitle: sub.into(),
                category: cat.into(),
                shortcut: sc.into(),
            });
        }
    }

    ui.set_command_items(ModelRc::new(VecModel::from(items)));
}

fn render_revision_step(ui: &AppWindow, st: &AppState) {
    let Some(ref deck) = st.active_deck else {
        return;
    };
    let total = deck.items.len();
    ui.set_revision_deck_title(deck.title.as_str().into());
    ui.set_revision_total_count(total as i32);
    ui.set_revision_current_index(st.active_rev_idx as i32);
    ui.set_revision_score(st.active_rev_score as i32);

    if st.active_rev_idx >= total {
        ui.set_revision_finished(true);
        return;
    }
    ui.set_revision_finished(false);
    let item = &deck.items[st.active_rev_idx];

    if deck.deck_type == DeckType::Flashcards {
        ui.set_revision_mode(1);
        ui.set_flashcard_front(item.get("front").and_then(|v| v.as_str()).unwrap_or("").into());
        ui.set_flashcard_back(item.get("back").and_then(|v| v.as_str()).unwrap_or("").into());
        ui.set_flashcard_flipped(false);
        let prev = st.storage.get_srs_card(&deck.id, st.active_rev_idx);
        ui.set_srs_label_again(format_interval_label(preview_next_interval_days(prev.as_ref(), 0)).into());
        ui.set_srs_label_hard(format_interval_label(preview_next_interval_days(prev.as_ref(), 3)).into());
        ui.set_srs_label_good(format_interval_label(preview_next_interval_days(prev.as_ref(), 4)).into());
        ui.set_srs_label_easy(format_interval_label(preview_next_interval_days(prev.as_ref(), 5)).into());
    } else {
        ui.set_revision_mode(2);
        ui.set_qcm_question(item.get("question").and_then(|v| v.as_str()).unwrap_or("").into());
        let choices = item.get("choices").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let get_c = |i: usize| -> SharedString {
            choices
                .get(i)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .into()
        };
        ui.set_qcm_choice_a(get_c(0));
        ui.set_qcm_choice_b(get_c(1));
        ui.set_qcm_choice_c(get_c(2));
        ui.set_qcm_choice_d(get_c(3));
        ui.set_qcm_selected_choice(-1);
        ui.set_qcm_correct_choice(
            item.get("answer_index")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32,
        );
        ui.set_qcm_explanation(
            item.get("explanation")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .into(),
        );
    }
}

fn update_convert_prompt(ui: &AppWindow) {
    let level = ui.get_ai_level().to_string();
    let keep_exact = ui.get_convert_fidelity_index() == 0;
    let extra = ui.get_convert_extra().to_string();
    let resp = build_document_conversion_prompt(&level, keep_exact, &extra);
    ui.set_convert_prompt_output(resp.prompt.as_str().into());
    ui.set_convert_stats(format!("{} car. · ~{} tok.", resp.char_count, resp.estimated_tokens).into());
}

fn main() -> Result<(), slint::PlatformError> {
    let data_dir = resolve_data_dir();
    let storage = Storage::new(data_dir).expect("Impossible d'initialiser Storage");
    let _ = storage.purge_expired_trash(30);
    let settings = storage.get_settings();

    let ui = AppWindow::new()?;
    let toast_timer = Rc::new(Timer::default());
    let autosave_timer = Rc::new(Timer::default());
    let preview_timer = Rc::new(Timer::default());
    let search_timer = Rc::new(Timer::default());
    let find_timer = Rc::new(Timer::default());
    let pomodoro_timer = Rc::new(Timer::default());
    let preview_model = Rc::new(VecModel::<PreviewBlock>::default());
    ui.set_preview_blocks(ModelRc::from(preview_model.clone()));

    let collapsed_set: HashSet<String> = settings.collapsed_subjects.iter().cloned().collect();
    let draw_engine = DrawEngine::new(
        &settings.draw_color,
        settings.draw_width as i32,
        settings.draw_grid,
    );

    let state = Rc::new(RefCell::new(AppState {
        storage,
        notes: Vec::new(),
        subjects: Vec::new(),
        decks: Vec::new(),
        current_note: None,
        collapsed_subjects: collapsed_set,
        selected_note_ids: HashSet::new(),
        selected_excerpt: String::new(),
        selected_excerpt_source: String::new(),
        grammar_matches: Vec::new(),
        active_deck: None,
        active_rev_idx: 0,
        active_rev_score: 0,
        draw_engine,
        draw_zoom_pct: 100,
        settings: settings.clone(),
        dirty_note: false,
        pomodoro_remaining_secs: settings.pomodoro_work_mins.clamp(1, 120) * 60,
        pomodoro_running: false,
        pomodoro_is_break: false,
        pinned_note_ids: settings.pinned_note_ids.clone(),
        open_tab_ids: settings.open_tab_ids.clone(),
        filter_kind: None,
        filter_tag: String::new(),
        find_matches: Vec::new(),
        find_current: 0,
        audio_recorder: AudioRecorder::new(),
        image_cache: RefCell::new(HashMap::new()),
        code_highlight_cache: RefCell::new(HashMap::new()),
        preview_model,
        preview_hashes: RefCell::new(Vec::new()),
        preview_note_id: RefCell::new(String::new()),
        last_outline_hash: RefCell::new(0),
    }));

    // Appliquer les réglages persistants
    apply_theme(&ui, theme_name_to_mode(&settings.theme));
    ui.set_editor_font_size(settings.editor_font_size.clamp(12, 22) as i32);
    ui.set_reading_width(settings.reading_width.clamp(580, 1200) as i32);
    ui.set_high_contrast(settings.high_contrast);
    ui.set_dyslexia_mode(settings.dyslexia_mode);
    if let Some(ref sd) = settings.sync_dir {
        if !sd.trim().is_empty() {
            ui.set_sync_dir_display(shorten_home_path(std::path::Path::new(sd)).into());
        }
    }
    {
        let exp_dir = resolve_export_dir(&settings, &state.borrow().storage.data_dir);
        ui.set_export_dir_display(shorten_home_path(&exp_dir).into());
    }
    ui.set_view_mode(match settings.view_mode.as_str() {
        "edit" => 0,
        "preview" => 2,
        _ => 1,
    });
    ui.set_sidebar_collapsed(settings.sidebar_collapsed);
    ui.set_show_outline_panel(settings.show_outline);
    let init_work_mins = settings.pomodoro_work_mins.clamp(1, 120);
    let init_break_mins = settings.pomodoro_break_mins.clamp(1, 60);
    ui.set_pomodoro_work_mins(init_work_mins as i32);
    ui.set_pomodoro_break_mins(init_break_mins as i32);
    ui.set_default_flashcards_count(settings.default_flashcards_count.clamp(1, 50) as i32);
    ui.set_default_qcm_count(settings.default_qcm_count.clamp(1, 50) as i32);
    let init_prompt = effective_base_prompt(&settings);
    let init_preset_id = if !settings.gemini_base_prompt.trim().is_empty() {
        detect_preset_id(&settings.gemini_base_prompt)
    } else {
        settings.gemini_prompt_preset.as_str()
    };
    ui.set_gemini_preset_index(preset_id_to_index(init_preset_id));
    ui.set_gemini_base_prompt(init_prompt.into());
    ui.set_focus_mode(settings.focus_mode);
    ui.set_pomodoro_sessions(settings.pomodoro_sessions as i32);
    ui.set_pomodoro_display(format_mm_ss(init_work_mins * 60).into());
    ui.set_pomodoro_can_reset(false);
    ui.set_grammar_lang_index(if settings.grammar_lang == "en" { 1 } else { 0 });
    ui.set_symbols_latex_mode(settings.symbol_mode == "latex");
    ui.set_symbols_category_index(match settings.symbol_cat.as_str() {
        "ensembles" => 1,
        "maths" => 2,
        "grec" => 3,
        "info" => 4,
        _ => 0,
    });
    ui.set_ai_detail_index(match settings.ai_detail {
        DetailLevel::Concis => 0,
        DetailLevel::Approfondi => 2,
        DetailLevel::Standard => 1,
    });
    ui.set_ai_level(settings.ai_level.as_str().into());
    ui.set_ai_strict_only(settings.ai_strict_only);
    ui.set_convert_fidelity_index(if settings.convert_fidelity == "clean" { 1 } else { 0 });
    ui.set_draw_color(settings.draw_color.as_str().into());
    ui.set_draw_width(settings.draw_width as f32);
    ui.set_draw_grid(settings.draw_grid);
    ui.set_drawing_image(state.borrow().draw_engine.to_slint_image());

    sync_symbols(&ui);
    update_convert_prompt(&ui);

    {
        let mut st = state.borrow_mut();
        sync_sidebar_and_subjects(&ui, &mut st);
        let initial_id = settings
            .last_note_id
            .clone()
            .filter(|id| st.notes.iter().any(|n| &n.id == id))
            .or_else(|| st.notes.first().map(|n| n.id.clone()));
        if let Some(id) = initial_id {
            open_note_in_ui(&ui, &mut st, &id);
        }
    }

    // Thème, vue & sidebar
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_toggle_theme_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let next = (u.get_theme_mode() + 1) % 3;
            apply_theme(&u, next);
            persist_ui_settings(&u, &mut st_c.borrow_mut());
            show_toast(&u, &tt, &format!("Apparence : {}", mode_to_theme_label(next)));
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_set_theme_mode_requested(move |mode| {
            let Some(u) = ui_w.upgrade() else { return };
            apply_theme(&u, mode);
            persist_ui_settings(&u, &mut st_c.borrow_mut());
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_view_mode_changed(move |mode| {
            let Some(u) = ui_w.upgrade() else { return };
            u.set_view_mode(mode);
            let mut st = st_c.borrow_mut();
            if mode != 0 {
                sync_preview(&u, &st);
            }
            persist_ui_settings(&u, &mut st);
        });
    }
    {
        ui.on_open_gemini_web_requested(move || {
            let _ = open::that("https://gemini.google.com/app");
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_toggle_focus_mode_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                persist_ui_settings(&u, &mut st_c.borrow_mut());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_toggle_outline_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                persist_ui_settings(&u, &mut st_c.borrow_mut());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_toggle_pin_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let Some(id) = st.current_note.as_ref().map(|n| n.id.clone()) else {
                return;
            };
            let now_pinned = if let Some(pos) = st.pinned_note_ids.iter().position(|x| x == &id) {
                st.pinned_note_ids.remove(pos);
                false
            } else {
                st.pinned_note_ids.insert(0, id);
                true
            };
            sync_sidebar_and_subjects(&u, &mut st);
            persist_ui_settings(&u, &mut st);
            show_toast(
                &u,
                &tt,
                if now_pinned { "Cours épinglé en favori." } else { "Cours retiré des favoris." },
            );
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_close_tab_requested(move |tab_id| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let tid = tab_id.to_string();
            let was_active = st.current_note.as_ref().map(|n| n.id.as_str()) == Some(tid.as_str());
            if was_active && st.dirty_note {
                save_current_note(&u, &mut st);
            }
            st.open_tab_ids.retain(|id| id != &tid);
            if was_active {
                if let Some(next_id) = st.open_tab_ids.last().cloned() {
                    open_note_in_ui(&u, &mut st, &next_id);
                } else {
                    st.current_note = None;
                    u.set_has_current_note(false);
                    u.set_active_screen(0);
                    sync_sidebar_and_subjects(&u, &mut st);
                }
            } else {
                sync_sidebar_and_subjects(&u, &mut st);
            }
            persist_ui_settings(&u, &mut st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_home_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                if st.dirty_note {
                    save_current_note(&u, &mut st);
                }
                sync_sidebar_and_subjects(&u, &mut st);
                u.set_active_screen(0);
            }
        });
    }

    // Minuteur Pomodoro (Focus / Pause configurables)
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let pt = pomodoro_timer.clone();
        let tt = toast_timer.clone();
        ui.on_pomodoro_toggle_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let (running, can_reset) = {
                let mut st = st_c.borrow_mut();
                st.pomodoro_running = !st.pomodoro_running;
                let work_secs = st.settings.pomodoro_work_mins.clamp(1, 120) * 60;
                (
                    st.pomodoro_running,
                    st.pomodoro_running || st.pomodoro_is_break || st.pomodoro_remaining_secs != work_secs,
                )
            };
            u.set_pomodoro_running(running);
            u.set_pomodoro_can_reset(can_reset);
            if running {
                let ui_w2 = ui_w.clone();
                let st_c2 = st_c.clone();
                let tt2 = tt.clone();
                pt.start(TimerMode::Repeated, Duration::from_secs(1), move || {
                    let Some(u2) = ui_w2.upgrade() else { return };
                    let mut st = st_c2.borrow_mut();
                    if !st.pomodoro_running {
                        return;
                    }
                    if st.pomodoro_remaining_secs > 0 {
                        st.pomodoro_remaining_secs -= 1;
                    }
                    let work_mins = st.settings.pomodoro_work_mins.clamp(1, 120);
                    let break_mins = st.settings.pomodoro_break_mins.clamp(1, 60);
                    if st.pomodoro_remaining_secs == 0 {
                        if !st.pomodoro_is_break {
                            st.pomodoro_is_break = true;
                            st.pomodoro_remaining_secs = break_mins * 60;
                            st.settings.pomodoro_sessions += 1;
                            let _ = st.storage.save_settings(&st.settings);
                            let subj = st
                                .current_note
                                .as_ref()
                                .map(|n| n.subject.clone())
                                .unwrap_or_else(|| "Général".to_string());
                            let _ = st.storage.record_study_session(&subj, work_mins * 60);
                            u2.set_pomodoro_sessions(st.settings.pomodoro_sessions as i32);
                            u2.set_pomodoro_is_break(true);
                            sync_sidebar_and_subjects(&u2, &mut st);
                            show_toast(
                                &u2,
                                &tt2,
                                &format!("Session Focus terminée ! {break_mins} min de pause."),
                            );
                        } else {
                            st.pomodoro_is_break = false;
                            st.pomodoro_remaining_secs = work_mins * 60;
                            u2.set_pomodoro_is_break(false);
                            show_toast(&u2, &tt2, "Pause terminée ! Prêt pour une nouvelle session.");
                        }
                    }
                    u2.set_pomodoro_can_reset(true);
                    u2.set_pomodoro_display(format_mm_ss(st.pomodoro_remaining_secs).into());
                });
            } else {
                pt.stop();
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let pt = pomodoro_timer.clone();
        ui.on_pomodoro_reset_requested(move || {
            pt.stop();
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let work_secs = st.settings.pomodoro_work_mins.clamp(1, 120) * 60;
            st.pomodoro_running = false;
            st.pomodoro_is_break = false;
            st.pomodoro_remaining_secs = work_secs;
            u.set_pomodoro_running(false);
            u.set_pomodoro_is_break(false);
            u.set_pomodoro_can_reset(false);
            u.set_pomodoro_display(format_mm_ss(work_secs).into());
        });
    }

    // Palette de commandes Ctrl+K (Raycast)
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_command_palette_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                u.set_command_query("".into());
                sync_command_palette(&u, &st_c.borrow(), "");
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_command_query_changed(move |q| {
            if let Some(u) = ui_w.upgrade() {
                sync_command_palette(&u, &st_c.borrow(), &q);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_execute_command_requested(move |cmd_id| {
            let Some(u) = ui_w.upgrade() else { return };
            let id = cmd_id.to_string();
            if let Some(note_id) = id.strip_prefix("note:") {
                let mut st = st_c.borrow_mut();
                if st.dirty_note {
                    save_current_note(&u, &mut st);
                }
                open_note_in_ui(&u, &mut st, note_id);
                return;
            }
            match id.as_str() {
                "cmd:new_note" => u.invoke_new_note_requested(),
                "cmd:home" => u.invoke_open_home_requested(),
                "cmd:prompt" => {
                    u.set_prompt_tab(0);
                    u.set_show_prompt_modal(true);
                    u.invoke_open_prompt_modal(0);
                }
                "cmd:convert" => {
                    u.set_prompt_tab(1);
                    u.set_show_prompt_modal(true);
                    u.invoke_open_prompt_modal(1);
                }
                "cmd:drawing" => u.invoke_open_drawing_requested(),
                "cmd:revisions" => u.invoke_open_revisions_requested(),
                "cmd:focus" => {
                    u.set_focus_mode(!u.get_focus_mode());
                    u.invoke_toggle_focus_mode_requested();
                }
                "cmd:outline" => {
                    u.set_show_outline_panel(!u.get_show_outline_panel());
                    u.invoke_toggle_outline_requested();
                }
                "cmd:pomodoro" => u.invoke_pomodoro_toggle_requested(),
                "cmd:theme" => u.invoke_toggle_theme_requested(),
                "cmd:import_local" => u.invoke_import_local_doc_requested(),
                "cmd:backup" => u.invoke_open_backup_requested(),
                "cmd:trash" => u.invoke_open_trash_requested(),
                "cmd:prefs" => u.invoke_open_prefs_requested(),
                "cmd:export_pdf" => u.invoke_export_requested("pdf".into()),
                "cmd:export_docx" => u.invoke_export_requested("docx".into()),
                "cmd:export_dir" => u.invoke_choose_export_dir_requested(),
                _ => {}
            }
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_toggle_subject_collapsed(move |sub| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let s = sub.to_string();
            if !st.collapsed_subjects.remove(&s) {
                st.collapsed_subjects.insert(s);
            }
            sync_sidebar_selection_only(&u, &st);
            persist_ui_settings(&u, &mut st);
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_note_requested(move |id| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if st.dirty_note {
                save_current_note(&u, &mut st);
            }
            open_note_in_ui(&u, &mut st, &id);
        });
    }

    // Recherche FTS5 (debouncée 90 ms)
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let s_timer = search_timer.clone();
        ui.on_search_changed(move |q| {
            let Some(u) = ui_w.upgrade() else { return };
            let trimmed = q.trim().to_string();
            if trimmed.is_empty() {
                s_timer.stop();
                u.set_search_hits(ModelRc::new(VecModel::from(Vec::<SearchHitItem>::new())));
                return;
            }
            let ui_w2 = ui_w.clone();
            let st_c2 = st_c.clone();
            s_timer.start(TimerMode::SingleShot, Duration::from_millis(90), move || {
                let Some(u2) = ui_w2.upgrade() else { return };
                let st = st_c2.borrow();
                let hits = st
                    .storage
                    .search_notes(&trimmed, 20)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| SearchHitItem {
                        id: r.id.into(),
                        title: r.title.into(),
                        subject: r.subject.into(),
                        snippet: r.snippet.replace("<mark>", "").replace("</mark>", "").into(),
                    })
                    .collect::<Vec<_>>();
                u2.set_search_hits(ModelRc::new(VecModel::from(hits)));
            });
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_search_hit(move |id| {
            let Some(u) = ui_w.upgrade() else { return };
            u.set_search_query("".into());
            u.set_search_hits(ModelRc::new(VecModel::from(Vec::<SearchHitItem>::new())));
            let mut st = st_c.borrow_mut();
            open_note_in_ui(&u, &mut st, &id);
        });
    }

    // Réindexation & suppression
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_reindex_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let count = st.storage.reindex_all().unwrap_or(0);
            sync_sidebar_and_subjects(&u, &mut st);
            show_toast(&u, &tt, &format!("{count} page(s) synchronisée(s)."));
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_delete_note_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if let Some(curr) = st.current_note.take() {
                let _ = st.storage.move_note_to_trash(&curr.id);
                st.selected_note_ids.remove(&curr.id);
                st.open_tab_ids.retain(|id| id != &curr.id);
                st.pinned_note_ids.retain(|id| id != &curr.id);
                sync_sidebar_and_subjects(&u, &mut st);
                if let Some(first) = st.notes.first().map(|n| n.id.clone()) {
                    open_note_in_ui(&u, &mut st, &first);
                } else {
                    u.set_has_current_note(false);
                    u.set_current_subject("Cahier".into());
                    u.set_current_title("Aucune page".into());
                }
                show_toast(&u, &tt, "Cours déplacé vers la corbeille.");
            }
        });
    }

    // Modale Création Page / Matière
    {
        let ui_w = ui.as_weak();
        ui.on_new_note_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            u.set_create_dialog_mode(0);
            u.set_create_dialog_title("Nouveau cours".into());
            u.set_create_dialog_subject_index(u.get_note_subject_index().max(0));
            u.set_show_create_dialog(true);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_new_note_in_subject(move |sub| {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            let idx = st.subjects.iter().position(|s| s == sub.as_str()).unwrap_or(0);
            u.set_create_dialog_mode(0);
            u.set_create_dialog_title("Nouveau cours".into());
            u.set_create_dialog_subject_index(idx as i32);
            u.set_show_create_dialog(true);
        });
    }
    {
        let ui_w = ui.as_weak();
        ui.on_new_subject_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            u.set_create_dialog_mode(1);
            u.set_create_dialog_title("".into());
            u.set_show_create_dialog(true);
        });
    }
    {
        let ui_w = ui.as_weak();
        ui.on_create_dialog_cancelled(move || {
            if let Some(u) = ui_w.upgrade() {
                u.set_show_create_dialog(false);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_create_dialog_confirmed(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let title = u.get_create_dialog_title().to_string();
            let trimmed = title.trim();
            if trimmed.is_empty() {
                return;
            }
            let mut st = st_c.borrow_mut();
            if u.get_create_dialog_mode() == 1 {
                let _ = st.storage.create_subject(trimmed);
                sync_sidebar_and_subjects(&u, &mut st);
                show_toast(&u, &tt, &format!("Matière « {trimmed} » créée."));
            } else {
                let idx = u.get_create_dialog_subject_index().max(0) as usize;
                let subject = st
                    .subjects
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| "Général".to_string());
                let tpl_idx = u.get_create_dialog_template_index().max(0) as usize;
                let tpl = template_by_index(tpl_idx);
                if let Ok(created) = st.storage.create_note(&NoteCreate {
                    title: trimmed.to_string(),
                    subject,
                    content: tpl.content.to_string(),
                    tags: Vec::new(),
                    kind: tpl.default_kind,
                }) {
                    u.set_create_dialog_template_index(0);
                    sync_sidebar_and_subjects(&u, &mut st);
                    open_note_in_ui(&u, &mut st, &created.id);
                    show_toast(&u, &tt, "Page créée.");
                }
            }
            u.set_show_create_dialog(false);
        });
    }

    // Autosave éditeur
    {
        let schedule_save = {
            let ui_w = ui.as_weak();
            let st_c = state.clone();
            let at = autosave_timer.clone();
            move || {
                let Some(u) = ui_w.upgrade() else { return };
                u.set_save_status("Enregistrement…".into());
                st_c.borrow_mut().dirty_note = true;
                let ui_w2 = ui_w.clone();
                let st_c2 = st_c.clone();
                at.start(TimerMode::SingleShot, Duration::from_millis(450), move || {
                    if let Some(u2) = ui_w2.upgrade() {
                        save_current_note(&u2, &mut st_c2.borrow_mut());
                    }
                });
            }
        };

        let s1 = schedule_save.clone();
        ui.on_note_title_edited(move |_| s1());
        let s2 = schedule_save.clone();
        ui.on_note_tags_edited(move |_| s2());
        let s3 = schedule_save.clone();
        let ui_w_prev = ui.as_weak();
        let st_c_prev = state.clone();
        let pt_prev = preview_timer.clone();
        ui.on_note_content_edited(move |_| {
            let ui_w2 = ui_w_prev.clone();
            let st_c2 = st_c_prev.clone();
            pt_prev.start(TimerMode::SingleShot, Duration::from_millis(120), move || {
                if let Some(u) = ui_w2.upgrade() {
                    if u.get_view_mode() != 0 {
                        sync_preview_inner(&u, &st_c2.borrow(), false);
                    }
                }
            });
            s3();
        });
    }

    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_note_subject_changed(move |_| {
            if let Some(u) = ui_w.upgrade() {
                save_current_note(&u, &mut st_c.borrow_mut());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_note_kind_changed(move |lbl| {
            if let Some(u) = ui_w.upgrade() {
                u.set_note_kind_index(kind_to_index(&str_to_kind(&lbl)));
                save_current_note(&u, &mut st_c.borrow_mut());
            }
        });
    }

    // Formatage Markdown & Symboles
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_insert_markdown_requested(move |kind| {
            let Some(u) = ui_w.upgrade() else { return };
            let snippet = match kind.as_str() {
                "h2" => "\n## Titre de section\n",
                "h3" => "\n### Sous-titre\n",
                "bold" => "**texte**",
                "italic" => "*italique*",
                "quote" => "\n> Définition ou remarque\n",
                "code" => "\n```python\n# code\n```\n",
                "math" | "math-inline" => "$x^2 + y^2 = z^2$",
                "math-block" => "\n$$\n\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}\n$$\n",
                "table" => "\n| Colonne 1 | Colonne 2 | Colonne 3 |\n| --- | --- | --- |\n| Valeur 1 | Valeur 2 | Valeur 3 |\n| Valeur 4 | Valeur 5 | Valeur 6 |\n",
                "checkbox" => "\n- [ ] Tâche à faire\n",
                "callout" => "\n> [!NOTE] À retenir\n> Point essentiel du cours.\n",
                _ => "",
            };
            let mut cur = u.get_note_content().to_string();
            cur.push_str(snippet);
            u.set_note_content(cur.into());
            let mut st = st_c.borrow_mut();
            sync_preview(&u, &st);
            save_current_note(&u, &mut st);
        });
    }

    {
        let ui_w = ui.as_weak();
        ui.on_open_symbols_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let open = !u.get_show_symbols_panel();
            u.set_show_symbols_panel(open);
            if open {
                sync_symbols(&u);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_symbols_category_changed(move |idx| {
            if let Some(u) = ui_w.upgrade() {
                u.set_symbols_category_index(idx);
                u.set_symbols_search("".into());
                sync_symbols(&u);
                persist_ui_settings(&u, &mut st_c.borrow_mut());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        ui.on_symbols_search_changed(move |_| {
            if let Some(u) = ui_w.upgrade() {
                sync_symbols(&u);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_insert_symbol_requested(move |item| {
            let Some(u) = ui_w.upgrade() else { return };
            let to_insert = if u.get_symbols_latex_mode() {
                format!("${}$", item.latex)
            } else {
                item.sym.to_string()
            };
            let mut content = u.get_note_content().to_string();
            content.push_str(&to_insert);
            u.set_note_content(content.into());
            let mut st = st_c.borrow_mut();
            sync_preview(&u, &st);
            save_current_note(&u, &mut st);
        });
    }

    // Correction grammaticale FR / EN
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_grammar_lang_changed(move |_| {
            if let Some(u) = ui_w.upgrade() {
                persist_ui_settings(&u, &mut st_c.borrow_mut());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_check_grammar_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let text = u.get_note_content().to_string();
            let lang = if u.get_grammar_lang_index() == 1 { "en" } else { "fr" };
            let lang_lbl = if lang == "en" { "Anglais" } else { "Français" };
            let res = check_grammar(&text, lang);
            u.set_show_grammar_panel(true);
            if res.offline {
                u.set_grammar_summary(format!("Correction ({lang_lbl}) — Service hors-ligne").into());
                u.set_grammar_suggestions(ModelRc::new(VecModel::from(Vec::<GrammarSuggestionItem>::new())));
                return;
            }
            let suggestions: Vec<GrammarSuggestionItem> = res
                .matches
                .iter()
                .enumerate()
                .map(|(idx, m)| GrammarSuggestionItem {
                    index: idx as i32,
                    original: m.original.as_str().into(),
                    message: if m.short_message.is_empty() {
                        m.message.as_str().into()
                    } else {
                        m.short_message.as_str().into()
                    },
                    primary_replacement: m
                        .replacements
                        .first()
                        .map(|s| s.as_str())
                        .unwrap_or("")
                        .into(),
                })
                .collect();
            let count = suggestions.len();
            u.set_grammar_summary(format!("Correction ({lang_lbl}) — {count} suggestion(s)").into());
            u.set_grammar_suggestions(ModelRc::new(VecModel::from(suggestions)));
            st_c.borrow_mut().grammar_matches = res.matches;
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_grammar_apply_one_requested(move |idx| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let i = idx as usize;
            if i >= st.grammar_matches.len() {
                return;
            }
            let m = st.grammar_matches[i].clone();
            let Some(rep) = m.replacements.first().cloned() else {
                return;
            };
            let content = u.get_note_content().to_string();
            let mut chars: Vec<char> = content.chars().collect();
            let end = (m.offset + m.length).min(chars.len());
            if m.offset <= end {
                let rep_chars: Vec<char> = rep.chars().collect();
                let delta = rep_chars.len() as isize - (end - m.offset) as isize;
                chars.splice(m.offset..end, rep_chars);
                let new_text: String = chars.into_iter().collect();
                u.set_note_content(new_text.into());
                st.grammar_matches.remove(i);
                for other in &mut st.grammar_matches {
                    if other.offset > m.offset {
                        other.offset = (other.offset as isize + delta).max(0) as usize;
                    }
                }
                let suggestions: Vec<GrammarSuggestionItem> = st
                    .grammar_matches
                    .iter()
                    .enumerate()
                    .map(|(j, item)| GrammarSuggestionItem {
                        index: j as i32,
                        original: item.original.as_str().into(),
                        message: item.message.as_str().into(),
                        primary_replacement: item.replacements.first().map(|s| s.as_str()).unwrap_or("").into(),
                    })
                    .collect();
                u.set_grammar_suggestions(ModelRc::new(VecModel::from(suggestions)));
                save_current_note(&u, &mut st);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_grammar_apply_all_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let mut matches = st.grammar_matches.clone();
            matches.sort_by(|a, b| b.offset.cmp(&a.offset));
            let mut chars: Vec<char> = u.get_note_content().to_string().chars().collect();
            for m in matches {
                if let Some(rep) = m.replacements.first() {
                    let end = (m.offset + m.length).min(chars.len());
                    if m.offset <= end {
                        chars.splice(m.offset..end, rep.chars());
                    }
                }
            }
            let new_text: String = chars.into_iter().collect();
            u.set_note_content(new_text.into());
            st.grammar_matches.clear();
            u.set_grammar_suggestions(ModelRc::new(VecModel::from(Vec::<GrammarSuggestionItem>::new())));
            u.set_grammar_summary("Toutes les corrections appliquées".into());
            save_current_note(&u, &mut st);
            show_toast(&u, &tt, "Corrections appliquées.");
        });
    }

    // Export (PDF, DOCX, HTML, MD, TXT)
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_export_requested(move |fmt| {
            let Some(u) = ui_w.upgrade() else { return };
            u.set_show_more_menu(false);
            let mut st = st_c.borrow_mut();
            if st.dirty_note {
                save_current_note(&u, &mut st);
            }
            let Some(ref note) = st.current_note else {
                return;
            };
            let export_dir = resolve_export_dir(&st.settings, &st.storage.data_dir);
            if let Err(e) = fs::create_dir_all(&export_dir) {
                show_toast(&u, &tt, &format!("Impossible de créer le dossier d'export : {e}"));
                return;
            }
            let stem = slugify_filename(&note.title);
            let result: Result<(Vec<u8>, &str), String> = match fmt.as_str() {
                "pdf" => export_pdf(note, &st.storage).map(|b| (b, "pdf")),
                "docx" => export_docx(note, &st.storage).map(|b| (b, "docx")),
                "html" => Ok((export_html(note, &st.storage), "html")),
                "txt" => Ok((export_txt(note), "txt")),
                _ => Ok((export_markdown(note), "md")),
            };
            match result {
                Ok((bytes, ext)) => {
                    let out_path = export_dir.join(format!("{stem}.{ext}"));
                    match fs::write(&out_path, bytes) {
                        Ok(_) => show_toast(&u, &tt, &format!("Exporté : {}", shorten_home_path(&out_path))),
                        Err(e) => show_toast(&u, &tt, &format!("Erreur d'écriture : {e}")),
                    }
                }
                Err(err) => show_toast(&u, &tt, &err),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_choose_export_dir_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let current_dir = {
                let st = st_c.borrow();
                resolve_export_dir(&st.settings, &st.storage.data_dir)
            };
            match pick_directory_native(&current_dir) {
                NativeDirPick::Selected(dir) => {
                    let mut st = st_c.borrow_mut();
                    st.settings.export_dir = Some(dir.display().to_string());
                    let _ = st.storage.save_settings(&st.settings);
                    let short = shorten_home_path(&dir);
                    u.set_export_dir_display(short.as_str().into());
                    show_toast(&u, &tt, &format!("Dossier d'export : {short}"));
                }
                NativeDirPick::Cancelled => {}
                NativeDirPick::Unavailable => {
                    u.set_export_dir_input(shorten_home_path(&current_dir).into());
                    u.set_show_export_dir_dialog(true);
                }
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_save_export_dir_requested(move |raw_path| {
            let Some(u) = ui_w.upgrade() else { return };
            let trimmed = raw_path.trim();
            if trimmed.is_empty() {
                return;
            }
            let path = expand_tilde(trimmed);
            if let Err(e) = fs::create_dir_all(&path) {
                show_toast(&u, &tt, &format!("Dossier invalide : {e}"));
                return;
            }
            let mut st = st_c.borrow_mut();
            st.settings.export_dir = Some(path.display().to_string());
            let _ = st.storage.save_settings(&st.settings);
            let short = shorten_home_path(&path);
            u.set_export_dir_display(short.as_str().into());
            show_toast(&u, &tt, &format!("Dossier d'export : {short}"));
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_reset_export_dir_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.settings.export_dir = None;
            let _ = st.storage.save_settings(&st.settings);
            let def = default_export_dir(&st.storage.data_dir);
            let short = shorten_home_path(&def);
            u.set_export_dir_display(short.as_str().into());
            show_toast(&u, &tt, &format!("Dossier d'export réinitialisé : {short}"));
        });
    }

    // Prompt Gemini (Multi-cours + Conversion PDF/DOCX + Import)
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_prompt_modal(move |tab| {
            let Some(u) = ui_w.upgrade() else { return };
            u.set_prompt_tab(tab);
            u.set_show_prompt_modal(true);
            let mut st = st_c.borrow_mut();
            if st.selected_note_ids.is_empty() && st.selected_excerpt.is_empty() {
                if let Some(id) = st.current_note.as_ref().map(|n| n.id.clone()) {
                    st.selected_note_ids.insert(id);
                }
            }
            sync_picker(&u, &st, true);
            update_convert_prompt(&u);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_explain_selection_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            if st.current_note.is_none() {
                return;
            }
            u.set_action_explain(true);
            u.set_action_summary(false);
            u.set_prompt_tab(0);
            u.set_show_prompt_modal(true);
            sync_picker(&u, &st, true);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_picker_filter_changed(move |_| {
            if let Some(u) = ui_w.upgrade() {
                sync_picker(&u, &st_c.borrow(), false);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_picker_toggle_note(move |id| {
            if let Some(u) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                let s = id.to_string();
                if !st.selected_note_ids.remove(&s) {
                    st.selected_note_ids.insert(s);
                }
                sync_picker(&u, &st, true);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_picker_select_current(move || {
            if let Some(u) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.selected_note_ids.clear();
                if let Some(id) = st.current_note.as_ref().map(|n| n.id.clone()) {
                    st.selected_note_ids.insert(id);
                }
                sync_picker(&u, &st, true);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_picker_clear(move || {
            if let Some(u) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.selected_note_ids.clear();
                sync_picker(&u, &st, true);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_clear_excerpt_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.selected_excerpt.clear();
                sync_picker(&u, &st, true);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_generate_prompt_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let mut actions = Vec::new();
            if u.get_action_structure() { actions.push(PromptAction::Structure); }
            if u.get_action_summary() { actions.push(PromptAction::Summary); }
            if u.get_action_explain() { actions.push(PromptAction::Explain); }
            if u.get_action_flashcards() { actions.push(PromptAction::Flashcards); }
            if u.get_action_qcm() { actions.push(PromptAction::Qcm); }
            if u.get_action_question() { actions.push(PromptAction::Question); }

            let mut notes = Vec::new();
            for id in &st.selected_note_ids {
                if let Ok(Some(n)) = st.storage.get_note(id) {
                    notes.push(n);
                }
            }
            let detail = match u.get_ai_detail_index() {
                0 => DetailLevel::Concis,
                2 => DetailLevel::Approfondi,
                _ => DetailLevel::Standard,
            };
            let req = PromptRequest {
                note_ids: st.selected_note_ids.iter().cloned().collect(),
                selected_text: st.selected_excerpt.clone(),
                selected_source_title: st.selected_excerpt_source.clone(),
                actions,
                custom_question: u.get_ai_question().to_string(),
                detail_level: detail,
                study_level: u.get_ai_level().to_string(),
                strict_course_only: u.get_ai_strict_only(),
                flashcards_count: st.settings.default_flashcards_count.clamp(1, 50) as usize,
                qcm_count: st.settings.default_qcm_count.clamp(1, 50) as usize,
                base_prompt: effective_base_prompt(&st.settings),
            };
            let resp = build_prompt(&req, &notes);
            u.set_generated_prompt(resp.prompt.as_str().into());
            u.set_prompt_stats(format!("{} car. · ~{} tok.", resp.char_count, resp.estimated_tokens).into());
            u.set_prompt_schemas_count(collect_selected_schema_files(&st).len() as i32);
            persist_ui_settings(&u, &mut st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_open_prompt_schemas_dir_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            let schemas = collect_selected_schema_files(&st);
            if schemas.is_empty() {
                show_toast(&u, &tt, "Aucun schéma dans les cours sélectionnés.");
                return;
            }
            let out_dir = resolve_export_dir(&st.settings, &st.storage.data_dir)
                .join("cahier-gemini-schemas");
            let _ = fs::remove_dir_all(&out_dir);
            if let Err(e) = fs::create_dir_all(&out_dir) {
                show_toast(&u, &tt, &format!("Erreur création dossier : {e}"));
                return;
            }
            for src in &schemas {
                if let Some(name) = src.file_name() {
                    let _ = fs::copy(src, out_dir.join(name));
                }
            }
            let _ = open::that(&out_dir);
            show_toast(
                &u,
                &tt,
                &format!(
                    "{} schéma(s) prêt(s) dans {} — glissez-les dans Gemini !",
                    schemas.len(),
                    shorten_home_path(&out_dir)
                ),
            );
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_export_prompt_pdf_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            let mut notes = Vec::new();
            for id in &st.selected_note_ids {
                if let Ok(Some(n)) = st.storage.get_note(id) {
                    notes.push(n);
                }
            }
            if notes.is_empty() {
                show_toast(&u, &tt, "Sélectionnez au moins un cours.");
                return;
            }
            let export_dir = resolve_export_dir(&st.settings, &st.storage.data_dir);
            let _ = fs::create_dir_all(&export_dir);
            let out = export_dir.join("gemini-cours-avec-schemas.pdf");
            match export_subject_polycopie_pdf("Cours pour Gemini", &notes, &st.storage) {
                Ok(bytes) => match fs::write(&out, bytes) {
                    Ok(_) => {
                        let _ = open::that(&export_dir);
                        show_toast(
                            &u,
                            &tt,
                            &format!("PDF avec schémas créé : {}", shorten_home_path(&out)),
                        );
                    }
                    Err(e) => show_toast(&u, &tt, &format!("Erreur écriture PDF : {e}")),
                },
                Err(e) => show_toast(&u, &tt, &e),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let tt = toast_timer.clone();
        ui.on_copy_text_requested(move |txt| {
            let Some(u) = ui_w.upgrade() else { return };
            match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(txt.to_string())) {
                Ok(_) => show_toast(&u, &tt, "Copié dans le presse-papiers !"),
                Err(_) => show_toast(&u, &tt, "Impossible d'accéder au presse-papiers."),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_convert_options_changed(move || {
            if let Some(u) = ui_w.upgrade() {
                update_convert_prompt(&u);
                persist_ui_settings(&u, &mut st_c.borrow_mut());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_save_converted_note_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let content = u.get_convert_note_content().to_string();
            if content.trim().is_empty() {
                show_toast(&u, &tt, "Collez d'abord le Markdown généré.");
                return;
            }
            let mut st = st_c.borrow_mut();
            let title = u.get_convert_note_title().to_string();
            let idx = u.get_convert_note_subject_index().max(0) as usize;
            let subject = st.subjects.get(idx).cloned().unwrap_or_else(|| "Général".to_string());
            if let Ok(created) = st.storage.create_note(&NoteCreate {
                title: if title.trim().is_empty() { "Cours converti".to_string() } else { title },
                subject,
                content,
                tags: Vec::new(),
                kind: NoteKind::Cours,
            }) {
                u.set_convert_note_title("".into());
                u.set_convert_note_content("".into());
                u.set_show_prompt_modal(false);
                sync_sidebar_and_subjects(&u, &mut st);
                open_note_in_ui(&u, &mut st, &created.id);
                show_toast(&u, &tt, "Cours créé depuis le Markdown !");
            }
        });
    }

    // Importation réponses Gemini (Flashcards / QCM / Fiche / Insertion)
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_import_revision_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let raw = u.get_import_raw().to_string();
            let decks = extract_revision_decks(&raw);
            if decks.is_empty() {
                show_toast(&u, &tt, "Aucun bloc JSON Flashcards/QCM détecté.");
                return;
            }
            let mut st = st_c.borrow_mut();
            let idx = u.get_import_subject_index().max(0) as usize;
            let subject = st.subjects.get(idx).cloned().unwrap_or_else(|| "Général".to_string());
            let title_override = u.get_import_title().to_string();
            let src_ids: Vec<String> = st.selected_note_ids.iter().cloned().collect();
            let mut last_deck = None;
            for (dtype, detected_title, items) in decks {
                let final_title = if !title_override.trim().is_empty() {
                    title_override.clone()
                } else if !detected_title.is_empty() {
                    detected_title
                } else {
                    "Révision Gemini".to_string()
                };
                if let Ok(d) = st.storage.save_deck(&final_title, &subject, dtype, &src_ids, &items) {
                    last_deck = Some(d);
                }
            }
            u.set_import_raw("".into());
            u.set_import_title("".into());
            u.set_show_prompt_modal(false);
            sync_sidebar_and_subjects(&u, &mut st);
            if let Some(d) = last_deck {
                st.active_deck = Some(d);
                st.active_rev_idx = 0;
                st.active_rev_score = 0;
                render_revision_step(&u, &st);
                u.set_show_revisions_modal(true);
            }
            show_toast(&u, &tt, "Deck de révision importé !");
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_import_note_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let raw = u.get_import_raw().to_string();
            if raw.trim().is_empty() {
                return;
            }
            let mut st = st_c.borrow_mut();
            let idx = u.get_import_subject_index().max(0) as usize;
            let subject = st.subjects.get(idx).cloned().unwrap_or_else(|| "Général".to_string());
            let title = u.get_import_title().to_string();
            if let Ok(created) = st.storage.create_note(&NoteCreate {
                title: if title.trim().is_empty() { "Fiche Gemini".to_string() } else { title },
                subject,
                content: raw,
                tags: vec!["gemini".to_string()],
                kind: NoteKind::Fiche,
            }) {
                u.set_import_raw("".into());
                u.set_import_title("".into());
                u.set_show_prompt_modal(false);
                sync_sidebar_and_subjects(&u, &mut st);
                open_note_in_ui(&u, &mut st, &created.id);
                show_toast(&u, &tt, "Fiche enregistrée !");
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_import_insert_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let raw = u.get_import_raw().to_string();
            if raw.trim().is_empty() {
                return;
            }
            let mut content = u.get_note_content().to_string();
            content.push_str("\n\n---\n\n");
            content.push_str(raw.trim());
            content.push('\n');
            u.set_note_content(content.into());
            u.set_import_raw("".into());
            u.set_show_prompt_modal(false);
            save_current_note(&u, &mut st_c.borrow_mut());
            show_toast(&u, &tt, "Réponse insérée dans la page.");
        });
    }

    // Tableau de dessin (Schémas à la souris)
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_drawing_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.draw_engine.editing_filename = None;
            st.draw_engine.reset();
            u.set_drawing_editing_existing(false);
            u.set_draw_caption("".into());
            u.set_drawing_image(st.draw_engine.to_slint_image());
            u.set_show_drawing_modal(true);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_tool_changed(move |t| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.draw_engine.commit_selection(true);
            st.draw_engine.tool = t.to_string();
            u.set_draw_tool(t);
            u.set_drawing_image(st.draw_engine.to_slint_image());
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_color_changed(move |c| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.draw_engine.color_hex = c.to_string();
            st.draw_engine.color = parse_hex_color(&c);
            u.set_draw_color(c);
            persist_ui_settings(&u, &mut st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_width_changed(move |w| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.draw_engine.width = (w.round() as i32).clamp(1, 24);
            persist_ui_settings(&u, &mut st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_grid_changed(move |g| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.draw_engine.grid = g;
            if st.draw_engine.history_idx == 0 {
                st.draw_engine.reset();
                u.set_drawing_image(st.draw_engine.to_slint_image());
            }
            persist_ui_settings(&u, &mut st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_undo_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.draw_engine.undo();
                u.set_drawing_image(st.draw_engine.to_slint_image());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_redo_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.draw_engine.redo();
                u.set_drawing_image(st.draw_engine.to_slint_image());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_clear_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                let mut st = st_c.borrow_mut();
                st.draw_engine.reset();
                u.set_drawing_image(st.draw_engine.to_slint_image());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_pointer_down(move |fx, fy| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let eng = &mut st.draw_engine;
            let x = fx.round() as i32;
            let y = fy.round() as i32;

            if eng.tool == "select" {
                if let Some(ref mut sel) = eng.selection {
                    if x >= sel.x && x <= sel.x + sel.w as i32 && y >= sel.y && y <= sel.y + sel.h as i32 {
                        sel.dragging = true;
                        sel.drag_start_x = x;
                        sel.drag_start_y = y;
                        sel.orig_x = sel.x;
                        sel.orig_y = sel.y;
                        return;
                    }
                    eng.commit_selection(true);
                }
                eng.selecting = true;
                eng.start_x = x;
                eng.start_y = y;
                eng.snapshot = Some(eng.canvas.clone());
                return;
            }

            eng.commit_selection(true);

            // Outil Texte : rendu vectoriel lisse TTF (repli bitmap)
            if eng.tool == "text" {
                let label = u.get_draw_text_stamp().to_string();
                let trimmed = label.trim();
                if !trimmed.is_empty() {
                    let px_size = (eng.width as f32 * 3.5).clamp(16.0, 42.0);
                    draw_vector_text(&mut eng.canvas, x, y, trimmed, px_size, eng.color);
                    eng.ops.push(DrawOp::Text {
                        x,
                        y: y + px_size as i32,
                        text: trimmed.to_string(),
                        color: eng.color_hex.clone(),
                        size: px_size,
                    });
                    eng.push_history();
                    u.set_drawing_image(eng.to_slint_image());
                }
                return;
            }

            eng.drawing = true;
            eng.start_x = x;
            eng.start_y = y;
            eng.last_x = x;
            eng.last_y = y;
            eng.active_stroke.clear();
            eng.active_stroke.push((x, y));
            if eng.tool == "eraser" {
                let w = (eng.width * 3).max(10);
                erase_disc_preserving_grid(&mut eng.canvas, x, y, (w / 2).max(4), eng.grid);
            } else if eng.tool == "pen" {
                put_disc(&mut eng.canvas, x, y, (eng.width / 2).max(1), eng.color);
            } else {
                eng.snapshot = Some(eng.canvas.clone());
            }
            u.set_drawing_image(eng.to_slint_image());
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_pointer_move(move |fx, fy| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let eng = &mut st.draw_engine;
            let x = fx.round() as i32;
            let y = fy.round() as i32;

            if eng.tool == "select" {
                if let Some(ref mut sel) = eng.selection {
                    if sel.dragging {
                        sel.x = sel.orig_x + (x - sel.drag_start_x);
                        sel.y = sel.orig_y + (y - sel.drag_start_y);
                        u.set_drawing_image(eng.to_slint_image());
                        return;
                    }
                }
                if eng.selecting {
                    if let Some(ref snap) = eng.snapshot {
                        eng.canvas.as_mut().copy_from_slice(snap.as_raw());
                        draw_dashed_rect(
                            &mut eng.canvas,
                            eng.start_x.min(x),
                            eng.start_y.min(y),
                            (x - eng.start_x).abs(),
                            (y - eng.start_y).abs(),
                        );
                        u.set_drawing_image(eng.to_slint_image());
                    }
                }
                return;
            }

            if !eng.drawing {
                return;
            }
            if eng.tool == "eraser" {
                if x == eng.last_x && y == eng.last_y {
                    return;
                }
                let w = (eng.width * 3).max(10);
                erase_thick_line(&mut eng.canvas, eng.last_x, eng.last_y, x, y, w, eng.grid);
                eng.last_x = x;
                eng.last_y = y;
            } else if eng.tool == "pen" {
                if x == eng.last_x && y == eng.last_y {
                    return;
                }
                draw_thick_line(&mut eng.canvas, eng.last_x, eng.last_y, x, y, eng.width, eng.color);
                eng.active_stroke.push((x, y));
                eng.last_x = x;
                eng.last_y = y;
            } else if let Some(ref snap) = eng.snapshot {
                eng.canvas.as_mut().copy_from_slice(snap.as_raw());
                match eng.tool.as_str() {
                    "line" => draw_thick_line(&mut eng.canvas, eng.start_x, eng.start_y, x, y, eng.width, eng.color),
                    "arrow" => draw_arrow(&mut eng.canvas, eng.start_x, eng.start_y, x, y, eng.width, eng.color),
                    "rect" => draw_rect_outline(&mut eng.canvas, eng.start_x, eng.start_y, x, y, eng.width, eng.color),
                    "ellipse" => draw_ellipse_outline(&mut eng.canvas, eng.start_x, eng.start_y, x, y, eng.width, eng.color),
                    _ => {}
                }
            }
            u.set_drawing_image(eng.to_slint_image());
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_pointer_up(move |fx, fy| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let eng = &mut st.draw_engine;
            let x = fx.round() as i32;
            let y = fy.round() as i32;

            if eng.tool == "select" {
                if let Some(ref mut sel) = eng.selection {
                    if sel.dragging {
                        sel.dragging = false;
                        return;
                    }
                }
                if eng.selecting {
                    eng.selecting = false;
                    if let Some(snap) = eng.snapshot.take() {
                        eng.canvas = snap;
                        let rx = eng.start_x.min(x).max(0) as u32;
                        let ry = eng.start_y.min(y).max(0) as u32;
                        let rw = ((x - eng.start_x).abs() as u32).min(CANVAS_W.saturating_sub(rx));
                        let rh = ((y - eng.start_y).abs() as u32).min(CANVAS_H.saturating_sub(ry));
                        if rw >= 8 && rh >= 8 {
                            let mut patch = RgbaImage::new(rw, rh);
                            for py in 0..rh {
                                for px in 0..rw {
                                    let p = *eng.canvas.get_pixel(rx + px, ry + py);
                                    let is_white = p[0] > 248 && p[1] > 248 && p[2] > 248;
                                    let is_grid = (p[0] as i32 - 236).abs() <= 4
                                        && (p[1] as i32 - 235).abs() <= 4
                                        && (p[2] as i32 - 232).abs() <= 4;
                                    patch.put_pixel(
                                        px,
                                        py,
                                        if is_white || is_grid { Rgba([0, 0, 0, 0]) } else { p },
                                    );
                                }
                            }
                            fill_background(&mut eng.canvas, rx, ry, rw, rh, eng.grid);
                            let base = eng.canvas.clone();
                            eng.selection = Some(SelectionBox {
                                x: rx as i32,
                                y: ry as i32,
                                w: rw,
                                h: rh,
                                base,
                                patch,
                                dragging: false,
                                drag_start_x: 0,
                                drag_start_y: 0,
                                orig_x: rx as i32,
                                orig_y: ry as i32,
                            });
                        }
                    }
                    u.set_drawing_image(eng.to_slint_image());
                }
                return;
            }

            if eng.drawing {
                eng.drawing = false;
                eng.snapshot = None;
                let col = eng.color_hex.clone();
                let w = eng.width;
                let sx = eng.start_x;
                let sy = eng.start_y;
                match eng.tool.as_str() {
                    "pen" => {
                        let pts = std::mem::take(&mut eng.active_stroke);
                        if !pts.is_empty() {
                            eng.ops.push(DrawOp::Polyline { pts, color: col, width: w });
                        }
                    }
                    "line" => eng.ops.push(DrawOp::Line { x0: sx, y0: sy, x1: x, y1: y, color: col, width: w }),
                    "arrow" => eng.ops.push(DrawOp::Arrow { x0: sx, y0: sy, x1: x, y1: y, color: col, width: w }),
                    "rect" => eng.ops.push(DrawOp::Rect { x0: sx, y0: sy, x1: x, y1: y, color: col, width: w }),
                    "ellipse" => eng.ops.push(DrawOp::Ellipse { x0: sx, y0: sy, x1: x, y1: y, color: col, width: w }),
                    _ => {}
                }
                eng.push_history();
                u.set_drawing_image(eng.to_slint_image());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_edit_schema_requested(move |filename, alt| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let fname = filename.to_string();
            if let Some(path) = st.storage.get_asset_path(&fname) {
                if let Ok(dyn_img) = image::open(&path) {
                    let resized = dyn_img
                        .resize_exact(CANVAS_W, CANVAS_H, image::imageops::FilterType::Triangle)
                        .to_rgba8();
                    st.draw_engine.selection = None;
                    st.draw_engine.canvas = resized;
                    let snap = st.draw_engine.canvas.clone();
                    st.draw_engine.history.clear();
                    st.draw_engine.history.push(snap);
                    st.draw_engine.history_idx = 0;
                    st.draw_engine.editing_filename = Some(fname);
                    u.set_drawing_editing_existing(true);
                    u.set_draw_caption(alt);
                    u.set_drawing_image(st.draw_engine.to_slint_image());
                    u.set_show_drawing_modal(true);
                }
            }
        });
    }
    {
        let delete_schema = {
            let ui_w = ui.as_weak();
            let st_c = state.clone();
            let tt = toast_timer.clone();
            move |fname: String| {
                let Some(u) = ui_w.upgrade() else { return };
                let mut st = st_c.borrow_mut();
                let _ = st.storage.delete_asset(&fname);
                let escaped = regex::escape(&fname);
                let pat = format!(r"\n?!\[[^\]]*\]\(/api/assets/{escaped}(?:\?[^)]*)?\)\n?");
                if let Ok(re) = Regex::new(&pat) {
                    let content = u.get_note_content().to_string();
                    let cleaned = re.replace_all(&content, "\n").to_string();
                    u.set_note_content(cleaned.into());
                }
                st.draw_engine.editing_filename = None;
                u.set_show_drawing_modal(false);
                sync_preview(&u, &st);
                save_current_note(&u, &mut st);
                show_toast(&u, &tt, "Schéma supprimé définitivement.");
            }
        };

        let d1 = delete_schema.clone();
        ui.on_delete_schema_requested(move |fname| d1(fname.to_string()));

        let d2 = delete_schema;
        let st_c = state.clone();
        ui.on_draw_delete_requested(move || {
            let maybe = st_c.borrow().draw_engine.editing_filename.clone();
            if let Some(fname) = maybe {
                d2(fname);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_draw_insert_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let png = match st.draw_engine.encode_png() {
                Ok(b) => b,
                Err(e) => {
                    show_toast(&u, &tt, &e);
                    return;
                }
            };
            let caption = u.get_draw_caption().to_string();
            let label = if caption.trim().is_empty() { "Schéma" } else { caption.trim() };

            if let Some(existing) = st.draw_engine.editing_filename.clone() {
                if st.storage.update_drawing_png(&existing, &png).unwrap_or(false) {
                    st.image_cache.borrow_mut().remove(&existing);
                    let escaped = regex::escape(&existing);
                    let pat = format!(r"!\[[^\]]*\]\(/api/assets/{escaped}(?:\?[^)]*)?\)");
                    if let Ok(re) = Regex::new(&pat) {
                        let content = u.get_note_content().to_string();
                        let updated_md = re
                            .replace_all(&content, format!("![{label}](/api/assets/{existing})"))
                            .to_string();
                        u.set_note_content(updated_md.into());
                    }
                    st.draw_engine.editing_filename = None;
                    u.set_show_drawing_modal(false);
                    sync_preview(&u, &st);
                    save_current_note(&u, &mut st);
                    show_toast(&u, &tt, "Schéma mis à jour !");
                }
                return;
            }

            if let Ok(filename) = st.storage.save_drawing_png(&png) {
                let md = format!("\n![{label}](/api/assets/{filename})\n");
                let mut content = u.get_note_content().to_string();
                content.push_str(&md);
                u.set_note_content(content.into());
                u.set_show_drawing_modal(false);
                if u.get_view_mode() == 0 {
                    u.set_view_mode(1);
                }
                sync_preview(&u, &st);
                save_current_note(&u, &mut st);
                show_toast(&u, &tt, "Schéma enregistré et inséré !");
            }
        });
    }

    // Révisions (Flashcards & QCM)
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_revisions_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            sync_sidebar_and_subjects(&u, &mut st_c.borrow_mut());
            u.set_revision_mode(0);
            u.set_show_revisions_modal(true);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_start_deck_requested(move |id| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if let Some(d) = st.decks.iter().find(|d| d.id == id.as_str()).cloned() {
                st.active_deck = Some(d);
                st.active_rev_idx = 0;
                st.active_rev_score = 0;
                render_revision_step(&u, &st);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_delete_deck_requested(move |id| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let _ = st.storage.delete_deck(&id);
            sync_sidebar_and_subjects(&u, &mut st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_flashcard_rate_requested(move |quality| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if let Some(ref deck) = st.active_deck {
                let prev = st.storage.get_srs_card(&deck.id, st.active_rev_idx);
                let today = Utc::now().date_naive();
                let updated = sm2_review(prev.as_ref(), &deck.id, st.active_rev_idx, quality.clamp(0, 5) as u8, today);
                let _ = st.storage.upsert_srs_card(&updated);
            }
            if quality >= 3 {
                st.active_rev_score += 1;
            }
            st.active_rev_idx += 1;
            sync_sidebar_and_subjects(&u, &mut st);
            render_revision_step(&u, &st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_export_deck_anki_requested(move |deck_id, fmt| {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            let Some(deck) = st.decks.iter().find(|d| d.id == deck_id.as_str()) else {
                return;
            };
            let export_dir = resolve_export_dir(&st.settings, &st.storage.data_dir);
            let _ = fs::create_dir_all(&export_dir);
            let stem = slugify_filename(&deck.title);
            let res = if fmt == "apkg" {
                export_deck_anki_apkg(deck).map(|b| (b, "apkg"))
            } else {
                Ok((export_deck_anki_csv(deck), "csv"))
            };
            match res {
                Ok((bytes, ext)) => {
                    let out = export_dir.join(format!("{stem}.{ext}"));
                    match fs::write(&out, bytes) {
                        Ok(_) => show_toast(&u, &tt, &format!("Anki exporté : {}", shorten_home_path(&out))),
                        Err(e) => show_toast(&u, &tt, &format!("Erreur écriture : {e}")),
                    }
                }
                Err(e) => show_toast(&u, &tt, &e),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_draw_zoom_requested(move |delta| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.draw_zoom_pct = (st.draw_zoom_pct + delta).clamp(50, 220);
            u.set_draw_zoom_pct(st.draw_zoom_pct);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_draw_export_svg_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            let svg = st.draw_engine.export_svg();
            let export_dir = resolve_export_dir(&st.settings, &st.storage.data_dir);
            let _ = fs::create_dir_all(&export_dir);
            let stamp = Utc::now().format("%Y%m%d-%H%M%S");
            let out = export_dir.join(format!("schema-{stamp}.svg"));
            match fs::write(&out, svg) {
                Ok(_) => show_toast(&u, &tt, &format!("SVG exporté : {}", shorten_home_path(&out))),
                Err(e) => show_toast(&u, &tt, &format!("Erreur SVG : {e}")),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_toggle_checkbox_requested(move |line_idx| {
            let Some(u) = ui_w.upgrade() else { return };
            let idx = line_idx.max(0) as usize;
            let raw = u.get_note_content().to_string();
            let mut lines: Vec<String> = raw.lines().map(str::to_string).collect();
            if let Some(line) = lines.get_mut(idx) {
                if let Some(pos) = line.find("[ ]") {
                    line.replace_range(pos..pos + 3, "[x]");
                } else if let Some(pos) = line.find("[x]") {
                    line.replace_range(pos..pos + 3, "[ ]");
                } else if let Some(pos) = line.find("[X]") {
                    line.replace_range(pos..pos + 3, "[ ]");
                }
                let updated = lines.join("\n");
                u.set_note_content(updated.into());
                let mut st = st_c.borrow_mut();
                sync_preview(&u, &st);
                save_current_note(&u, &mut st);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_open_wikilink_requested(move |link_id| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let id_str = link_id.to_string();
            if let Some(title) = id_str.strip_prefix("new:") {
                let subject = st
                    .current_note
                    .as_ref()
                    .map(|n| n.subject.clone())
                    .unwrap_or_else(|| "Général".to_string());
                if let Ok(created) = st.storage.create_note(&NoteCreate {
                    title: title.to_string(),
                    subject,
                    content: format!("# {title}\n\n"),
                    tags: Vec::new(),
                    kind: NoteKind::Cours,
                }) {
                    sync_sidebar_and_subjects(&u, &mut st);
                    open_note_in_ui(&u, &mut st, &created.id);
                    show_toast(&u, &tt, &format!("Page « {title} » créée via [[lien]]."));
                }
            } else {
                if st.dirty_note {
                    save_current_note(&u, &mut st);
                }
                open_note_in_ui(&u, &mut st, &id_str);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_set_filter_kind_requested(move |idx| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.filter_kind = match idx {
                1 => Some(NoteKind::Cours),
                2 => Some(NoteKind::Fiche),
                3 => Some(NoteKind::Exercices),
                _ => None,
            };
            u.set_filter_kind_index(idx);
            sync_sidebar_selection_only(&u, &st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_set_filter_tag_requested(move |tag| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let t = tag.trim().to_string();
            if st.filter_tag.eq_ignore_ascii_case(&t) {
                st.filter_tag.clear();
            } else {
                st.filter_tag = t;
            }
            u.set_filter_tag(st.filter_tag.as_str().into());
            sync_sidebar_selection_only(&u, &st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_force_save_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            save_current_note(&u, &mut st_c.borrow_mut());
            show_toast(&u, &tt, "Cours enregistré.");
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_cycle_tab_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if st.open_tab_ids.len() <= 1 {
                return;
            }
            let curr_id = st.current_note.as_ref().map(|n| n.id.clone()).unwrap_or_default();
            let idx = st.open_tab_ids.iter().position(|id| id == &curr_id).unwrap_or(0);
            let next_id = st.open_tab_ids[(idx + 1) % st.open_tab_ids.len()].clone();
            if st.dirty_note {
                save_current_note(&u, &mut st);
            }
            open_note_in_ui(&u, &mut st, &next_id);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let f_timer = find_timer.clone();
        ui.on_find_query_changed(move |q| {
            let Some(u) = ui_w.upgrade() else { return };
            let query = q.to_string();
            if query.is_empty() {
                f_timer.stop();
                let mut st = st_c.borrow_mut();
                st.find_matches.clear();
                st.find_current = 0;
                u.set_find_status("0 / 0".into());
                return;
            }
            let ui_w2 = ui_w.clone();
            let st_c2 = st_c.clone();
            f_timer.start(TimerMode::SingleShot, Duration::from_millis(90), move || {
                let Some(u2) = ui_w2.upgrade() else { return };
                let mut st = st_c2.borrow_mut();
                let content = u2.get_note_content().to_string();
                st.find_matches.clear();
                st.find_current = 0;
                if let Ok(re) = RegexBuilder::new(&regex::escape(&query))
                    .case_insensitive(true)
                    .build()
                {
                    for m in re.find_iter(&content) {
                        st.find_matches.push((m.start(), m.end()));
                    }
                }
                let total = st.find_matches.len();
                let cur = if total == 0 { 0 } else { 1 };
                u2.set_find_status(format!("{cur} / {total}").into());
            });
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_find_next_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if st.find_matches.is_empty() {
                u.set_find_status("0 / 0".into());
                return;
            }
            st.find_current = (st.find_current + 1) % st.find_matches.len();
            u.set_find_status(format!("{} / {}", st.find_current + 1, st.find_matches.len()).into());
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_find_prev_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if st.find_matches.is_empty() {
                u.set_find_status("0 / 0".into());
                return;
            }
            let len = st.find_matches.len();
            st.find_current = (st.find_current + len - 1) % len;
            u.set_find_status(format!("{} / {}", st.find_current + 1, len).into());
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_replace_one_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let q = u.get_find_query().to_string();
            let rep = u.get_replace_query().to_string();
            if q.is_empty() {
                return;
            }
            let content = u.get_note_content().to_string();
            if let Ok(re) = RegexBuilder::new(&regex::escape(&q))
                .case_insensitive(true)
                .build()
            {
                if let Some(m) = re.find(&content) {
                    let mut updated = String::with_capacity(content.len() + rep.len());
                    updated.push_str(&content[..m.start()]);
                    updated.push_str(&rep);
                    updated.push_str(&content[m.end()..]);
                    u.set_note_content(updated.into());
                    let mut st = st_c.borrow_mut();
                    sync_preview(&u, &st);
                    save_current_note(&u, &mut st);
                    u.invoke_find_query_changed(q.into());
                    show_toast(&u, &tt, "Occurrence remplacée.");
                }
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_replace_all_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let q = u.get_find_query().to_string();
            let rep = u.get_replace_query().to_string();
            if q.is_empty() {
                return;
            }
            let content = u.get_note_content().to_string();
            let pat = regex::escape(&q);
            if let Ok(re) = Regex::new(&format!("(?i){pat}")) {
                let count = re.find_iter(&content).count();
                if count > 0 {
                    let replaced = re.replace_all(&content, rep.as_str()).to_string();
                    u.set_note_content(replaced.into());
                    let mut st = st_c.borrow_mut();
                    sync_preview(&u, &st);
                    save_current_note(&u, &mut st);
                    u.invoke_find_query_changed(q.into());
                    show_toast(&u, &tt, &format!("{count} occurrence(s) remplacée(s)."));
                }
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_paste_or_import_image_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            // 1. Essayer l'image du presse-papiers (Ctrl+V / Ctrl+Shift+V)
            if let Ok(mut cb) = arboard::Clipboard::new() {
                if let Ok(img_data) = cb.get_image() {
                    if let Some(rgba) = RgbaImage::from_raw(
                        img_data.width as u32,
                        img_data.height as u32,
                        img_data.bytes.into_owned(),
                    ) {
                        let mut png = Vec::new();
                        if image::DynamicImage::ImageRgba8(rgba)
                            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
                            .is_ok()
                        {
                            if let Ok(fname) = st.storage.save_image_bytes(&png, "png", "capture") {
                                let mut content = u.get_note_content().to_string();
                                content.push_str(&format!("\n![Capture](/api/assets/{fname})\n"));
                                u.set_note_content(content.into());
                                sync_preview(&u, &st);
                                save_current_note(&u, &mut st);
                                show_toast(&u, &tt, "Capture collée depuis le presse-papiers !");
                                return;
                            }
                        }
                    }
                }
            }
            // 2. Sinon sélecteur de fichier image natif (Windows & Linux via rfd)
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Choisir une image à insérer")
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
            {
                if let Ok(bytes) = fs::read(&path) {
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
                    if let Ok(fname) = st.storage.save_image_bytes(&bytes, ext, "image") {
                        let label = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Image");
                        let mut content = u.get_note_content().to_string();
                        content.push_str(&format!("\n![{label}](/api/assets/{fname})\n"));
                        u.set_note_content(content.into());
                        sync_preview(&u, &st);
                        save_current_note(&u, &mut st);
                        show_toast(&u, &tt, "Image importée et insérée !");
                    }
                }
            } else {
                show_toast(&u, &tt, "Aucune image sélectionnée.");
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_toggle_audio_record_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if st.audio_recorder.is_recording() {
                if let Some((fname, secs)) = st.audio_recorder.stop() {
                    u.set_audio_recording(false);
                    let mut content = u.get_note_content().to_string();
                    content.push_str(&format!("\n[Mémo vocal ({secs}s)](/api/assets/{fname})\n"));
                    u.set_note_content(content.into());
                    sync_preview(&u, &st);
                    save_current_note(&u, &mut st);
                    show_toast(&u, &tt, &format!("Mémo vocal enregistré ({secs}s)."));
                } else {
                    u.set_audio_recording(false);
                    show_toast(&u, &tt, "Enregistrement trop court ou vide.");
                }
            } else {
                let assets_dir = st.storage.assets_dir.clone();
                match st.audio_recorder.start(&assets_dir) {
                    Ok(_) => {
                        u.set_audio_recording(true);
                        u.set_audio_elapsed_display("REC".into());
                        show_toast(&u, &tt, "Enregistrement vocal démarré… Cliquez à nouveau pour stopper.");
                    }
                    Err(e) => show_toast(&u, &tt, &e),
                }
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_play_audio_requested(move |fname| {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            if let Some(p) = st.storage.get_asset_path(&fname) {
                match play_audio_file(&p) {
                    Ok(_) => show_toast(&u, &tt, "Lecture du mémo vocal…"),
                    Err(e) => show_toast(&u, &tt, &e),
                }
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_delete_audio_requested(move |fname| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let fname_str = fname.to_string();
            let _ = st.storage.delete_asset(&fname_str);
            let escaped = regex::escape(&fname_str);
            let pat = format!(r"\n?\[[^\]]*\]\(/api/assets/{escaped}(?:\?[^)]*)?\)\n?");
            if let Ok(re) = Regex::new(&pat) {
                let content = u.get_note_content().to_string();
                let cleaned = re.replace_all(&content, "\n").to_string();
                u.set_note_content(cleaned.into());
            }
            sync_preview(&u, &st);
            save_current_note(&u, &mut st);
            show_toast(&u, &tt, "Mémo vocal supprimé.");
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_import_local_doc_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let Some(path) = rfd::FileDialog::new()
                .set_title("Importer un PDF ou DOCX en Markdown")
                .add_filter("Documents", &["pdf", "docx"])
                .pick_file()
            else {
                return;
            };
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            let res = if ext == "docx" {
                import_docx_to_markdown(&path)
            } else {
                import_pdf_to_markdown(&path)
            };
            match res {
                Ok((title, content)) => {
                    let mut st = st_c.borrow_mut();
                    let sub_idx = u.get_note_subject_index().max(0) as usize;
                    let subject = st.subjects.get(sub_idx).cloned().unwrap_or_else(|| "Général".to_string());
                    if let Ok(created) = st.storage.create_note(&NoteCreate {
                        title,
                        subject,
                        content,
                        tags: vec![ext],
                        kind: NoteKind::Cours,
                    }) {
                        sync_sidebar_and_subjects(&u, &mut st);
                        open_note_in_ui(&u, &mut st, &created.id);
                        show_toast(&u, &tt, "Document importé en Markdown !");
                    }
                }
                Err(e) => show_toast(&u, &tt, &e),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_trash_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            sync_sidebar_and_subjects(&u, &mut st_c.borrow_mut());
            u.set_show_trash_modal(true);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_restore_trash_requested(move |tid| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if let Ok(Some(restored)) = st.storage.restore_trash_item(&tid) {
                sync_sidebar_and_subjects(&u, &mut st);
                if restored.contains('/') {
                    open_note_in_ui(&u, &mut st, &restored);
                }
                show_toast(&u, &tt, "Élément restauré !");
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_purge_trash_requested(move |tid| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let _ = st.storage.purge_trash_item(&tid);
            sync_sidebar_and_subjects(&u, &mut st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_empty_trash_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            let count = st.storage.empty_trash().unwrap_or(0);
            sync_sidebar_and_subjects(&u, &mut st);
            show_toast(&u, &tt, &format!("{count} élément(s) supprimé(s) définitivement."));
        });
    }
    {
        let ui_w = ui.as_weak();
        ui.on_open_subject_manager_requested(move |sub| {
            let Some(u) = ui_w.upgrade() else { return };
            u.set_manage_subject_name(sub.clone());
            u.set_manage_subject_rename_input(sub);
            u.set_show_subject_modal(true);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_rename_subject_requested(move |old_name, new_name| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            match st.storage.rename_subject(&old_name, &new_name) {
                Ok(moved) => {
                    for (old_id, new_id) in &moved {
                        for id in &mut st.open_tab_ids {
                            if id == old_id { *id = new_id.clone(); }
                        }
                        for id in &mut st.pinned_note_ids {
                            if id == old_id { *id = new_id.clone(); }
                        }
                        if st.current_note.as_ref().map(|n| &n.id) == Some(old_id) {
                            if let Ok(Some(fresh)) = st.storage.get_note(new_id) {
                                st.current_note = Some(fresh);
                                u.set_current_subject(new_name.clone());
                            }
                        }
                    }
                    u.set_show_subject_modal(false);
                    sync_sidebar_and_subjects(&u, &mut st);
                    show_toast(&u, &tt, &format!("Matière renommée en « {new_name} »."));
                }
                Err(e) => show_toast(&u, &tt, &e),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_export_subject_polycopie_requested(move |subject, fmt| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if st.dirty_note {
                save_current_note(&u, &mut st);
            }
            let metas = st.storage.list_notes(Some(&subject)).unwrap_or_default();
            let mut details = Vec::new();
            for m in metas {
                if let Ok(Some(d)) = st.storage.get_note(&m.id) {
                    details.push(d);
                }
            }
            if details.is_empty() {
                show_toast(&u, &tt, "Aucun cours dans cette matière.");
                return;
            }
            let export_dir = resolve_export_dir(&st.settings, &st.storage.data_dir);
            let _ = fs::create_dir_all(&export_dir);
            let stem = slugify_filename(&format!("polycopie-{subject}"));
            let res = if fmt == "docx" {
                export_subject_polycopie_docx(&subject, &details, &st.storage).map(|b| (b, "docx"))
            } else {
                export_subject_polycopie_pdf(&subject, &details, &st.storage).map(|b| (b, "pdf"))
            };
            match res {
                Ok((bytes, ext)) => {
                    let out = export_dir.join(format!("{stem}.{ext}"));
                    match fs::write(&out, bytes) {
                        Ok(_) => {
                            u.set_show_subject_modal(false);
                            show_toast(&u, &tt, &format!("Polycopié exporté : {}", shorten_home_path(&out)));
                        }
                        Err(e) => show_toast(&u, &tt, &e.to_string()),
                    }
                }
                Err(e) => show_toast(&u, &tt, &e),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_trash_subject_requested(move |subject| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if let Ok(Some(_)) = st.storage.move_subject_to_trash(&subject) {
                u.set_show_subject_modal(false);
                sync_sidebar_and_subjects(&u, &mut st);
                if st.current_note.as_ref().map(|n| n.subject == subject.as_str()).unwrap_or(false) {
                    st.current_note = None;
                    u.set_has_current_note(false);
                    u.set_active_screen(0);
                }
                show_toast(&u, &tt, &format!("Matière « {subject} » déplacée en corbeille."));
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        ui.on_open_backup_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                u.set_backup_status("".into());
                u.set_show_backup_modal(true);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_export_backup_zip_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            let export_dir = resolve_export_dir(&st.settings, &st.storage.data_dir);
            let stamp = Utc::now().format("%Y%m%d-%H%M%S");
            let dest = export_dir.join(format!("cahier-backup-{stamp}.zip"));
            match export_full_backup_zip(&st.storage.data_dir, &dest) {
                Ok(n) => u.set_backup_status(format!("Sauvegarde créée ({n} fichiers) : {}", shorten_home_path(&dest)).into()),
                Err(e) => u.set_backup_status(e.into()),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_choose_sync_dir_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let cur = resolve_export_dir(&st_c.borrow().settings, &st_c.borrow().storage.data_dir);
            if let NativeDirPick::Selected(dir) = pick_directory_native(&cur) {
                let mut st = st_c.borrow_mut();
                st.settings.sync_dir = Some(dir.display().to_string());
                let _ = st.storage.save_settings(&st.settings);
                u.set_sync_dir_display(shorten_home_path(&dir).into());
                u.set_backup_status("Dossier de synchronisation configuré.".into());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_sync_folder_now_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            let Some(ref target) = st.settings.sync_dir else {
                u.set_backup_status("Choisissez d'abord un dossier de synchronisation.".into());
                return;
            };
            match sync_to_folder(&st.storage.data_dir, std::path::Path::new(target)) {
                Ok(n) => u.set_backup_status(format!("Synchronisé ({n} fichiers copiés).").into()),
                Err(e) => u.set_backup_status(e.into()),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_git_snapshot_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let st = st_c.borrow();
            match git_snapshot_data_dir(&st.storage.data_dir) {
                Ok(msg) | Err(msg) => u.set_backup_status(msg.into()),
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_open_prefs_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                let st = st_c.borrow();
                let eff = effective_base_prompt(&st.settings);
                let pid = if !st.settings.gemini_base_prompt.trim().is_empty() {
                    detect_preset_id(&st.settings.gemini_base_prompt)
                } else {
                    st.settings.gemini_prompt_preset.as_str()
                };
                u.set_gemini_preset_index(preset_id_to_index(pid));
                u.set_gemini_base_prompt(eff.into());
                u.set_pomodoro_work_mins(st.settings.pomodoro_work_mins.clamp(1, 120) as i32);
                u.set_pomodoro_break_mins(st.settings.pomodoro_break_mins.clamp(1, 60) as i32);
                u.set_default_flashcards_count(
                    st.settings.default_flashcards_count.clamp(1, 50) as i32,
                );
                u.set_default_qcm_count(st.settings.default_qcm_count.clamp(1, 50) as i32);
                u.set_show_prefs_modal(true);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_select_gemini_preset_requested(move |idx| {
            if let Some(u) = ui_w.upgrade() {
                let id = preset_index_to_id(idx);
                let text = prompt_preset_by_id(id);
                u.set_gemini_preset_index(preset_id_to_index(id));
                u.set_gemini_base_prompt(text.into());
                let mut st = st_c.borrow_mut();
                st.settings.gemini_prompt_preset = id.to_string();
                st.settings.gemini_base_prompt.clear();
                let _ = st.storage.save_settings(&st.settings);
                let label = match id {
                    "pedagogique" => "Pédagogique & Intuitif",
                    "synthetique" => "Fiche Mémo (Synthétique)",
                    "academique" => "Académique & Rigoureux",
                    _ => "Examen & Points clés",
                };
                show_toast(&u, &tt, &format!("Profil Gemini activé : {label}."));
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_reset_gemini_prompt_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                u.set_gemini_preset_index(0);
                u.set_gemini_base_prompt(DEFAULT_GEMINI_BASE_PROMPT.into());
                let mut st = st_c.borrow_mut();
                st.settings.gemini_prompt_preset = "examen".to_string();
                st.settings.gemini_base_prompt.clear();
                let _ = st.storage.save_settings(&st.settings);
                show_toast(&u, &tt, "Prompt Gemini réinitialisé (Examen & Points clés).");
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let tt = toast_timer.clone();
        ui.on_save_settings_requested(move || {
            if let Some(u) = ui_w.upgrade() {
                persist_ui_settings(&u, &mut st_c.borrow_mut());
                show_toast(&u, &tt, "Paramètres enregistrés.");
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_qcm_select_choice(move |choice| {
            let Some(u) = ui_w.upgrade() else { return };
            if u.get_qcm_selected_choice() >= 0 {
                return;
            }
            u.set_qcm_selected_choice(choice);
            if choice == u.get_qcm_correct_choice() {
                st_c.borrow_mut().active_rev_score += 1;
                u.set_revision_score(st_c.borrow().active_rev_score as i32);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_qcm_next_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.active_rev_idx += 1;
            render_revision_step(&u, &st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_revision_restart_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            st.active_rev_idx = 0;
            st.active_rev_score = 0;
            render_revision_step(&u, &st);
        });
    }
    {
        let ui_w = ui.as_weak();
        ui.on_revision_back_to_list(move || {
            if let Some(u) = ui_w.upgrade() {
                u.set_revision_mode(0);
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_prefs_changed(move || {
            if let Some(u) = ui_w.upgrade() {
                persist_ui_settings(&u, &mut st_c.borrow_mut());
            }
        });
    }

    ui.run()
}
