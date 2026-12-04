use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use cahier_core::exporter::{
    export_docx, export_html, export_markdown, export_pdf, export_txt,
};
use cahier_core::grammar::check_grammar;
use cahier_core::importer::extract_revision_decks;
use cahier_core::models::{
    AppSettings, DeckType, DetailLevel, NoteCreate, NoteDetail, NoteKind, NoteMeta, NoteUpdate,
    PromptAction, PromptRequest, RevisionDeck,
};
use cahier_core::prompt_builder::{build_document_conversion_prompt, build_prompt};
use cahier_core::storage::{slugify_filename, Storage};
use image::{ImageFormat, Rgba, RgbaImage};
use regex::Regex;
use slint::{
    ComponentHandle, Image as SlintImage, ModelRc, SharedPixelBuffer, SharedString, Timer,
    TimerMode, VecModel,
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
        fill_background(&mut self.canvas, 0, 0, CANVAS_W, CANVAS_H, self.grid);
        self.history.clear();
        self.history.push(self.canvas.clone());
        self.history_idx = 0;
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
        let mut display = self.canvas.clone();
        if let Some(ref sel) = self.selection {
            display = sel.base.clone();
            blit_alpha(&mut display, &sel.patch, sel.x, sel.y);
            draw_dashed_rect(&mut display, sel.x, sel.y, sel.w as i32, sel.h as i32);
        }
        let mut buf = SharedPixelBuffer::<slint::Rgba8Pixel>::new(CANVAS_W, CANVAS_H);
        buf.make_mut_bytes().copy_from_slice(display.as_raw());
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

fn sync_preview(ui: &AppWindow, st: &AppState) {
    let raw = ui.get_note_content().to_string();
    let img_re = Regex::new(r"^!\[([^\]]*)\]\(/api/assets/([a-zA-Z0-9._-]+\.(?:png|jpg|jpeg|webp))(?:\?[^)]*)?\)$").unwrap();
    let lines: Vec<&str> = raw.lines().collect();
    let mut blocks: Vec<PreviewBlock> = Vec::new();
    let mut outline: Vec<OutlineItem> = Vec::new();
    let mut schema_count: i32 = 0;
    let mut code_count: i32 = 0;
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i].trim();
        if line.is_empty() {
            i += 1;
            continue;
        }

        // Bloc de code ```
        if let Some(rest) = line.strip_prefix("```") {
            let lang = rest.trim().to_string();
            let mut code_lines = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            code_count += 1;
            blocks.push(PreviewBlock {
                kind: "code".into(),
                text: code_lines.join("\n").into(),
                lang: lang.into(),
                image: SlintImage::default(),
                image_filename: "".into(),
                image_alt: "".into(),
            });
            continue;
        }

        // Bloc maths $$
        if line.starts_with("$$") {
            let mut math_text = line.trim_matches('$').trim().to_string();
            if !line.ends_with("$$") || line == "$$" {
                let mut mlines = Vec::new();
                if !math_text.is_empty() {
                    mlines.push(math_text);
                }
                i += 1;
                while i < lines.len() && !lines[i].trim().starts_with("$$") {
                    mlines.push(lines[i].trim().to_string());
                    i += 1;
                }
                math_text = mlines.join("  ");
            }
            i += 1;
            blocks.push(PreviewBlock {
                kind: "math".into(),
                text: math_text.into(),
                lang: "".into(),
                image: SlintImage::default(),
                image_filename: "".into(),
                image_alt: "".into(),
            });
            continue;
        }

        // Image schéma PNG
        if let Some(caps) = img_re.captures(line) {
            let alt = caps.get(1).map(|m| m.as_str()).unwrap_or("Schéma");
            let filename = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let img = st
                .storage
                .get_asset_path(filename)
                .and_then(|p| load_png_as_slint_image(&p))
                .unwrap_or_default();
            schema_count += 1;
            blocks.push(PreviewBlock {
                kind: "image".into(),
                text: "".into(),
                lang: "".into(),
                image: img,
                image_filename: filename.into(),
                image_alt: if alt.is_empty() { "Schéma" } else { alt }.into(),
            });
            i += 1;
            continue;
        }

        // Titres
        if let Some(t) = line.strip_prefix("### ").or_else(|| line.strip_prefix("#### ")) {
            let clean = t.trim();
            outline.push(OutlineItem { level: 3, title: clean.into() });
            blocks.push(PreviewBlock {
                kind: "h3".into(),
                text: clean.into(),
                lang: "".into(),
                image: SlintImage::default(),
                image_filename: "".into(),
                image_alt: "".into(),
            });
            i += 1;
            continue;
        }
        if let Some(t) = line.strip_prefix("## ") {
            let clean = t.trim();
            outline.push(OutlineItem { level: 2, title: clean.into() });
            blocks.push(PreviewBlock {
                kind: "h2".into(),
                text: clean.into(),
                lang: "".into(),
                image: SlintImage::default(),
                image_filename: "".into(),
                image_alt: "".into(),
            });
            i += 1;
            continue;
        }
        if let Some(t) = line.strip_prefix("# ") {
            let clean = t.trim();
            outline.push(OutlineItem { level: 1, title: clean.into() });
            blocks.push(PreviewBlock {
                kind: "h1".into(),
                text: clean.into(),
                lang: "".into(),
                image: SlintImage::default(),
                image_filename: "".into(),
                image_alt: "".into(),
            });
            i += 1;
            continue;
        }

        // Citation >
        if let Some(q) = line.strip_prefix('>') {
            blocks.push(PreviewBlock {
                kind: "quote".into(),
                text: q.trim().into(),
                lang: "".into(),
                image: SlintImage::default(),
                image_filename: "".into(),
                image_alt: "".into(),
            });
            i += 1;
            continue;
        }

        // Liste
        if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            blocks.push(PreviewBlock {
                kind: "list".into(),
                text: item.trim().replace("**", "").into(),
                lang: "".into(),
                image: SlintImage::default(),
                image_filename: "".into(),
                image_alt: "".into(),
            });
            i += 1;
            continue;
        }

        // Paragraphe
        blocks.push(PreviewBlock {
            kind: "paragraph".into(),
            text: line.replace("**", "").into(),
            lang: "".into(),
            image: SlintImage::default(),
            image_filename: "".into(),
            image_alt: "".into(),
        });
        i += 1;
    }

    let words = raw.split_whitespace().count() as i32;
    let read_mins = ((words as f32) / 200.0).ceil().max(1.0) as i32;
    ui.set_stat_words(words);
    ui.set_stat_read_minutes(read_mins);
    ui.set_stat_schemas(schema_count);
    ui.set_stat_code_blocks(code_count);
    ui.set_outline_items(ModelRc::new(VecModel::from(outline)));
    ui.set_preview_blocks(ModelRc::new(VecModel::from(blocks)));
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
    settings: AppSettings,
    dirty_note: bool,
    pomodoro_remaining_secs: u32,
    pomodoro_running: bool,
    pomodoro_is_break: bool,
    pinned_note_ids: Vec<String>,
    open_tab_ids: Vec<String>,
}

fn resolve_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("COURSNOTE_DATA_DIR") {
        return PathBuf::from(custom);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("data").exists() {
        return cwd.join("data");
    }
    if let Some(parent) = cwd.parent() {
        if parent.join("data").exists() {
            return parent.join("data");
        }
    }
    cwd.join("data")
}

fn default_export_dir(data_dir: &std::path::Path) -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        let home_path = PathBuf::from(home);
        let downloads = home_path.join("Downloads");
        return downloads;
    }
    data_dir.join("exports")
}

fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home);
        }
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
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
    if let Ok(home) = std::env::var("HOME") {
        let home_path = PathBuf::from(&home);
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

enum NativeDirPick {
    Selected(PathBuf),
    Cancelled,
    Unavailable,
}

fn pick_directory_native(initial: &std::path::Path) -> NativeDirPick {
    let initial_str = format!("{}/", initial.display());
    if let Ok(out) = Command::new("zenity")
        .args([
            "--file-selection",
            "--directory",
            "--title=Choisir le dossier d'export",
            &format!("--filename={initial_str}"),
        ])
        .output()
    {
        if out.status.success() {
            let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !picked.is_empty() {
                return NativeDirPick::Selected(PathBuf::from(picked));
            }
        }
        return NativeDirPick::Cancelled;
    }

    if let Ok(out) = Command::new("kdialog")
        .args([
            "--getexistingdirectory",
            &initial.display().to_string(),
            "--title",
            "Choisir le dossier d'export",
        ])
        .output()
    {
        if out.status.success() {
            let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !picked.is_empty() {
                return NativeDirPick::Selected(PathBuf::from(picked));
            }
        }
        return NativeDirPick::Cancelled;
    }

    NativeDirPick::Unavailable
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

    let active_id = st
        .current_note
        .as_ref()
        .map(|n| n.id.as_str())
        .unwrap_or("");
    let pinned_set: HashSet<&str> = st.pinned_note_ids.iter().map(|s| s.as_str()).collect();

    let mut by_subject: HashMap<String, Vec<NoteMeta>> = HashMap::new();
    for s in &sub_names {
        by_subject.insert(s.clone(), Vec::new());
    }
    for n in &st.notes {
        by_subject.entry(n.subject.clone()).or_default().push(n.clone());
    }

    let mut entries: Vec<SidebarEntry> = Vec::new();
    for s in &sub_names {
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
            if let Some(list) = by_subject.get(s) {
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
    }
    ui.set_sidebar_entries(ModelRc::new(VecModel::from(entries)));
    ui.set_revisions_count(st.decks.len() as i32);

    // Onglets ouverts (Safari / Xcode)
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
    ui.set_current_note_pinned(!active_id.is_empty() && pinned_set.contains(active_id));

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
        })
        .collect();
    ui.set_decks(ModelRc::new(VecModel::from(deck_items)));
    sync_picker(ui, st);
}

fn sync_picker(ui: &AppWindow, st: &AppState) {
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
        st.settings.last_note_id = Some(note.id.clone());
        st.settings.open_tab_ids = st.open_tab_ids.clone();
        st.settings.pinned_note_ids = st.pinned_note_ids.clone();
        let _ = st.storage.save_settings(&st.settings);
        st.current_note = Some(note);
        st.dirty_note = false;
        sync_sidebar_and_subjects(ui, st);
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
        st.settings.last_note_id = Some(updated.id.clone());
        st.settings.open_tab_ids = st.open_tab_ids.clone();
        st.settings.pinned_note_ids = st.pinned_note_ids.clone();
        let _ = st.storage.save_settings(&st.settings);
        st.current_note = Some(updated);
        st.dirty_note = false;
        sync_sidebar_and_subjects(ui, st);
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
    let settings = storage.get_settings();

    let ui = AppWindow::new()?;
    let toast_timer = Rc::new(Timer::default());
    let autosave_timer = Rc::new(Timer::default());
    let pomodoro_timer = Rc::new(Timer::default());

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
        settings: settings.clone(),
        dirty_note: false,
        pomodoro_remaining_secs: 25 * 60,
        pomodoro_running: false,
        pomodoro_is_break: false,
        pinned_note_ids: settings.pinned_note_ids.clone(),
        open_tab_ids: settings.open_tab_ids.clone(),
    }));

    // Appliquer les réglages persistants
    apply_theme(&ui, theme_name_to_mode(&settings.theme));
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
    ui.set_focus_mode(settings.focus_mode);
    ui.set_pomodoro_sessions(settings.pomodoro_sessions as i32);
    ui.set_pomodoro_display(format_mm_ss(25 * 60).into());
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
            let _ = Command::new("xdg-open")
                .arg("https://gemini.google.com/app")
                .spawn();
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

    // Minuteur Pomodoro (25:00 Focus / 05:00 Pause)
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        let pt = pomodoro_timer.clone();
        let tt = toast_timer.clone();
        ui.on_pomodoro_toggle_requested(move || {
            let Some(u) = ui_w.upgrade() else { return };
            let running = {
                let mut st = st_c.borrow_mut();
                st.pomodoro_running = !st.pomodoro_running;
                st.pomodoro_running
            };
            u.set_pomodoro_running(running);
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
                    if st.pomodoro_remaining_secs == 0 {
                        if !st.pomodoro_is_break {
                            st.pomodoro_is_break = true;
                            st.pomodoro_remaining_secs = 5 * 60;
                            st.settings.pomodoro_sessions += 1;
                            let _ = st.storage.save_settings(&st.settings);
                            u2.set_pomodoro_sessions(st.settings.pomodoro_sessions as i32);
                            u2.set_pomodoro_is_break(true);
                            show_toast(&u2, &tt2, "Session Focus terminée ! 5 min de pause.");
                        } else {
                            st.pomodoro_is_break = false;
                            st.pomodoro_remaining_secs = 25 * 60;
                            u2.set_pomodoro_is_break(false);
                            show_toast(&u2, &tt2, "Pause terminée ! Prêt pour une nouvelle session.");
                        }
                    }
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
            st.pomodoro_running = false;
            st.pomodoro_is_break = false;
            st.pomodoro_remaining_secs = 25 * 60;
            u.set_pomodoro_running(false);
            u.set_pomodoro_is_break(false);
            u.set_pomodoro_display(format_mm_ss(25 * 60).into());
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
            sync_sidebar_and_subjects(&u, &mut st);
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

    // Recherche FTS5
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_search_changed(move |q| {
            let Some(u) = ui_w.upgrade() else { return };
            let trimmed = q.trim();
            if trimmed.is_empty() {
                u.set_search_hits(ModelRc::new(VecModel::from(Vec::<SearchHitItem>::new())));
                return;
            }
            let st = st_c.borrow();
            let hits = st
                .storage
                .search_notes(trimmed, 20)
                .unwrap_or_default()
                .into_iter()
                .map(|r| SearchHitItem {
                    id: r.id.into(),
                    title: r.title.into(),
                    subject: r.subject.into(),
                    snippet: r.snippet.replace("<mark>", "").replace("</mark>", "").into(),
                })
                .collect::<Vec<_>>();
            u.set_search_hits(ModelRc::new(VecModel::from(hits)));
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
                let _ = st.storage.delete_note(&curr.id);
                st.selected_note_ids.remove(&curr.id);
                sync_sidebar_and_subjects(&u, &mut st);
                if let Some(first) = st.notes.first().map(|n| n.id.clone()) {
                    open_note_in_ui(&u, &mut st, &first);
                } else {
                    u.set_has_current_note(false);
                    u.set_current_subject("Cahier".into());
                    u.set_current_title("Aucune page".into());
                }
                show_toast(&u, &tt, "Page supprimée.");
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
                if let Ok(created) = st.storage.create_note(&NoteCreate {
                    title: trimmed.to_string(),
                    subject,
                    content: String::new(),
                    tags: Vec::new(),
                    kind: NoteKind::Cours,
                }) {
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
        ui.on_note_content_edited(move |_| {
            if let Some(u) = ui_w_prev.upgrade() {
                if u.get_view_mode() != 0 {
                    sync_preview(&u, &st_c_prev.borrow());
                }
            }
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
                "quote" => "\n> Définition ou remarque\n",
                "code" => "\n```python\n# code\n```\n",
                "math" | "math-inline" => "$x^2 + y^2 = z^2$",
                "math-block" => "\n$$\n\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}\n$$\n",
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
            save_current_note(&u, &mut st_c.borrow_mut());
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
            sync_picker(&u, &st);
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
            sync_picker(&u, &st);
        });
    }
    {
        let ui_w = ui.as_weak();
        let st_c = state.clone();
        ui.on_picker_filter_changed(move |_| {
            if let Some(u) = ui_w.upgrade() {
                sync_picker(&u, &st_c.borrow());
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
                sync_picker(&u, &st);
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
                sync_picker(&u, &st);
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
                sync_picker(&u, &st);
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
                sync_picker(&u, &st);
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
                ..Default::default()
            };
            let resp = build_prompt(&req, &notes);
            u.set_generated_prompt(resp.prompt.as_str().into());
            u.set_prompt_stats(format!("{} car. · ~{} tok.", resp.char_count, resp.estimated_tokens).into());
            persist_ui_settings(&u, &mut st);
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

            // Outil Texte : tamponner le texte saisi sur le canvas
            if eng.tool == "text" {
                let label = u.get_draw_text_stamp().to_string();
                let trimmed = label.trim();
                if !trimmed.is_empty() {
                    let scale = (eng.width / 2).clamp(2, 5);
                    draw_bitmap_text(&mut eng.canvas, x, y, trimmed, scale, eng.color);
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
            if eng.tool == "pen" || eng.tool == "eraser" {
                let color = if eng.tool == "eraser" {
                    Rgba([255, 255, 255, 255])
                } else {
                    eng.color
                };
                let w = if eng.tool == "eraser" {
                    (eng.width * 3).max(8)
                } else {
                    eng.width
                };
                put_disc(&mut eng.canvas, x, y, (w / 2).max(1), color);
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
                        eng.canvas = snap.clone();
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
            if eng.tool == "pen" || eng.tool == "eraser" {
                let color = if eng.tool == "eraser" {
                    Rgba([255, 255, 255, 255])
                } else {
                    eng.color
                };
                let w = if eng.tool == "eraser" {
                    (eng.width * 3).max(8)
                } else {
                    eng.width
                };
                draw_thick_line(&mut eng.canvas, eng.last_x, eng.last_y, x, y, w, color);
                eng.last_x = x;
                eng.last_y = y;
            } else if let Some(ref snap) = eng.snapshot {
                eng.canvas = snap.clone();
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
        ui.on_flashcard_answer_requested(move |known| {
            let Some(u) = ui_w.upgrade() else { return };
            let mut st = st_c.borrow_mut();
            if known {
                st.active_rev_score += 1;
            }
            st.active_rev_idx += 1;
            render_revision_step(&u, &st);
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

    ui.run()
}
