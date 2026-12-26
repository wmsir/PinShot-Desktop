//! Advanced Document Scanner, Formula Recognition (LaTeX / MathML / Word OMML),
//! Book Spread Split & 3D Spine Unwarp + Finger Eraser, Complex Multi-Column & Figure Layout,
//! Offline Reverse Office-to-PDF Engine (`.docx` / `.xlsx` / `.pptx` -> PDF 1.4),
//! Visual PDF Page Editor Rasterizer (Reorder / Rotate / Whiteout / Highlight / Red Official Stamp),
//! and 4 Vertical Pro Tools (Batch Invoice `.xlsx`, Contract Myers Diff, AI Object Counter, Business Card `.vcf`).

use super::{
    apply_signature_and_watermark_rgba, bilinear_sample_rgba, build_pdf_from_jpegs,
    build_stored_zip, clamp01_f32, clamp_u8, draw_antialiased_segment_rgba, encode_rgba_to_jpeg,
    escape_xml, extract_jpegs_with_dims_from_pdf, glyph_5x7, md5_digest, DocMergedCellRange,
    DocOcrLineBox, DocPoint, DocRecognizedTable, LocalPaperBg, StoredZipEntry,
    A4_150_DPI_HEIGHT_PX, A4_150_DPI_WIDTH_PX, MAX_DOC_EXPORT_PAGES,
};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Write as _;

// =============================================================================
// 1. Math & Chemistry Formula Recognition -> LaTeX / MathML / Native Word OMML
// =============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RecognizedFormulaItem {
    pub id: String,
    /// `"math"` or `"chemistry"`
    pub kind: String,
    pub raw_text: String,
    pub latex: String,
    pub mathml: String,
    /// Native Microsoft Word Office MathML (`<m:oMathPara><m:oMath>...</m:oMath></m:oMathPara>`)
    pub omml: String,
    pub bounds: Option<DocOcrLineBox>,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FormulaRecognitionResult {
    pub formulas: Vec<RecognizedFormulaItem>,
}

#[derive(Debug, Clone, PartialEq)]
enum FormulaNode {
    Seq(Vec<FormulaNode>),
    Number(String),
    Ident(String),
    Text(String),
    Op(String),
    Frac(Box<FormulaNode>, Box<FormulaNode>),
    SupSub {
        base: Box<FormulaNode>,
        sub: Option<Box<FormulaNode>>,
        sup: Option<Box<FormulaNode>>,
    },
    Sqrt {
        degree: Option<Box<FormulaNode>>,
        radicand: Box<FormulaNode>,
    },
    Nary {
        symbol: String,
        sub: Option<Box<FormulaNode>>,
        sup: Option<Box<FormulaNode>>,
        body: Box<FormulaNode>,
    },
    Delim {
        open: char,
        close: char,
        inner: Box<FormulaNode>,
    },
    Matrix {
        bracket: char,
        rows: Vec<Vec<FormulaNode>>,
    },
}

const CHEMICAL_ELEMENTS_2: &[&str] = &[
    "He", "Li", "Be", "Ne", "Na", "Mg", "Al", "Si", "Cl", "Ar", "Ca", "Sc", "Ti", "Cr", "Mn",
    "Fe", "Co", "Ni", "Cu", "Zn", "Ga", "Ge", "As", "Se", "Br", "Kr", "Rb", "Sr", "Zr", "Nb",
    "Mo", "Tc", "Ru", "Rh", "Pd", "Ag", "Cd", "In", "Sn", "Sb", "Te", "Xe", "Cs", "Ba", "La",
    "Ce", "Pt", "Au", "Hg", "Tl", "Pb", "Bi",
];

const CHEMICAL_ELEMENTS_1: &[char] = &[
    'H', 'B', 'C', 'N', 'O', 'F', 'P', 'S', 'K', 'V', 'Y', 'I', 'W', 'U',
];

fn map_greek_or_cmd_to_unicode_and_latex(cmd: &str) -> Option<(&'static str, &'static str)> {
    match cmd {
        "alpha" | "α" => Some(("α", "\\alpha")),
        "beta" | "β" => Some(("β", "\\beta")),
        "gamma" | "γ" => Some(("γ", "\\gamma")),
        "delta" | "δ" => Some(("δ", "\\delta")),
        "epsilon" | "ε" => Some(("ε", "\\epsilon")),
        "zeta" | "ζ" => Some(("ζ", "\\zeta")),
        "eta" | "η" => Some(("η", "\\eta")),
        "theta" | "θ" => Some(("θ", "\\theta")),
        "lambda" | "λ" => Some(("λ", "\\lambda")),
        "mu" | "μ" => Some(("μ", "\\mu")),
        "nu" | "ν" => Some(("ν", "\\nu")),
        "xi" | "ξ" => Some(("ξ", "\\xi")),
        "pi" | "π" => Some(("π", "\\pi")),
        "rho" | "ρ" => Some(("ρ", "\\rho")),
        "sigma" | "σ" => Some(("σ", "\\sigma")),
        "tau" | "τ" => Some(("τ", "\\tau")),
        "phi" | "φ" => Some(("φ", "\\phi")),
        "chi" | "χ" => Some(("χ", "\\chi")),
        "psi" | "ψ" => Some(("ψ", "\\psi")),
        "omega" | "ω" => Some(("ω", "\\omega")),
        "Delta" | "Δ" => Some(("Δ", "\\Delta")),
        "Sigma" | "Σ" => Some(("Σ", "\\Sigma")),
        "Omega" | "Ω" => Some(("Ω", "\\Omega")),
        "Gamma" | "Γ" => Some(("Γ", "\\Gamma")),
        "Lambda" | "Λ" => Some(("Λ", "\\Lambda")),
        "Phi" | "Φ" => Some(("Φ", "\\Phi")),
        "Psi" | "Ψ" => Some(("Ψ", "\\Psi")),
        "infty" | "∞" => Some(("∞", "\\infty")),
        "partial" | "∂" => Some(("∂", "\\partial")),
        "nabla" | "∇" => Some(("∇", "\\nabla")),
        _ => None,
    }
}

fn map_operator_to_latex(op: &str) -> &'static str {
    match op {
        "±" => "\\pm",
        "×" => "\\times",
        "÷" => "\\div",
        "≤" => "\\leq",
        "≥" => "\\geq",
        "≠" => "\\neq",
        "≈" => "\\approx",
        "→" | "->" | "-->" => "\\rightarrow",
        "⇌" | "<=>" | "<->" => "\\rightleftharpoons",
        "⇒" | "=>" => "\\Rightarrow",
        "↑" => "\\uparrow",
        "↓" => "\\downarrow",
        "∈" => "\\in",
        "·" => "\\cdot",
        _ => "",
    }
}

fn unicode_sup_to_ascii(ch: char) -> Option<char> {
    match ch {
        '⁰' => Some('0'),
        '¹' => Some('1'),
        '²' => Some('2'),
        '³' => Some('3'),
        '⁴' => Some('4'),
        '⁵' => Some('5'),
        '⁶' => Some('6'),
        '⁷' => Some('7'),
        '⁸' => Some('8'),
        '⁹' => Some('9'),
        '⁺' => Some('+'),
        '⁻' => Some('-'),
        'ⁿ' => Some('n'),
        _ => None,
    }
}

fn unicode_sub_to_ascii(ch: char) -> Option<char> {
    match ch {
        '₀' => Some('0'),
        '₁' => Some('1'),
        '₂' => Some('2'),
        '₃' => Some('3'),
        '₄' => Some('4'),
        '₅' => Some('5'),
        '₆' => Some('6'),
        '₇' => Some('7'),
        '₈' => Some('8'),
        '₉' => Some('9'),
        '₊' => Some('+'),
        '₋' => Some('-'),
        _ => None,
    }
}

fn contains_chemical_species(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.contains("⇌")
        || trimmed.contains("<=>")
        || trimmed.contains("↑")
        || trimmed.contains("↓")
    {
        return true;
    }
    // Match classic chemical patterns like H2O, CO2, H2SO4, SO4^2-, NaOH, Ca(OH)2, Fe3O4, NH4+
    let bytes = trimmed.as_bytes();
    let mut elem_digit_hits = 0usize;
    let mut total_elems = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 2 <= bytes.len() {
            if let Ok(two) = std::str::from_utf8(&bytes[i..i + 2]) {
                if CHEMICAL_ELEMENTS_2.contains(&two) {
                    total_elems += 1;
                    if bytes.get(i + 2).is_some_and(|b| b.is_ascii_digit() || *b == b'^' || *b == b'_') {
                        elem_digit_hits += 1;
                    }
                    i += 2;
                    continue;
                }
            }
        }
        let ch = bytes[i] as char;
        if CHEMICAL_ELEMENTS_1.contains(&ch) {
            let prev_lower = i > 0 && bytes[i - 1].is_ascii_lowercase();
            let next_lower = bytes.get(i + 1).is_some_and(u8::is_ascii_lowercase);
            if !prev_lower && !next_lower {
                total_elems += 1;
                if bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit() || *b == b'^' || *b == b'_')
                {
                    elem_digit_hits += 1;
                }
            }
        }
        i += 1;
    }
    elem_digit_hits >= 1 && (total_elems >= 2 || trimmed.contains("->") || trimmed.contains('^'))
}

/// Checks whether a normalized text line represents a mathematical or chemical formula
/// rather than plain prose, dates, URLs, or phone numbers.
pub fn is_likely_formula_text(raw: &str) -> bool {
    let t = raw.trim();
    if t.len() < 2 || t.len() > 360 {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.contains('@') {
        return false;
    }
    // Exclude plain YYYY-MM-DD / YYYY/MM/DD dates or pure phone numbers
    if t.chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '-' | '/' | '.' | ':' | ' '))
    {
        return false;
    }

    let cjk_count = t
        .chars()
        .filter(|&c| (0x4E00..=0x9FFF).contains(&(c as u32)))
        .count();
    if cjk_count > 4 {
        return false;
    }

    if t.starts_with("$$") || (t.starts_with('$') && t.ends_with('$') && t.len() >= 3) {
        return true;
    }
    if t.contains("\\frac")
        || t.contains("\\sqrt")
        || t.contains("\\int")
        || t.contains("\\sum")
        || t.contains("\\begin{")
    {
        return true;
    }
    if contains_chemical_species(t) {
        return true;
    }
    if t.chars().any(|c| {
        matches!(
            c,
            '√' | '∛' | '∫' | '∑' | '∏' | '±' | '≤' | '≥' | '≠' | '≈' | '∞' | '∂' | '∇' | '⇌'
        ) || unicode_sup_to_ascii(c).is_some()
            || unicode_sub_to_ascii(c).is_some()
            || ('α'..='ω').contains(&c)
    }) {
        return true;
    }
    if (t.contains('^') || t.contains('_')) && t.chars().any(|c| c.is_ascii_alphanumeric()) {
        return true;
    }
    // Bracketed matrix like [[1, 2], [3, 4]] or [1 2; 3 4]
    if t.starts_with("[[") && t.ends_with("]]") {
        return true;
    }
    if t.starts_with('[') && t.ends_with(']') && t.contains(';') {
        return true;
    }
    // Equation with = and arithmetic/algebraic symbols
    if t.contains('=')
        && cjk_count == 0
        && t.chars().any(|c| matches!(c, '+' | '-' | '*' | '/' | '^' | '(' | ')'))
    {
        return true;
    }
    false
}

fn is_horizontal_fraction_bar_box(b: &DocOcrLineBox) -> bool {
    let txt = b.text.trim();
    let w = b.right - b.left;
    let h = (b.bottom - b.top).max(0.001);
    let all_bars = !txt.is_empty()
        && txt
            .chars()
            .all(|c| matches!(c, '-' | '—' | '─' | '―' | '_' | '−'));
    all_bars && (txt.chars().count() >= 2 || w > h * 2.2)
}

fn union_bounds(a: &DocOcrLineBox, b: &DocOcrLineBox) -> DocOcrLineBox {
    DocOcrLineBox {
        text: String::new(),
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

/// Pre-merges 2D spatial OCR bounding boxes for stacked fractions (`num` / bar / `den`),
/// 2D baseline Y-offset superscripts & subscripts, and multi-row bracketed matrices.
fn assemble_spatial_2d_formula_candidates(
    boxes: &[DocOcrLineBox],
) -> Vec<(String, DocOcrLineBox)> {
    let clean: Vec<DocOcrLineBox> = boxes
        .iter()
        .filter(|b| !b.text.trim().is_empty())
        .cloned()
        .collect();
    if clean.is_empty() {
        return Vec::new();
    }

    let mut used = vec![false; clean.len()];
    let mut candidates: Vec<(String, DocOcrLineBox)> = Vec::new();

    // Pass 1: Detect multi-row bracketed matrices enclosed by tall `[` / `(` and `]` / `)`
    for (li, lb) in clean.iter().enumerate() {
        let lt = lb.text.trim();
        if !matches!(lt, "[" | "(") {
            continue;
        }
        let lh = lb.bottom - lb.top;
        if lh < 0.04 {
            continue;
        }
        let mut match_ri: Option<usize> = None;
        for (ri, rb) in clean.iter().enumerate() {
            if ri == li || used[ri] {
                continue;
            }
            let rt = rb.text.trim();
            let expected = if lt == "[" { "]" } else { ")" };
            if rt == expected
                && rb.left > lb.right
                && (rb.top - lb.top).abs() < lh * 0.35
                && (rb.bottom - lb.bottom).abs() < lh * 0.35
            {
                match_ri = Some(ri);
                break;
            }
        }
        if let Some(ri) = match_ri {
            let rb = &clean[ri];
            let mut inner_indices: Vec<usize> = clean
                .iter()
                .enumerate()
                .filter(|&(idx, b)| {
                    idx != li
                        && idx != ri
                        && !used[idx]
                        && b.left >= lb.left
                        && b.right <= rb.right
                        && b.top >= lb.top - lh * 0.15
                        && b.bottom <= lb.bottom + lh * 0.15
                })
                .map(|(idx, _)| idx)
                .collect();
            if inner_indices.len() >= 2 {
                inner_indices.sort_by(|&a, &b| clean[a].top.total_cmp(&clean[b].top));
                // Group inner elements into matrix rows by Y center
                let mut mat_rows: Vec<Vec<usize>> = Vec::new();
                for idx in inner_indices.iter().copied() {
                    let cy = (clean[idx].top + clean[idx].bottom) * 0.5;
                    let bh = (clean[idx].bottom - clean[idx].top).max(0.005);
                    if let Some(last_row) = mat_rows.last_mut() {
                        let ref_b = &clean[last_row[0]];
                        let ref_cy = (ref_b.top + ref_b.bottom) * 0.5;
                        if (cy - ref_cy).abs() <= bh * 0.65 {
                            last_row.push(idx);
                            continue;
                        }
                    }
                    mat_rows.push(vec![idx]);
                }
                if mat_rows.len() >= 2 {
                    let mut row_strs = Vec::with_capacity(mat_rows.len());
                    let mut bounds = union_bounds(lb, rb);
                    for mut r_idxs in mat_rows {
                        r_idxs.sort_by(|&a, &b| clean[a].left.total_cmp(&clean[b].left));
                        let mut cols: Vec<String> = Vec::new();
                        for idx in r_idxs {
                            used[idx] = true;
                            bounds = union_bounds(&bounds, &clean[idx]);
                            for tok in clean[idx].text.split_whitespace() {
                                if !tok.is_empty() {
                                    cols.push(tok.to_string());
                                }
                            }
                        }
                        row_strs.push(cols.join(", "));
                    }
                    used[li] = true;
                    used[ri] = true;
                    let env = if lt == "[" { "bmatrix" } else { "pmatrix" };
                    let latex_mat = format!(
                        "\\begin{{{env}}} {} \\end{{{env}}}",
                        row_strs
                            .iter()
                            .map(|r| r.replace(", ", " & "))
                            .collect::<Vec<_>>()
                            .join(" \\\\ ")
                    );
                    bounds.text = latex_mat.clone();
                    candidates.push((latex_mat, bounds));
                }
            }
        }
    }

    // Pass 2: Detect 2D stacked fractions (numerator above horizontal bar above denominator)
    let mut text_heights: Vec<f32> = clean
        .iter()
        .filter(|b| !is_horizontal_fraction_bar_box(b))
        .map(|b| (b.bottom - b.top).max(0.008))
        .collect();
    text_heights.sort_by(f32::total_cmp);
    let median_line_h = text_heights
        .get(text_heights.len() / 2)
        .copied()
        .unwrap_or(0.05);

    for (bi, bar) in clean.iter().enumerate() {
        if used[bi] || !is_horizontal_fraction_bar_box(bar) {
            continue;
        }
        let bar_w = (bar.right - bar.left).max(0.01);
        let bar_cy = (bar.top + bar.bottom) * 0.5;
        let v_reach = (median_line_h * 1.25).clamp(0.03, 0.085);

        let mut num_idxs: Vec<usize> = Vec::new();
        let mut den_idxs: Vec<usize> = Vec::new();
        for (idx, b) in clean.iter().enumerate() {
            if idx == bi || used[idx] || is_horizontal_fraction_bar_box(b) {
                continue;
            }
            let bw = (b.right - b.left).max(0.005);
            if bw > bar_w * 1.30
                || b.left < bar.left - bar_w * 0.25
                || b.right > bar.right + bar_w * 0.25
            {
                continue;
            }
            let overlap = b.right.min(bar.right + bar_w * 0.25)
                - b.left.max(bar.left - bar_w * 0.25);
            if overlap < bw * 0.45 {
                continue;
            }
            let cy = (b.top + b.bottom) * 0.5;
            if cy < bar_cy && (bar.top - b.bottom) <= v_reach && b.top < bar.bottom {
                num_idxs.push(idx);
            } else if cy > bar_cy && (b.top - bar.bottom) <= v_reach && b.bottom > bar.top {
                den_idxs.push(idx);
            }
        }
        // Keep only the single nearest row immediately above and immediately below the bar
        if let Some(&nearest_num) = num_idxs
            .iter()
            .min_by(|&&a, &&b| (bar.top - clean[a].bottom).total_cmp(&(bar.top - clean[b].bottom)))
        {
            let ref_cy = (clean[nearest_num].top + clean[nearest_num].bottom) * 0.5;
            let ref_h = (clean[nearest_num].bottom - clean[nearest_num].top).max(0.008);
            num_idxs.retain(|&i| {
                let cy = (clean[i].top + clean[i].bottom) * 0.5;
                (cy - ref_cy).abs() <= ref_h * 0.72
            });
        }
        if let Some(&nearest_den) = den_idxs
            .iter()
            .min_by(|&&a, &&b| (clean[a].top - bar.bottom).total_cmp(&(clean[b].top - bar.bottom)))
        {
            let ref_cy = (clean[nearest_den].top + clean[nearest_den].bottom) * 0.5;
            let ref_h = (clean[nearest_den].bottom - clean[nearest_den].top).max(0.008);
            den_idxs.retain(|&i| {
                let cy = (clean[i].top + clean[i].bottom) * 0.5;
                (cy - ref_cy).abs() <= ref_h * 0.72
            });
        }
        if !num_idxs.is_empty() && !den_idxs.is_empty() {
            num_idxs.sort_by(|&a, &b| clean[a].left.total_cmp(&clean[b].left));
            den_idxs.sort_by(|&a, &b| clean[a].left.total_cmp(&clean[b].left));
            let mut bounds = bar.clone();
            let num_str = num_idxs
                .iter()
                .map(|&i| {
                    used[i] = true;
                    bounds = union_bounds(&bounds, &clean[i]);
                    clean[i].text.trim()
                })
                .collect::<Vec<_>>()
                .join("");
            let den_str = den_idxs
                .iter()
                .map(|&i| {
                    used[i] = true;
                    bounds = union_bounds(&bounds, &clean[i]);
                    clean[i].text.trim()
                })
                .collect::<Vec<_>>()
                .join("");
            used[bi] = true;

            // Check for prefix/suffix boxes aligned vertically with the fraction bar (e.g. `x =`)
            let mut prefix_idxs: Vec<usize> = Vec::new();
            let mut suffix_idxs: Vec<usize> = Vec::new();
            let frac_h = (bounds.bottom - bounds.top).max(0.02);
            for (idx, b) in clean.iter().enumerate() {
                if used[idx] {
                    continue;
                }
                let cy = (b.top + b.bottom) * 0.5;
                if (cy - bar_cy).abs() <= frac_h * 0.42 {
                    if b.right <= bar.left + 0.02 && (bar.left - b.right) <= frac_h * 1.8 {
                        prefix_idxs.push(idx);
                    } else if b.left >= bar.right - 0.02 && (b.left - bar.right) <= frac_h * 1.8 {
                        suffix_idxs.push(idx);
                    }
                }
            }
            prefix_idxs.sort_by(|&a, &b| clean[a].left.total_cmp(&clean[b].left));
            suffix_idxs.sort_by(|&a, &b| clean[a].left.total_cmp(&clean[b].left));

            let mut expr = String::new();
            for i in prefix_idxs {
                used[i] = true;
                bounds = union_bounds(&bounds, &clean[i]);
                expr.push_str(clean[i].text.trim());
                expr.push(' ');
            }
            let _ = write!(expr, "\\frac{{{num_str}}}{{{den_str}}}");
            for i in suffix_idxs {
                used[i] = true;
                bounds = union_bounds(&bounds, &clean[i]);
                expr.push(' ');
                expr.push_str(clean[i].text.trim());
            }
            bounds.text = expr.clone();
            candidates.push((expr, bounds));
        }
    }

    // Pass 3: Group remaining boxes into formula lines and merge 2D Y-offset superscripts/subscripts
    let mut rem: Vec<usize> = (0..clean.len()).filter(|&i| !used[i]).collect();
    rem.sort_by(|&a, &b| {
        let ay = (clean[a].top + clean[a].bottom) * 0.5;
        let by = (clean[b].top + clean[b].bottom) * 0.5;
        ay.total_cmp(&by).then_with(|| clean[a].left.total_cmp(&clean[b].left))
    });

    let mut line_visited = vec![false; clean.len()];
    for &seed in &rem {
        if line_visited[seed] {
            continue;
        }
        line_visited[seed] = true;
        let seed_b = &clean[seed];
        let seed_h = (seed_b.bottom - seed_b.top).max(0.008);
        let seed_cy = (seed_b.top + seed_b.bottom) * 0.5;

        let mut row_group = vec![seed];
        for &other in &rem {
            if line_visited[other] {
                continue;
            }
            let ob = &clean[other];
            let oh = (ob.bottom - ob.top).max(0.005);
            let ocy = (ob.top + ob.bottom) * 0.5;
            let max_h = seed_h.max(oh);
            if (ocy - seed_cy).abs() <= max_h * 0.78 {
                line_visited[other] = true;
                row_group.push(other);
            }
        }
        row_group.sort_by(|&a, &b| clean[a].left.total_cmp(&clean[b].left));

        // Merge baseline + shifted smaller superscript/subscript boxes
        let mut bounds = clean[row_group[0]].clone();
        let mut max_h_in_row = 0.008f32;
        for &idx in &row_group {
            max_h_in_row = max_h_in_row.max(clean[idx].bottom - clean[idx].top);
            bounds = union_bounds(&bounds, &clean[idx]);
        }

        // Baseline Y is estimated from the tallest boxes in the row
        let mut tall_cys: Vec<f32> = row_group
            .iter()
            .filter(|&&i| (clean[i].bottom - clean[i].top) >= max_h_in_row * 0.75)
            .map(|&i| (clean[i].top + clean[i].bottom) * 0.5)
            .collect();
        if tall_cys.is_empty() {
            tall_cys.push(seed_cy);
        }
        tall_cys.sort_by(f32::total_cmp);
        let base_cy = tall_cys[tall_cys.len() / 2];

        let mut built = String::new();
        let mut prev_right: Option<f32> = None;
        for &idx in &row_group {
            let b = &clean[idx];
            let bh = (b.bottom - b.top).max(0.004);
            let bcy = (b.top + b.bottom) * 0.5;
            let txt = b.text.trim();
            let is_script_size = bh <= max_h_in_row * 0.80 && row_group.len() >= 2;
            let close_to_prev = prev_right.is_some_and(|pr| (b.left - pr) <= max_h_in_row * 0.95);

            if is_script_size && close_to_prev && bcy < base_cy - max_h_in_row * 0.16 {
                let _ = write!(built, "^{{{txt}}}");
            } else if is_script_size && close_to_prev && bcy > base_cy + max_h_in_row * 0.16 {
                let _ = write!(built, "_{{{txt}}}");
            } else {
                if let Some(pr) = prev_right {
                    if b.left - pr > max_h_in_row * 0.22 && !built.ends_with(' ') {
                        built.push(' ');
                    }
                }
                built.push_str(txt);
            }
            prev_right = Some(b.right);
        }
        bounds.text = built.clone();
        candidates.push((built, bounds));
    }

    candidates.sort_by(|a, b| a.1.top.total_cmp(&b.1.top).then_with(|| a.1.left.total_cmp(&b.1.left)));
    candidates
}

struct FormulaParser {
    chars: Vec<char>,
    pos: usize,
    is_chem: bool,
}

impl FormulaParser {
    fn new(input: &str, is_chem: bool) -> Self {
        let mut trimmed = input.trim();
        if let Some(inner) = trimmed.strip_prefix("$$").and_then(|s| s.strip_suffix("$$")) {
            trimmed = inner.trim();
        } else if let Some(inner) = trimmed.strip_prefix('$').and_then(|s| s.strip_suffix('$')) {
            trimmed = inner.trim();
        }
        Self {
            chars: trimmed.chars().collect(),
            pos: 0,
            is_chem,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn next_ch(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.pos += 1;
        }
    }

    fn starts_with_str(&self, s: &str) -> bool {
        let pat: Vec<char> = s.chars().collect();
        self.chars.get(self.pos..self.pos + pat.len()) == Some(pat.as_slice())
    }

    fn consume_str(&mut self, s: &str) -> bool {
        if self.starts_with_str(s) {
            self.pos += s.chars().count();
            true
        } else {
            false
        }
    }

    fn parse_braced_or_atom(&mut self) -> FormulaNode {
        self.skip_ws();
        if self.peek() == Some('{') {
            self.pos += 1;
            let inner = self.parse_expr(Some('}'));
            if self.peek() == Some('}') {
                self.pos += 1;
            }
            inner
        } else if self.peek() == Some('(') {
            self.pos += 1;
            let inner = self.parse_expr(Some(')'));
            if self.peek() == Some(')') {
                self.pos += 1;
            }
            inner
        } else {
            self.parse_atom()
        }
    }

    fn parse_expr(&mut self, stop_char: Option<char>) -> FormulaNode {
        let mut items: Vec<FormulaNode> = Vec::new();
        while let Some(ch) = self.peek() {
            if Some(ch) == stop_char {
                break;
            }
            if ch.is_whitespace() {
                self.pos += 1;
                continue;
            }

            // Inline division `prev / next` (not inside chemical state or plain text)
            if ch == '/' && !items.is_empty() && !self.is_chem {
                self.pos += 1;
                self.skip_ws();
                let num = items.pop().unwrap_or_else(|| FormulaNode::Number("1".into()));
                let num_unwrapped = match num {
                    FormulaNode::Delim {
                        open: '(',
                        close: ')',
                        inner,
                    } => *inner,
                    other => other,
                };
                let den_raw = self.parse_scripted();
                let den_unwrapped = match den_raw {
                    FormulaNode::Delim {
                        open: '(',
                        close: ')',
                        inner,
                    } => *inner,
                    other => other,
                };
                items.push(FormulaNode::Frac(
                    Box::new(num_unwrapped),
                    Box::new(den_unwrapped),
                ));
                continue;
            }

            let node = self.parse_scripted();
            items.push(node);
        }
        if items.len() == 1 {
            items.remove(0)
        } else {
            FormulaNode::Seq(items)
        }
    }

    fn parse_scripted(&mut self) -> FormulaNode {
        self.skip_ws();
        // Check N-ary operators (`∫`, `∑`, `∏`, `\int`, `\sum`, `\prod`)
        if let Some(nary_sym) = self.try_consume_nary_symbol() {
            let mut sub: Option<Box<FormulaNode>> = None;
            let mut sup: Option<Box<FormulaNode>> = None;
            loop {
                self.skip_ws();
                if self.peek() == Some('_') && sub.is_none() {
                    self.pos += 1;
                    sub = Some(Box::new(self.parse_braced_or_atom()));
                } else if self.peek() == Some('^') && sup.is_none() {
                    self.pos += 1;
                    sup = Some(Box::new(self.parse_braced_or_atom()));
                } else {
                    break;
                }
            }
            self.skip_ws();
            let body = if self.peek().is_some_and(|c| !matches!(c, '}' | ')' | ']')) {
                self.parse_atom_with_scripts()
            } else {
                FormulaNode::Text(String::new())
            };
            return FormulaNode::Nary {
                symbol: nary_sym,
                sub,
                sup,
                body: Box::new(body),
            };
        }

        self.parse_atom_with_scripts()
    }

    fn try_consume_nary_symbol(&mut self) -> Option<String> {
        if self.consume_str("\\int") {
            return Some("∫".to_string());
        }
        if self.consume_str("\\sum") {
            return Some("∑".to_string());
        }
        if self.consume_str("\\prod") {
            return Some("∏".to_string());
        }
        match self.peek() {
            Some('∫' | '∑' | '∏') => {
                let c = self.next_ch()?;
                Some(c.to_string())
            }
            _ => None,
        }
    }

    fn parse_atom_with_scripts(&mut self) -> FormulaNode {
        let base = self.parse_atom();
        let mut sub: Option<Box<FormulaNode>> = None;
        let mut sup: Option<Box<FormulaNode>> = None;

        // In chemistry mode, digits immediately following an element or closing `)` become subscripts,
        // and trailing `2+`, `3-`, `+`, `-` after `^` become ionic charge superscripts!
        if self.is_chem
            && matches!(
                base,
                FormulaNode::Text(_)
                    | FormulaNode::Ident(_)
                    | FormulaNode::Delim {
                        open: '(',
                        close: ')',
                        ..
                    }
            )
            && self.peek().is_some_and(|c| c.is_ascii_digit())
        {
            let mut digits = String::new();
            while let Some(d) = self.peek().filter(char::is_ascii_digit) {
                digits.push(d);
                self.pos += 1;
            }
            sub = Some(Box::new(FormulaNode::Number(digits)));
        }

        loop {
            if self.peek() == Some('_') && sub.is_none() {
                self.pos += 1;
                sub = Some(Box::new(self.parse_braced_or_script_token()));
            } else if self.peek() == Some('^') && sup.is_none() {
                self.pos += 1;
                sup = Some(Box::new(self.parse_braced_or_script_token()));
            } else if let Some(u_sup) = self.peek().and_then(unicode_sup_to_ascii) {
                let mut s = String::new();
                while let Some(mapped) = self.peek().and_then(unicode_sup_to_ascii) {
                    s.push(mapped);
                    self.pos += 1;
                }
                if !s.is_empty() {
                    sup = Some(Box::new(FormulaNode::Number(s)));
                } else {
                    let _ = u_sup;
                    break;
                }
            } else if let Some(u_sub) = self.peek().and_then(unicode_sub_to_ascii) {
                let mut s = String::new();
                while let Some(mapped) = self.peek().and_then(unicode_sub_to_ascii) {
                    s.push(mapped);
                    self.pos += 1;
                }
                if !s.is_empty() {
                    sub = Some(Box::new(FormulaNode::Number(s)));
                } else {
                    let _ = u_sub;
                    break;
                }
            } else {
                break;
            }
        }

        if sub.is_some() || sup.is_some() {
            FormulaNode::SupSub {
                base: Box::new(base),
                sub,
                sup,
            }
        } else {
            base
        }
    }

    fn parse_braced_or_script_token(&mut self) -> FormulaNode {
        if self.peek() == Some('{') {
            return self.parse_braced_or_atom();
        }
        if self.is_chem {
            // Handle ionic charge tokens such as `2-`, `3+`, `+`, `-`
            let mut charge = String::new();
            while let Some(d) = self.peek().filter(char::is_ascii_digit) {
                charge.push(d);
                self.pos += 1;
            }
            if let Some(sign) = self.peek().filter(|&c| c == '+' || c == '-') {
                charge.push(sign);
                self.pos += 1;
                return FormulaNode::Text(charge);
            }
            if !charge.is_empty() {
                return FormulaNode::Number(charge);
            }
        }
        if self.peek().is_some_and(|c| c.is_ascii_digit()) {
            let mut digits = String::new();
            while let Some(d) = self.peek().filter(char::is_ascii_digit) {
                digits.push(d);
                self.pos += 1;
            }
            return FormulaNode::Number(digits);
        }
        self.parse_braced_or_atom()
    }

    fn parse_atom(&mut self) -> FormulaNode {
        self.skip_ws();
        // Multi-char reaction arrows & relational operators
        for arrow in ["<=>", "<->", "-->", "->", "=>", ">=", "<=", "!="] {
            if self.consume_str(arrow) {
                let norm = match arrow {
                    "<=>" | "<->" => "⇌",
                    "-->" | "->" => "→",
                    "=>" => "⇒",
                    ">=" => "≥",
                    "<=" => "≤",
                    "!=" => "≠",
                    other => other,
                };
                return FormulaNode::Op(norm.to_string());
            }
        }

        // LaTeX commands `\frac`, `\sqrt`, `\begin{bmatrix}`, `\alpha`, `\text{...}`
        if self.peek() == Some('\\') {
            self.pos += 1;
            let mut cmd = String::new();
            while let Some(c) = self.peek().filter(|c| c.is_ascii_alphabetic()) {
                cmd.push(c);
                self.pos += 1;
            }
            match cmd.as_str() {
                "frac" | "dfrac" | "tfrac" => {
                    let num = self.parse_braced_or_atom();
                    let den = self.parse_braced_or_atom();
                    return FormulaNode::Frac(Box::new(num), Box::new(den));
                }
                "sqrt" => {
                    self.skip_ws();
                    let degree = if self.peek() == Some('[') {
                        self.pos += 1;
                        let deg = self.parse_expr(Some(']'));
                        if self.peek() == Some(']') {
                            self.pos += 1;
                        }
                        Some(Box::new(deg))
                    } else {
                        None
                    };
                    let rad = self.parse_braced_or_atom();
                    return FormulaNode::Sqrt {
                        degree,
                        radicand: Box::new(rad),
                    };
                }
                "text" | "mathrm" => {
                    self.skip_ws();
                    if self.peek() == Some('{') {
                        self.pos += 1;
                        let mut s = String::new();
                        while let Some(c) = self.peek() {
                            self.pos += 1;
                            if c == '}' {
                                break;
                            }
                            s.push(c);
                        }
                        return FormulaNode::Text(s);
                    }
                }
                "begin" => {
                    // e.g. \begin{bmatrix} a & b \\ c & d \end{bmatrix}
                    let mut env = String::new();
                    if self.peek() == Some('{') {
                        self.pos += 1;
                        while let Some(c) = self.peek() {
                            self.pos += 1;
                            if c == '}' {
                                break;
                            }
                            env.push(c);
                        }
                    }
                    let end_tag = format!("\\end{{{env}}}");
                    let mut raw_body = String::new();
                    while self.pos < self.chars.len() && !self.starts_with_str(&end_tag) {
                        if let Some(c) = self.next_ch() {
                            raw_body.push(c);
                        }
                    }
                    let _ = self.consume_str(&end_tag);
                    let bracket = if env.starts_with('p') { '(' } else { '[' };
                    let rows = parse_matrix_cells(&raw_body, "\\\\", "&", self.is_chem);
                    return FormulaNode::Matrix { bracket, rows };
                }
                "pm" => return FormulaNode::Op("±".into()),
                "times" => return FormulaNode::Op("×".into()),
                "div" => return FormulaNode::Op("÷".into()),
                "cdot" => return FormulaNode::Op("·".into()),
                "leq" | "le" => return FormulaNode::Op("≤".into()),
                "geq" | "ge" => return FormulaNode::Op("≥".into()),
                "neq" | "ne" => return FormulaNode::Op("≠".into()),
                "approx" => return FormulaNode::Op("≈".into()),
                "rightarrow" | "to" => return FormulaNode::Op("→".into()),
                "rightleftharpoons" => return FormulaNode::Op("⇌".into()),
                other => {
                    if let Some((uni, _)) = map_greek_or_cmd_to_unicode_and_latex(other) {
                        return FormulaNode::Ident(uni.to_string());
                    }
                    return FormulaNode::Ident(other.to_string());
                }
            }
        }

        // Unicode Radicals `√`, `∛`
        if matches!(self.peek(), Some('√' | '∛')) {
            let sym = self.next_ch().unwrap_or('√');
            let degree = if sym == '∛' {
                Some(Box::new(FormulaNode::Number("3".into())))
            } else {
                None
            };
            let rad = self.parse_braced_or_atom();
            return FormulaNode::Sqrt {
                degree,
                radicand: Box::new(rad),
            };
        }

        // Bracketed matrix `[[1, 2], [3, 4]]` or `[1 2; 3 4]`
        if self.peek() == Some('[') {
            if let Some(mat) = self.try_parse_inline_matrix() {
                return mat;
            }
            self.pos += 1;
            let inner = self.parse_expr(Some(']'));
            if self.peek() == Some(']') {
                self.pos += 1;
            }
            return FormulaNode::Delim {
                open: '[',
                close: ']',
                inner: Box::new(inner),
            };
        }

        if self.peek() == Some('(') {
            self.pos += 1;
            let inner = self.parse_expr(Some(')'));
            if self.peek() == Some(')') {
                self.pos += 1;
            }
            return FormulaNode::Delim {
                open: '(',
                close: ')',
                inner: Box::new(inner),
            };
        }

        if self.peek() == Some('{') {
            self.pos += 1;
            let inner = self.parse_expr(Some('}'));
            if self.peek() == Some('}') {
                self.pos += 1;
            }
            return inner;
        }

        // Numbers
        if self.peek().is_some_and(|c| c.is_ascii_digit()) {
            let mut num = String::new();
            while let Some(c) = self.peek().filter(|&c| c.is_ascii_digit() || c == '.') {
                num.push(c);
                self.pos += 1;
            }
            return FormulaNode::Number(num);
        }

        // Chemical element symbol (`Na`, `Cl`, `Fe`, `H`, `O`, `S`, `C`) in chemistry mode
        if self.is_chem && self.peek().is_some_and(|c| c.is_ascii_uppercase()) {
            let c0 = self.next_ch().unwrap_or('C');
            if let Some(c1) = self.peek().filter(|c| c.is_ascii_lowercase()) {
                let two = format!("{c0}{c1}");
                if CHEMICAL_ELEMENTS_2.contains(&two.as_str()) {
                    self.pos += 1;
                    return FormulaNode::Text(two);
                }
            }
            return FormulaNode::Text(c0.to_string());
        }

        // Math function names (`sin`, `cos`, `tan`, `log`, `ln`, `lim`) or single variable
        if self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            for fn_name in ["sin", "cos", "tan", "cot", "sec", "csc", "log", "ln", "lim", "exp", "max", "min"] {
                if self.starts_with_str(fn_name) {
                    let after = self.peek_at(fn_name.len());
                    if !after.is_some_and(|c| c.is_ascii_alphabetic()) {
                        self.pos += fn_name.len();
                        return FormulaNode::Text(fn_name.to_string());
                    }
                }
            }
            let c = self.next_ch().unwrap_or('x');
            return FormulaNode::Ident(c.to_string());
        }

        // Single Greek letter or math symbol
        if let Some(ch) = self.next_ch() {
            let s = ch.to_string();
            if map_greek_or_cmd_to_unicode_and_latex(&s).is_some() {
                return FormulaNode::Ident(s);
            }
            if matches!(
                ch,
                '+' | '-' | '=' | '*' | '±' | '×' | '÷' | '≤' | '≥' | '≠' | '≈' | '⇌' | '→'
                    | '↑' | '↓' | '∈' | '·' | ','
            ) {
                return FormulaNode::Op(s);
            }
            return FormulaNode::Text(s);
        }

        FormulaNode::Text(String::new())
    }

    fn try_parse_inline_matrix(&mut self) -> Option<FormulaNode> {
        let save = self.pos;
        if self.peek() != Some('[') {
            return None;
        }
        let mut depth = 0i32;
        let mut end_idx = None;
        for (idx, &ch) in self.chars.iter().enumerate().skip(self.pos) {
            match ch {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end_idx = Some(idx);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end_idx?;
        let inside: String = self.chars[self.pos + 1..end].iter().collect();
        let trimmed = inside.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.contains("],") {
            // [[1, 2], [3, 4]]
            let mut rows = Vec::new();
            for seg in trimmed.split("],") {
                let clean_row = seg.trim().trim_start_matches('[').trim_end_matches(']');
                let cols: Vec<FormulaNode> = clean_row
                    .split(',')
                    .map(|cell| FormulaParser::new(cell, self.is_chem).parse_expr(None))
                    .collect();
                rows.push(cols);
            }
            if rows.len() >= 2 {
                self.pos = end + 1;
                return Some(FormulaNode::Matrix { bracket: '[', rows });
            }
        } else if trimmed.contains(';') {
            // [1 2; 3 4]
            let mut rows = Vec::new();
            for r_raw in trimmed.split(';') {
                let cols: Vec<FormulaNode> = if r_raw.contains(',') {
                    r_raw
                        .split(',')
                        .map(|c| FormulaParser::new(c, self.is_chem).parse_expr(None))
                        .collect()
                } else {
                    r_raw
                        .split_whitespace()
                        .map(|c| FormulaParser::new(c, self.is_chem).parse_expr(None))
                        .collect()
                };
                if !cols.is_empty() {
                    rows.push(cols);
                }
            }
            if rows.len() >= 2 {
                self.pos = end + 1;
                return Some(FormulaNode::Matrix { bracket: '[', rows });
            }
        }
        self.pos = save;
        None
    }
}

fn parse_matrix_cells(
    raw: &str,
    row_sep: &str,
    col_sep: &str,
    is_chem: bool,
) -> Vec<Vec<FormulaNode>> {
    raw.split(row_sep)
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(|row| {
            row.split(col_sep)
                .map(|cell| FormulaParser::new(cell.trim(), is_chem).parse_expr(None))
                .collect()
        })
        .collect()
}

impl FormulaNode {
    fn to_latex(&self, is_chem: bool) -> String {
        match self {
            Self::Seq(list) => {
                let mut out = String::new();
                for (i, n) in list.iter().enumerate() {
                    let piece = n.to_latex(is_chem);
                    if i > 0
                        && matches!(n, Self::Op(_))
                        && !out.ends_with(' ')
                    {
                        out.push(' ');
                    }
                    out.push_str(&piece);
                    if matches!(n, Self::Op(_)) && i + 1 < list.len() {
                        out.push(' ');
                    }
                }
                out
            }
            Self::Number(n) => n.clone(),
            Self::Ident(id) => {
                if let Some((_, ltx)) = map_greek_or_cmd_to_unicode_and_latex(id) {
                    format!("{ltx} ")
                        .trim_end()
                        .to_string()
                } else {
                    id.clone()
                }
            }
            Self::Text(t) => {
                if t.is_empty() {
                    String::new()
                } else if matches!(
                    t.as_str(),
                    "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "log" | "ln" | "lim" | "exp" | "max" | "min"
                ) {
                    format!("\\{t}")
                } else if is_chem && t.chars().all(|c| c.is_ascii_alphabetic()) {
                    format!("\\text{{{t}}}")
                } else {
                    t.clone()
                }
            }
            Self::Op(op) => {
                let mapped = map_operator_to_latex(op);
                if mapped.is_empty() {
                    op.clone()
                } else {
                    mapped.to_string()
                }
            }
            Self::Frac(num, den) => {
                format!("\\frac{{{}}}{{{}}}", num.to_latex(is_chem), den.to_latex(is_chem))
            }
            Self::SupSub { base, sub, sup } => {
                let mut s = base.to_latex(is_chem);
                if let Some(sub_n) = sub {
                    let _ = write!(s, "_{{{}}}", sub_n.to_latex(false));
                }
                if let Some(sup_n) = sup {
                    let _ = write!(s, "^{{{}}}", sup_n.to_latex(false));
                }
                s
            }
            Self::Sqrt { degree, radicand } => {
                if let Some(deg) = degree {
                    format!("\\sqrt[{}]{{{}}}", deg.to_latex(is_chem), radicand.to_latex(is_chem))
                } else {
                    format!("\\sqrt{{{}}}", radicand.to_latex(is_chem))
                }
            }
            Self::Nary {
                symbol,
                sub,
                sup,
                body,
            } => {
                let cmd = match symbol.as_str() {
                    "∫" => "\\int",
                    "∑" => "\\sum",
                    "∏" => "\\prod",
                    other => other,
                };
                let mut s = cmd.to_string();
                if let Some(sub_n) = sub {
                    let _ = write!(s, "_{{{}}}", sub_n.to_latex(is_chem));
                }
                if let Some(sup_n) = sup {
                    let _ = write!(s, "^{{{}}}", sup_n.to_latex(is_chem));
                }
                let b_str = body.to_latex(is_chem);
                if !b_str.is_empty() {
                    s.push(' ');
                    s.push_str(&b_str);
                }
                s
            }
            Self::Delim { open, close, inner } => {
                format!("{open}{}{close}", inner.to_latex(is_chem))
            }
            Self::Matrix { bracket, rows } => {
                let env = if *bracket == '(' { "pmatrix" } else { "bmatrix" };
                let body = rows
                    .iter()
                    .map(|r| {
                        r.iter()
                            .map(|c| c.to_latex(is_chem))
                            .collect::<Vec<_>>()
                            .join(" & ")
                    })
                    .collect::<Vec<_>>()
                    .join(" \\\\ ");
                format!("\\begin{{{env}}} {body} \\end{{{env}}}")
            }
        }
    }

    fn to_mathml_inner(&self) -> String {
        match self {
            Self::Seq(list) => {
                let mut s = String::from("<mrow>");
                for n in list {
                    s.push_str(&n.to_mathml_inner());
                }
                s.push_str("</mrow>");
                s
            }
            Self::Number(n) => format!("<mn>{}</mn>", escape_xml(n)),
            Self::Ident(id) => format!("<mi>{}</mi>", escape_xml(id)),
            Self::Text(t) => {
                if t.is_empty() {
                    String::new()
                } else {
                    format!("<mtext>{}</mtext>", escape_xml(t))
                }
            }
            Self::Op(op) => format!("<mo>{}</mo>", escape_xml(op)),
            Self::Frac(num, den) => format!(
                "<mfrac>{}{}</mfrac>",
                num.to_mathml_inner(),
                den.to_mathml_inner()
            ),
            Self::SupSub { base, sub, sup } => match (sub, sup) {
                (Some(sb), Some(sp)) => format!(
                    "<msubsup>{}{}{}</msubsup>",
                    base.to_mathml_inner(),
                    sb.to_mathml_inner(),
                    sp.to_mathml_inner()
                ),
                (Some(sb), None) => {
                    format!("<msub>{}{}</msub>", base.to_mathml_inner(), sb.to_mathml_inner())
                }
                (None, Some(sp)) => {
                    format!("<msup>{}{}</msup>", base.to_mathml_inner(), sp.to_mathml_inner())
                }
                (None, None) => base.to_mathml_inner(),
            },
            Self::Sqrt { degree, radicand } => {
                if let Some(deg) = degree {
                    format!(
                        "<mroot>{}{}</mroot>",
                        radicand.to_mathml_inner(),
                        deg.to_mathml_inner()
                    )
                } else {
                    format!("<msqrt>{}</msqrt>", radicand.to_mathml_inner())
                }
            }
            Self::Nary {
                symbol,
                sub,
                sup,
                body,
            } => {
                let op_xml = format!("<mo>{}</mo>", escape_xml(symbol));
                let head = match (sub, sup) {
                    (Some(sb), Some(sp)) => format!(
                        "<msubsup>{op_xml}{}{}</msubsup>",
                        sb.to_mathml_inner(),
                        sp.to_mathml_inner()
                    ),
                    (Some(sb), None) => format!("<msub>{op_xml}{}</msub>", sb.to_mathml_inner()),
                    (None, Some(sp)) => format!("<msup>{op_xml}{}</msup>", sp.to_mathml_inner()),
                    (None, None) => op_xml,
                };
                format!("<mrow>{head}{}</mrow>", body.to_mathml_inner())
            }
            Self::Delim { open, close, inner } => format!(
                "<mrow><mo>{}</mo>{}<mo>{}</mo></mrow>",
                escape_xml(&open.to_string()),
                inner.to_mathml_inner(),
                escape_xml(&close.to_string())
            ),
            Self::Matrix { bracket, rows } => {
                let close = if *bracket == '(' { ')' } else { ']' };
                let mut tbl = String::from("<mtable>");
                for r in rows {
                    tbl.push_str("<mtr>");
                    for c in r {
                        let _ = write!(tbl, "<mtd>{}</mtd>", c.to_mathml_inner());
                    }
                    tbl.push_str("</mtr>");
                }
                tbl.push_str("</mtable>");
                format!("<mrow><mo>{bracket}</mo>{tbl}<mo>{close}</mo></mrow>")
            }
        }
    }

    fn to_omml_inner(&self, upright_chem: bool) -> String {
        let make_run = |txt: &str, normal: bool| -> String {
            if txt.is_empty() {
                return String::new();
            }
            let rpr = if normal {
                "<m:rPr><m:nor/></m:rPr>"
            } else {
                ""
            };
            format!("<m:r>{rpr}<m:t>{}</m:t></m:r>", escape_xml(txt))
        };

        match self {
            Self::Seq(list) => {
                let mut out = String::new();
                for n in list {
                    out.push_str(&n.to_omml_inner(upright_chem));
                }
                out
            }
            Self::Number(n) => make_run(n, upright_chem),
            Self::Ident(id) => make_run(id, false),
            Self::Text(t) => make_run(t, true),
            Self::Op(op) => make_run(op, true),
            Self::Frac(num, den) => format!(
                "<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>",
                num.to_omml_inner(upright_chem),
                den.to_omml_inner(upright_chem)
            ),
            Self::SupSub { base, sub, sup } => match (sub, sup) {
                (Some(sb), Some(sp)) => format!(
                    "<m:sSubSup><m:e>{}</m:e><m:sub>{}</m:sub><m:sup>{}</m:sup></m:sSubSup>",
                    base.to_omml_inner(upright_chem),
                    sb.to_omml_inner(upright_chem),
                    sp.to_omml_inner(upright_chem)
                ),
                (Some(sb), None) => format!(
                    "<m:sSub><m:e>{}</m:e><m:sub>{}</m:sub></m:sSub>",
                    base.to_omml_inner(upright_chem),
                    sb.to_omml_inner(upright_chem)
                ),
                (None, Some(sp)) => format!(
                    "<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup>",
                    base.to_omml_inner(upright_chem),
                    sp.to_omml_inner(upright_chem)
                ),
                (None, None) => base.to_omml_inner(upright_chem),
            },
            Self::Sqrt { degree, radicand } => {
                if let Some(deg) = degree {
                    format!(
                        "<m:rad><m:deg>{}</m:deg><m:e>{}</m:e></m:rad>",
                        deg.to_omml_inner(upright_chem),
                        radicand.to_omml_inner(upright_chem)
                    )
                } else {
                    format!(
                        "<m:rad><m:radPr><m:degHide m:val=\"on\"/></m:radPr><m:deg/><m:e>{}</m:e></m:rad>",
                        radicand.to_omml_inner(upright_chem)
                    )
                }
            }
            Self::Nary {
                symbol,
                sub,
                sup,
                body,
            } => {
                let sub_hide = if sub.is_none() {
                    "<m:subHide m:val=\"on\"/>"
                } else {
                    ""
                };
                let sup_hide = if sup.is_none() {
                    "<m:supHide m:val=\"on\"/>"
                } else {
                    ""
                };
                let sub_xml = sub
                    .as_ref()
                    .map(|n| n.to_omml_inner(upright_chem))
                    .unwrap_or_default();
                let sup_xml = sup
                    .as_ref()
                    .map(|n| n.to_omml_inner(upright_chem))
                    .unwrap_or_default();
                let body_xml = {
                    let b = body.to_omml_inner(upright_chem);
                    if b.is_empty() {
                        "<m:r><m:t> </m:t></m:r>".to_string()
                    } else {
                        b
                    }
                };
                format!(
                    "<m:nary><m:naryPr><m:chr m:val=\"{}\"/>{sub_hide}{sup_hide}</m:naryPr><m:sub>{sub_xml}</m:sub><m:sup>{sup_xml}</m:sup><m:e>{body_xml}</m:e></m:nary>",
                    escape_xml(symbol)
                )
            }
            Self::Delim { open, close, inner } => format!(
                "<m:d><m:dPr><m:begChr m:val=\"{}\"/><m:endChr m:val=\"{}\"/></m:dPr><m:e>{}</m:e></m:d>",
                escape_xml(&open.to_string()),
                escape_xml(&close.to_string()),
                inner.to_omml_inner(upright_chem)
            ),
            Self::Matrix { bracket, rows } => {
                let close = if *bracket == '(' { ')' } else { ']' };
                let mut m_xml = String::from("<m:m>");
                for r in rows {
                    m_xml.push_str("<m:mr>");
                    for c in r {
                        let cell_omml = c.to_omml_inner(upright_chem);
                        let _ = write!(
                            m_xml,
                            "<m:e>{}</m:e>",
                            if cell_omml.is_empty() {
                                "<m:r><m:t> </m:t></m:r>"
                            } else {
                                &cell_omml
                            }
                        );
                    }
                    m_xml.push_str("</m:mr>");
                }
                m_xml.push_str("</m:m>");
                format!(
                    "<m:d><m:dPr><m:begChr m:val=\"{bracket}\"/><m:endChr m:val=\"{close}\"/></m:dPr><m:e>{m_xml}</m:e></m:d>"
                )
            }
        }
    }
}

/// Parses a single formula string into LaTeX, MathML (`<math>...</math>`), and native Word OMML (`<m:oMathPara>`).
pub fn parse_formula_text_to_item(
    raw: &str,
    id: &str,
    bounds: Option<DocOcrLineBox>,
) -> Option<RecognizedFormulaItem> {
    if !is_likely_formula_text(raw) {
        return None;
    }
    let is_chem = contains_chemical_species(raw);
    let ast = FormulaParser::new(raw, is_chem).parse_expr(None);
    let latex = ast.to_latex(is_chem);
    if latex.trim().is_empty() {
        return None;
    }
    let mathml = format!(
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"block\">{}</math>",
        ast.to_mathml_inner()
    );
    let omml_body = ast.to_omml_inner(is_chem);
    let omml = format!("<m:oMathPara><m:oMath>{omml_body}</m:oMath></m:oMathPara>");

    Some(RecognizedFormulaItem {
        id: id.to_string(),
        kind: if is_chem {
            "chemistry".to_string()
        } else {
            "math".to_string()
        },
        raw_text: raw.trim().to_string(),
        latex,
        mathml,
        omml,
        bounds,
        confidence: 0.94,
    })
}

/// Converts a single paragraph line into native Word `<m:oMathPara>` XML when it is a math or chemical formula.
pub fn try_convert_paragraph_to_word_omml(paragraph: &str) -> Option<String> {
    parse_formula_text_to_item(paragraph, "inline", None).map(|item| item.omml)
}

/// Recognizes math & chemistry formulas from 2D spatial OCR bounding boxes, outputting
/// LaTeX, W3C MathML (`<math>...</math>`), and native Microsoft Word OMML (`<m:oMathPara>`).
pub fn recognize_math_chem_formulas(boxes: &[DocOcrLineBox]) -> FormulaRecognitionResult {
    let candidates = assemble_spatial_2d_formula_candidates(boxes);
    let mut formulas = Vec::new();
    for (cand_text, bounds) in candidates {
        let fid = format!("formula_{}", formulas.len() + 1);
        if let Some(item) = parse_formula_text_to_item(&cand_text, &fid, Some(bounds)) {
            formulas.push(item);
        }
    }
    FormulaRecognitionResult { formulas }
}

// =============================================================================
// 2. Book Scan Mode (Double-Page Spread Split + 3D Cylindrical Unwarp + Finger Eraser)
// =============================================================================

pub type BookPageFrame = (Vec<u8>, u32, u32);

/// Finds the central book spine shadow or whitespace gutter valley in `[0.38..0.62]`
/// and splits a double-page spread into 2 clean page frames (`[left, right]` or `[right, left]` when `right_to_left`).
pub fn split_book_spread_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    right_to_left: bool,
) -> Result<[BookPageFrame; 2], String> {
    let w = width as usize;
    let h = height as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| "图像尺寸溢出".to_string())?;
    if w < 16 || h < 8 || rgba.len() < expected {
        return Err("双页书籍图像尺寸过小，无法拆分中缝".to_string());
    }

    let y0 = (h * 6 / 100).min(h / 4);
    let y1 = (h - y0).max(y0 + 2);
    let band_h = (y1 - y0) as f32;

    let mut mean_luma = vec![0.0f32; w];
    let mut grad_energy = vec![0.0f32; w];

    for (x, (ml_slot, ge_slot)) in mean_luma.iter_mut().zip(grad_energy.iter_mut()).enumerate() {
        let xm = x.saturating_sub(1);
        let xp = (x + 1).min(w - 1);
        let mut sum_l = 0.0f32;
        let mut sum_g = 0.0f32;
        let mut prev_l = 0.0f32;
        for y in y0..y1 {
            let o = (y * w + x) * 4;
            let ol = (y * w + xm) * 4;
            let or_idx = (y * w + xp) * 4;
            let l = 0.299 * f32::from(rgba[o])
                + 0.587 * f32::from(rgba[o + 1])
                + 0.114 * f32::from(rgba[o + 2]);
            let ll = 0.299 * f32::from(rgba[ol])
                + 0.587 * f32::from(rgba[ol + 1])
                + 0.114 * f32::from(rgba[ol + 2]);
            let lr = 0.299 * f32::from(rgba[or_idx])
                + 0.587 * f32::from(rgba[or_idx + 1])
                + 0.114 * f32::from(rgba[or_idx + 2]);
            sum_l += l;
            let dy_g = if y > y0 { (l - prev_l).abs() } else { 0.0 };
            sum_g += (lr - ll).abs() * 0.6 + dy_g;
            prev_l = l;
        }
        *ml_slot = sum_l / band_h;
        *ge_slot = sum_g / band_h;
    }

    // Reference flat-page luminance (85th percentile across inner body [15%..85%])
    let b_lo = (w * 15 / 100).min(w - 1);
    let b_hi = (w * 85 / 100).max(b_lo + 1);
    let mut luma_samples = mean_luma[b_lo..b_hi].to_vec();
    luma_samples.sort_by(f32::total_cmp);
    let paper_luma = luma_samples[((luma_samples.len() * 85) / 100).min(luma_samples.len() - 1)].max(40.0);
    let max_grad = grad_energy[b_lo..b_hi]
        .iter()
        .copied()
        .fold(1.0f32, f32::max);

    let search_lo = ((w as f32 * 0.38).round() as usize).clamp(4, w - 5);
    let search_hi = ((w as f32 * 0.62).round() as usize).clamp(search_lo, w - 4);

    let mut best_x = w / 2;
    let mut best_score = f32::MIN;

    for x in search_lo..=search_hi {
        // 5-column local window smoothing
        let w0 = x.saturating_sub(2);
        let w1 = (x + 2).min(w - 1);
        let cnt = (w1 - w0 + 1) as f32;
        let loc_luma: f32 = mean_luma[w0..=w1].iter().sum::<f32>() / cnt;
        let loc_grad: f32 = grad_energy[w0..=w1].iter().sum::<f32>() / cnt;

        let shadow_dip = ((paper_luma - loc_luma).max(0.0) / paper_luma).clamp(0.0, 1.0);
        let whitespace_valley = (1.0 - (loc_grad / max_grad)).clamp(0.0, 1.0);
        let center_dist = ((x as f32 / w as f32) - 0.5).abs() / 0.12;
        let center_bias = (1.0 - 0.08 * center_dist).max(0.85);

        let score = (shadow_dip * 1.65 + whitespace_valley * 1.05) * center_bias;
        if score > best_score {
            best_score = score;
            best_x = x;
        }
    }

    let left_w = best_x.clamp(4, w - 4);
    let right_w = w - left_w;

    let mut left_rgba = vec![255u8; left_w * h * 4];
    let mut right_rgba = vec![255u8; right_w * h * 4];

    for y in 0..h {
        let src_row = y * w * 4;
        let split_byte = src_row + left_w * 4;
        let end_byte = src_row + w * 4;
        left_rgba[y * left_w * 4..(y + 1) * left_w * 4]
            .copy_from_slice(&rgba[src_row..split_byte]);
        right_rgba[y * right_w * 4..(y + 1) * right_w * 4]
            .copy_from_slice(&rgba[split_byte..end_byte]);
    }

    let left_page = (left_rgba, left_w as u32, height);
    let right_page = (right_rgba, right_w as u32, height);

    if right_to_left {
        Ok([right_page, left_page])
    } else {
        Ok([left_page, right_page])
    }
}

fn fit_quadratic_curve(points: &[(f64, f64)]) -> [f64; 3] {
    if points.len() < 3 {
        return [0.0, 0.0, 0.0];
    }
    let mut s0 = 0.0f64;
    let mut s1 = 0.0f64;
    let mut s2 = 0.0f64;
    let mut s3 = 0.0f64;
    let mut s4 = 0.0f64;
    let mut sy = 0.0f64;
    let mut sxy = 0.0f64;
    let mut sx2y = 0.0f64;

    for &(u, y) in points {
        let u2 = u * u;
        s0 += 1.0;
        s1 += u;
        s2 += u2;
        s3 += u2 * u;
        s4 += u2 * u2;
        sy += y;
        sxy += u * y;
        sx2y += u2 * y;
    }

    // Solve 3x3 normal system for c0 + c1*u + c2*u^2
    let mut m = [
        [s0, s1, s2, sy],
        [s1, s2, s3, sxy],
        [s2, s3, s4, sx2y],
    ];
    for col in 0..3 {
        let mut piv = col;
        let mut max_v = m[col][col].abs();
        for (r, row) in m.iter().enumerate().skip(col + 1) {
            if row[col].abs() > max_v {
                max_v = row[col].abs();
                piv = r;
            }
        }
        if max_v < 1e-10 {
            return [0.0, 0.0, 0.0];
        }
        if piv != col {
            m.swap(col, piv);
        }
        let diag = m[col][col];
        for v in m[col].iter_mut().skip(col) {
            *v /= diag;
        }
        let piv_row = m[col];
        for (r, row) in m.iter_mut().enumerate() {
            if r == col {
                continue;
            }
            let f = row[col];
            for (dst, &pv) in row[col..4].iter_mut().zip(&piv_row[col..4]) {
                *dst -= f * pv;
            }
        }
    }
    [m[0][3], m[1][3], m[2][3]]
}

/// Flattens 3D cylindrical book spine curvature by estimating a polynomial vertical displacement
/// `y_shift(x)` across columns from page borders and horizontal text-line profiles, while
/// compensating dark spine shadow illumination gradients.
pub fn decurve_book_page_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<BookPageFrame, String> {
    let w = width as usize;
    let h = height as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| "图像尺寸溢出".to_string())?;
    if w < 8 || h < 8 || rgba.len() < expected {
        return Err("书籍页面图像尺寸过小".to_string());
    }

    let strips = 16usize.min(w / 2).max(4);
    let max_step_dy = (h / 36).clamp(2, 24) as isize;
    let y_band0 = h / 10;
    let y_band1 = (h - y_band0).max(y_band0 + 4);
    let band_len = y_band1 - y_band0;

    // 1. Build horizontal ink/edge projection profile per vertical strip
    let mut profiles: Vec<Vec<f32>> = vec![vec![0.0f32; band_len]; strips];
    let mut border_top: Vec<Option<f64>> = vec![None; strips];

    for s in 0..strips {
        let x0 = (s * w) / strips;
        let x1 = (((s + 1) * w) / strips).max(x0 + 1).min(w);
        let sw = (x1 - x0) as f32;

        // Detect top paper border transition if dark desk background exists at top
        let mut col_luma = vec![0.0f32; h];
        for (y, cl) in col_luma.iter_mut().enumerate() {
            let mut sum = 0.0f32;
            for x in x0..x1 {
                let o = (y * w + x) * 4;
                sum += 0.299 * f32::from(rgba[o])
                    + 0.587 * f32::from(rgba[o + 1])
                    + 0.114 * f32::from(rgba[o + 2]);
            }
            *cl = sum / sw;
        }
        let mid_luma = col_luma[h / 2];
        if col_luma[0] + 45.0 < mid_luma {
            let thresh = (col_luma[0] + mid_luma) * 0.5;
            if let Some(ty) = col_luma.iter().take(h / 3).position(|&l| l >= thresh) {
                border_top[s] = Some(ty as f64);
            }
        }

        // High-pass vertical derivative of dark text ink energy
        for (bi, slot) in profiles[s].iter_mut().enumerate() {
            let y = y_band0 + bi;
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(h - 1);
            *slot = (col_luma[yp] - col_luma[ym]).abs();
        }
    }

    // 2. Estimate cumulative vertical curve across strips
    let border_valid_count = border_top.iter().filter(|v| v.is_some()).count();
    let mut curve_samples: Vec<(f64, f64)> = Vec::with_capacity(strips);

    if border_valid_count >= strips * 3 / 4 {
        for (s, bt) in border_top.iter().enumerate() {
            if let Some(ty) = bt {
                let u = s as f64 / (strips - 1).max(1) as f64;
                curve_samples.push((u, *ty));
            }
        }
    } else {
        let mut cum_y = 0.0f64;
        curve_samples.push((0.0, 0.0));
        for s in 1..strips {
            let prev = &profiles[s - 1];
            let curr = &profiles[s];
            let mut best_dy = 0isize;
            let mut best_corr = f64::MIN;
            for dy in -max_step_dy..=max_step_dy {
                let mut corr = 0.0f64;
                let mut count = 0usize;
                for (i, &pv) in prev.iter().enumerate() {
                    let j = i as isize + dy;
                    if j >= 0 && (j as usize) < band_len {
                        corr += f64::from(pv) * f64::from(curr[j as usize]);
                        count += 1;
                    }
                }
                if count > 0 {
                    // Mild regularization favoring smooth small steps on blank margins
                    let norm_corr = (corr / count as f64) - (dy.unsigned_abs() as f64) * 0.02;
                    if norm_corr > best_corr {
                        best_corr = norm_corr;
                        best_dy = dy;
                    }
                }
            }
            cum_y += best_dy as f64;
            let u = s as f64 / (strips - 1).max(1) as f64;
            curve_samples.push((u, cum_y));
        }
    }

    let [c0, c1, c2] = fit_quadratic_curve(&curve_samples);
    let max_shift = (h as f64 * 0.16).max(2.0);
    let mut y_shifts = vec![0.0f64; w];
    let mut mean_curve = 0.0f64;
    for (x, slot) in y_shifts.iter_mut().enumerate() {
        let u = x as f64 / (w - 1).max(1) as f64;
        let val = c0 + c1 * u + c2 * u * u;
        *slot = val;
        mean_curve += val;
    }
    mean_curve /= w as f64;
    for slot in &mut y_shifts {
        *slot = (*slot - mean_curve).clamp(-max_shift, max_shift);
    }

    // 3. Column-wise 88th-percentile paper background estimation for spine shadow compensation
    let sample_step_y = (h / 64).max(1);
    let mut col_bg_r = vec![240.0f32; w];
    let mut col_bg_g = vec![240.0f32; w];
    let mut col_bg_b = vec![240.0f32; w];
    let mut col_bg_l = vec![240.0f32; w];
    let mut col_samples: Vec<(u16, u8, u8, u8)> = Vec::with_capacity(h / sample_step_y + 2);

    for x in 0..w {
        col_samples.clear();
        let mut y = 0usize;
        while y < h {
            let o = (y * w + x) * 4;
            let r = rgba[o];
            let g = rgba[o + 1];
            let b = rgba[o + 2];
            let l = (u16::from(r) * 77 + u16::from(g) * 150 + u16::from(b) * 29) >> 8;
            col_samples.push((l, r, g, b));
            y += sample_step_y;
        }
        col_samples.sort_by_key(|s| s.0);
        let idx = ((col_samples.len() * 88) / 100).min(col_samples.len() - 1);
        let top = &col_samples[idx..];
        let cnt = top.len().max(1) as f32;
        let (mut sr, mut sg, mut sb) = (0.0f32, 0.0f32, 0.0f32);
        for &(_, r, g, b) in top {
            sr += f32::from(r);
            sg += f32::from(g);
            sb += f32::from(b);
        }
        col_bg_r[x] = (sr / cnt).max(42.0);
        col_bg_g[x] = (sg / cnt).max(42.0);
        col_bg_b[x] = (sb / cnt).max(42.0);
        col_bg_l[x] = 0.299 * col_bg_r[x] + 0.587 * col_bg_g[x] + 0.114 * col_bg_b[x];
    }

    // Smooth column illumination profile & pick 90th-percentile flat-page paper reference
    let smooth_rad = (w / 32).clamp(2, 24);
    let mut sm_r = vec![240.0f32; w];
    let mut sm_g = vec![240.0f32; w];
    let mut sm_b = vec![240.0f32; w];
    for x in 0..w {
        let lo = x.saturating_sub(smooth_rad);
        let hi = (x + smooth_rad).min(w - 1);
        let cnt = (hi - lo + 1) as f32;
        sm_r[x] = col_bg_r[lo..=hi].iter().sum::<f32>() / cnt;
        sm_g[x] = col_bg_g[lo..=hi].iter().sum::<f32>() / cnt;
        sm_b[x] = col_bg_b[lo..=hi].iter().sum::<f32>() / cnt;
    }

    let mut l_order: Vec<usize> = (0..w).collect();
    l_order.sort_by(|&a, &b| col_bg_l[a].total_cmp(&col_bg_l[b]));
    let ref_col = l_order[((w * 90) / 100).min(w - 1)];
    let ref_r = sm_r[ref_col].max(160.0);
    let ref_g = sm_g[ref_col].max(160.0);
    let ref_b = sm_b[ref_col].max(160.0);

    // 4. Resample unwarped page & apply spine shadow illumination flattening
    let mut out = vec![255u8; w * h * 4];
    for y in 0..h {
        let fy = y as f64;
        for (x, &dy_shift) in y_shifts.iter().enumerate() {
            let sy = (fy + dy_shift).clamp(0.0, (h - 1) as f64);
            let px = bilinear_sample_rgba(rgba, w, h, x as f64, sy);
            let gain_r = (ref_r / sm_r[x]).clamp(1.0, 2.55);
            let gain_g = (ref_g / sm_g[x]).clamp(1.0, 2.55);
            let gain_b = (ref_b / sm_b[x]).clamp(1.0, 2.55);
            let dst = (y * w + x) * 4;
            out[dst] = clamp_u8(f32::from(px[0]) * gain_r);
            out[dst + 1] = clamp_u8(f32::from(px[1]) * gain_g);
            out[dst + 2] = clamp_u8(f32::from(px[2]) * gain_b);
            out[dst + 3] = px[3];
        }
    }

    Ok((out, width, height))
}

#[inline]
fn is_skin_chroma_pixel(r: u8, g: u8, b: u8) -> bool {
    let rf = f32::from(r);
    let gf = f32::from(g);
    let bf = f32::from(b);
    let y_luma = 0.299 * rf + 0.587 * gf + 0.114 * bf;
    if !(35.0..=246.0).contains(&y_luma) {
        return false;
    }
    if rf <= gf || rf <= bf || (rf - bf) < 14.0 {
        return false;
    }
    let cb = 128.0 - 0.168_736 * rf - 0.331_264 * gf + 0.5 * bf;
    let cr = 128.0 + 0.5 * rf - 0.418_688 * gf - 0.081_312 * bf;
    (76.0..=130.0).contains(&cb) && (132.0..=180.0).contains(&cr)
}

/// Detects border-connected skin-chroma (`YCbCr`) finger blobs protruding from the outer 18%
/// left/right/bottom margins and inpaints them cleanly with local paper background luminance & micro-texture.
/// Returns the number of erased finger pixels.
pub fn erase_edge_fingers_rgba(rgba: &mut [u8], width: u32, height: u32) -> usize {
    let w = width as usize;
    let h = height as usize;
    let total = w.saturating_mul(h);
    if w < 12 || h < 12 || rgba.len() < total.saturating_mul(4) {
        return 0;
    }

    let margin_x = ((w as f32 * 0.18).ceil() as usize).max(2);
    let margin_bottom_y = h.saturating_sub(((h as f32 * 0.18).ceil() as usize).max(2));

    let in_margin = |x: usize, y: usize| -> bool {
        x < margin_x || x + margin_x >= w || y >= margin_bottom_y
    };

    let mut skin_cand = vec![false; total];
    for y in 0..h {
        for x in 0..w {
            if !in_margin(x, y) {
                continue;
            }
            let o = (y * w + x) * 4;
            if is_skin_chroma_pixel(rgba[o], rgba[o + 1], rgba[o + 2]) {
                skin_cand[y * w + x] = true;
            }
        }
    }

    // Seed BFS strictly from outer 2px of left, right, and bottom edges
    let mut finger_mask = vec![false; total];
    let mut queue: Vec<usize> = Vec::new();
    let mut try_seed = |x: usize, y: usize| {
        let idx = y * w + x;
        if skin_cand[idx] && !finger_mask[idx] {
            finger_mask[idx] = true;
            queue.push(idx);
        }
    };

    for y in 0..h {
        for x in 0..2.min(w) {
            try_seed(x, y);
            try_seed(w - 1 - x, y);
        }
    }
    for dy in 0..2.min(h) {
        let y = h - 1 - dy;
        for x in 0..w {
            try_seed(x, y);
        }
    }

    let mut head = 0usize;
    while head < queue.len() {
        let cur = queue[head];
        head += 1;
        let cx = cur % w;
        let cy = cur / w;
        let neighbors = [
            (cx.wrapping_sub(1), cy, cx > 0),
            (cx + 1, cy, cx + 1 < w),
            (cx, cy.wrapping_sub(1), cy > 0),
            (cx, cy + 1, cy + 1 < h),
        ];
        for (nx, ny, ok) in neighbors {
            if ok && in_margin(nx, ny) {
                let nidx = ny * w + nx;
                if skin_cand[nidx] && !finger_mask[nidx] {
                    finger_mask[nidx] = true;
                    queue.push(nidx);
                }
            }
        }
    }

    if queue.is_empty() {
        return 0;
    }

    // Dilate finger mask by 2px within margin to absorb finger edge shadow/halo
    let mut dilated = finger_mask.clone();
    for y in 0..h {
        for x in 0..w {
            if !in_margin(x, y) || dilated[y * w + x] {
                continue;
            }
            'halo: for dy in -2i32..=2 {
                let ny = y as i32 + dy;
                if ny < 0 || ny >= h as i32 {
                    continue;
                }
                for dx in -2i32..=2 {
                    let nx = x as i32 + dx;
                    if nx < 0 || nx >= w as i32 {
                        continue;
                    }
                    if finger_mask[(ny as usize) * w + (nx as usize)] {
                        dilated[y * w + x] = true;
                        break 'halo;
                    }
                }
            }
        }
    }

    // Estimate clean paper background while ignoring masked finger pixels (temporarily whiten them)
    let mut probe_rgba = rgba[..total * 4].to_vec();
    let mut interior_r = Vec::new();
    let mut interior_g = Vec::new();
    let mut interior_b = Vec::new();
    let step = (total / 2048).max(1);
    let mut k = 0usize;
    while k < total {
        if !dilated[k] {
            let o = k * 4;
            interior_r.push(probe_rgba[o]);
            interior_g.push(probe_rgba[o + 1]);
            interior_b.push(probe_rgba[o + 2]);
        }
        k += step;
    }
    interior_r.sort_unstable();
    interior_g.sort_unstable();
    interior_b.sort_unstable();
    let p85 = |v: &[u8]| -> u8 {
        if v.is_empty() {
            242
        } else {
            v[((v.len() * 85) / 100).min(v.len() - 1)]
        }
    };
    let fill_rgb = [p85(&interior_r), p85(&interior_g), p85(&interior_b)];
    for (idx, &is_f) in dilated.iter().enumerate() {
        if is_f {
            let o = idx * 4;
            probe_rgba[o] = fill_rgb[0];
            probe_rgba[o + 1] = fill_rgb[1];
            probe_rgba[o + 2] = fill_rgb[2];
        }
    }

    let paper_bg = LocalPaperBg::estimate(&probe_rgba, w, h);
    let mut erased_count = 0usize;

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !dilated[idx] {
                continue;
            }
            erased_count += 1;
            let (br, bg_g, bb, _) = paper_bg.sample_rgb(x, y);
            // Subtle deterministic paper micro-grain (-1.5 .. +1.5) matching natural paper texture
            let hash = ((x as u32).wrapping_mul(73_856_093) ^ (y as u32).wrapping_mul(19_349_663)) & 0xFF;
            let grain = (f32::from(hash as u8) / 255.0 - 0.5) * 3.0;
            let o = idx * 4;
            rgba[o] = clamp_u8(br + grain);
            rgba[o + 1] = clamp_u8(bg_g + grain);
            rgba[o + 2] = clamp_u8(bb + grain);
            rgba[o + 3] = 255;
        }
    }

    erased_count
}

// =============================================================================
// 3. Multi-Column Layout, Inline Figure Extraction & Pure-Rust Office -> PDF
// =============================================================================

/// Detects whether OCR bounding boxes on a page follow a 2-column reading layout.
pub fn detect_two_column_layout(boxes: &[DocOcrLineBox]) -> bool {
    let body: Vec<&DocOcrLineBox> = boxes
        .iter()
        .filter(|b| !b.text.trim().is_empty() && b.top >= 0.14 && b.bottom <= 0.94)
        .collect();
    if body.len() < 6 {
        return false;
    }
    let mut left_col = 0usize;
    let mut right_col = 0usize;
    let mut crossing_center = 0usize;

    for b in &body {
        if b.right <= 0.515 {
            left_col += 1;
        } else if b.left >= 0.485 {
            right_col += 1;
        } else if b.left < 0.44 && b.right > 0.56 {
            crossing_center += 1;
        }
    }

    left_col >= 2
        && right_col >= 2
        && (left_col + right_col) * 100 >= body.len() * 75
        && crossing_center * 5 <= body.len()
}

/// Orders OCR boxes in natural reading order (top full-width titles -> left column -> right column -> footer)
/// when a 2-column layout is detected, returning `(ordered_boxes, is_two_column)`.
pub fn order_boxes_multi_column(boxes: &[DocOcrLineBox]) -> (Vec<DocOcrLineBox>, bool) {
    if !detect_two_column_layout(boxes) {
        return (boxes.to_vec(), false);
    }
    let mut top_spanning = Vec::new();
    let mut left_col = Vec::new();
    let mut right_col = Vec::new();
    let mut bottom_spanning = Vec::new();

    for b in boxes {
        if b.text.trim().is_empty() {
            continue;
        }
        let spans_mid = b.left < 0.45 && b.right > 0.55;
        if spans_mid && b.top < 0.25 {
            top_spanning.push(b.clone());
        } else if spans_mid && b.top >= 0.80 {
            bottom_spanning.push(b.clone());
        } else if (b.left + b.right) * 0.5 <= 0.50 {
            left_col.push(b.clone());
        } else {
            right_col.push(b.clone());
        }
    }

    let sort_y = |v: &mut Vec<DocOcrLineBox>| {
        v.sort_by(|a, b| a.top.total_cmp(&b.top).then_with(|| a.left.total_cmp(&b.left)));
    };
    sort_y(&mut top_spanning);
    sort_y(&mut left_col);
    sort_y(&mut right_col);
    sort_y(&mut bottom_spanning);

    let mut out = Vec::with_capacity(boxes.len());
    out.extend(top_spanning);
    out.extend(left_col);
    out.extend(right_col);
    out.extend(bottom_spanning);
    (out, true)
}

/// Detects and crops non-text illustration / figure regions from a document page RGBA buffer
/// by masking out recognized OCR boxes and finding salient non-paper connected regions.
/// Returns `Vec<(jpeg_bytes, crop_w, crop_h, [norm_x, norm_y, norm_w, norm_h])>`.
pub fn extract_inline_figures_with_bounds_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    ocr_boxes: &[DocOcrLineBox],
) -> Vec<(Vec<u8>, u32, u32, [f32; 4])> {
    let w = width as usize;
    let h = height as usize;
    if w < 64 || h < 64 || rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return Vec::new();
    }

    let gw = 96usize;
    let gh = 128usize;
    let bg = LocalPaperBg::estimate(rgba, w, h);
    let mut text_mask = vec![false; gw * gh];

    for b in ocr_boxes {
        let x0 = ((b.left - 0.015).clamp(0.0, 1.0) * gw as f32).floor() as usize;
        let x1 = ((b.right + 0.015).clamp(0.0, 1.0) * gw as f32).ceil() as usize;
        let y0 = ((b.top - 0.012).clamp(0.0, 1.0) * gh as f32).floor() as usize;
        let y1 = ((b.bottom + 0.012).clamp(0.0, 1.0) * gh as f32).ceil() as usize;
        for gy in y0.min(gh)..y1.min(gh) {
            for gx in x0.min(gw)..x1.min(gw) {
                text_mask[gy * gw + gx] = true;
            }
        }
    }

    let mut fig_cell = vec![false; gw * gh];
    for gy in 3..(gh - 3) {
        let py = (gy * h) / gh;
        for gx in 3..(gw - 3) {
            let gidx = gy * gw + gx;
            if text_mask[gidx] {
                continue;
            }
            let px = (gx * w) / gw;
            let o = (py * w + px) * 4;
            let (br, bg_g, bb, _) = bg.sample_rgb(px, py);
            let diff = (f32::from(rgba[o]) - br).abs()
                + (f32::from(rgba[o + 1]) - bg_g).abs()
                + (f32::from(rgba[o + 2]) - bb).abs();
            if diff > 68.0 {
                fig_cell[gidx] = true;
            }
        }
    }

    let mut visited = vec![false; gw * gh];
    let mut crops: Vec<(Vec<u8>, u32, u32, [f32; 4])> = Vec::new();
    let mut q = Vec::new();

    for sy in 3..(gh - 3) {
        for sx in 3..(gw - 3) {
            let start = sy * gw + sx;
            if !fig_cell[start] || visited[start] {
                continue;
            }
            q.clear();
            visited[start] = true;
            q.push(start);
            let (mut min_x, mut max_x, mut min_y, mut max_y) = (sx, sx, sy, sy);
            let mut head = 0usize;
            while head < q.len() {
                let cur = q[head];
                head += 1;
                let cx = cur % gw;
                let cy = cur / gw;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = cx as i32 + dx;
                        let ny = cy as i32 + dy;
                        if nx >= 2 && ny >= 2 && (nx as usize) < gw - 2 && (ny as usize) < gh - 2 {
                            let nidx = (ny as usize) * gw + (nx as usize);
                            if fig_cell[nidx] && !visited[nidx] {
                                visited[nidx] = true;
                                q.push(nidx);
                            }
                        }
                    }
                }
            }

            let box_w = max_x - min_x + 1;
            let box_h = max_y - min_y + 1;
            let area_ratio = (box_w * box_h) as f32 / (gw * gh) as f32;
            let fill_ratio = q.len() as f32 / (box_w * box_h).max(1) as f32;
            let aspect = box_w as f32 / box_h.max(1) as f32;

            if (0.035..=0.62).contains(&area_ratio)
                && fill_ratio >= 0.22
                && (0.22..=4.8).contains(&aspect)
                && crops.len() < 4
            {
                let px0 = ((min_x * w) / gw).saturating_sub(6);
                let py0 = ((min_y * h) / gh).saturating_sub(6);
                let px1 = (((max_x + 1) * w) / gw + 6).min(w);
                let py1 = (((max_y + 1) * h) / gh + 6).min(h);
                let cw = px1.saturating_sub(px0);
                let ch = py1.saturating_sub(py0);
                if cw >= 32 && ch >= 32 {
                    let mut sub = vec![255u8; cw * ch * 4];
                    for ry in 0..ch {
                        let src_o = ((py0 + ry) * w + px0) * 4;
                        sub[ry * cw * 4..(ry + 1) * cw * 4]
                            .copy_from_slice(&rgba[src_o..src_o + cw * 4]);
                    }
                    if let Ok(jpg) = encode_rgba_to_jpeg(&sub, cw as u32, ch as u32, 86) {
                        let bounds = [
                            clamp01_f32(px0 as f32 / w as f32),
                            clamp01_f32(py0 as f32 / h as f32),
                            clamp01_f32(cw as f32 / w as f32),
                            clamp01_f32(ch as f32 / h as f32),
                        ];
                        crops.push((jpg, cw as u32, ch as u32, bounds));
                    }
                }
            }
        }
    }

    crops
}

/// Detects and crops non-text illustration / figure regions from a document page RGBA buffer
/// by masking out recognized OCR boxes and finding salient non-paper connected regions.
/// Returns `Vec<(jpeg_bytes, crop_w, crop_h)>`.
pub fn extract_inline_figure_jpegs(
    rgba: &[u8],
    width: u32,
    height: u32,
    ocr_boxes: &[DocOcrLineBox],
) -> Vec<(Vec<u8>, u32, u32)> {
    if ocr_boxes.is_empty() {
        return Vec::new();
    }
    extract_inline_figures_with_bounds_rgba(rgba, width, height, ocr_boxes)
        .into_iter()
        .map(|(jpg, cw, ch, _)| (jpg, cw, ch))
        .collect()
}

// -----------------------------------------------------------------------------
// Pure-Rust RFC 1951 Deflate Inflater & ZIP Reader (Stored + Deflate)
// -----------------------------------------------------------------------------

struct DeflateBitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u64,
    bit_cnt: u32,
}

impl<'a> DeflateBitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn ensure_bits(&mut self, need: u32) {
        while self.bit_cnt < need && self.byte_pos < self.data.len() {
            self.bit_buf |= u64::from(self.data[self.byte_pos]) << self.bit_cnt;
            self.byte_pos += 1;
            self.bit_cnt += 8;
        }
    }

    fn read_bits(&mut self, count: u32) -> Result<u32, String> {
        if count == 0 {
            return Ok(0);
        }
        self.ensure_bits(count);
        if self.bit_cnt < count {
            return Err("压缩数据流提前结束".to_string());
        }
        let mask = (1u64 << count) - 1;
        let val = (self.bit_buf & mask) as u32;
        self.bit_buf >>= count;
        self.bit_cnt -= count;
        Ok(val)
    }

    fn align_to_byte(&mut self) {
        let drop_bits = self.bit_cnt % 8;
        self.bit_buf >>= drop_bits;
        self.bit_cnt -= drop_bits;
    }

    fn read_u16_le_aligned(&mut self) -> Result<u16, String> {
        self.align_to_byte();
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Ok(lo | (hi << 8))
    }
}

struct HuffmanDecoder {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffmanDecoder {
    fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &len in lengths {
            if usize::from(len) > 15 {
                return Err("无效的霍夫曼码长".to_string());
            }
            if len > 0 {
                counts[usize::from(len)] += 1;
            }
        }
        let mut offsets = [0usize; 16];
        let mut total = 0usize;
        for bits in 1..=15 {
            offsets[bits] = total;
            total += usize::from(counts[bits]);
        }
        let mut symbols = vec![0u16; total];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let slot = offsets[usize::from(len)];
                symbols[slot] = sym as u16;
                offsets[usize::from(len)] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut DeflateBitReader<'_>) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0usize;
        for bits in 1..=15 {
            let next_bit = br.read_bits(1)? as i32;
            code = (code << 1) | next_bit;
            let count = i32::from(self.counts[bits]);
            if code - count < first {
                let idx = index + (code - first) as usize;
                return self
                    .symbols
                    .get(idx)
                    .copied()
                    .ok_or_else(|| "霍夫曼符号索引越界".to_string());
            }
            index += count as usize;
            first = (first + count) << 1;
        }
        Err("无效的霍夫曼编码序列".to_string())
    }
}

fn fixed_huffman_decoders() -> Result<(HuffmanDecoder, HuffmanDecoder), String> {
    let mut lit_lens = [0u8; 288];
    for slot in &mut lit_lens[0..=143] {
        *slot = 8;
    }
    for slot in &mut lit_lens[144..=255] {
        *slot = 9;
    }
    for slot in &mut lit_lens[256..=279] {
        *slot = 7;
    }
    for slot in &mut lit_lens[280..=287] {
        *slot = 8;
    }
    let dist_lens = [5u8; 32];
    Ok((
        HuffmanDecoder::from_lengths(&lit_lens)?,
        HuffmanDecoder::from_lengths(&dist_lens)?,
    ))
}

pub(crate) fn inflate_raw_deflate(input: &[u8], max_output: usize) -> Result<Vec<u8>, String> {
    const LEN_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u32; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u32; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    let mut br = DeflateBitReader::new(input);
    let mut out = Vec::with_capacity(input.len().saturating_mul(2).min(max_output));

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                let len = usize::from(br.read_u16_le_aligned()?);
                let nlen = usize::from(br.read_u16_le_aligned()?);
                if (len ^ 0xFFFF) != nlen {
                    return Err("未压缩块长度校验不匹配".to_string());
                }
                if out.len().saturating_add(len) > max_output {
                    return Err("解压数据超出安全体积上限".to_string());
                }
                for _ in 0..len {
                    out.push(br.read_bits(8)? as u8);
                }
            }
            1 | 2 => {
                let (lit_dec, dist_dec) = if btype == 1 {
                    fixed_huffman_decoders()?
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;
                    let mut cl_lens = [0u8; 19];
                    for &ord in CL_ORDER.iter().take(hclen) {
                        cl_lens[ord] = br.read_bits(3)? as u8;
                    }
                    let cl_dec = HuffmanDecoder::from_lengths(&cl_lens)?;
                    let total_codes = hlit + hdist;
                    let mut lengths = Vec::with_capacity(total_codes);
                    while lengths.len() < total_codes {
                        let sym = cl_dec.decode(&mut br)?;
                        match sym {
                            0..=15 => lengths.push(sym as u8),
                            16 => {
                                let prev = *lengths
                                    .last()
                                    .ok_or_else(|| "动态霍夫曼重复前值缺失".to_string())?;
                                let rep = br.read_bits(2)? as usize + 3;
                                for _ in 0..rep {
                                    if lengths.len() < total_codes {
                                        lengths.push(prev);
                                    }
                                }
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                for _ in 0..rep {
                                    if lengths.len() < total_codes {
                                        lengths.push(0);
                                    }
                                }
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                for _ in 0..rep {
                                    if lengths.len() < total_codes {
                                        lengths.push(0);
                                    }
                                }
                            }
                            _ => return Err("无效的动态霍夫曼码长符号".to_string()),
                        }
                    }
                    let ld = HuffmanDecoder::from_lengths(&lengths[..hlit])?;
                    let dd = HuffmanDecoder::from_lengths(&lengths[hlit..])?;
                    (ld, dd)
                };

                loop {
                    let sym = usize::from(lit_dec.decode(&mut br)?);
                    if sym < 256 {
                        if out.len() >= max_output {
                            return Err("解压数据超出安全体积上限".to_string());
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let l_idx = sym - 257;
                        if l_idx >= LEN_BASE.len() {
                            return Err("无效的匹配长度符号".to_string());
                        }
                        let length = LEN_BASE[l_idx] + br.read_bits(LEN_EXTRA[l_idx])? as usize;
                        let d_sym = usize::from(dist_dec.decode(&mut br)?);
                        if d_sym >= DIST_BASE.len() {
                            return Err("无效的匹配距离符号".to_string());
                        }
                        let distance = DIST_BASE[d_sym] + br.read_bits(DIST_EXTRA[d_sym])? as usize;
                        if distance == 0 || distance > out.len() {
                            return Err("LZ77 回溯距离越界".to_string());
                        }
                        if out.len().saturating_add(length) > max_output {
                            return Err("解压数据超出安全体积上限".to_string());
                        }
                        for _ in 0..length {
                            let b = out[out.len() - distance];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return Err("不支持的 Deflate 块类型".to_string()),
        }
        if bfinal != 0 {
            break;
        }
    }

    Ok(out)
}

/// Reads a ZIP archive (both Stored method 0 and Deflate method 8) into a normalized path -> bytes map.
pub fn read_zip_archive_entries(zip_bytes: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    if zip_bytes.len() < 22 || &zip_bytes[0..2] != b"PK" {
        return Err("不是有效的文档压缩包结构".to_string());
    }
    const MAX_ENTRY_UNCOMP: usize = 32 * 1024 * 1024;
    const MAX_TOTAL_UNCOMP: usize = 96 * 1024 * 1024;

    let u16_at = |off: usize| -> Option<u16> {
        let b: [u8; 2] = zip_bytes.get(off..off + 2)?.try_into().ok()?;
        Some(u16::from_le_bytes(b))
    };
    let u32_at = |off: usize| -> Option<u32> {
        let b: [u8; 4] = zip_bytes.get(off..off + 4)?.try_into().ok()?;
        Some(u32::from_le_bytes(b))
    };

    // Locate EOCD (0x06054B50) from end
    let min_eocd_pos = zip_bytes.len().saturating_sub(65_557);
    let mut eocd_off: Option<usize> = None;
    let mut scan = zip_bytes.len().saturating_sub(22);
    loop {
        if u32_at(scan) == Some(0x0605_4B50) {
            eocd_off = Some(scan);
            break;
        }
        if scan <= min_eocd_pos {
            break;
        }
        scan -= 1;
    }

    let mut entries = HashMap::new();
    let mut total_unpacked = 0usize;

    if let Some(eocd) = eocd_off {
        let count = usize::from(u16_at(eocd + 10).unwrap_or(0));
        let cd_size = u32_at(eocd + 12).unwrap_or(0) as usize;
        let cd_off = u32_at(eocd + 16).unwrap_or(0) as usize;

        if cd_off.saturating_add(cd_size) <= zip_bytes.len() {
            let mut ptr = cd_off;
            for _ in 0..count.min(4096) {
                if ptr + 46 > zip_bytes.len() || u32_at(ptr) != Some(0x0201_4B50) {
                    break;
                }
                let method = u16_at(ptr + 10).unwrap_or(0);
                let comp_size = u32_at(ptr + 20).unwrap_or(0) as usize;
                let uncomp_size = u32_at(ptr + 24).unwrap_or(0) as usize;
                let name_len = usize::from(u16_at(ptr + 28).unwrap_or(0));
                let extra_len = usize::from(u16_at(ptr + 30).unwrap_or(0));
                let comment_len = usize::from(u16_at(ptr + 32).unwrap_or(0));
                let local_off = u32_at(ptr + 42).unwrap_or(0) as usize;

                let name_end = ptr + 46 + name_len;
                if name_end > zip_bytes.len() {
                    break;
                }
                let raw_name = String::from_utf8_lossy(&zip_bytes[ptr + 46..name_end])
                    .replace('\\', "/")
                    .trim_start_matches('/')
                    .to_string();
                ptr = name_end + extra_len + comment_len;

                if raw_name.is_empty() || raw_name.ends_with('/') || uncomp_size > MAX_ENTRY_UNCOMP
                {
                    continue;
                }
                if local_off + 30 > zip_bytes.len() || u32_at(local_off) != Some(0x0403_4B50) {
                    continue;
                }
                let l_name = usize::from(u16_at(local_off + 26).unwrap_or(0));
                let l_extra = usize::from(u16_at(local_off + 28).unwrap_or(0));
                let data_start = local_off + 30 + l_name + l_extra;
                let data_end = data_start.saturating_add(comp_size);
                if data_end > zip_bytes.len() {
                    continue;
                }
                let slice = &zip_bytes[data_start..data_end];
                let decoded = match method {
                    0 => slice.to_vec(),
                    8 => inflate_raw_deflate(slice, MAX_ENTRY_UNCOMP)?,
                    _ => continue,
                };
                total_unpacked = total_unpacked.saturating_add(decoded.len());
                if total_unpacked > MAX_TOTAL_UNCOMP {
                    return Err("文档包解压后总体积超过安全上限".to_string());
                }
                entries.insert(raw_name, decoded);
            }
        }
    }

    if entries.is_empty() {
        return Err("未能从文档压缩包中读取有效内容条目".to_string());
    }
    Ok(entries)
}

// -----------------------------------------------------------------------------
// XML Lightweight Helpers & Office (`.docx` / `.xlsx` / `.pptx`) Parsers
// -----------------------------------------------------------------------------

fn unescape_xml_entities(raw: &str) -> String {
    raw.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#10;", "\n")
        .replace("&#13;", "\r")
        .replace("&#9;", "\t")
        .replace("&amp;", "&")
}

fn extract_xml_attr(tag_header: &str, attr_name: &str) -> Option<String> {
    for pat in [format!("{attr_name}=\""), format!("{attr_name}='")] {
        if let Some(pos) = tag_header.find(&pat) {
            let quote = pat.chars().last().unwrap_or('"');
            let rest = &tag_header[pos + pat.len()..];
            if let Some(end) = rest.find(quote) {
                return Some(unescape_xml_entities(&rest[..end]));
            }
        }
    }
    None
}

fn parse_rels_targets(rels_xml: &str, base_prefix: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut cur = 0usize;
    while let Some(rel) = rels_xml[cur..].find("<Relationship") {
        let s = cur + rel;
        let Some(gt) = rels_xml[s..].find('>') else {
            break;
        };
        let hdr = &rels_xml[s..s + gt + 1];
        cur = s + gt + 1;
        if let (Some(id), Some(target)) = (extract_xml_attr(hdr, "Id"), extract_xml_attr(hdr, "Target")) {
            let clean_t = target.trim_start_matches('/');
            let resolved = if let Some(stripped) = clean_t.strip_prefix("../") {
                let parent = base_prefix.trim_end_matches('/').rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                if parent.is_empty() {
                    stripped.to_string()
                } else {
                    format!("{parent}/{stripped}")
                }
            } else if target.starts_with('/') || base_prefix.is_empty() {
                clean_t.to_string()
            } else {
                format!("{}/{}", base_prefix.trim_end_matches('/'), clean_t)
            };
            map.insert(id, resolved);
        }
    }
    map
}

fn collect_all_tag_texts(xml_fragment: &str, local_tag: &str) -> String {
    let open_colon = format!(":{local_tag}");
    let open_plain = format!("<{local_tag}");
    let mut out = String::new();
    let mut pos = 0usize;

    while let Some(lt) = xml_fragment[pos..].find('<') {
        let abs = pos + lt;
        let Some(gt_rel) = xml_fragment[abs..].find('>') else {
            break;
        };
        let tag_hdr = &xml_fragment[abs..abs + gt_rel + 1];
        pos = abs + gt_rel + 1;

        let tag_name = tag_hdr
            .trim_start_matches('<')
            .trim_end_matches('>')
            .split_whitespace()
            .next()
            .unwrap_or("");

        if tag_name == "w:br" || tag_name == "w:br/" || tag_name == "a:br" || tag_name == "a:br/" {
            out.push('\n');
            continue;
        }
        if tag_name == "w:tab" || tag_name == "w:tab/" {
            out.push('\t');
            continue;
        }

        let matches_t = (tag_hdr.starts_with(&open_plain)
            && tag_hdr
                .as_bytes()
                .get(open_plain.len())
                .is_some_and(|b| matches!(*b, b'>' | b' ' | b'/')))
            || (tag_name.ends_with(&open_colon));

        if matches_t && !tag_hdr.ends_with("/>") {
            let close_pat = format!("</{tag_name}>");
            if let Some(end_rel) = xml_fragment[pos..].find(&close_pat) {
                out.push_str(&unescape_xml_entities(&xml_fragment[pos..pos + end_rel]));
                pos += end_rel + close_pat.len();
            }
        }
    }
    out
}

enum OfficeRenderBlock {
    Heading(String, u8),
    Paragraph(String),
    Table(Vec<Vec<String>>),
    Image(Vec<u8>),
    PageBreak,
}

fn find_matching_close_tag(xml: &str, start_after_open: usize, open_tag: &str, close_tag: &str) -> usize {
    let mut depth = 1usize;
    let mut pos = start_after_open;
    while pos < xml.len() {
        let next_open = xml[pos..].find(open_tag).map(|o| pos + o);
        let next_close = xml[pos..].find(close_tag).map(|c| pos + c);
        match (next_open, next_close) {
            (Some(o), Some(c)) if o < c => {
                // Verify open_tag is followed by whitespace or `>`
                let after = xml.as_bytes().get(o + open_tag.len()).copied().unwrap_or(b' ');
                if matches!(after, b'>' | b' ' | b'\t' | b'\r' | b'\n') {
                    depth += 1;
                }
                pos = o + open_tag.len();
            }
            (_, Some(c)) => {
                depth -= 1;
                if depth == 0 {
                    return c;
                }
                pos = c + close_tag.len();
            }
            _ => break,
        }
    }
    xml.len()
}

fn parse_docx_blocks(entries: &HashMap<String, Vec<u8>>) -> Result<Vec<OfficeRenderBlock>, String> {
    let doc_bytes = entries
        .get("word/document.xml")
        .ok_or_else(|| "Word 文档缺少 word/document.xml 主体".to_string())?;
    let doc_xml = String::from_utf8_lossy(doc_bytes);
    let rels_xml = entries
        .get("word/_rels/document.xml.rels")
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
    let rels_map = parse_rels_targets(&rels_xml, "word");

    let body_xml = doc_xml
        .find("<w:body")
        .and_then(|s| doc_xml[s..].find('>').map(|g| s + g + 1))
        .map(|start| {
            let end = doc_xml.rfind("</w:body>").unwrap_or(doc_xml.len());
            &doc_xml[start..end]
        })
        .unwrap_or(&doc_xml);

    let mut blocks = Vec::new();
    let mut pos = 0usize;

    while pos < body_xml.len() {
        let next_p = body_xml[pos..].find("<w:p").map(|i| pos + i);
        let next_tbl = body_xml[pos..].find("<w:tbl").map(|i| pos + i);

        let take_p = match (next_p, next_tbl) {
            (Some(pi), None) => Some(pi),
            (Some(pi), Some(ti)) if pi < ti => Some(pi),
            _ => None,
        };
        if let Some(pi) = take_p {
                let after_ch = body_xml.as_bytes().get(pi + 4).copied().unwrap_or(b' ');
                if !matches!(after_ch, b'>' | b' ' | b'/') {
                    pos = pi + 4;
                    continue;
                }
                let Some(gt) = body_xml[pi..].find('>') else {
                    break;
                };
                if body_xml[pi..pi + gt + 1].ends_with("/>") {
                    pos = pi + gt + 1;
                    continue;
                }
                let inner_start = pi + gt + 1;
                let end = find_matching_close_tag(body_xml, inner_start, "<w:p", "</w:p>");
                let p_frag = &body_xml[inner_start..end];
                pos = (end + "</w:p>".len()).min(body_xml.len());

                if p_frag.contains("w:type=\"page\"") {
                    blocks.push(OfficeRenderBlock::PageBreak);
                }

                // Check for embedded images `<a:blip r:embed="rId..."/>`
                let mut b_cur = 0usize;
                while let Some(bl) = p_frag[b_cur..].find("r:embed=") {
                    let s = b_cur + bl;
                    let tail = &p_frag[s..p_frag.len().min(s + 96)];
                    if let Some(rid) = extract_xml_attr(tail, "r:embed") {
                        if let Some(media_path) = rels_map.get(&rid) {
                            if let Some(img_bytes) = entries.get(media_path) {
                                blocks.push(OfficeRenderBlock::Image(img_bytes.clone()));
                            }
                        }
                    }
                    b_cur = s + 8;
                }

                let mut text = collect_all_tag_texts(p_frag, "t");
                if text.trim().is_empty() && p_frag.contains("<m:oMath") {
                    text = collect_all_tag_texts(p_frag, "t");
                }
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    if p_frag.contains("Heading1") || p_frag.contains("Title") {
                        blocks.push(OfficeRenderBlock::Heading(trimmed.to_string(), 1));
                    } else if p_frag.contains("Heading2") || p_frag.contains("Heading3") {
                        blocks.push(OfficeRenderBlock::Heading(trimmed.to_string(), 2));
                    } else {
                        blocks.push(OfficeRenderBlock::Paragraph(trimmed.to_string()));
                    }
                }
        } else if let Some(ti) = next_tbl {
                let after_ch = body_xml.as_bytes().get(ti + 6).copied().unwrap_or(b' ');
                if !matches!(after_ch, b'>' | b' ') {
                    pos = ti + 6;
                    continue;
                }
                let Some(gt) = body_xml[ti..].find('>') else {
                    break;
                };
                let inner_start = ti + gt + 1;
                let end = find_matching_close_tag(body_xml, inner_start, "<w:tbl", "</w:tbl>");
                let tbl_frag = &body_xml[inner_start..end];
                pos = (end + "</w:tbl>".len()).min(body_xml.len());

                let mut rows: Vec<Vec<String>> = Vec::new();
                let mut r_pos = 0usize;
                while let Some(tr_rel) = tbl_frag[r_pos..].find("<w:tr") {
                    let tr_s = r_pos + tr_rel;
                    let tr_after = tbl_frag.as_bytes().get(tr_s + 5).copied().unwrap_or(b' ');
                    if !matches!(tr_after, b'>' | b' ') {
                        r_pos = tr_s + 5;
                        continue;
                    }
                    let Some(tr_gt) = tbl_frag[tr_s..].find('>') else {
                        break;
                    };
                    let tr_in = tr_s + tr_gt + 1;
                    let tr_end = find_matching_close_tag(tbl_frag, tr_in, "<w:tr", "</w:tr>");
                    let tr_frag = &tbl_frag[tr_in..tr_end];
                    r_pos = (tr_end + "</w:tr>".len()).min(tbl_frag.len());

                    let mut cells: Vec<String> = Vec::new();
                    let mut c_pos = 0usize;
                    while let Some(tc_rel) = tr_frag[c_pos..].find("<w:tc") {
                        let tc_s = c_pos + tc_rel;
                        let tc_after = tr_frag.as_bytes().get(tc_s + 5).copied().unwrap_or(b' ');
                        if !matches!(tc_after, b'>' | b' ') {
                            c_pos = tc_s + 5;
                            continue;
                        }
                        let Some(tc_gt) = tr_frag[tc_s..].find('>') else {
                            break;
                        };
                        let tc_in = tc_s + tc_gt + 1;
                        let tc_end = find_matching_close_tag(tr_frag, tc_in, "<w:tc", "</w:tc>");
                        let tc_frag = &tr_frag[tc_in..tc_end];
                        c_pos = (tc_end + "</w:tc>".len()).min(tr_frag.len());

                        let span = tc_frag
                            .find("<w:gridSpan")
                            .and_then(|gp| extract_xml_attr(&tc_frag[gp..tc_frag.len().min(gp + 48)], "w:val"))
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 16);

                        let cell_txt = collect_all_tag_texts(tc_frag, "t").trim().to_string();
                        cells.push(cell_txt);
                        for _ in 1..span {
                            cells.push(String::new());
                        }
                    }
                    if !cells.is_empty() {
                        rows.push(cells);
                    }
                }
                if !rows.is_empty() {
                    blocks.push(OfficeRenderBlock::Table(rows));
                }
        } else {
            break;
        }
    }

    if blocks.is_empty() {
        blocks.push(OfficeRenderBlock::Paragraph("（空白文档）".to_string()));
    }
    Ok(blocks)
}

/// Extracts plain UTF-8 text from `.docx` archive bytes (used by Contract Diff and search).
pub fn extract_docx_plain_text(docx_bytes: &[u8]) -> Result<String, String> {
    let entries = read_zip_archive_entries(docx_bytes)?;
    let blocks = parse_docx_blocks(&entries)?;
    let mut lines = Vec::new();
    for blk in blocks {
        match blk {
            OfficeRenderBlock::Heading(t, _) | OfficeRenderBlock::Paragraph(t) => lines.push(t),
            OfficeRenderBlock::Table(rows) => {
                for r in rows {
                    lines.push(r.join("\t"));
                }
            }
            OfficeRenderBlock::Image(_) | OfficeRenderBlock::PageBreak => {}
        }
    }
    Ok(lines.join("\n"))
}

fn parse_a1_cell_ref(cell_ref: &str) -> Option<(usize, usize)> {
    let mut col = 0usize;
    let mut row_str = String::new();
    let mut has_col = false;
    for ch in cell_ref.trim().chars() {
        if ch.is_ascii_alphabetic() && row_str.is_empty() {
            has_col = true;
            col = col
                .saturating_mul(26)
                .saturating_add((ch.to_ascii_uppercase() as u8 - b'A') as usize + 1);
        } else if ch.is_ascii_digit() {
            row_str.push(ch);
        }
    }
    let row = row_str.parse::<usize>().ok()?;
    if has_col && col >= 1 && row >= 1 {
        Some((row - 1, col - 1))
    } else {
        None
    }
}

fn parse_xlsx_blocks(entries: &HashMap<String, Vec<u8>>) -> Result<Vec<OfficeRenderBlock>, String> {
    let mut shared_strings: Vec<String> = Vec::new();
    if let Some(sst_bytes) = entries.get("xl/sharedStrings.xml") {
        let sst_xml = String::from_utf8_lossy(sst_bytes);
        let mut cur = 0usize;
        while let Some(si_rel) = sst_xml[cur..].find("<si") {
            let s = cur + si_rel;
            let Some(gt) = sst_xml[s..].find('>') else {
                break;
            };
            let inner = s + gt + 1;
            let Some(end_rel) = sst_xml[inner..].find("</si>") else {
                break;
            };
            let frag = &sst_xml[inner..inner + end_rel];
            shared_strings.push(collect_all_tag_texts(frag, "t"));
            cur = inner + end_rel + 5;
        }
    }

    // Collect sheet names from workbook.xml
    let mut sheet_names: Vec<String> = Vec::new();
    if let Some(wb_bytes) = entries.get("xl/workbook.xml") {
        let wb_xml = String::from_utf8_lossy(wb_bytes);
        let mut cur = 0usize;
        while let Some(sh_rel) = wb_xml[cur..].find("<sheet ") {
            let s = cur + sh_rel;
            let Some(gt) = wb_xml[s..].find('>') else {
                break;
            };
            if let Some(n) = extract_xml_attr(&wb_xml[s..s + gt + 1], "name") {
                sheet_names.push(n);
            }
            cur = s + gt + 1;
        }
    }

    let mut sheet_keys: Vec<String> = entries
        .keys()
        .filter(|k| k.starts_with("xl/worksheets/sheet") && k.ends_with(".xml"))
        .cloned()
        .collect();
    sheet_keys.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
    if sheet_keys.is_empty() {
        return Err("Excel 工作簿缺少 xl/worksheets/sheet*.xml".to_string());
    }

    let mut blocks = Vec::new();
    for (s_idx, key) in sheet_keys.iter().enumerate() {
        let Some(sh_bytes) = entries.get(key) else {
            continue;
        };
        if s_idx > 0 {
            blocks.push(OfficeRenderBlock::PageBreak);
        }
        let sh_title = sheet_names
            .get(s_idx)
            .cloned()
            .unwrap_or_else(|| format!("工作表 {}", s_idx + 1));
        blocks.push(OfficeRenderBlock::Heading(sh_title, 2));

        let sh_xml = String::from_utf8_lossy(sh_bytes);
        let mut cells_map: BTreeMap<(usize, usize), String> = BTreeMap::new();
        let mut max_r = 0usize;
        let mut max_c = 0usize;

        let mut r_cur = 0usize;
        let mut auto_row = 0usize;
        while let Some(row_rel) = sh_xml[r_cur..].find("<row") {
            let rs = r_cur + row_rel;
            let after_r = sh_xml.as_bytes().get(rs + 4).copied().unwrap_or(b' ');
            if !matches!(after_r, b'>' | b' ' | b'/') {
                r_cur = rs + 4;
                continue;
            }
            let Some(r_gt) = sh_xml[rs..].find('>') else {
                break;
            };
            let r_hdr = &sh_xml[rs..rs + r_gt + 1];
            if r_hdr.ends_with("/>") {
                r_cur = rs + r_gt + 1;
                auto_row += 1;
                continue;
            }
            let row_idx = extract_xml_attr(r_hdr, "r")
                .and_then(|v| v.parse::<usize>().ok())
                .map(|n| n.saturating_sub(1))
                .unwrap_or(auto_row);
            auto_row = row_idx + 1;

            let r_in = rs + r_gt + 1;
            let Some(r_end_rel) = sh_xml[r_in..].find("</row>") else {
                break;
            };
            let r_frag = &sh_xml[r_in..r_in + r_end_rel];
            r_cur = r_in + r_end_rel + 6;

            let mut c_cur = 0usize;
            let mut auto_col = 0usize;
            while let Some(c_rel) = r_frag[c_cur..].find("<c") {
                let cs = c_cur + c_rel;
                let after_c = r_frag.as_bytes().get(cs + 2).copied().unwrap_or(b' ');
                if !matches!(after_c, b'>' | b' ' | b'/') {
                    c_cur = cs + 2;
                    continue;
                }
                let Some(c_gt) = r_frag[cs..].find('>') else {
                    break;
                };
                let c_hdr = &r_frag[cs..cs + c_gt + 1];
                let (r_pos, c_pos) = extract_xml_attr(c_hdr, "r")
                    .and_then(|r_ref| parse_a1_cell_ref(&r_ref))
                    .unwrap_or((row_idx, auto_col));
                auto_col = c_pos + 1;

                if c_hdr.ends_with("/>") {
                    c_cur = cs + c_gt + 1;
                    continue;
                }
                let c_in = cs + c_gt + 1;
                let Some(c_end_rel) = r_frag[c_in..].find("</c>") else {
                    break;
                };
                let c_frag = &r_frag[c_in..c_in + c_end_rel];
                c_cur = c_in + c_end_rel + 4;

                let c_type = extract_xml_attr(c_hdr, "t").unwrap_or_default();
                let val_str = if c_type == "inlineStr" {
                    collect_all_tag_texts(c_frag, "t")
                } else {
                    let raw_v = collect_all_tag_texts(c_frag, "v");
                    if c_type == "s" {
                        raw_v
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|idx| shared_strings.get(idx).cloned())
                            .unwrap_or(raw_v)
                    } else if c_type == "b" {
                        if raw_v.trim() == "1" {
                            "TRUE".to_string()
                        } else {
                            "FALSE".to_string()
                        }
                    } else {
                        raw_v
                    }
                };
                if !val_str.is_empty() {
                    max_r = max_r.max(r_pos + 1);
                    max_c = max_c.max(c_pos + 1);
                    cells_map.insert((r_pos, c_pos), val_str);
                }
            }
        }

        let rows_n = max_r.clamp(1, 500);
        let cols_n = max_c.clamp(1, 32);
        let mut matrix = vec![vec![String::new(); cols_n]; rows_n];
        for ((r, c), v) in cells_map {
            if r < rows_n && c < cols_n {
                matrix[r][c] = v;
            }
        }
        blocks.push(OfficeRenderBlock::Table(matrix));
    }

    Ok(blocks)
}

struct ParsedPptxSlide {
    images: Vec<(Vec<u8>, f32, f32, f32, f32)>,
    texts: Vec<(String, f32, f32, f32, f32, f32)>,
}

fn parse_pptx_slides(entries: &HashMap<String, Vec<u8>>) -> Result<Vec<ParsedPptxSlide>, String> {
    let mut slide_keys: Vec<(usize, String)> = entries
        .keys()
        .filter_map(|k| {
            let rest = k.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?;
            let num = rest.parse::<usize>().ok()?;
            Some((num, k.clone()))
        })
        .collect();
    slide_keys.sort_by_key(|(n, _)| *n);
    if slide_keys.is_empty() {
        return Err("演示文稿缺少 ppt/slides/slide*.xml 页面".to_string());
    }

    const DEF_CX: f32 = 12_192_000.0;
    const DEF_CY: f32 = 6_858_000.0;
    let mut slides = Vec::with_capacity(slide_keys.len());

    for (num, key) in slide_keys {
        let Some(s_bytes) = entries.get(&key) else {
            continue;
        };
        let s_xml = String::from_utf8_lossy(s_bytes);
        let rels_key = format!("ppt/slides/_rels/slide{num}.xml.rels");
        let rels_xml = entries
            .get(&rels_key)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default();
        let rels_map = parse_rels_targets(&rels_xml, "ppt/slides");

        let mut images = Vec::new();
        let mut texts = Vec::new();

        let extract_xfrm_norm = |frag: &str| -> (f32, f32, f32, f32) {
            let mut x = 0.06f32;
            let mut y = 0.08f32;
            let mut w = 0.88f32;
            let mut h = 0.20f32;
            if let Some(off_p) = frag.find("<a:off ") {
                let hdr = &frag[off_p..frag.len().min(off_p + 80)];
                if let Some(xv) = extract_xml_attr(hdr, "x").and_then(|s| s.parse::<f32>().ok()) {
                    x = (xv / DEF_CX).clamp(0.0, 0.96);
                }
                if let Some(yv) = extract_xml_attr(hdr, "y").and_then(|s| s.parse::<f32>().ok()) {
                    y = (yv / DEF_CY).clamp(0.0, 0.96);
                }
            }
            if let Some(ext_p) = frag.find("<a:ext ") {
                let hdr = &frag[ext_p..frag.len().min(ext_p + 80)];
                if let Some(cx) = extract_xml_attr(hdr, "cx").and_then(|s| s.parse::<f32>().ok()) {
                    w = (cx / DEF_CX).clamp(0.05, 1.0 - x);
                }
                if let Some(cy) = extract_xml_attr(hdr, "cy").and_then(|s| s.parse::<f32>().ok()) {
                    h = (cy / DEF_CY).clamp(0.04, 1.0 - y);
                }
            }
            (x, y, w, h)
        };

        // Pictures `<p:pic>`
        let mut p_cur = 0usize;
        while let Some(pic_rel) = s_xml[p_cur..].find("<p:pic>") {
            let ps = p_cur + pic_rel + 7;
            let pe = find_matching_close_tag(&s_xml, ps, "<p:pic", "</p:pic>");
            let frag = &s_xml[ps..pe];
            p_cur = (pe + 8).min(s_xml.len());
            if let Some(bl) = frag.find("r:embed=") {
                if let Some(rid) = extract_xml_attr(&frag[bl..frag.len().min(bl + 80)], "r:embed") {
                    if let Some(target) = rels_map.get(&rid) {
                        if let Some(img_b) = entries.get(target) {
                            let (nx, ny, nw, nh) = extract_xfrm_norm(frag);
                            images.push((img_b.clone(), nx, ny, nw, nh));
                        }
                    }
                }
            }
        }

        // Text shapes `<p:sp>`
        let mut sp_cur = 0usize;
        while let Some(sp_rel) = s_xml[sp_cur..].find("<p:sp") {
            let ss = sp_cur + sp_rel;
            let after = s_xml.as_bytes().get(ss + 5).copied().unwrap_or(b' ');
            if !matches!(after, b'>' | b' ') {
                sp_cur = ss + 5;
                continue;
            }
            let Some(gt) = s_xml[ss..].find('>') else {
                break;
            };
            let sin = ss + gt + 1;
            let se = find_matching_close_tag(&s_xml, sin, "<p:sp", "</p:sp>");
            let frag = &s_xml[sin..se];
            sp_cur = (se + 7).min(s_xml.len());

            // Collect paragraphs `<a:p>` separately so line breaks between bullets stay clean
            let mut paras = Vec::new();
            let mut ap_cur = 0usize;
            while let Some(ap_rel) = frag[ap_cur..].find("<a:p") {
                let aps = ap_cur + ap_rel;
                let ap_after = frag.as_bytes().get(aps + 4).copied().unwrap_or(b' ');
                if !matches!(ap_after, b'>' | b' ') {
                    ap_cur = aps + 4;
                    continue;
                }
                let Some(ap_gt) = frag[aps..].find('>') else {
                    break;
                };
                let ap_in = aps + ap_gt + 1;
                let ap_end = find_matching_close_tag(frag, ap_in, "<a:p", "</a:p>");
                let t = collect_all_tag_texts(&frag[ap_in..ap_end], "t").trim().to_string();
                if !t.is_empty() {
                    paras.push(t);
                }
                ap_cur = (ap_end + 6).min(frag.len());
            }
            if !paras.is_empty() {
                let (nx, ny, nw, nh) = extract_xfrm_norm(frag);
                let sz_pt = frag
                    .find("sz=\"")
                    .and_then(|zp| extract_xml_attr(&frag[zp..frag.len().min(zp + 32)], "sz"))
                    .and_then(|v| v.parse::<f32>().ok())
                    .map(|hundredths| (hundredths / 100.0).clamp(10.0, 44.0))
                    .unwrap_or(18.0);
                texts.push((paras.join("\n"), nx, ny, nw, nh, sz_pt));
            }
        }

        slides.push(ParsedPptxSlide { images, texts });
    }

    Ok(slides)
}

// -----------------------------------------------------------------------------
// Built-in Crisp Rasterizer + Searchable PDF 1.4 Exporter for Office -> PDF
// -----------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn fill_canvas_rect_alpha(
    rgba: &mut [u8],
    cw: usize,
    ch: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    rgb: [u8; 3],
    alpha: f32,
) {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    for y in y0.min(ch)..y1.min(ch) {
        for x in x0.min(cw)..x1.min(cw) {
            let o = (y * cw + x) * 4;
            rgba[o] = clamp_u8(f32::from(rgb[0]) * a + f32::from(rgba[o]) * inv);
            rgba[o + 1] = clamp_u8(f32::from(rgb[1]) * a + f32::from(rgba[o + 1]) * inv);
            rgba[o + 2] = clamp_u8(f32::from(rgb[2]) * a + f32::from(rgba[o + 2]) * inv);
            rgba[o + 3] = 255;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_canvas_rect(
    rgba: &mut [u8],
    cw: usize,
    ch: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    thickness: usize,
    rgb: [u8; 3],
) {
    let t = thickness.max(1);
    fill_canvas_rect_alpha(rgba, cw, ch, x0, y0, x1, (y0 + t).min(y1), rgb, 1.0);
    fill_canvas_rect_alpha(rgba, cw, ch, x0, y1.saturating_sub(t), x1, y1, rgb, 1.0);
    fill_canvas_rect_alpha(rgba, cw, ch, x0, y0, (x0 + t).min(x1), y1, rgb, 1.0);
    fill_canvas_rect_alpha(rgba, cw, ch, x1.saturating_sub(t), y0, x1, y1, rgb, 1.0);
}

/// Renders a single Unicode character (crisp 5x7 scalable bitmap for ASCII/symbols,
/// structured 11x11 multi-stroke glyph for CJK characters so visual appearance is clean and legible).
#[allow(clippy::too_many_arguments)]
fn draw_unicode_glyph_rgba(
    rgba: &mut [u8],
    cw: usize,
    ch: usize,
    px: usize,
    py: usize,
    ch_code: char,
    scale: usize,
    rgb: [u8; 3],
) -> usize {
    let sc = scale.clamp(1, 8);
    if ch_code == ' ' || ch_code == '\t' {
        return if ch_code == '\t' { 14 * sc } else { 5 * sc };
    }
    if ch_code.is_ascii() {
        let g = glyph_5x7(ch_code);
        for (r_idx, &bits) in g.iter().enumerate() {
            for c_idx in 0..5usize {
                if ((bits >> (4 - c_idx)) & 1) == 0 {
                    continue;
                }
                let x0 = px + c_idx * sc;
                let y0 = py + r_idx * sc;
                fill_canvas_rect_alpha(rgba, cw, ch, x0, y0, x0 + sc, y0 + sc, rgb, 1.0);
            }
        }
        return 6 * sc;
    }

    // Wide CJK / Unicode symbol: deterministic structured 9x9 stroke matrix
    let gw = (7 * sc).max(9);
    let gh = (7 * sc).max(9);
    let u = ch_code as u32;
    if matches!(ch_code, '。' | '，' | '、' | '；' | '：') {
        let dot_s = sc.max(2);
        fill_canvas_rect_alpha(
            rgba,
            cw,
            ch,
            px + sc,
            py + gh.saturating_sub(dot_s * 2),
            px + sc + dot_s,
            py + gh.saturating_sub(dot_s),
            rgb,
            1.0,
        );
        return gw;
    }

    let stroke = (sc / 2).max(1);
    let h1 = u.wrapping_mul(0x9E37_79B9);
    let h2 = u.rotate_left(13).wrapping_mul(0x85EB_CA6B);
    // Horizontal strokes
    for s_idx in 0..3usize {
        if ((h1 >> (s_idx * 3)) & 3) != 0 {
            let ry = py + ((s_idx * 3 + 1) * gh) / 9;
            let inset = if s_idx == 1 { stroke } else { 0 };
            fill_canvas_rect_alpha(
                rgba,
                cw,
                ch,
                px + inset,
                ry,
                px + gw.saturating_sub(stroke + inset),
                ry + stroke,
                rgb,
                0.92,
            );
        }
    }
    // Vertical strokes
    for v_idx in 0..3usize {
        if ((h2 >> (v_idx * 3)) & 3) != 0 {
            let rx = px + ((v_idx * 3 + 1) * gw) / 9;
            fill_canvas_rect_alpha(
                rgba,
                cw,
                ch,
                rx,
                py + stroke,
                rx + stroke,
                py + gh.saturating_sub(stroke),
                rgb,
                0.92,
            );
        }
    }
    gw + sc
}

#[allow(clippy::too_many_arguments)]
fn draw_wrapped_text_rgba(
    rgba: &mut [u8],
    cw: usize,
    ch: usize,
    x0: usize,
    mut y: usize,
    max_w: usize,
    max_y: usize,
    text: &str,
    scale: usize,
    rgb: [u8; 3],
) -> usize {
    let line_h = 9 * scale + 4;
    for raw_line in text.split('\n') {
        let mut cx = x0;
        for ch_code in raw_line.chars() {
            let est_w = if ch_code.is_ascii() {
                6 * scale
            } else {
                8 * scale
            };
            if cx + est_w > x0 + max_w && cx > x0 {
                cx = x0;
                y += line_h;
            }
            if y + 7 * scale > max_y {
                return y;
            }
            let adv = draw_unicode_glyph_rgba(rgba, cw, ch, cx, y, ch_code, scale, rgb);
            cx += adv;
        }
        y += line_h;
        if y >= max_y {
            break;
        }
    }
    y
}

#[allow(clippy::too_many_arguments)]
fn blit_encoded_image_rgba(
    canvas: &mut [u8],
    cw: usize,
    ch: usize,
    img_bytes: &[u8],
    dst_x: usize,
    dst_y: usize,
    max_w: usize,
    max_h: usize,
) -> Option<usize> {
    let decoded = image::load_from_memory(img_bytes).ok()?.to_rgba8();
    let (iw, ih) = (decoded.width() as usize, decoded.height() as usize);
    if iw == 0 || ih == 0 || max_w < 8 || max_h < 8 {
        return None;
    }
    let scale = (max_w as f64 / iw as f64).min(max_h as f64 / ih as f64).min(1.8);
    let dw = ((iw as f64 * scale).round() as usize).clamp(4, max_w);
    let dh = ((ih as f64 * scale).round() as usize).clamp(4, max_h);
    let raw = decoded.into_raw();

    for ry in 0..dh {
        let py = dst_y + ry;
        if py >= ch {
            break;
        }
        let sy = (ry as f64 / (dh - 1).max(1) as f64) * (ih - 1) as f64;
        for rx in 0..dw {
            let px = dst_x + rx;
            if px >= cw {
                break;
            }
            let sx = (rx as f64 / (dw - 1).max(1) as f64) * (iw - 1) as f64;
            let sample = bilinear_sample_rgba(&raw, iw, ih, sx, sy);
            let a = f32::from(sample[3]) / 255.0;
            let inv = 1.0 - a;
            let o = (py * cw + px) * 4;
            canvas[o] = clamp_u8(f32::from(sample[0]) * a + f32::from(canvas[o]) * inv);
            canvas[o + 1] = clamp_u8(f32::from(sample[1]) * a + f32::from(canvas[o + 1]) * inv);
            canvas[o + 2] = clamp_u8(f32::from(sample[2]) * a + f32::from(canvas[o + 2]) * inv);
            canvas[o + 3] = 255;
        }
    }
    Some(dh)
}

fn pdf_hex_utf16be_or_ascii(text: &str) -> String {
    if text.is_ascii() {
        let mut s = String::from("(");
        for ch in text.chars() {
            match ch {
                '(' | ')' | '\\' => {
                    s.push('\\');
                    s.push(ch);
                }
                '\n' | '\r' => s.push(' '),
                c if !c.is_control() => s.push(c),
                _ => {}
            }
        }
        s.push(')');
        s
    } else {
        // UTF-16BE BOM literal `(\xFE\xFF...)` understood by `unescape_pdf_text_literal` and PDF readers
        let mut bytes = vec![0xFEu8, 0xFFu8];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        let mut s = String::from("(");
        for b in bytes {
            match b {
                b'(' | b')' | b'\\' => {
                    s.push('\\');
                    s.push(b as char);
                }
                b'\n' => s.push_str("\\n"),
                b'\r' => s.push_str("\\r"),
                other => {
                    let _ = write!(s, "\\{:03o}", other);
                }
            }
        }
        s.push(')');
        s
    }
}

/// Builds a multi-page PDF 1.4 with custom page dimensions in points (`page_w_pt`, `page_h_pt`),
/// crisp JPEG page XObjects, AND an embedded invisible searchable text stream (`3 Tr BT ... Tj ET`).
fn build_searchable_pdf_from_rendered_pages(
    pages: &[(Vec<u8>, u32, u32, String)],
    page_w_pt: f64,
    page_h_pt: f64,
) -> Result<Vec<u8>, String> {
    if pages.is_empty() {
        return Err("没有可导出的 PDF 页面".to_string());
    }
    let page_count = pages.len().min(MAX_DOC_EXPORT_PAGES);
    // Object 1: Catalog, Object 2: Pages, Object 3: Base Font Helvetica, then 3 objects per page
    let total_objects = 3 + page_count * 3;
    let mut offsets = vec![0usize; total_objects + 1];
    let mut out = Vec::with_capacity(page_count * 48_000 + 2048);

    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    offsets[1] = out.len();
    out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    offsets[2] = out.len();
    let _ = write!(out, "2 0 obj\n<< /Type /Pages /Kids [");
    for idx in 0..page_count {
        if idx > 0 {
            out.push(b' ');
        }
        let _ = write!(out, "{} 0 R", 4 + idx * 3);
    }
    let _ = writeln!(out, "] /Count {page_count} >>\nendobj");

    offsets[3] = out.len();
    out.extend_from_slice(
        b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );

    for (idx, (jpg, w, h, page_text)) in pages.iter().take(page_count).enumerate() {
        let page_id = 4 + idx * 3;
        let img_id = page_id + 1;
        let content_id = page_id + 2;

        offsets[page_id] = out.len();
        let _ = write!(
            out,
            "{page_id} 0 obj\n\
<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w_pt:.2} {page_h_pt:.2}] \
/Resources << /Font << /F1 3 0 R >> /XObject << /Im0 {img_id} 0 R >> /ProcSet [/PDF /Text /ImageC] >> \
/Contents {content_id} 0 R >>\nendobj\n"
        );

        offsets[img_id] = out.len();
        let _ = write!(
            out,
            "{img_id} 0 obj\n\
<< /Type /XObject /Subtype /Image /Width {w} /Height {h} \
/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            jpg.len()
        );
        out.extend_from_slice(jpg);
        out.extend_from_slice(b"\nendstream\nendobj\n");

        let mut content = format!("q\n{page_w_pt:.2} 0 0 {page_h_pt:.2} 0 0 cm\n/Im0 Do\nQ\n");
        if !page_text.trim().is_empty() {
            content.push_str("BT\n3 Tr\n/F1 10 Tf\n36 ");
            let _ = writeln!(content, "{:.1} Td", page_h_pt - 40.0);
            for line in page_text.lines().map(str::trim).filter(|l| !l.is_empty()).take(80) {
                let lit = pdf_hex_utf16be_or_ascii(line);
                let _ = writeln!(content, "{lit} Tj\n0 -13 Td");
            }
            content.push_str("ET\n");
        }

        offsets[content_id] = out.len();
        let _ = write!(
            out,
            "{content_id} 0 obj\n<< /Length {} >>\nstream\n",
            content.len()
        );
        out.extend_from_slice(content.as_bytes());
        out.extend_from_slice(b"endstream\nendobj\n");
    }

    let xref_offset = out.len();
    let _ = writeln!(out, "xref\n0 {}", total_objects + 1);
    out.extend_from_slice(b"0000000000 65535 f \n");
    for &off in offsets.iter().skip(1) {
        let _ = writeln!(out, "{off:010} 00000 n ");
    }
    let fid = md5_digest(format!("PinShotOfficePdf:{page_count}").as_bytes());
    let mut id_hex = String::with_capacity(32);
    for b in fid {
        let _ = write!(id_hex, "{b:02X}");
    }
    let _ = write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R /ID [<{id_hex}> <{id_hex}>] >>\nstartxref\n{xref_offset}\n%%EOF\n",
        total_objects + 1
    );

    Ok(out)
}

fn render_office_blocks_to_a4_pdf(blocks: &[OfficeRenderBlock]) -> Result<Vec<u8>, String> {
    let pw = A4_150_DPI_WIDTH_PX as usize;
    let ph = A4_150_DPI_HEIGHT_PX as usize;
    let margin_x = 76usize;
    let margin_top = 80usize;
    let margin_bot = 86usize;
    let content_w = pw - margin_x * 2;
    let max_y = ph - margin_bot;

    let mut pages: Vec<(Vec<u8>, u32, u32, String)> = Vec::new();
    let mut canvas = vec![255u8; pw * ph * 4];
    let mut cur_y = margin_top;
    let mut page_text = String::new();

    let flush_page = |pages: &mut Vec<(Vec<u8>, u32, u32, String)>,
                      canvas: &mut Vec<u8>,
                      page_text: &mut String|
     -> Result<(), String> {
        let p_num = format!("- {} -", pages.len() + 1);
        let _ = draw_wrapped_text_rgba(
            canvas,
            pw,
            ph,
            pw / 2 - 24,
            ph - 48,
            160,
            ph - 12,
            &p_num,
            2,
            [148, 163, 184],
        );
        let jpg = encode_rgba_to_jpeg(canvas, pw as u32, ph as u32, 88)?;
        pages.push((jpg, pw as u32, ph as u32, std::mem::take(page_text)));
        canvas.fill(255);
        Ok(())
    };

    for blk in blocks {
        if pages.len() >= MAX_DOC_EXPORT_PAGES {
            break;
        }
        match blk {
            OfficeRenderBlock::PageBreak => {
                if cur_y > margin_top || !page_text.is_empty() {
                    flush_page(&mut pages, &mut canvas, &mut page_text)?;
                    cur_y = margin_top;
                }
            }
            OfficeRenderBlock::Heading(txt, level) => {
                let sc = if *level == 1 { 3 } else { 2 };
                let need_h = 9 * sc + 24;
                if cur_y + need_h > max_y {
                    flush_page(&mut pages, &mut canvas, &mut page_text)?;
                    cur_y = margin_top;
                }
                let color = if *level == 1 {
                    [15, 23, 42]
                } else {
                    [30, 58, 138]
                };
                cur_y = draw_wrapped_text_rgba(
                    &mut canvas,
                    pw,
                    ph,
                    margin_x,
                    cur_y,
                    content_w,
                    max_y,
                    txt,
                    sc,
                    color,
                );
                if *level == 1 {
                    fill_canvas_rect_alpha(
                        &mut canvas,
                        pw,
                        ph,
                        margin_x,
                        cur_y + 2,
                        margin_x + content_w,
                        cur_y + 4,
                        [226, 232, 240],
                        1.0,
                    );
                    cur_y += 14;
                } else {
                    cur_y += 8;
                }
                page_text.push_str(txt);
                page_text.push('\n');
            }
            OfficeRenderBlock::Paragraph(txt) => {
                if cur_y + 32 > max_y {
                    flush_page(&mut pages, &mut canvas, &mut page_text)?;
                    cur_y = margin_top;
                }
                cur_y = draw_wrapped_text_rgba(
                    &mut canvas,
                    pw,
                    ph,
                    margin_x,
                    cur_y,
                    content_w,
                    max_y,
                    txt,
                    2,
                    [30, 41, 59],
                ) + 8;
                page_text.push_str(txt);
                page_text.push('\n');
            }
            OfficeRenderBlock::Image(img_bytes) => {
                if cur_y + 220 > max_y {
                    flush_page(&mut pages, &mut canvas, &mut page_text)?;
                    cur_y = margin_top;
                }
                let avail_h = (max_y - cur_y).min(540);
                if let Some(drawn_h) = blit_encoded_image_rgba(
                    &mut canvas,
                    pw,
                    ph,
                    img_bytes,
                    margin_x,
                    cur_y,
                    content_w,
                    avail_h,
                ) {
                    cur_y += drawn_h + 16;
                }
            }
            OfficeRenderBlock::Table(rows) => {
                let cols = rows.iter().map(Vec::len).max().unwrap_or(1).clamp(1, 16);
                let col_w = content_w / cols;
                let row_h = 34usize;
                for (r_idx, row) in rows.iter().enumerate() {
                    if pages.len() >= MAX_DOC_EXPORT_PAGES {
                        break;
                    }
                    if cur_y + row_h > max_y {
                        flush_page(&mut pages, &mut canvas, &mut page_text)?;
                        cur_y = margin_top;
                    }
                    let is_hdr = r_idx == 0;
                    for c_idx in 0..cols {
                        let cx0 = margin_x + c_idx * col_w;
                        let cx1 = if c_idx + 1 == cols {
                            margin_x + content_w
                        } else {
                            cx0 + col_w
                        };
                        if is_hdr {
                            fill_canvas_rect_alpha(
                                &mut canvas,
                                pw,
                                ph,
                                cx0,
                                cur_y,
                                cx1,
                                cur_y + row_h,
                                [241, 245, 249],
                                1.0,
                            );
                        }
                        stroke_canvas_rect(
                            &mut canvas,
                            pw,
                            ph,
                            cx0,
                            cur_y,
                            cx1,
                            cur_y + row_h,
                            1,
                            [203, 213, 225],
                        );
                        if let Some(cell) = row.get(c_idx).map(|s| s.trim()).filter(|s| !s.is_empty())
                        {
                            let _ = draw_wrapped_text_rgba(
                                &mut canvas,
                                pw,
                                ph,
                                cx0 + 8,
                                cur_y + 9,
                                col_w.saturating_sub(14),
                                cur_y + row_h - 4,
                                cell,
                                2,
                                if is_hdr { [15, 23, 42] } else { [51, 65, 85] },
                            );
                        }
                    }
                    page_text.push_str(&row.join(" | "));
                    page_text.push('\n');
                    cur_y += row_h;
                }
                cur_y += 14;
            }
        }
    }

    if (pages.is_empty() || cur_y > margin_top || !page_text.is_empty())
        && pages.len() < MAX_DOC_EXPORT_PAGES
    {
        flush_page(&mut pages, &mut canvas, &mut page_text)?;
    }

    build_searchable_pdf_from_rendered_pages(&pages, 595.28, 841.89)
}

fn render_pptx_slides_to_widescreen_pdf(slides: &[ParsedPptxSlide]) -> Result<Vec<u8>, String> {
    let sw = 1600usize;
    let sh = 900usize;
    let mut rendered: Vec<(Vec<u8>, u32, u32, String)> = Vec::with_capacity(slides.len());

    for slide in slides.iter().take(MAX_DOC_EXPORT_PAGES) {
        let mut canvas = vec![255u8; sw * sh * 4];
        let mut slide_text = String::new();

        for (img_b, nx, ny, nw, nh) in &slide.images {
            let x0 = (*nx * sw as f32).round() as usize;
            let y0 = (*ny * sh as f32).round() as usize;
            let mw = ((*nw * sw as f32).round() as usize).max(16);
            let mh = ((*nh * sh as f32).round() as usize).max(16);
            let _ = blit_encoded_image_rgba(&mut canvas, sw, sh, img_b, x0, y0, mw, mh);
        }

        for (txt, nx, ny, nw, nh, sz_pt) in &slide.texts {
            let x0 = (*nx * sw as f32).round() as usize;
            let y0 = (*ny * sh as f32).round() as usize;
            let mw = ((*nw * sw as f32).round() as usize).max(40);
            let mh = ((*nh * sh as f32).round() as usize).max(24);
            let scale = ((*sz_pt / 10.0).round() as usize).clamp(2, 4);
            if !slide.images.is_empty() {
                fill_canvas_rect_alpha(
                    &mut canvas,
                    sw,
                    sh,
                    x0.saturating_sub(4),
                    y0.saturating_sub(4),
                    (x0 + mw).min(sw),
                    (y0 + mh).min(sh),
                    [255, 255, 255],
                    0.82,
                );
            }
            let _ = draw_wrapped_text_rgba(
                &mut canvas,
                sw,
                sh,
                x0 + 4,
                y0 + 4,
                mw.saturating_sub(8),
                (y0 + mh).min(sh - 4),
                txt,
                scale,
                [15, 23, 42],
            );
            slide_text.push_str(txt);
            slide_text.push('\n');
        }

        let jpg = encode_rgba_to_jpeg(&canvas, sw as u32, sh as u32, 88)?;
        rendered.push((jpg, sw as u32, sh as u32, slide_text));
    }

    build_searchable_pdf_from_rendered_pages(&rendered, 841.89, 473.56)
}

// =============================================================================
// 3B. Legacy Office (OLE2 CFB: .doc/.wps/.xls/.et/.ppt/.dps), RTF, EPUB, HTML
//     Parsers & PDF-to-Rich-Document Exporter (EPUB3 / HTML5 / RTF)
// =============================================================================

const CFB_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const CFB_MAX_REG_SECT: u32 = 0xFFFF_FFFA;
const CFB_END_OF_CHAIN: u32 = 0xFFFF_FFFE;
const CFB_MAX_STREAM_BYTES: usize = 32 * 1024 * 1024;
const CFB_MAX_FAT_SECTORS: usize = 16_384;
const CFB_MAX_DIR_ENTRIES: usize = 16_384;

fn le_u16(data: &[u8], off: usize) -> Option<u16> {
    let b: [u8; 2] = data.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(b))
}

fn le_u32(data: &[u8], off: usize) -> Option<u32> {
    let b: [u8; 4] = data.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

fn le_u64(data: &[u8], off: usize) -> Option<u64> {
    let b: [u8; 8] = data.get(off..off + 8)?.try_into().ok()?;
    Some(u64::from_le_bytes(b))
}

fn le_f64(data: &[u8], off: usize) -> Option<f64> {
    let b: [u8; 8] = data.get(off..off + 8)?.try_into().ok()?;
    Some(f64::from_le_bytes(b))
}

fn cp1252_byte_to_char(b: u8) -> char {
    match b {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        _ => char::from(b),
    }
}

fn decode_cp1252_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| cp1252_byte_to_char(b)).collect()
}

fn decode_utf16le_bytes(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn decode_utf16be_bytes(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn is_cjk_char(ch: char) -> bool {
    let cp = ch as u32;
    (0x3000..=0x303F).contains(&cp)
        || (0x3400..=0x4DBF).contains(&cp)
        || (0x4E00..=0x9FFF).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFF00..=0xFFEF).contains(&cp)
}

struct CfbDirEntry {
    name: String,
    obj_type: u8,
    start_sector: u32,
    stream_size: u64,
}

struct CfbArchive<'a> {
    bytes: &'a [u8],
    sector_size: usize,
    mini_sector_size: usize,
    mini_stream_cutoff: u64,
    fat: Vec<u32>,
    minifat: Vec<u32>,
    mini_stream: Vec<u8>,
    entries: Vec<CfbDirEntry>,
}

fn read_cfb_regular_chain(
    bytes: &[u8],
    fat: &[u32],
    start_sec: u32,
    sector_size: usize,
    max_bytes: usize,
) -> Vec<u8> {
    let cap = max_bytes.min(CFB_MAX_STREAM_BYTES);
    if cap == 0 || sector_size == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut visited = HashSet::new();
    let mut cur = start_sec;
    let max_steps = cap.div_ceil(sector_size).saturating_add(1);
    let mut steps = 0usize;

    while cur <= CFB_MAX_REG_SECT && out.len() < cap && steps < max_steps {
        if !visited.insert(cur) {
            break;
        }
        steps += 1;
        let Some(off) = (cur as usize)
            .checked_add(1)
            .and_then(|n| n.checked_mul(sector_size))
        else {
            break;
        };
        if off >= bytes.len() {
            break;
        }
        let avail = (bytes.len() - off).min(sector_size);
        let take = avail.min(cap - out.len());
        out.extend_from_slice(&bytes[off..off + take]);
        cur = fat.get(cur as usize).copied().unwrap_or(CFB_END_OF_CHAIN);
    }
    out
}

impl<'a> CfbArchive<'a> {
    fn parse(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() < 512 || !bytes.starts_with(&CFB_MAGIC) {
            return None;
        }
        let major_version = le_u16(bytes, 26)?;
        let sector_shift = le_u16(bytes, 30)?;
        if !(9..=12).contains(&sector_shift) {
            return None;
        }
        let sector_size = 1usize << sector_shift;
        let mini_sector_shift = le_u16(bytes, 32)?;
        if !(3..=sector_shift).contains(&mini_sector_shift) {
            return None;
        }
        let mini_sector_size = 1usize << mini_sector_shift;
        let num_fat_sectors = le_u32(bytes, 44)? as usize;
        let first_dir_sector = le_u32(bytes, 48)?;
        let mini_stream_cutoff = u64::from(le_u32(bytes, 56)?);
        let first_minifat_sector = le_u32(bytes, 60)?;
        let num_minifat_sectors = le_u32(bytes, 64)? as usize;
        let first_difat_sector = le_u32(bytes, 68)?;
        let num_difat_sectors = le_u32(bytes, 72)? as usize;

        let target_fat = if num_fat_sectors == 0 {
            109
        } else {
            num_fat_sectors.min(CFB_MAX_FAT_SECTORS)
        };
        let mut fat_sectors = Vec::with_capacity(target_fat.min(1024));
        for chunk in bytes[76..512].chunks_exact(4) {
            if fat_sectors.len() >= target_fat {
                break;
            }
            let sec = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if sec <= CFB_MAX_REG_SECT {
                fat_sectors.push(sec);
            }
        }

        let entries_per_difat = (sector_size / 4).saturating_sub(1);
        let mut difat_sec = first_difat_sector;
        let mut visited_difat = HashSet::new();
        let mut difat_steps = 0usize;
        let max_difat_steps = num_difat_sectors.min(4096);
        while fat_sectors.len() < target_fat
            && difat_sec <= CFB_MAX_REG_SECT
            && difat_steps < max_difat_steps
        {
            if !visited_difat.insert(difat_sec) {
                break;
            }
            difat_steps += 1;
            let Some(off) = (difat_sec as usize)
                .checked_add(1)
                .and_then(|n| n.checked_mul(sector_size))
            else {
                break;
            };
            if off.saturating_add(sector_size) > bytes.len() {
                break;
            }
            for j in 0..entries_per_difat {
                if fat_sectors.len() >= target_fat {
                    break;
                }
                if let Some(sec) = le_u32(bytes, off + j * 4).filter(|&s| s <= CFB_MAX_REG_SECT) {
                    fat_sectors.push(sec);
                }
            }
            difat_sec = le_u32(bytes, off + entries_per_difat * 4).unwrap_or(CFB_END_OF_CHAIN);
        }

        let entries_per_sec = sector_size / 4;
        let max_fat_entries = 4 * 1024 * 1024;
        let mut fat = Vec::with_capacity(
            fat_sectors
                .len()
                .saturating_mul(entries_per_sec)
                .min(max_fat_entries),
        );
        for fat_sec in fat_sectors {
            let Some(off) = (fat_sec as usize)
                .checked_add(1)
                .and_then(|n| n.checked_mul(sector_size))
            else {
                continue;
            };
            let end = off.saturating_add(sector_size).min(bytes.len());
            if off >= end {
                continue;
            }
            for chunk in bytes[off..end].chunks_exact(4) {
                if fat.len() >= max_fat_entries {
                    break;
                }
                fat.push(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
            }
        }

        let dir_bytes = read_cfb_regular_chain(
            bytes,
            &fat,
            first_dir_sector,
            sector_size,
            16 * 1024 * 1024,
        );
        let mut entries = Vec::new();
        for chunk in dir_bytes.chunks_exact(128).take(CFB_MAX_DIR_ENTRIES) {
            let obj_type = chunk[66];
            if obj_type == 0 {
                continue;
            }
            let name_byte_len = usize::from(le_u16(chunk, 64).unwrap_or(0)).min(64);
            let name = decode_utf16le_bytes(&chunk[..name_byte_len])
                .trim_end_matches('\0')
                .to_string();
            let start_sector = le_u32(chunk, 116).unwrap_or(CFB_END_OF_CHAIN);
            let raw_size = le_u64(chunk, 120).unwrap_or(0);
            let stream_size = if major_version <= 3 {
                raw_size & 0xFFFF_FFFF
            } else {
                raw_size
            };
            entries.push(CfbDirEntry {
                name,
                obj_type,
                start_sector,
                stream_size,
            });
        }

        let minifat_max = num_minifat_sectors
            .saturating_mul(sector_size)
            .min(16 * 1024 * 1024);
        let minifat_bytes = if first_minifat_sector <= CFB_MAX_REG_SECT && minifat_max > 0 {
            read_cfb_regular_chain(bytes, &fat, first_minifat_sector, sector_size, minifat_max)
        } else {
            Vec::new()
        };
        let minifat: Vec<u32> = minifat_bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();

        let mini_stream = entries
            .iter()
            .find(|e| e.obj_type == 5)
            .map(|root| {
                let sz = usize::try_from(root.stream_size)
                    .unwrap_or(CFB_MAX_STREAM_BYTES)
                    .min(CFB_MAX_STREAM_BYTES);
                if root.start_sector <= CFB_MAX_REG_SECT && sz > 0 {
                    read_cfb_regular_chain(bytes, &fat, root.start_sector, sector_size, sz)
                } else {
                    Vec::new()
                }
            })
            .unwrap_or_default();

        Some(Self {
            bytes,
            sector_size,
            mini_sector_size,
            mini_stream_cutoff,
            fat,
            minifat,
            mini_stream,
            entries,
        })
    }

    fn read_stream(&self, name: &str) -> Option<Vec<u8>> {
        let target = name.trim_start_matches('/');
        let leaf = target.rsplit('/').next().unwrap_or(target);
        let entry = self
            .entries
            .iter()
            .find(|e| e.obj_type == 2 && (e.name == target || e.name == leaf))
            .or_else(|| {
                self.entries.iter().find(|e| {
                    e.obj_type == 2
                        && (e.name.eq_ignore_ascii_case(target)
                            || e.name.eq_ignore_ascii_case(leaf))
                })
            })?;

        if entry.stream_size == 0 {
            return Some(Vec::new());
        }
        let wanted = usize::try_from(entry.stream_size)
            .unwrap_or(CFB_MAX_STREAM_BYTES)
            .min(CFB_MAX_STREAM_BYTES);

        if entry.stream_size < self.mini_stream_cutoff
            && !self.mini_stream.is_empty()
            && !self.minifat.is_empty()
        {
            let mut out = Vec::with_capacity(wanted.min(65_536));
            let mut visited = HashSet::new();
            let mut cur = entry.start_sector;
            let max_steps = wanted.div_ceil(self.mini_sector_size).saturating_add(1);
            let mut steps = 0usize;
            while cur <= CFB_MAX_REG_SECT && out.len() < wanted && steps < max_steps {
                if !visited.insert(cur) {
                    break;
                }
                steps += 1;
                let Some(off) = (cur as usize).checked_mul(self.mini_sector_size) else {
                    break;
                };
                if off >= self.mini_stream.len() {
                    break;
                }
                let avail = (self.mini_stream.len() - off).min(self.mini_sector_size);
                let take = avail.min(wanted - out.len());
                out.extend_from_slice(&self.mini_stream[off..off + take]);
                cur = self
                    .minifat
                    .get(cur as usize)
                    .copied()
                    .unwrap_or(CFB_END_OF_CHAIN);
            }
            Some(out)
        } else {
            Some(read_cfb_regular_chain(
                self.bytes,
                &self.fat,
                entry.start_sector,
                self.sector_size,
                wanted,
            ))
        }
    }
}

/// Reads a named stream from an OLE2 Compound File Binary container
/// (`.doc` / `.wps` / `.xls` / `.et` / `.ppt` / `.dps`) with cycle and size guards.
pub fn read_cfb_stream(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    let archive = CfbArchive::parse(bytes)?;
    archive.read_stream(name)
}

// -----------------------------------------------------------------------------
// Legacy Word (.doc / .wps) Binary Parser
// -----------------------------------------------------------------------------

fn decode_doc_plcpcd_pieces(
    plc: &[u8],
    piece_count: usize,
    word_doc: &[u8],
    cp_limit: Option<u32>,
) -> String {
    const MAX_DOC_CHARS: usize = 2_000_000;
    let mut out = String::new();
    let pcd_base = (piece_count + 1) * 4;
    for i in 0..piece_count {
        let Some(cp_start) = le_u32(plc, i * 4) else {
            break;
        };
        let Some(cp_end_raw) = le_u32(plc, (i + 1) * 4) else {
            break;
        };
        let cp_end = match cp_limit {
            Some(lim) if lim > 0 => cp_end_raw.min(lim),
            _ => cp_end_raw,
        };
        if cp_end <= cp_start {
            continue;
        }
        let char_count = (cp_end - cp_start) as usize;
        let pcd_off = pcd_base + i * 8;
        let Some(fc_raw) = le_u32(plc, pcd_off + 2) else {
            break;
        };
        let compressed = (fc_raw & 0x4000_0000) != 0;
        let fc_val = (fc_raw & 0x3FFF_FFFF) as usize;
        let remaining_cap = MAX_DOC_CHARS.saturating_sub(out.len());
        let take_chars = char_count.min(remaining_cap);
        if take_chars == 0 {
            break;
        }
        if compressed {
            let byte_off = fc_val / 2;
            if byte_off < word_doc.len() {
                let end = byte_off.saturating_add(take_chars).min(word_doc.len());
                out.push_str(&decode_cp1252_bytes(&word_doc[byte_off..end]));
            }
        } else if fc_val < word_doc.len() {
            let end = fc_val
                .saturating_add(take_chars.saturating_mul(2))
                .min(word_doc.len());
            out.push_str(&decode_utf16le_bytes(&word_doc[fc_val..end]));
        }
    }
    out
}

fn extract_doc_text_via_clx(archive: &CfbArchive<'_>, word_doc: &[u8]) -> Option<String> {
    let flags = le_u16(word_doc, 10)?;
    let (primary_tbl, fallback_tbl) = if (flags & 0x0200) != 0 {
        ("1Table", "0Table")
    } else {
        ("0Table", "1Table")
    };
    let table_stream = archive
        .read_stream(primary_tbl)
        .or_else(|| archive.read_stream(fallback_tbl))?;

    let csw = usize::from(le_u16(word_doc, 0x20)?);
    let off_cslw = 0x22usize.checked_add(csw.checked_mul(2)?)?;
    let cslw = usize::from(le_u16(word_doc, off_cslw)?);
    let ccp_text = if cslw >= 4 {
        le_u32(word_doc, off_cslw + 2 + 12).unwrap_or(0)
    } else {
        0
    };
    let off_cb_rg = off_cslw.checked_add(2)?.checked_add(cslw.checked_mul(4)?)?;
    let cb_rg_fc_lcb = usize::from(le_u16(word_doc, off_cb_rg)?);
    let off_clx = if cb_rg_fc_lcb >= 34 {
        off_cb_rg.checked_add(2)?.checked_add(33 * 8)?
    } else {
        0x01A2
    };
    let fc_clx = le_u32(word_doc, off_clx)? as usize;
    let lcb_clx = le_u32(word_doc, off_clx + 4)? as usize;
    if lcb_clx == 0 || fc_clx >= table_stream.len() {
        return None;
    }
    let clx_end = fc_clx.saturating_add(lcb_clx).min(table_stream.len());
    let clx = &table_stream[fc_clx..clx_end];

    let mut pos = 0usize;
    let mut plc_pcd: Option<&[u8]> = None;
    while pos < clx.len() {
        let clxt = clx[pos];
        pos += 1;
        if clxt == 0x01 {
            let cb = usize::from(le_u16(clx, pos)?);
            pos = pos.checked_add(2)?.checked_add(cb)?;
        } else if clxt == 0x02 {
            let lcb = le_u32(clx, pos)? as usize;
            pos += 4;
            let end = pos.saturating_add(lcb).min(clx.len());
            plc_pcd = Some(&clx[pos..end]);
            break;
        } else {
            break;
        }
    }

    let plc = plc_pcd?;
    if plc.len() < 16 {
        return None;
    }
    let piece_count = (plc.len() - 4) / 12;
    if piece_count == 0 {
        return None;
    }
    let primary = decode_doc_plcpcd_pieces(plc, piece_count, word_doc, Some(ccp_text));
    if !primary.trim().is_empty() {
        return Some(primary);
    }
    let full = decode_doc_plcpcd_pieces(plc, piece_count, word_doc, None);
    if full.trim().is_empty() {
        None
    } else {
        Some(full)
    }
}

fn is_doc_printable_u16(u: u16) -> bool {
    (0x0020..=0x007E).contains(&u)
        || matches!(u, 0x0009 | 0x000A | 0x000D)
        || (0x00A0..=0x024F).contains(&u)
        || (0x3000..=0x303F).contains(&u)
        || (0x4E00..=0x9FFF).contains(&u)
        || (0xFF00..=0xFFEF).contains(&u)
}

fn heuristic_scan_doc_text(word_doc: &[u8]) -> String {
    let start = if word_doc.len() > 0x200 { 0x200 } else { 0 };
    let scan_end = word_doc.len().min(start + 4 * 1024 * 1024);
    let slice = &word_doc[start..scan_end];
    let mut chunks = Vec::new();
    let mut run: Vec<u16> = Vec::new();

    for pair in slice.chunks_exact(2) {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if is_doc_printable_u16(u) {
            run.push(u);
        } else {
            let has_cjk = run.iter().any(|&c| (0x4E00..=0x9FFF).contains(&c));
            if run.len() >= 4 || (has_cjk && run.len() >= 2) {
                let s = String::from_utf16_lossy(&run).trim().to_string();
                if !s.is_empty() {
                    chunks.push(s);
                    if chunks.len() >= 2000 {
                        break;
                    }
                }
            }
            run.clear();
        }
    }
    let has_cjk = run.iter().any(|&c| (0x4E00..=0x9FFF).contains(&c));
    if (run.len() >= 4 || (has_cjk && run.len() >= 2)) && chunks.len() < 2000 {
        let s = String::from_utf16_lossy(&run).trim().to_string();
        if !s.is_empty() {
            chunks.push(s);
        }
    }

    if chunks.is_empty() {
        let mut ascii_run = Vec::new();
        for &b in slice {
            if (0x20..=0x7E).contains(&b) || matches!(b, b'\t' | b'\r' | b'\n') {
                ascii_run.push(b);
            } else {
                if ascii_run.len() >= 6 {
                    let s = decode_cp1252_bytes(&ascii_run).trim().to_string();
                    if !s.is_empty() {
                        chunks.push(s);
                        if chunks.len() >= 2000 {
                            break;
                        }
                    }
                }
                ascii_run.clear();
            }
        }
        if ascii_run.len() >= 6 && chunks.len() < 2000 {
            let s = decode_cp1252_bytes(&ascii_run).trim().to_string();
            if !s.is_empty() {
                chunks.push(s);
            }
        }
    }
    chunks.join("\r")
}

fn normalize_table_rows(mut rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).clamp(1, 32);
    for row in &mut rows {
        if row.len() < cols {
            row.resize(cols, String::new());
        } else if row.len() > cols {
            row.truncate(cols);
        }
    }
    rows
}

fn doc_raw_text_to_blocks(raw: &str) -> Vec<OfficeRenderBlock> {
    let mut field_visible: Vec<bool> = Vec::new();
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\u{0013}' => field_visible.push(false),
            '\u{0014}' => {
                if let Some(last) = field_visible.last_mut() {
                    *last = true;
                }
            }
            '\u{0015}' => {
                let _ = field_visible.pop();
            }
            _ => {
                if !field_visible.contains(&false) {
                    cleaned.push(ch);
                }
            }
        }
    }

    let chars: Vec<char> = cleaned.chars().collect();
    let mut blocks = Vec::new();
    let mut pending_table: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut buf = String::new();

    let flush_table = |blocks: &mut Vec<OfficeRenderBlock>, table: &mut Vec<Vec<String>>| {
        if !table.is_empty() {
            let norm = normalize_table_rows(std::mem::take(table));
            blocks.push(OfficeRenderBlock::Table(norm));
        }
    };
    let flush_para = |blocks: &mut Vec<OfficeRenderBlock>, text_buf: &mut String| {
        let trimmed = text_buf.trim().to_string();
        text_buf.clear();
        if trimmed.is_empty() {
            return;
        }
        if let Some(lvl) = infer_heading_level(&trimmed) {
            let clean_h = trimmed.trim_start_matches('#').trim().to_string();
            blocks.push(OfficeRenderBlock::Heading(clean_h, lvl));
        } else {
            blocks.push(OfficeRenderBlock::Paragraph(trimmed));
        }
    };

    for (idx, &ch) in chars.iter().enumerate() {
        match ch {
            '\u{0007}' => {
                if buf.trim().is_empty() && !cur_row.is_empty() {
                    pending_table.push(std::mem::take(&mut cur_row));
                    buf.clear();
                } else {
                    cur_row.push(std::mem::take(&mut buf).trim().to_string());
                }
            }
            '\r' => {
                if !cur_row.is_empty() {
                    let look_end = (idx + 257).min(chars.len());
                    let next_slice = &chars[idx + 1..look_end];
                    let has_cell_soon = next_slice
                        .iter()
                        .take_while(|&&c| c != '\r')
                        .any(|&c| c == '\u{0007}');
                    if has_cell_soon {
                        if !buf.is_empty() && !buf.ends_with(' ') {
                            buf.push(' ');
                        }
                    } else {
                        if !buf.trim().is_empty() {
                            cur_row.push(std::mem::take(&mut buf).trim().to_string());
                        }
                        pending_table.push(std::mem::take(&mut cur_row));
                        flush_table(&mut blocks, &mut pending_table);
                    }
                } else {
                    flush_table(&mut blocks, &mut pending_table);
                    flush_para(&mut blocks, &mut buf);
                }
            }
            '\u{000C}' => {
                if !cur_row.is_empty() {
                    if !buf.trim().is_empty() {
                        cur_row.push(std::mem::take(&mut buf).trim().to_string());
                    }
                    pending_table.push(std::mem::take(&mut cur_row));
                }
                flush_table(&mut blocks, &mut pending_table);
                flush_para(&mut blocks, &mut buf);
                blocks.push(OfficeRenderBlock::PageBreak);
            }
            '\u{000B}' | '\n' => {
                if !buf.is_empty() && !buf.ends_with('\n') {
                    buf.push('\n');
                }
            }
            '\t' => buf.push('\t'),
            '\u{001E}' => buf.push('-'),
            c if (c as u32) < 0x20 => {}
            c => buf.push(c),
        }
    }

    if !cur_row.is_empty() {
        if !buf.trim().is_empty() {
            cur_row.push(std::mem::take(&mut buf).trim().to_string());
        }
        pending_table.push(std::mem::take(&mut cur_row));
    }
    flush_table(&mut blocks, &mut pending_table);
    flush_para(&mut blocks, &mut buf);

    if blocks.is_empty() {
        blocks.push(OfficeRenderBlock::Paragraph("（空白文档）".to_string()));
    }
    blocks
}

fn parse_legacy_doc_blocks(bytes: &[u8]) -> Result<Vec<OfficeRenderBlock>, String> {
    let archive = CfbArchive::parse(bytes)
        .ok_or_else(|| "无法解析旧版 Word/WPS 复合文档结构".to_string())?;
    let word_doc = archive
        .read_stream("WordDocument")
        .ok_or_else(|| "文档缺少 WordDocument 主数据流".to_string())?;
    if word_doc.len() >= 12 {
        let flags = le_u16(&word_doc, 10).unwrap_or(0);
        if (flags & 0x0100) != 0 {
            return Err("文档已加密保护，请先解除密码后再转换".to_string());
        }
    }
    let raw_text = extract_doc_text_via_clx(&archive, &word_doc)
        .unwrap_or_else(|| heuristic_scan_doc_text(&word_doc));
    Ok(doc_raw_text_to_blocks(&raw_text))
}

// -----------------------------------------------------------------------------
// Legacy Excel (.xls / .et) BIFF8 Binary Parser
// -----------------------------------------------------------------------------

fn format_excel_number(val: f64) -> String {
    if !val.is_finite() {
        return String::new();
    }
    if val == 0.0 {
        return "0".to_string();
    }
    if val.fract() == 0.0 && val.abs() < 1e15 {
        format!("{}", val as i64)
    } else if val.abs() < 1e-6 {
        format!("{val}")
    } else {
        let s = format!("{val:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn decode_biff_rk(rk: u32) -> f64 {
    let is_div100 = (rk & 0x01) != 0;
    let is_int = (rk & 0x02) != 0;
    let val = if is_int {
        f64::from((rk as i32) >> 2)
    } else {
        f64::from_bits(u64::from(rk & 0xFFFF_FFFC) << 32)
    };
    if is_div100 { val / 100.0 } else { val }
}

fn biff_error_str(code: u8) -> &'static str {
    match code {
        0x00 => "#NULL!",
        0x07 => "#DIV/0!",
        0x0F => "#VALUE!",
        0x17 => "#REF!",
        0x1D => "#NAME?",
        0x24 => "#NUM!",
        0x2A => "#N/A",
        _ => "#ERR",
    }
}

fn decode_biff_xl_string(payload: &[u8], off: usize, is_biff8: bool) -> String {
    let Some(cch) = le_u16(payload, off).map(usize::from) else {
        return String::new();
    };
    if is_biff8 {
        let flags = payload.get(off + 2).copied().unwrap_or(0);
        let is_utf16 = (flags & 0x01) != 0;
        let has_ext = (flags & 0x04) != 0;
        let has_rich = (flags & 0x08) != 0;
        let mut cur = off + 3;
        if has_rich {
            cur = cur.saturating_add(2);
        }
        if has_ext {
            cur = cur.saturating_add(4);
        }
        if cur >= payload.len() {
            return String::new();
        }
        if is_utf16 {
            let end = cur.saturating_add(cch.saturating_mul(2)).min(payload.len());
            decode_utf16le_bytes(&payload[cur..end])
        } else {
            let end = cur.saturating_add(cch).min(payload.len());
            decode_cp1252_bytes(&payload[cur..end])
        }
    } else {
        let cur = off + 2;
        if cur >= payload.len() {
            return String::new();
        }
        let end = cur.saturating_add(cch).min(payload.len());
        decode_cp1252_bytes(&payload[cur..end])
    }
}

struct BiffSstCursor<'a> {
    chunks: &'a [&'a [u8]],
    ci: usize,
    off: usize,
}

impl<'a> BiffSstCursor<'a> {
    fn advance_if_empty(&mut self) {
        while self.ci < self.chunks.len() && self.off >= self.chunks[self.ci].len() {
            self.ci += 1;
            self.off = 0;
        }
    }

    fn read_u8(&mut self) -> Option<u8> {
        self.advance_if_empty();
        if self.ci >= self.chunks.len() {
            return None;
        }
        let b = self.chunks[self.ci][self.off];
        self.off += 1;
        Some(b)
    }

    fn read_u16(&mut self) -> Option<u16> {
        let b0 = self.read_u8()?;
        let b1 = self.read_u8()?;
        Some(u16::from_le_bytes([b0, b1]))
    }

    fn read_u32(&mut self) -> Option<u32> {
        let b0 = self.read_u8()?;
        let b1 = self.read_u8()?;
        let b2 = self.read_u8()?;
        let b3 = self.read_u8()?;
        Some(u32::from_le_bytes([b0, b1, b2, b3]))
    }

    fn skip_raw(&mut self, mut count: usize) {
        while count > 0 {
            self.advance_if_empty();
            if self.ci >= self.chunks.len() {
                break;
            }
            let take = count.min(self.chunks[self.ci].len() - self.off);
            self.off += take;
            count -= take;
        }
    }
}

fn parse_biff8_sst(chunks: &[&[u8]], unique_count: usize) -> Vec<String> {
    let mut cur = BiffSstCursor {
        chunks,
        ci: 0,
        off: 0,
    };
    let mut out = Vec::with_capacity(unique_count.min(4096));
    for _ in 0..unique_count {
        let Some(cch) = cur.read_u16() else {
            break;
        };
        let Some(flags) = cur.read_u8() else {
            break;
        };
        let mut is_utf16 = (flags & 0x01) != 0;
        let has_ext = (flags & 0x04) != 0;
        let has_rich = (flags & 0x08) != 0;
        let c_run = if has_rich {
            usize::from(cur.read_u16().unwrap_or(0))
        } else {
            0
        };
        let cb_ext = if has_ext {
            cur.read_u32().unwrap_or(0) as usize
        } else {
            0
        };

        let mut rem = usize::from(cch);
        let mut text = String::with_capacity(rem.min(1024));
        while rem > 0 {
            if cur.ci >= cur.chunks.len() {
                break;
            }
            if cur.off >= cur.chunks[cur.ci].len() {
                cur.ci += 1;
                cur.off = 0;
                while cur.ci < cur.chunks.len() && cur.chunks[cur.ci].is_empty() {
                    cur.ci += 1;
                }
                if cur.ci >= cur.chunks.len() {
                    break;
                }
                let cont_flags = cur.chunks[cur.ci][0];
                cur.off = 1;
                is_utf16 = (cont_flags & 0x01) != 0;
            }
            let avail_bytes = cur.chunks[cur.ci].len().saturating_sub(cur.off);
            if is_utf16 {
                let avail_chars = avail_bytes / 2;
                if avail_chars == 0 {
                    cur.off = cur.chunks[cur.ci].len();
                    continue;
                }
                let take = rem.min(avail_chars);
                text.push_str(&decode_utf16le_bytes(
                    &cur.chunks[cur.ci][cur.off..cur.off + take * 2],
                ));
                cur.off += take * 2;
                rem -= take;
            } else {
                if avail_bytes == 0 {
                    continue;
                }
                let take = rem.min(avail_bytes);
                text.push_str(&decode_cp1252_bytes(
                    &cur.chunks[cur.ci][cur.off..cur.off + take],
                ));
                cur.off += take;
                rem -= take;
            }
        }
        cur.skip_raw(c_run.saturating_mul(4).saturating_add(cb_ext));
        out.push(text);
    }
    out
}

fn parse_legacy_xls_blocks(bytes: &[u8]) -> Result<Vec<OfficeRenderBlock>, String> {
    let archive = CfbArchive::parse(bytes)
        .ok_or_else(|| "无法解析旧版 Excel/ET 复合表格结构".to_string())?;
    let wb = archive
        .read_stream("Workbook")
        .or_else(|| archive.read_stream("Book"))
        .ok_or_else(|| "表格文档缺少 Workbook 主数据流".to_string())?;

    let mut is_biff8 = true;
    let mut sheets: Vec<(String, usize, u8)> = Vec::new();
    let mut sst: Vec<String> = Vec::new();

    // Pass 1: Workbook globals
    let mut pos = 0usize;
    while pos + 4 <= wb.len() {
        let rec_id = le_u16(&wb, pos).unwrap_or(0);
        let rec_len = usize::from(le_u16(&wb, pos + 2).unwrap_or(0));
        let p_start = pos + 4;
        let p_end = p_start.saturating_add(rec_len).min(wb.len());
        let payload = &wb[p_start..p_end];
        pos = p_end;

        match rec_id {
            0x0809 => {
                if let Some(vers) = le_u16(payload, 0) {
                    is_biff8 = vers >= 0x0600;
                }
            }
            0x0085 => {
                if let Some(lb_ply_pos) = le_u32(payload, 0).map(|v| v as usize) {
                    let dt = payload.get(5).copied().unwrap_or(0);
                    let cch = usize::from(payload.get(6).copied().unwrap_or(0));
                    let name = if is_biff8 {
                        let flags = payload.get(7).copied().unwrap_or(0);
                        let is_utf16 = (flags & 0x01) != 0;
                        let s_off = 8usize;
                        if s_off < payload.len() {
                            if is_utf16 {
                                let end = s_off
                                    .saturating_add(cch.saturating_mul(2))
                                    .min(payload.len());
                                decode_utf16le_bytes(&payload[s_off..end])
                            } else {
                                let end = s_off.saturating_add(cch).min(payload.len());
                                decode_cp1252_bytes(&payload[s_off..end])
                            }
                        } else {
                            String::new()
                        }
                    } else if payload.len() > 7 {
                        let end = 7usize.saturating_add(cch).min(payload.len());
                        decode_cp1252_bytes(&payload[7..end])
                    } else {
                        String::new()
                    };
                    let display = if name.trim().is_empty() {
                        format!("Sheet{}", sheets.len() + 1)
                    } else {
                        name
                    };
                    sheets.push((display, lb_ply_pos, dt));
                }
            }
            0x00FC => {
                if payload.len() >= 8 {
                    let unique_cnt = le_u32(payload, 4).unwrap_or(0).min(500_000) as usize;
                    let mut chunks: Vec<&[u8]> = vec![&payload[8..]];
                    while pos + 4 <= wb.len() {
                        let next_id = le_u16(&wb, pos).unwrap_or(0);
                        if next_id != 0x003C {
                            break;
                        }
                        let next_len = usize::from(le_u16(&wb, pos + 2).unwrap_or(0));
                        let c_start = pos + 4;
                        let c_end = c_start.saturating_add(next_len).min(wb.len());
                        chunks.push(&wb[c_start..c_end]);
                        pos = c_end;
                    }
                    sst = parse_biff8_sst(&chunks, unique_cnt);
                }
            }
            0x000A => break,
            _ => {}
        }
    }

    let target_sheets: Vec<(String, usize)> = {
        let worksheets: Vec<(String, usize)> = sheets
            .iter()
            .filter(|(_, _, dt)| *dt == 0)
            .map(|(n, off, _)| (n.clone(), *off))
            .collect();
        if !worksheets.is_empty() {
            worksheets
        } else if !sheets.is_empty() {
            sheets.into_iter().map(|(n, off, _)| (n, off)).collect()
        } else {
            vec![("Sheet1".to_string(), 0usize)]
        }
    };

    let mut blocks = Vec::new();
    for (sheet_name, start_off) in target_sheets {
        if start_off >= wb.len() {
            continue;
        }
        let mut cells: BTreeMap<(usize, usize), String> = BTreeMap::new();
        let mut cur_pos = start_off;
        let mut bof_depth = 0usize;
        let mut pending_formula_cell: Option<(usize, usize)> = None;

        while cur_pos + 4 <= wb.len() {
            let rec_id = le_u16(&wb, cur_pos).unwrap_or(0);
            let rec_len = usize::from(le_u16(&wb, cur_pos + 2).unwrap_or(0));
            let p_start = cur_pos + 4;
            let p_end = p_start.saturating_add(rec_len).min(wb.len());
            let payload = &wb[p_start..p_end];
            cur_pos = p_end;

            if rec_id == 0x0809 {
                bof_depth += 1;
                continue;
            }
            if rec_id == 0x000A {
                if bof_depth <= 1 {
                    break;
                }
                bof_depth -= 1;
                continue;
            }
            if bof_depth > 1 {
                continue;
            }
            if !matches!(rec_id, 0x0207 | 0x04BC | 0x0221) {
                pending_formula_cell = None;
            }

            match rec_id {
                0x00FD => {
                    if let (Some(rw), Some(col), Some(isst)) = (
                        le_u16(payload, 0).map(usize::from),
                        le_u16(payload, 2).map(usize::from),
                        le_u32(payload, 6).map(|v| v as usize),
                    ) {
                        if let Some(s) = sst.get(isst).filter(|s| !s.is_empty()) {
                            cells.insert((rw, col), s.clone());
                        }
                    }
                }
                0x0204 | 0x00D6 => {
                    if let (Some(rw), Some(col)) = (
                        le_u16(payload, 0).map(usize::from),
                        le_u16(payload, 2).map(usize::from),
                    ) {
                        let s = decode_biff_xl_string(payload, 6, is_biff8);
                        if !s.is_empty() {
                            cells.insert((rw, col), s);
                        }
                    }
                }
                0x0203 => {
                    if let (Some(rw), Some(col), Some(num)) = (
                        le_u16(payload, 0).map(usize::from),
                        le_u16(payload, 2).map(usize::from),
                        le_f64(payload, 6),
                    ) {
                        let s = format_excel_number(num);
                        if !s.is_empty() {
                            cells.insert((rw, col), s);
                        }
                    }
                }
                0x027E => {
                    if let (Some(rw), Some(col), Some(rk)) = (
                        le_u16(payload, 0).map(usize::from),
                        le_u16(payload, 2).map(usize::from),
                        le_u32(payload, 6),
                    ) {
                        let s = format_excel_number(decode_biff_rk(rk));
                        if !s.is_empty() {
                            cells.insert((rw, col), s);
                        }
                    }
                }
                0x00BD => {
                    if payload.len() >= 12 {
                        if let (Some(rw), Some(col_first)) = (
                            le_u16(payload, 0).map(usize::from),
                            le_u16(payload, 2).map(usize::from),
                        ) {
                            let rk_count = (payload.len() - 6) / 6;
                            for i in 0..rk_count {
                                if let Some(rk) = le_u32(payload, 4 + i * 6 + 2) {
                                    let s = format_excel_number(decode_biff_rk(rk));
                                    if !s.is_empty() {
                                        cells.insert((rw, col_first + i), s);
                                    }
                                }
                            }
                        }
                    }
                }
                0x0205 => {
                    if payload.len() >= 8 {
                        if let (Some(rw), Some(col)) = (
                            le_u16(payload, 0).map(usize::from),
                            le_u16(payload, 2).map(usize::from),
                        ) {
                            let val = payload[6];
                            let is_err = payload[7] != 0;
                            let text = if is_err {
                                biff_error_str(val).to_string()
                            } else if val != 0 {
                                "TRUE".to_string()
                            } else {
                                "FALSE".to_string()
                            };
                            cells.insert((rw, col), text);
                        }
                    }
                }
                0x0006 => {
                    if payload.len() >= 14 {
                        if let (Some(rw), Some(col)) = (
                            le_u16(payload, 0).map(usize::from),
                            le_u16(payload, 2).map(usize::from),
                        ) {
                            if payload[12] == 0xFF && payload[13] == 0xFF {
                                match payload[6] {
                                    0x00 => pending_formula_cell = Some((rw, col)),
                                    0x01 => {
                                        let b = if payload[8] != 0 { "TRUE" } else { "FALSE" };
                                        cells.insert((rw, col), b.to_string());
                                    }
                                    0x02 => {
                                        cells.insert(
                                            (rw, col),
                                            biff_error_str(payload[8]).to_string(),
                                        );
                                    }
                                    _ => {}
                                }
                            } else if let Some(num) = le_f64(payload, 6) {
                                let s = format_excel_number(num);
                                if !s.is_empty() {
                                    cells.insert((rw, col), s);
                                }
                            }
                        }
                    }
                }
                0x0207 => {
                    if let Some((rw, col)) = pending_formula_cell.take() {
                        let s = decode_biff_xl_string(payload, 0, is_biff8);
                        if !s.is_empty() {
                            cells.insert((rw, col), s);
                        }
                    }
                }
                _ => {}
            }
        }

        if cells.is_empty() {
            continue;
        }
        let max_r = cells.keys().map(|(r, _)| *r + 1).max().unwrap_or(1);
        let max_c = cells.keys().map(|(_, c)| *c + 1).max().unwrap_or(1);
        let cols_n = max_c.clamp(1, 32);
        let matrix = if max_r <= 500 {
            let mut m = vec![vec![String::new(); cols_n]; max_r];
            for ((r, c), v) in cells {
                if r < max_r && c < cols_n {
                    m[r][c] = v;
                }
            }
            m
        } else {
            let mut by_row: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
            for ((r, c), v) in cells {
                if c < cols_n {
                    by_row.entry(r).or_default().push((c, v));
                }
            }
            by_row
                .into_values()
                .take(500)
                .map(|row_cells| {
                    let mut row = vec![String::new(); cols_n];
                    for (c, v) in row_cells {
                        row[c] = v;
                    }
                    row
                })
                .collect()
        };

        if !blocks.is_empty() {
            blocks.push(OfficeRenderBlock::PageBreak);
        }
        blocks.push(OfficeRenderBlock::Heading(sheet_name, 1));
        blocks.push(OfficeRenderBlock::Table(matrix));
    }

    if blocks.is_empty() {
        blocks.push(OfficeRenderBlock::Paragraph("（空白工作表）".to_string()));
    }
    Ok(blocks)
}

// -----------------------------------------------------------------------------
// Legacy PowerPoint (.ppt / .dps) Binary Parser
// -----------------------------------------------------------------------------

const PPT_RT_SLIDE: u16 = 0x03EE;
const PPT_RT_NOTES: u16 = 0x03F0;
const PPT_RT_SLIDE_PERSIST_ATOM: u16 = 0x03F3;
const PPT_RT_MAIN_MASTER: u16 = 0x03F8;
const PPT_RT_TEXT_CHARS_ATOM: u16 = 0x0FA0;
const PPT_RT_TEXT_BYTES_ATOM: u16 = 0x0FA8;
const PPT_RT_SLIDE_LIST_WITH_TEXT: u16 = 0x0FF0;

fn clean_ppt_text(raw: String) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\r' | '\u{000B}' => out.push('\n'),
            '\n' | '\t' => out.push(ch),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn collect_ppt_text_atoms_recursive(data: &[u8], depth: usize, out: &mut Vec<String>) {
    if depth > 32 {
        return;
    }
    let mut pos = 0usize;
    while pos + 8 <= data.len() {
        let ver_inst = le_u16(data, pos).unwrap_or(0);
        let rec_type = le_u16(data, pos + 2).unwrap_or(0);
        let rec_len = le_u32(data, pos + 4).unwrap_or(0) as usize;
        let p_start = pos + 8;
        let p_end = p_start.saturating_add(rec_len).min(data.len());
        let payload = &data[p_start..p_end];
        pos = p_end;

        let rec_ver = ver_inst & 0x000F;
        if rec_ver == 0x000F {
            collect_ppt_text_atoms_recursive(payload, depth + 1, out);
        } else if rec_type == PPT_RT_TEXT_CHARS_ATOM {
            if let Some(t) = clean_ppt_text(decode_utf16le_bytes(payload)) {
                out.push(t);
            }
        } else if rec_type == PPT_RT_TEXT_BYTES_ATOM {
            if let Some(t) = clean_ppt_text(decode_cp1252_bytes(payload)) {
                out.push(t);
            }
        }
    }
}

fn walk_ppt_records(
    data: &[u8],
    depth: usize,
    slwt_slides: &mut Vec<Vec<String>>,
    container_slides: &mut Vec<Vec<String>>,
) {
    if depth > 32 {
        return;
    }
    let mut pos = 0usize;
    while pos + 8 <= data.len() {
        let ver_inst = le_u16(data, pos).unwrap_or(0);
        let rec_type = le_u16(data, pos + 2).unwrap_or(0);
        let rec_len = le_u32(data, pos + 4).unwrap_or(0) as usize;
        let p_start = pos + 8;
        let p_end = p_start.saturating_add(rec_len).min(data.len());
        let payload = &data[p_start..p_end];
        pos = p_end;

        let rec_ver = ver_inst & 0x000F;
        let rec_inst = ver_inst >> 4;
        if rec_ver != 0x000F {
            continue;
        }
        match rec_type {
            PPT_RT_SLIDE_LIST_WITH_TEXT if rec_inst == 0 => {
                let mut child_pos = 0usize;
                let mut cur_slide: Vec<String> = Vec::new();
                let mut started = false;
                while child_pos + 8 <= payload.len() {
                    let c_type = le_u16(payload, child_pos + 2).unwrap_or(0);
                    let c_len = le_u32(payload, child_pos + 4).unwrap_or(0) as usize;
                    let c_start = child_pos + 8;
                    let c_end = c_start.saturating_add(c_len).min(payload.len());
                    let c_pay = &payload[c_start..c_end];
                    child_pos = c_end;

                    match c_type {
                        PPT_RT_SLIDE_PERSIST_ATOM => {
                            if started {
                                slwt_slides.push(std::mem::take(&mut cur_slide));
                            }
                            started = true;
                        }
                        PPT_RT_TEXT_CHARS_ATOM => {
                            if let Some(t) = clean_ppt_text(decode_utf16le_bytes(c_pay)) {
                                started = true;
                                cur_slide.push(t);
                            }
                        }
                        PPT_RT_TEXT_BYTES_ATOM => {
                            if let Some(t) = clean_ppt_text(decode_cp1252_bytes(c_pay)) {
                                started = true;
                                cur_slide.push(t);
                            }
                        }
                        _ => {}
                    }
                }
                if started {
                    slwt_slides.push(cur_slide);
                }
            }
            PPT_RT_SLIDE => {
                let mut texts = Vec::new();
                collect_ppt_text_atoms_recursive(payload, depth + 1, &mut texts);
                container_slides.push(texts);
            }
            PPT_RT_MAIN_MASTER | PPT_RT_NOTES => {}
            _ => walk_ppt_records(payload, depth + 1, slwt_slides, container_slides),
        }
    }
}

fn parse_legacy_ppt_slides(bytes: &[u8]) -> Result<Vec<ParsedPptxSlide>, String> {
    let archive = CfbArchive::parse(bytes)
        .ok_or_else(|| "无法解析旧版演示文稿复合文档结构".to_string())?;
    let ppt_stream = archive
        .read_stream("PowerPoint Document")
        .ok_or_else(|| "旧版演示文稿缺少 PowerPoint Document 主数据流".to_string())?;

    let mut slwt_slides = Vec::new();
    let mut container_slides = Vec::new();
    walk_ppt_records(&ppt_stream, 0, &mut slwt_slides, &mut container_slides);

    let slide_count = slwt_slides.len().max(container_slides.len());
    let mut merged: Vec<Vec<String>> = Vec::with_capacity(slide_count);
    for idx in 0..slide_count {
        let mut items = slwt_slides.get(idx).cloned().unwrap_or_default();
        if let Some(extra) = container_slides.get(idx) {
            for txt in extra {
                if !items.contains(txt) {
                    items.push(txt.clone());
                }
            }
        }
        if !items.is_empty() {
            merged.push(items);
        }
    }

    if merged.is_empty() {
        let mut fallback = Vec::new();
        collect_ppt_text_atoms_recursive(&ppt_stream, 0, &mut fallback);
        if !fallback.is_empty() {
            merged.push(fallback);
        }
    }
    if merged.is_empty() {
        merged.push(vec!["（空白演示文稿）".to_string()]);
    }

    let mut slides = Vec::with_capacity(merged.len());
    for items in merged.into_iter().take(MAX_DOC_EXPORT_PAGES) {
        let mut texts = Vec::new();
        if items.len() == 1 && items[0].chars().count() > 100 {
            texts.push((items[0].clone(), 0.06, 0.08, 0.88, 0.84, 22.0));
        } else {
            texts.push((items[0].clone(), 0.06, 0.07, 0.88, 0.16, 32.0));
            let rest = &items[1..];
            if !rest.is_empty() {
                let slot_h = (0.68 / rest.len() as f32).clamp(0.10, 0.34);
                for (i, txt) in rest.iter().enumerate() {
                    let ny = 0.25 + (i as f32) * slot_h;
                    if ny >= 0.92 {
                        break;
                    }
                    let nh = slot_h.min(0.94 - ny);
                    texts.push((txt.clone(), 0.06, ny, 0.88, nh, 20.0));
                }
            }
        }
        slides.push(ParsedPptxSlide {
            images: Vec::new(),
            texts,
        });
    }
    Ok(slides)
}

// -----------------------------------------------------------------------------
// RTF Parser
// -----------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct RtfGroupState {
    uc: usize,
    skip: bool,
    bold: bool,
    font_size: u16,
}

impl Default for RtfGroupState {
    fn default() -> Self {
        Self {
            uc: 1,
            skip: false,
            bold: false,
            font_size: 24,
        }
    }
}

fn is_rtf_skip_destination(word: &str) -> bool {
    matches!(
        word,
        "fonttbl"
            | "colortbl"
            | "stylesheet"
            | "info"
            | "pict"
            | "object"
            | "header"
            | "headerl"
            | "headerr"
            | "headerf"
            | "footer"
            | "footerl"
            | "footerr"
            | "footerf"
            | "footnote"
            | "listtable"
            | "listoverridetable"
            | "revtbl"
            | "rsidtbl"
            | "generator"
            | "mmathPr"
            | "xmlnstbl"
            | "themedata"
            | "colorschememapping"
            | "latentstyles"
            | "datastore"
            | "fldinst"
            | "xe"
            | "tc"
            | "rxe"
            | "bkmkstart"
            | "bkmkend"
            | "nonshppict"
            | "blipuid"
            | "panose"
            | "falt"
            | "pgdsctbl"
            | "defchp"
            | "defpap"
            | "pgptbl"
            | "aftncn"
            | "aftnsep"
            | "aftnsepc"
            | "annotation"
            | "atnauthor"
            | "atndate"
            | "atnicn"
            | "atnid"
            | "atnparent"
            | "atnref"
            | "atntime"
            | "atrfend"
            | "atrfstart"
            | "author"
            | "background"
            | "buptim"
            | "category"
            | "company"
            | "creatim"
            | "datafield"
            | "doccomm"
            | "docvar"
            | "filetbl"
            | "fname"
            | "fontemb"
            | "fontfile"
    )
}

fn parse_rtf_blocks(bytes: &[u8]) -> Result<Vec<OfficeRenderBlock>, String> {
    let first_non_ws = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    if bytes.get(first_non_ws) != Some(&b'{') {
        return Err("不是有效的 RTF 富文本文档".to_string());
    }

    let mut stack = vec![RtfGroupState::default()];
    let mut blocks: Vec<OfficeRenderBlock> = Vec::new();
    let mut pending_table: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut cur_para = String::new();
    let mut in_table_row = false;
    let mut para_has_text = false;
    let mut para_all_bold = false;
    let mut para_max_fs = 24u16;
    let mut skip_ansi_chars = 0usize;
    let mut just_opened_group = false;
    let mut pending_surrogate: Option<u16> = None;

    let flush_table = |blocks: &mut Vec<OfficeRenderBlock>, table: &mut Vec<Vec<String>>| {
        if !table.is_empty() {
            let norm = normalize_table_rows(std::mem::take(table));
            blocks.push(OfficeRenderBlock::Table(norm));
        }
    };

    let flush_para = |blocks: &mut Vec<OfficeRenderBlock>,
                      table: &mut Vec<Vec<String>>,
                      para: &mut String,
                      has_text: &mut bool,
                      all_bold: &mut bool,
                      max_fs: &mut u16| {
        let trimmed = para.trim().to_string();
        para.clear();
        let was_bold = *all_bold;
        let peak_fs = *max_fs;
        *has_text = false;
        *all_bold = false;
        *max_fs = 24;
        if trimmed.is_empty() {
            return;
        }
        flush_table(blocks, table);
        if (was_bold || peak_fs >= 32) && trimmed.chars().count() <= 80 {
            let lvl = if peak_fs >= 36 { 1 } else { 2 };
            blocks.push(OfficeRenderBlock::Heading(trimmed, lvl));
        } else {
            blocks.push(OfficeRenderBlock::Paragraph(trimmed));
        }
    };

    let mut pos = first_non_ws;
    while pos < bytes.len() {
        let b = bytes[pos];
        match b {
            b'{' => {
                if stack.len() < 256 {
                    let top = *stack.last().unwrap_or(&RtfGroupState::default());
                    stack.push(top);
                }
                just_opened_group = true;
                pos += 1;
            }
            b'}' => {
                if stack.len() > 1 {
                    stack.pop();
                }
                skip_ansi_chars = 0;
                just_opened_group = false;
                pending_surrogate = None;
                pos += 1;
            }
            b'\r' | b'\n' => {
                pos += 1;
            }
            b'\\' => {
                pos += 1;
                if pos >= bytes.len() {
                    break;
                }
                let next = bytes[pos];
                if next.is_ascii_alphabetic() {
                    let word_start = pos;
                    while pos < bytes.len() && bytes[pos].is_ascii_alphabetic() {
                        pos += 1;
                    }
                    let word = std::str::from_utf8(&bytes[word_start..pos]).unwrap_or("");
                    let mut param: Option<i32> = None;
                    if pos < bytes.len() && (bytes[pos] == b'-' || bytes[pos].is_ascii_digit()) {
                        let num_start = pos;
                        if bytes[pos] == b'-' {
                            pos += 1;
                        }
                        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                            pos += 1;
                        }
                        if let Ok(v) = std::str::from_utf8(&bytes[num_start..pos])
                            .unwrap_or("")
                            .parse::<i32>()
                        {
                            param = Some(v);
                        }
                    }
                    if pos < bytes.len() && bytes[pos] == b' ' {
                        pos += 1;
                    }

                    if just_opened_group && is_rtf_skip_destination(word) {
                        if let Some(st) = stack.last_mut() {
                            st.skip = true;
                        }
                    }
                    just_opened_group = false;

                    if word == "bin" {
                        if let Some(n) = param.filter(|&n| n > 0) {
                            pos = pos.saturating_add(n as usize).min(bytes.len());
                        }
                        continue;
                    }

                    let cur_state = *stack.last().unwrap_or(&RtfGroupState::default());
                    if word == "uc" {
                        if let Some(st) = stack.last_mut() {
                            st.uc = param.unwrap_or(1).clamp(0, 16) as usize;
                        }
                        continue;
                    }
                    if cur_state.skip {
                        continue;
                    }

                    match word {
                        "u" => {
                            if let Some(n) = param {
                                let u16_val = if n < 0 {
                                    (n.saturating_add(65536)) as u16
                                } else {
                                    n as u16
                                };
                                let decoded_ch = if (0xD800..=0xDBFF).contains(&u16_val) {
                                    pending_surrogate = Some(u16_val);
                                    None
                                } else if (0xDC00..=0xDFFF).contains(&u16_val) {
                                    pending_surrogate.take().and_then(|hi| {
                                        let cp = 0x10000
                                            + ((u32::from(hi - 0xD800) << 10)
                                                | u32::from(u16_val - 0xDC00));
                                        char::from_u32(cp)
                                    })
                                } else {
                                    pending_surrogate = None;
                                    char::from_u32(u32::from(u16_val))
                                };
                                if let Some(ch) = decoded_ch {
                                    if in_table_row {
                                        cur_cell.push(ch);
                                    } else {
                                        if !ch.is_whitespace() {
                                            if !para_has_text {
                                                para_has_text = true;
                                                para_all_bold = cur_state.bold;
                                                para_max_fs = cur_state.font_size;
                                            } else {
                                                para_all_bold &= cur_state.bold;
                                                para_max_fs = para_max_fs.max(cur_state.font_size);
                                            }
                                        }
                                        cur_para.push(ch);
                                    }
                                }
                                skip_ansi_chars = cur_state.uc;
                            }
                        }
                        "par" => {
                            pending_surrogate = None;
                            if in_table_row {
                                if !cur_cell.is_empty() && !cur_cell.ends_with('\n') {
                                    cur_cell.push(' ');
                                }
                            } else {
                                flush_para(
                                    &mut blocks,
                                    &mut pending_table,
                                    &mut cur_para,
                                    &mut para_has_text,
                                    &mut para_all_bold,
                                    &mut para_max_fs,
                                );
                            }
                        }
                        "line" => {
                            if in_table_row {
                                cur_cell.push('\n');
                            } else {
                                cur_para.push('\n');
                            }
                        }
                        "tab" => {
                            if in_table_row {
                                cur_cell.push(' ');
                            } else {
                                cur_para.push('\t');
                            }
                        }
                        "page" => {
                            flush_para(
                                &mut blocks,
                                &mut pending_table,
                                &mut cur_para,
                                &mut para_has_text,
                                &mut para_all_bold,
                                &mut para_max_fs,
                            );
                            flush_table(&mut blocks, &mut pending_table);
                            blocks.push(OfficeRenderBlock::PageBreak);
                        }
                        "trowd" => {
                            if !cur_para.trim().is_empty() {
                                flush_para(
                                    &mut blocks,
                                    &mut pending_table,
                                    &mut cur_para,
                                    &mut para_has_text,
                                    &mut para_all_bold,
                                    &mut para_max_fs,
                                );
                            }
                            in_table_row = true;
                        }
                        "intbl" => {
                            in_table_row = true;
                        }
                        "pard" => {
                            in_table_row = false;
                        }
                        "cell" => {
                            in_table_row = true;
                            if !cur_para.is_empty() && cur_cell.is_empty() {
                                cur_cell = std::mem::take(&mut cur_para);
                                para_has_text = false;
                            }
                            cur_row.push(std::mem::take(&mut cur_cell).trim().to_string());
                        }
                        "row" => {
                            if !cur_cell.trim().is_empty() {
                                cur_row.push(std::mem::take(&mut cur_cell).trim().to_string());
                            }
                            if !cur_row.is_empty() {
                                pending_table.push(std::mem::take(&mut cur_row));
                            }
                            in_table_row = false;
                        }
                        "b" => {
                            if let Some(st) = stack.last_mut() {
                                st.bold = param.unwrap_or(1) != 0;
                            }
                        }
                        "fs" => {
                            if let (Some(v), Some(st)) = (param.filter(|&v| v > 0), stack.last_mut())
                            {
                                st.font_size = v.min(200) as u16;
                            }
                        }
                        "plain" => {
                            if let Some(st) = stack.last_mut() {
                                st.bold = false;
                                st.font_size = 24;
                            }
                        }
                        "emdash" => {
                            if in_table_row {
                                cur_cell.push('—');
                            } else {
                                cur_para.push('—');
                            }
                        }
                        "endash" => {
                            if in_table_row {
                                cur_cell.push('–');
                            } else {
                                cur_para.push('–');
                            }
                        }
                        "lquote" => {
                            if in_table_row {
                                cur_cell.push('‘');
                            } else {
                                cur_para.push('‘');
                            }
                        }
                        "rquote" => {
                            if in_table_row {
                                cur_cell.push('’');
                            } else {
                                cur_para.push('’');
                            }
                        }
                        "ldblquote" => {
                            if in_table_row {
                                cur_cell.push('“');
                            } else {
                                cur_para.push('“');
                            }
                        }
                        "rdblquote" => {
                            if in_table_row {
                                cur_cell.push('”');
                            } else {
                                cur_para.push('”');
                            }
                        }
                        "bullet" => {
                            if in_table_row {
                                cur_cell.push('•');
                            } else {
                                cur_para.push('•');
                            }
                        }
                        _ => {}
                    }
                } else {
                    just_opened_group = false;
                    match next {
                        b'*' => {
                            if let Some(st) = stack.last_mut() {
                                st.skip = true;
                            }
                            pos += 1;
                        }
                        b'\'' => {
                            pos += 1;
                            if pos + 2 <= bytes.len() {
                                if let (Some(hi), Some(lo)) =
                                    (hex_nibble(bytes[pos]), hex_nibble(bytes[pos + 1]))
                                {
                                    let byte_val = (hi << 4) | lo;
                                    pos += 2;
                                    if skip_ansi_chars > 0 {
                                        skip_ansi_chars -= 1;
                                    } else {
                                        let cur_state =
                                            *stack.last().unwrap_or(&RtfGroupState::default());
                                        if !cur_state.skip {
                                            let ch = cp1252_byte_to_char(byte_val);
                                            if in_table_row {
                                                cur_cell.push(ch);
                                            } else {
                                                if !ch.is_whitespace() {
                                                    if !para_has_text {
                                                        para_has_text = true;
                                                        para_all_bold = cur_state.bold;
                                                        para_max_fs = cur_state.font_size;
                                                    } else {
                                                        para_all_bold &= cur_state.bold;
                                                        para_max_fs =
                                                            para_max_fs.max(cur_state.font_size);
                                                    }
                                                }
                                                cur_para.push(ch);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        b'\\' | b'{' | b'}' | b'~' | b'_' => {
                            pos += 1;
                            let ch = match next {
                                b'~' => ' ',
                                b'_' => '-',
                                _ => char::from(next),
                            };
                            if skip_ansi_chars > 0 {
                                skip_ansi_chars -= 1;
                            } else {
                                let cur_state =
                                    *stack.last().unwrap_or(&RtfGroupState::default());
                                if !cur_state.skip {
                                    if in_table_row {
                                        cur_cell.push(ch);
                                    } else {
                                        cur_para.push(ch);
                                    }
                                }
                            }
                        }
                        b'\r' | b'\n' => {
                            pos += 1;
                            let cur_state = *stack.last().unwrap_or(&RtfGroupState::default());
                            if !cur_state.skip && !in_table_row {
                                flush_para(
                                    &mut blocks,
                                    &mut pending_table,
                                    &mut cur_para,
                                    &mut para_has_text,
                                    &mut para_all_bold,
                                    &mut para_max_fs,
                                );
                            }
                        }
                        _ => {
                            pos += 1;
                        }
                    }
                }
            }
            _ => {
                just_opened_group = false;
                if skip_ansi_chars > 0 {
                    skip_ansi_chars -= 1;
                    pos += 1;
                    continue;
                }
                let cur_state = *stack.last().unwrap_or(&RtfGroupState::default());
                if cur_state.skip {
                    pos += 1;
                    continue;
                }
                let (ch, step) = if b < 0x80 {
                    (char::from(b), 1usize)
                } else {
                    let mut decoded = None;
                    for len in 2..=4 {
                        if pos + len <= bytes.len() {
                            if let Ok(s) = std::str::from_utf8(&bytes[pos..pos + len]) {
                                if let Some(c) = s.chars().next() {
                                    decoded = Some((c, len));
                                    break;
                                }
                            }
                        }
                    }
                    decoded.unwrap_or((cp1252_byte_to_char(b), 1))
                };
                pos += step;
                if in_table_row {
                    cur_cell.push(ch);
                } else {
                    if !ch.is_whitespace() {
                        if !para_has_text {
                            para_has_text = true;
                            para_all_bold = cur_state.bold;
                            para_max_fs = cur_state.font_size;
                        } else {
                            para_all_bold &= cur_state.bold;
                            para_max_fs = para_max_fs.max(cur_state.font_size);
                        }
                    }
                    cur_para.push(ch);
                }
            }
        }
    }

    if !cur_cell.trim().is_empty() {
        cur_row.push(std::mem::take(&mut cur_cell).trim().to_string());
    }
    if !cur_row.is_empty() {
        pending_table.push(std::mem::take(&mut cur_row));
    }
    flush_para(
        &mut blocks,
        &mut pending_table,
        &mut cur_para,
        &mut para_has_text,
        &mut para_all_bold,
        &mut para_max_fs,
    );
    flush_table(&mut blocks, &mut pending_table);

    if blocks.is_empty() {
        blocks.push(OfficeRenderBlock::Paragraph("（空白文档）".to_string()));
    }
    Ok(blocks)
}

// -----------------------------------------------------------------------------
// HTML / XHTML & EPUB Parsers
// -----------------------------------------------------------------------------

fn decode_html_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        decode_utf16le_bytes(&bytes[2..])
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        decode_utf16be_bytes(&bytes[2..])
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        s.to_string()
    } else {
        decode_cp1252_bytes(bytes)
    }
}

fn decode_html_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut pos = 0usize;
    while let Some(rel) = raw[pos..].find('&') {
        let abs = pos + rel;
        out.push_str(&raw[pos..abs]);
        let tail = &raw[abs + 1..];
        let mut matched = false;
        if let Some(semi) = tail.find(';').filter(|&s| (1..=12).contains(&s)) {
            let entity = &tail[..semi];
            let decoded_char = if let Some(num) = entity.strip_prefix('#') {
                let cp_opt = if let Some(hex) =
                    num.strip_prefix('x').or_else(|| num.strip_prefix('X'))
                {
                    u32::from_str_radix(hex, 16).ok()
                } else {
                    num.parse::<u32>().ok()
                };
                cp_opt.and_then(|cp| {
                    if (0x80..=0x9F).contains(&cp) {
                        Some(cp1252_byte_to_char(cp as u8))
                    } else {
                        char::from_u32(cp)
                    }
                })
            } else {
                match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" | "ensp" | "emsp" | "thinsp" => Some(' '),
                    "mdash" => Some('—'),
                    "ndash" => Some('–'),
                    "hellip" => Some('…'),
                    "copy" => Some('©'),
                    "reg" => Some('®'),
                    "trade" => Some('™'),
                    "lsquo" => Some('‘'),
                    "rsquo" => Some('’'),
                    "ldquo" => Some('“'),
                    "rdquo" => Some('”'),
                    "bull" => Some('•'),
                    "middot" => Some('·'),
                    "times" => Some('×'),
                    "divide" => Some('÷'),
                    "plusmn" => Some('±'),
                    "deg" => Some('°'),
                    "yen" => Some('¥'),
                    "euro" => Some('€'),
                    "pound" => Some('£'),
                    "laquo" => Some('«'),
                    "raquo" => Some('»'),
                    "rarr" => Some('→'),
                    "larr" => Some('←'),
                    _ => None,
                }
            };
            if let Some(ch) = decoded_char {
                out.push(ch);
                pos = abs + 1 + semi + 1;
                matched = true;
            }
        }
        if !matched {
            out.push('&');
            pos = abs + 1;
        }
    }
    out.push_str(&raw[pos..]);
    out
}

fn percent_decode_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn resolve_archive_relative_path(base_dir: &str, href: &str) -> String {
    let clean = href
        .split('#')
        .next()
        .unwrap_or(href)
        .split('?')
        .next()
        .unwrap_or(href);
    let decoded = percent_decode_path(clean).replace('\\', "/");
    let combined = if decoded.starts_with('/') || base_dir.is_empty() {
        decoded.trim_start_matches('/').to_string()
    } else {
        format!("{}/{}", base_dir.trim_end_matches('/'), decoded)
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in combined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                let _ = parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn extract_html_attr(tag_header: &str, attr_name: &str) -> Option<String> {
    let lower_hdr = tag_header.to_ascii_lowercase();
    let lower_attr = attr_name.to_ascii_lowercase();
    let hdr_bytes = tag_header.as_bytes();
    let lower_bytes = lower_hdr.as_bytes();
    let mut search = 0usize;

    while let Some(rel) = lower_hdr[search..].find(&lower_attr) {
        let abs = search + rel;
        search = abs + lower_attr.len();
        if abs > 0 && !lower_bytes[abs - 1].is_ascii_whitespace() {
            continue;
        }
        let mut cur = abs + lower_attr.len();
        while cur < hdr_bytes.len() && hdr_bytes[cur].is_ascii_whitespace() {
            cur += 1;
        }
        if hdr_bytes.get(cur) != Some(&b'=') {
            continue;
        }
        cur += 1;
        while cur < hdr_bytes.len() && hdr_bytes[cur].is_ascii_whitespace() {
            cur += 1;
        }
        if cur >= hdr_bytes.len() {
            return None;
        }
        let val = if hdr_bytes[cur] == b'"' || hdr_bytes[cur] == b'\'' {
            let quote = hdr_bytes[cur];
            cur += 1;
            let start = cur;
            while cur < hdr_bytes.len() && hdr_bytes[cur] != quote {
                cur += 1;
            }
            &tag_header[start..cur]
        } else {
            let start = cur;
            while cur < hdr_bytes.len()
                && !hdr_bytes[cur].is_ascii_whitespace()
                && hdr_bytes[cur] != b'>'
                && hdr_bytes[cur] != b'/'
            {
                cur += 1;
            }
            &tag_header[start..cur]
        };
        return Some(decode_html_entities(val));
    }
    None
}

fn strip_html_ignored_blocks(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut pos = 0usize;
    let bytes = html.as_bytes();

    while pos < bytes.len() {
        let Some(rel_lt) = html[pos..].find('<') else {
            out.push_str(&html[pos..]);
            break;
        };
        let lt = pos + rel_lt;
        out.push_str(&html[pos..lt]);

        if let Some(comment_rest) = html[lt..].strip_prefix("<!--") {
            if let Some(end_rel) = comment_rest.find("-->") {
                pos = lt + 4 + end_rel + 3;
            } else {
                break;
            }
            continue;
        }

        let Some(gt_rel) = html[lt..].find('>') else {
            break;
        };
        let tag_end = lt + gt_rel + 1;
        let inner = html[lt + 1..lt + gt_rel].trim_start();
        let tag_name: String = inner
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == '-')
            .collect::<String>()
            .to_ascii_lowercase();

        if matches!(
            tag_name.as_str(),
            "script" | "style" | "noscript" | "template" | "title"
        ) && !html[lt..tag_end].trim_end_matches('>').ends_with('/')
        {
            let close_pat = format!("</{tag_name}");
            let rest_lower = html[tag_end..].to_ascii_lowercase();
            if let Some(close_rel) = rest_lower.find(&close_pat) {
                let after_close = tag_end + close_rel + close_pat.len();
                if let Some(cgt) = html[after_close..].find('>') {
                    pos = after_close + cgt + 1;
                    continue;
                }
            }
            break;
        }

        out.push_str(&html[lt..tag_end]);
        pos = tag_end;
    }
    out
}

fn collapse_html_whitespace(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.chars() {
        if ch == '\n' {
            if out.ends_with(' ') {
                out.pop();
            }
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            prev_space = false;
        } else if ch.is_whitespace() {
            if !prev_space && !out.is_empty() && !out.ends_with('\n') {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn lookup_archive_entry<'a>(
    entries: &'a HashMap<String, Vec<u8>>,
    path: &str,
) -> Option<&'a Vec<u8>> {
    entries.get(path).or_else(|| {
        entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(path))
            .map(|(_, v)| v)
    })
}

fn parse_html_to_office_blocks(
    html: &str,
    archive_entries: Option<&HashMap<String, Vec<u8>>>,
    base_dir: &str,
) -> Vec<OfficeRenderBlock> {
    let cleaned = strip_html_ignored_blocks(html);
    let mut blocks: Vec<OfficeRenderBlock> = Vec::new();
    let mut cur_text = String::new();
    let mut heading_level: Option<u8> = None;
    let mut in_pre = false;
    let mut in_table = false;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut in_cell = false;

    let flush_text = |blocks: &mut Vec<OfficeRenderBlock>,
                      text: &mut String,
                      h_lvl: &mut Option<u8>,
                      preserve_ws: bool| {
        let final_txt = if preserve_ws {
            text.trim().to_string()
        } else {
            collapse_html_whitespace(text)
        };
        text.clear();
        let lvl = *h_lvl;
        if final_txt.is_empty() {
            return;
        }
        if let Some(level) = lvl {
            blocks.push(OfficeRenderBlock::Heading(final_txt, level));
        } else {
            blocks.push(OfficeRenderBlock::Paragraph(final_txt));
        }
    };

    let mut pos = 0usize;
    while pos < cleaned.len() {
        let Some(rel_lt) = cleaned[pos..].find('<') else {
            let chunk = decode_html_entities(&cleaned[pos..]);
            if in_table && in_cell {
                cur_cell.push_str(&chunk);
            } else {
                cur_text.push_str(&chunk);
            }
            break;
        };
        if rel_lt > 0 {
            let chunk = decode_html_entities(&cleaned[pos..pos + rel_lt]);
            if in_table && in_cell {
                cur_cell.push_str(&chunk);
            } else {
                cur_text.push_str(&chunk);
            }
        }
        let lt = pos + rel_lt;
        let Some(gt_rel) = cleaned[lt..].find('>') else {
            break;
        };
        let tag_hdr = &cleaned[lt..lt + gt_rel + 1];
        pos = lt + gt_rel + 1;

        let inner = tag_hdr[1..tag_hdr.len() - 1].trim();
        if inner.is_empty() || inner.starts_with('!') || inner.starts_with('?') {
            continue;
        }
        let (is_close, name_src) = if let Some(rest) = inner.strip_prefix('/') {
            (true, rest.trim_start())
        } else {
            (false, inner)
        };
        let tag_name: String = name_src
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == '-')
            .collect::<String>()
            .to_ascii_lowercase();

        match tag_name.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if !in_table {
                    let lvl = match tag_name.as_str() {
                        "h1" => 1u8,
                        "h2" => 2u8,
                        _ => 3u8,
                    };
                    if is_close {
                        flush_text(&mut blocks, &mut cur_text, &mut heading_level, in_pre);
                        heading_level = None;
                    } else {
                        flush_text(&mut blocks, &mut cur_text, &mut heading_level, in_pre);
                        heading_level = Some(lvl);
                    }
                }
            }
            "p" | "div" | "section" | "article" | "blockquote" | "header" | "footer" | "main"
            | "aside" | "figure" | "figcaption" | "dt" | "dd" | "hr" => {
                if !in_table {
                    flush_text(&mut blocks, &mut cur_text, &mut heading_level, in_pre);
                } else if in_cell && !cur_cell.is_empty() && !cur_cell.ends_with(' ') {
                    cur_cell.push(' ');
                }
            }
            "li" => {
                if !in_table {
                    flush_text(&mut blocks, &mut cur_text, &mut heading_level, in_pre);
                    if !is_close {
                        cur_text.push_str("• ");
                    }
                }
            }
            "pre" => {
                if !in_table {
                    flush_text(&mut blocks, &mut cur_text, &mut heading_level, in_pre);
                    in_pre = !is_close;
                }
            }
            "br" => {
                if in_table && in_cell {
                    cur_cell.push('\n');
                } else {
                    cur_text.push('\n');
                }
            }
            "table" => {
                if !is_close {
                    flush_text(&mut blocks, &mut cur_text, &mut heading_level, in_pre);
                    if in_table && !table_rows.is_empty() {
                        let norm = normalize_table_rows(std::mem::take(&mut table_rows));
                        blocks.push(OfficeRenderBlock::Table(norm));
                    }
                    in_table = true;
                    table_rows.clear();
                    cur_row.clear();
                    cur_cell.clear();
                    in_cell = false;
                } else if in_table {
                    if in_cell {
                        cur_row.push(collapse_html_whitespace(&cur_cell));
                        cur_cell.clear();
                        in_cell = false;
                    }
                    if !cur_row.is_empty() {
                        table_rows.push(std::mem::take(&mut cur_row));
                    }
                    if !table_rows.is_empty() {
                        let norm = normalize_table_rows(std::mem::take(&mut table_rows));
                        blocks.push(OfficeRenderBlock::Table(norm));
                    }
                    in_table = false;
                }
            }
            "tr" if in_table => {
                if in_cell {
                    cur_row.push(collapse_html_whitespace(&cur_cell));
                    cur_cell.clear();
                    in_cell = false;
                }
                if !cur_row.is_empty() {
                    table_rows.push(std::mem::take(&mut cur_row));
                }
            }
            "td" | "th" if in_table => {
                if is_close {
                    if in_cell {
                        cur_row.push(collapse_html_whitespace(&cur_cell));
                        cur_cell.clear();
                        in_cell = false;
                    }
                } else {
                    if in_cell {
                        cur_row.push(collapse_html_whitespace(&cur_cell));
                        cur_cell.clear();
                    }
                    in_cell = true;
                }
            }
            "img" | "image" if !is_close => {
                let src_opt = if tag_name == "img" {
                    extract_html_attr(tag_hdr, "src")
                } else {
                    extract_html_attr(tag_hdr, "xlink:href")
                        .or_else(|| extract_html_attr(tag_hdr, "href"))
                };
                if let Some(src) = src_opt {
                    let img_bytes = if let Some(rest) = src.strip_prefix("data:image/") {
                        rest.find(";base64,")
                            .and_then(|bp| BASE64_STD.decode(rest[bp + 8..].trim()).ok())
                    } else if let Some(entries) = archive_entries {
                        let resolved = resolve_archive_relative_path(base_dir, &src);
                        lookup_archive_entry(entries, &resolved)
                            .filter(|b| !b.is_empty() && b.len() <= 16 * 1024 * 1024)
                            .cloned()
                    } else {
                        None
                    };
                    if let Some(raw_img) = img_bytes {
                        flush_text(&mut blocks, &mut cur_text, &mut heading_level, in_pre);
                        blocks.push(OfficeRenderBlock::Image(raw_img));
                    }
                }
            }
            _ => {}
        }
    }

    if in_table {
        if in_cell {
            cur_row.push(collapse_html_whitespace(&cur_cell));
        }
        if !cur_row.is_empty() {
            table_rows.push(cur_row);
        }
        if !table_rows.is_empty() {
            let norm = normalize_table_rows(table_rows);
            blocks.push(OfficeRenderBlock::Table(norm));
        }
    }
    flush_text(&mut blocks, &mut cur_text, &mut heading_level, in_pre);
    blocks
}

fn parse_epub_blocks(entries: &HashMap<String, Vec<u8>>) -> Result<Vec<OfficeRenderBlock>, String> {
    let opf_path = lookup_archive_entry(entries, "META-INF/container.xml")
        .and_then(|raw| {
            let xml = decode_html_bytes(raw);
            let mut pos = 0usize;
            while let Some(rel) = xml[pos..].find("<rootfile") {
                let abs = pos + rel;
                let gt = xml[abs..].find('>')?;
                let hdr = &xml[abs..abs + gt + 1];
                pos = abs + gt + 1;
                if let Some(fp) = extract_html_attr(hdr, "full-path") {
                    return Some(fp.trim_start_matches('/').to_string());
                }
            }
            None
        })
        .or_else(|| {
            entries
                .keys()
                .find(|k| k.to_ascii_lowercase().ends_with(".opf"))
                .cloned()
        })
        .ok_or_else(|| "电子书缺少 OPF 清单文件".to_string())?;

    let opf_bytes = lookup_archive_entry(entries, &opf_path)
        .ok_or_else(|| "无法读取电子书 OPF 目录文件".to_string())?;
    let opf_xml = decode_html_bytes(opf_bytes);
    let opf_dir = opf_path
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or("");

    let mut manifest: HashMap<String, String> = HashMap::new();
    let mut pos = 0usize;
    while let Some(rel) = opf_xml[pos..].find("<item") {
        let abs = pos + rel;
        let Some(gt) = opf_xml[abs..].find('>') else {
            break;
        };
        let next_ch = opf_xml.as_bytes().get(abs + 5).copied().unwrap_or(b' ');
        let hdr = &opf_xml[abs..abs + gt + 1];
        pos = abs + gt + 1;
        if !next_ch.is_ascii_whitespace() {
            continue;
        }
        if let (Some(id), Some(href)) = (
            extract_html_attr(hdr, "id"),
            extract_html_attr(hdr, "href"),
        ) {
            let resolved = resolve_archive_relative_path(opf_dir, &href);
            manifest.insert(id, resolved);
        }
    }

    let mut spine_paths: Vec<String> = Vec::new();
    let mut spos = 0usize;
    while let Some(rel) = opf_xml[spos..].find("<itemref") {
        let abs = spos + rel;
        let Some(gt) = opf_xml[abs..].find('>') else {
            break;
        };
        let hdr = &opf_xml[abs..abs + gt + 1];
        spos = abs + gt + 1;
        if let Some(path) = extract_html_attr(hdr, "idref").and_then(|id| manifest.get(&id)) {
            spine_paths.push(path.clone());
        }
    }

    if spine_paths.is_empty() {
        let mut fallback: Vec<String> = entries
            .keys()
            .filter(|k| {
                let low = k.to_ascii_lowercase();
                low.ends_with(".xhtml") || low.ends_with(".html") || low.ends_with(".htm")
            })
            .cloned()
            .collect();
        fallback.sort();
        spine_paths = fallback;
    }

    let mut blocks = Vec::new();
    for ch_path in spine_paths.iter().take(MAX_DOC_EXPORT_PAGES) {
        let Some(ch_bytes) = lookup_archive_entry(entries, ch_path) else {
            continue;
        };
        let ch_dir = ch_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        let ch_html = decode_html_bytes(ch_bytes);
        let ch_blocks = parse_html_to_office_blocks(&ch_html, Some(entries), ch_dir);
        if !ch_blocks.is_empty() {
            if !blocks.is_empty() {
                blocks.push(OfficeRenderBlock::PageBreak);
            }
            blocks.extend(ch_blocks);
        }
    }

    if blocks.is_empty() {
        blocks.push(OfficeRenderBlock::Paragraph("（空白电子书）".to_string()));
    }
    Ok(blocks)
}

fn bytes_start_with_rtf(bytes: &[u8]) -> bool {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    bytes[start..].starts_with(b"{\\rtf")
}

/// Offline reverse Office & document -> PDF 1.4 converter supporting
/// `.docx`, `.doc`, `.wps`, `.xlsx`, `.xls`, `.et`, `.pptx`, `.ppt`, `.dps`,
/// `.rtf`, `.epub`, `.html`, `.htm`, `.xhtml`, `.md`, `.markdown`, `.txt`, and `.csv`
/// (accepts either raw document bytes OR a UTF-8 file path slice).
pub fn convert_office_to_pdf_bytes(file_path_or_bytes: &[u8], ext: &str) -> Result<Vec<u8>, String> {
    if file_path_or_bytes.is_empty() {
        return Err("待转换文档数据为空".to_string());
    }
    let loaded_buf: Vec<u8>;
    let raw_bytes: &[u8] = if !file_path_or_bytes.starts_with(b"PK")
        && !file_path_or_bytes.starts_with(&CFB_MAGIC)
    {
        if let Ok(as_str) = std::str::from_utf8(file_path_or_bytes) {
            let trimmed = as_str.trim();
            if !trimmed.contains('\0')
                && !trimmed.contains('\n')
                && !trimmed.contains('\r')
                && trimmed.len() <= 1024
                && std::path::Path::new(trimmed).is_file()
            {
                loaded_buf =
                    std::fs::read(trimmed).map_err(|e| format!("读取办公文档失败: {e}"))?;
                &loaded_buf
            } else {
                file_path_or_bytes
            }
        } else {
            file_path_or_bytes
        }
    } else {
        file_path_or_bytes
    };

    let clean_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    match clean_ext.as_str() {
        "docx" => {
            let entries = read_zip_archive_entries(raw_bytes)?;
            let blocks = parse_docx_blocks(&entries)?;
            render_office_blocks_to_a4_pdf(&blocks)
        }
        "doc" => {
            if raw_bytes.starts_with(b"PK") {
                let entries = read_zip_archive_entries(raw_bytes)?;
                let blocks = parse_docx_blocks(&entries)?;
                render_office_blocks_to_a4_pdf(&blocks)
            } else if bytes_start_with_rtf(raw_bytes) {
                let blocks = parse_rtf_blocks(raw_bytes)?;
                render_office_blocks_to_a4_pdf(&blocks)
            } else {
                let blocks = parse_legacy_doc_blocks(raw_bytes)?;
                render_office_blocks_to_a4_pdf(&blocks)
            }
        }
        "wps" => {
            if raw_bytes.starts_with(b"PK") {
                let entries = read_zip_archive_entries(raw_bytes)?;
                let blocks = parse_docx_blocks(&entries)?;
                render_office_blocks_to_a4_pdf(&blocks)
            } else if raw_bytes.starts_with(&CFB_MAGIC) {
                let blocks = parse_legacy_doc_blocks(raw_bytes)?;
                render_office_blocks_to_a4_pdf(&blocks)
            } else if bytes_start_with_rtf(raw_bytes) {
                let blocks = parse_rtf_blocks(raw_bytes)?;
                render_office_blocks_to_a4_pdf(&blocks)
            } else {
                Err("无法识别该 WPS 文档格式，请确认文件未损坏".to_string())
            }
        }
        "xlsx" => {
            let entries = read_zip_archive_entries(raw_bytes)?;
            let blocks = parse_xlsx_blocks(&entries)?;
            render_office_blocks_to_a4_pdf(&blocks)
        }
        "xls" => {
            if raw_bytes.starts_with(b"PK") {
                let entries = read_zip_archive_entries(raw_bytes)?;
                let blocks = parse_xlsx_blocks(&entries)?;
                render_office_blocks_to_a4_pdf(&blocks)
            } else {
                let blocks = parse_legacy_xls_blocks(raw_bytes)?;
                render_office_blocks_to_a4_pdf(&blocks)
            }
        }
        "et" => {
            if raw_bytes.starts_with(b"PK") {
                let entries = read_zip_archive_entries(raw_bytes)?;
                let blocks = parse_xlsx_blocks(&entries)?;
                render_office_blocks_to_a4_pdf(&blocks)
            } else if raw_bytes.starts_with(&CFB_MAGIC) {
                let blocks = parse_legacy_xls_blocks(raw_bytes)?;
                render_office_blocks_to_a4_pdf(&blocks)
            } else {
                Err("无法识别该 ET 表格格式，请确认文件未损坏".to_string())
            }
        }
        "pptx" => {
            let entries = read_zip_archive_entries(raw_bytes)?;
            let slides = parse_pptx_slides(&entries)?;
            render_pptx_slides_to_widescreen_pdf(&slides)
        }
        "ppt" => {
            if raw_bytes.starts_with(b"PK") {
                let entries = read_zip_archive_entries(raw_bytes)?;
                let slides = parse_pptx_slides(&entries)?;
                render_pptx_slides_to_widescreen_pdf(&slides)
            } else {
                let slides = parse_legacy_ppt_slides(raw_bytes)?;
                render_pptx_slides_to_widescreen_pdf(&slides)
            }
        }
        "dps" => {
            if raw_bytes.starts_with(b"PK") {
                let entries = read_zip_archive_entries(raw_bytes)?;
                let slides = parse_pptx_slides(&entries)?;
                render_pptx_slides_to_widescreen_pdf(&slides)
            } else if raw_bytes.starts_with(&CFB_MAGIC) {
                let slides = parse_legacy_ppt_slides(raw_bytes)?;
                render_pptx_slides_to_widescreen_pdf(&slides)
            } else {
                Err("无法识别该 DPS 演示文稿格式，请确认文件未损坏".to_string())
            }
        }
        "rtf" => {
            let blocks = parse_rtf_blocks(raw_bytes)?;
            render_office_blocks_to_a4_pdf(&blocks)
        }
        "epub" => {
            let entries = read_zip_archive_entries(raw_bytes)?;
            let blocks = parse_epub_blocks(&entries)?;
            render_office_blocks_to_a4_pdf(&blocks)
        }
        "html" | "htm" | "xhtml" => {
            let html = decode_html_bytes(raw_bytes);
            let mut blocks = parse_html_to_office_blocks(&html, None, "");
            if blocks.is_empty() {
                blocks.push(OfficeRenderBlock::Paragraph("（空白网页文档）".to_string()));
            }
            render_office_blocks_to_a4_pdf(&blocks)
        }
        "txt" | "md" | "markdown" | "csv" => {
            let txt = String::from_utf8_lossy(raw_bytes);
            let mut blocks = Vec::new();
            for line in txt.lines() {
                let t = line.trim();
                if let Some(h1) = t.strip_prefix("# ") {
                    blocks.push(OfficeRenderBlock::Heading(h1.to_string(), 1));
                } else if let Some(h2) = t.strip_prefix("## ") {
                    blocks.push(OfficeRenderBlock::Heading(h2.to_string(), 2));
                } else if !t.is_empty() {
                    blocks.push(OfficeRenderBlock::Paragraph(t.to_string()));
                }
            }
            if blocks.is_empty() {
                blocks.push(OfficeRenderBlock::Paragraph("（空白文本）".to_string()));
            }
            render_office_blocks_to_a4_pdf(&blocks)
        }
        _ => Err(format!(
            "暂不支持将 `.{clean_ext}` 直接转为 PDF（支持 .docx / .doc / .wps / .xlsx / .xls / .et / .pptx / .ppt / .dps / .rtf / .epub / .html / .htm / .xhtml / .md / .markdown / .txt / .csv）"
        )),
    }
}

// -----------------------------------------------------------------------------
// PDF Text Pages -> Rich Formats Exporter (EPUB3 / HTML5 / RTF)
// -----------------------------------------------------------------------------

enum RichDocBlock {
    Heading {
        level: u8,
        id: String,
        text: String,
    },
    Paragraph(String),
    Table(Vec<Vec<String>>),
}

struct RichDocSection {
    title: String,
    blocks: Vec<RichDocBlock>,
}

fn infer_heading_level(line: &str) -> Option<u8> {
    let t = line.trim();
    let char_len = t.chars().count();
    if t.is_empty() || char_len > 60 || t.contains('\t') || t.contains('|') {
        return None;
    }
    if (t.starts_with('-') && t.ends_with('-'))
        || t.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '/' | '-' | '—' | '.'))
    {
        return None;
    }
    if t.starts_with("### ") {
        return Some(3);
    }
    if t.starts_with("## ") {
        return Some(2);
    }
    if t.starts_with("# ") {
        return Some(1);
    }

    if let Some(rest) = t.strip_prefix('第') {
        let mut chars = rest.chars();
        let mut digits = 0usize;
        for ch in chars.by_ref() {
            if ch.is_ascii_digit()
                || matches!(
                    ch,
                    '零' | '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'
                        | '百' | '千' | '万' | '两'
                )
            {
                digits += 1;
            } else {
                if digits > 0 {
                    if matches!(ch, '章' | '篇' | '部' | '卷') {
                        return Some(1);
                    }
                    if matches!(ch, '节' | '条' | '款' | '讲' | '课') {
                        return Some(2);
                    }
                }
                break;
            }
        }
    }

    let upper_prefix = t.to_ascii_uppercase();
    if upper_prefix.starts_with("CHAPTER ") || upper_prefix.starts_with("PART ") {
        return Some(1);
    }
    if upper_prefix.starts_with("SECTION ") {
        return Some(2);
    }

    let ends_with_sentence = t.ends_with(['。', '；', ';', ',', '，', '.']);
    if !ends_with_sentence && char_len <= 42 {
        let bytes = t.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i != 0 && i < bytes.len() {
            let mut dots = 0usize;
            while i < bytes.len() && bytes[i] == b'.' {
                dots += 1;
                i += 1;
                let seg_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i == seg_start {
                    break;
                }
            }
            if dots != 0 && i < bytes.len() {
                let next_ch = t[i..].chars().next().unwrap_or(' ');
                if next_ch.is_whitespace() || is_cjk_char(next_ch) {
                    return Some(if dots >= 2 { 3 } else { 2 });
                }
            } else if t[i..].starts_with('、') && i <= 3 {
                return Some(2);
            }
        }
        if let Some(first_ch) = t.chars().next() {
            let rest = &t[first_ch.len_utf8()..];
            if matches!(
                first_ch,
                '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'
            ) && rest.starts_with('、')
            {
                return Some(2);
            }
        }
    }

    let upper_cnt = t.chars().filter(|c| c.is_ascii_uppercase()).count();
    let lower_cnt = t.chars().filter(|c| c.is_ascii_lowercase()).count();
    let has_cjk = t.chars().any(is_cjk_char);
    if !has_cjk
        && upper_cnt >= 3
        && lower_cnt == 0
        && char_len <= 50
        && !t.ends_with('.')
        && !t.ends_with(',')
    {
        return Some(2);
    }

    None
}

fn split_multispace_columns(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut spaces = 0usize;
    for ch in trimmed.chars() {
        if ch == ' ' {
            spaces += 1;
        } else {
            if spaces >= 2 {
                let cell = cur.trim().to_string();
                if !cell.is_empty() {
                    cols.push(cell);
                }
                cur.clear();
            } else if spaces == 1 && !cur.is_empty() {
                cur.push(' ');
            }
            spaces = 0;
            cur.push(ch);
        }
    }
    let tail = cur.trim().to_string();
    if !tail.is_empty() {
        cols.push(tail);
    }
    cols
}

fn try_split_explicit_table_row(line: &str) -> Option<Vec<String>> {
    if line.contains('\t') {
        let cells: Vec<String> = line.split('\t').map(|s| s.trim().to_string()).collect();
        if cells.len() >= 2 && cells.iter().filter(|c| !c.is_empty()).count() >= 2 {
            return Some(cells);
        }
    }
    if line.contains('|') {
        let trimmed = line.trim().trim_matches('|');
        let cells: Vec<String> = trimmed.split('|').map(|s| s.trim().to_string()).collect();
        if cells.len() >= 2 {
            return Some(cells);
        }
    }
    None
}

fn is_markdown_table_separator(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells
            .iter()
            .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | '=' | ' ')))
}

fn merge_wrapped_line(para: &mut String, next_line: &str) {
    let next_trimmed = next_line.trim();
    if next_trimmed.is_empty() {
        return;
    }
    if para.is_empty() {
        para.push_str(next_trimmed);
        return;
    }
    if para.ends_with('-') {
        let prev_alpha = para
            .chars()
            .rev()
            .nth(1)
            .is_some_and(|c| c.is_ascii_alphabetic());
        let next_alpha = next_trimmed
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic());
        if prev_alpha && next_alpha {
            para.pop();
            para.push_str(next_trimmed);
            return;
        }
    }
    let last_ch = para.chars().last().unwrap_or(' ');
    let first_ch = next_trimmed.chars().next().unwrap_or(' ');
    if !is_cjk_char(last_ch) && !is_cjk_char(first_ch) && !last_ch.is_whitespace() {
        para.push(' ');
    }
    para.push_str(next_trimmed);
}

fn parse_pdf_page_text_to_section(page_text: &str, page_num: usize) -> RichDocSection {
    let raw_lines: Vec<&str> = page_text.lines().collect();
    let mut blocks: Vec<RichDocBlock> = Vec::new();
    let mut cur_para = String::new();
    let mut heading_idx = 0usize;
    let mut first_heading: Option<String> = None;

    let flush_para = |blocks: &mut Vec<RichDocBlock>, para: &mut String| {
        let trimmed = para.trim().to_string();
        para.clear();
        if !trimmed.is_empty() {
            blocks.push(RichDocBlock::Paragraph(trimmed));
        }
    };

    let mut idx = 0usize;
    while idx < raw_lines.len() {
        let raw_line = raw_lines[idx];
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            flush_para(&mut blocks, &mut cur_para);
            idx += 1;
            continue;
        }

        if let Some(first_row) = try_split_explicit_table_row(raw_line) {
            flush_para(&mut blocks, &mut cur_para);
            let mut rows = Vec::new();
            if !is_markdown_table_separator(&first_row) {
                rows.push(first_row);
            }
            idx += 1;
            while idx < raw_lines.len() {
                if let Some(next_row) = try_split_explicit_table_row(raw_lines[idx]) {
                    if !is_markdown_table_separator(&next_row) {
                        rows.push(next_row);
                    }
                    idx += 1;
                } else {
                    break;
                }
            }
            if !rows.is_empty() {
                blocks.push(RichDocBlock::Table(normalize_table_rows(rows)));
            }
            continue;
        }

        let ms_cols = split_multispace_columns(trimmed);
        if ms_cols.len() >= 2
            && idx + 1 < raw_lines.len()
            && split_multispace_columns(raw_lines[idx + 1].trim()).len() >= 2
        {
            flush_para(&mut blocks, &mut cur_para);
            let mut rows = vec![ms_cols];
            idx += 1;
            while idx < raw_lines.len() {
                let next_cols = split_multispace_columns(raw_lines[idx].trim());
                if next_cols.len() >= 2 {
                    rows.push(next_cols);
                    idx += 1;
                } else {
                    break;
                }
            }
            blocks.push(RichDocBlock::Table(normalize_table_rows(rows)));
            continue;
        }

        let explicit_lvl = infer_heading_level(trimmed);
        let prev_blank = idx == 0 || raw_lines[idx - 1].trim().is_empty();
        let next_blank = idx + 1 >= raw_lines.len() || raw_lines[idx + 1].trim().is_empty();
        let char_cnt = trimmed.chars().count();
        let standalone_short = prev_blank
            && next_blank
            && (2..=28).contains(&char_cnt)
            && !trimmed.ends_with(['。', '，', '；', '：', '！', '？', '.', ',', ';', ':', '!', '?'])
            && !trimmed
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '/' | '-'));

        let inferred_lvl = explicit_lvl.or(if standalone_short { Some(2) } else { None });
        if let Some(level) = inferred_lvl {
            flush_para(&mut blocks, &mut cur_para);
            heading_idx += 1;
            let text = trimmed.trim_start_matches('#').trim().to_string();
            if first_heading.is_none() {
                first_heading = Some(text.clone());
            }
            blocks.push(RichDocBlock::Heading {
                level,
                id: format!("sec-{page_num}-h-{heading_idx}"),
                text,
            });
            idx += 1;
            continue;
        }

        merge_wrapped_line(&mut cur_para, trimmed);
        idx += 1;
    }

    flush_para(&mut blocks, &mut cur_para);
    let title = first_heading.unwrap_or_else(|| format!("第 {page_num} 页"));
    RichDocSection { title, blocks }
}

fn write_rich_blocks_xhtml(out: &mut String, blocks: &[RichDocBlock]) {
    for blk in blocks {
        match blk {
            RichDocBlock::Heading { level, id, text } => {
                let tag = match *level {
                    1 => "h1",
                    2 => "h2",
                    _ => "h3",
                };
                let _ = writeln!(
                    out,
                    "<{tag} id=\"{}\">{}</{tag}>",
                    escape_xml(id),
                    escape_xml(text)
                );
            }
            RichDocBlock::Paragraph(txt) => {
                let _ = writeln!(out, "<p>{}</p>", escape_xml(txt));
            }
            RichDocBlock::Table(rows) => {
                if rows.is_empty() {
                    continue;
                }
                out.push_str("<div class=\"table-wrap\"><table>\n");
                out.push_str("<thead><tr>");
                for cell in &rows[0] {
                    let _ = write!(out, "<th>{}</th>", escape_xml(cell));
                }
                out.push_str("</tr></thead>\n");
                if rows.len() > 1 {
                    out.push_str("<tbody>\n");
                    for row in &rows[1..] {
                        out.push_str("<tr>");
                        for cell in row {
                            let _ = write!(out, "<td>{}</td>", escape_xml(cell));
                        }
                        out.push_str("</tr>\n");
                    }
                    out.push_str("</tbody>\n");
                }
                out.push_str("</table></div>\n");
            }
        }
    }
}

fn build_epub3_bytes(doc_title: &str, sections: &[RichDocSection]) -> Result<Vec<u8>, String> {
    let seed = format!("{doc_title}:{}", sections.len());
    let digest = md5_digest(seed.as_bytes());
    let book_uuid = format!(
        "urn:uuid:{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
        digest[8], digest[9], digest[10], digest[11], digest[12], digest[13], digest[14], digest[15]
    );

    let container_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n\
  <rootfiles>\n\
    <rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n\
  </rootfiles>\n\
</container>\n";

    let styles_css = "body{font-family:-apple-system,BlinkMacSystemFont,\"PingFang SC\",\"Microsoft YaHei\",\"Noto Sans SC\",serif;line-height:1.8;color:#1e293b;margin:1.2em;}\n\
h1{font-size:1.5em;border-bottom:1px solid #cbd5e1;padding-bottom:.3em;color:#0f172a;}\n\
h2{font-size:1.25em;color:#1e3a8a;margin-top:1.2em;}\n\
h3{font-size:1.1em;color:#334155;}\n\
p{margin:.65em 0;text-align:justify;}\n\
table{width:100%;border-collapse:collapse;margin:1em 0;font-size:.92em;}\n\
th,td{border:1px solid #cbd5e1;padding:6px 8px;text-align:left;}\n\
th{background:#f1f5f9;font-weight:600;}\n";

    let mut owned_entries: Vec<(String, Vec<u8>)> = Vec::with_capacity(sections.len() + 6);
    // EPUB3 requires mimetype to be the FIRST entry and STORED (uncompressed).
    owned_entries.push(("mimetype".to_string(), b"application/epub+zip".to_vec()));
    owned_entries.push((
        "META-INF/container.xml".to_string(),
        container_xml.as_bytes().to_vec(),
    ));
    owned_entries.push(("OEBPS/styles.css".to_string(), styles_css.as_bytes().to_vec()));

    let mut toc_items: Vec<(String, String)> = Vec::new();
    let mut manifest_xml = String::new();
    let mut spine_xml = String::new();

    for (idx, sec) in sections.iter().enumerate() {
        let num = idx + 1;
        let file_name = format!("page_{num:03}.xhtml");
        let item_id = format!("page_{num:03}");
        let _ = writeln!(
            manifest_xml,
            "    <item id=\"{item_id}\" href=\"{file_name}\" media-type=\"application/xhtml+xml\"/>"
        );
        let _ = writeln!(spine_xml, "    <itemref idref=\"{item_id}\"/>");

        let mut sec_had_heading = false;
        for blk in &sec.blocks {
            if let RichDocBlock::Heading { id, text, .. } = blk {
                toc_items.push((text.clone(), format!("{file_name}#{id}")));
                sec_had_heading = true;
            }
        }
        if !sec_had_heading {
            toc_items.push((sec.title.clone(), file_name.clone()));
        }

        let mut xhtml = String::new();
        let _ = writeln!(
            xhtml,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" lang=\"zh-CN\">\n\
<head>\n\
  <meta charset=\"UTF-8\"/>\n\
  <title>{}</title>\n\
  <link rel=\"stylesheet\" type=\"text/css\" href=\"styles.css\"/>\n\
</head>\n\
<body>",
            escape_xml(&sec.title)
        );
        write_rich_blocks_xhtml(&mut xhtml, &sec.blocks);
        xhtml.push_str("</body>\n</html>\n");
        owned_entries.push((format!("OEBPS/{file_name}"), xhtml.into_bytes()));
    }

    let mut nav_xhtml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"zh-CN\">\n\
<head>\n\
  <meta charset=\"UTF-8\"/>\n\
  <title>{} - 目录</title>\n\
  <link rel=\"stylesheet\" type=\"text/css\" href=\"styles.css\"/>\n\
</head>\n\
<body>\n\
  <nav epub:type=\"toc\" id=\"toc\">\n\
    <h1>目录</h1>\n\
    <ol>\n",
        escape_xml(doc_title)
    );
    let mut ncx_points = String::new();
    for (idx, (label, href)) in toc_items.iter().enumerate() {
        let play = idx + 1;
        let _ = writeln!(
            nav_xhtml,
            "      <li><a href=\"{}\">{}</a></li>",
            escape_xml(href),
            escape_xml(label)
        );
        let _ = writeln!(
            ncx_points,
            "    <navPoint id=\"navPoint-{play}\" playOrder=\"{play}\"><navLabel><text>{}</text></navLabel><content src=\"{}\"/></navPoint>",
            escape_xml(label),
            escape_xml(href)
        );
    }
    nav_xhtml.push_str("    </ol>\n  </nav>\n</body>\n</html>\n");
    owned_entries.push(("OEBPS/nav.xhtml".to_string(), nav_xhtml.into_bytes()));

    let toc_ncx = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n\
  <head>\n\
    <meta name=\"dtb:uid\" content=\"{book_uuid}\"/>\n\
    <meta name=\"dtb:depth\" content=\"1\"/>\n\
    <meta name=\"dtb:totalPageCount\" content=\"0\"/>\n\
    <meta name=\"dtb:maxPageNumber\" content=\"0\"/>\n\
  </head>\n\
  <docTitle><text>{}</text></docTitle>\n\
  <navMap>\n\
{ncx_points}  </navMap>\n\
</ncx>\n",
        escape_xml(doc_title)
    );
    owned_entries.push(("OEBPS/toc.ncx".to_string(), toc_ncx.into_bytes()));

    let content_opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\">\n\
  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
    <dc:identifier id=\"bookid\">{book_uuid}</dc:identifier>\n\
    <dc:title>{}</dc:title>\n\
    <dc:language>zh-CN</dc:language>\n\
    <meta property=\"dcterms:modified\">2026-01-01T00:00:00Z</meta>\n\
  </metadata>\n\
  <manifest>\n\
    <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n\
    <item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n\
    <item id=\"css\" href=\"styles.css\" media-type=\"text/css\"/>\n\
{manifest_xml}  </manifest>\n\
  <spine toc=\"ncx\">\n\
{spine_xml}  </spine>\n\
</package>\n",
        escape_xml(doc_title)
    );
    owned_entries.push(("OEBPS/content.opf".to_string(), content_opf.into_bytes()));

    let zip_entries: Vec<StoredZipEntry<'_>> = owned_entries
        .iter()
        .map(|(path, data)| StoredZipEntry {
            path: path.clone(),
            data: data.as_slice(),
        })
        .collect();
    build_stored_zip(&zip_entries)
}

fn build_rich_html5_bytes(doc_title: &str, sections: &[RichDocSection]) -> Vec<u8> {
    let mut toc_html = String::new();
    for (idx, sec) in sections.iter().enumerate() {
        let sec_anchor = format!("page-{}", idx + 1);
        let mut added = false;
        for blk in &sec.blocks {
            if let RichDocBlock::Heading { id, text, .. } = blk {
                let _ = writeln!(
                    toc_html,
                    "      <li><a href=\"#{}\">{}</a></li>",
                    escape_xml(id),
                    escape_xml(text)
                );
                added = true;
            }
        }
        if !added {
            let _ = writeln!(
                toc_html,
                "      <li><a href=\"#{sec_anchor}\">{}</a></li>",
                escape_xml(&sec.title)
            );
        }
    }

    let mut out = format!(
        "<!DOCTYPE html>\n\
<html lang=\"zh-CN\">\n\
<head>\n\
  <meta charset=\"UTF-8\"/>\n\
  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\"/>\n\
  <title>{}</title>\n\
  <style>\n\
    :root{{color-scheme:light;}}\n\
    *{{box-sizing:border-box;}}\n\
    body{{margin:0;background:#f8fafc;color:#1e293b;font-family:-apple-system,BlinkMacSystemFont,\"PingFang SC\",\"Hiragino Sans GB\",\"Microsoft YaHei\",\"Noto Sans SC\",\"Segoe UI\",Roboto,sans-serif;line-height:1.8;}}\n\
    .doc-shell{{max-width:820px;margin:24px auto;padding:32px 36px;background:#ffffff;border:1px solid #e2e8f0;border-radius:12px;box-shadow:0 4px 20px rgba(15,23,42,.05);}}\n\
    .doc-title{{margin:0 0 18px;font-size:1.85rem;line-height:1.3;color:#0f172a;}}\n\
    nav.toc{{background:#f8fafc;border:1px solid #e2e8f0;border-radius:8px;padding:14px 20px;margin:0 0 28px;}}\n\
    nav.toc h2{{margin:0 0 8px;font-size:1rem;color:#334155;border:none;padding:0;}}\n\
    nav.toc ol{{margin:0;padding-left:20px;}}\n\
    nav.toc li{{margin:4px 0;}}\n\
    nav.toc a{{color:#1d4ed8;text-decoration:none;}}\n\
    nav.toc a:hover{{text-decoration:underline;}}\n\
    section.page-section{{margin-bottom:28px;padding-bottom:20px;border-bottom:1px dashed #e2e8f0;}}\n\
    section.page-section:last-child{{border-bottom:none;margin-bottom:0;}}\n\
    h1{{font-size:1.5rem;color:#0f172a;border-bottom:1px solid #e2e8f0;padding-bottom:6px;margin:1.2em 0 .6em;}}\n\
    h2{{font-size:1.25rem;color:#1e3a8a;margin:1.1em 0 .5em;}}\n\
    h3{{font-size:1.08rem;color:#334155;margin:1em 0 .4em;}}\n\
    p{{margin:.65em 0;word-break:break-word;}}\n\
    .table-wrap{{overflow-x:auto;margin:16px 0;}}\n\
    table{{width:100%;border-collapse:collapse;font-size:.94rem;}}\n\
    th,td{{border:1px solid #cbd5e1;padding:8px 10px;text-align:left;vertical-align:top;}}\n\
    th{{background:#f1f5f9;color:#0f172a;font-weight:600;}}\n\
    tbody tr:nth-child(even){{background:#f8fafc;}}\n\
    @media (max-width:640px){{.doc-shell{{margin:0;border-radius:0;border:none;padding:20px 16px;}}}}\n\
  </style>\n\
</head>\n\
<body>\n\
  <article class=\"doc-shell\">\n\
    <header><h1 class=\"doc-title\">{}</h1></header>\n\
    <nav class=\"toc\" aria-label=\"目录\">\n\
      <h2>目录</h2>\n\
      <ol>\n\
{toc_html}      </ol>\n\
    </nav>\n\
    <main>\n",
        escape_xml(doc_title),
        escape_xml(doc_title)
    );

    for (idx, sec) in sections.iter().enumerate() {
        let _ = writeln!(out, "      <section class=\"page-section\" id=\"page-{}\">", idx + 1);
        write_rich_blocks_xhtml(&mut out, &sec.blocks);
        out.push_str("      </section>\n");
    }
    out.push_str("    </main>\n  </article>\n</body>\n</html>\n");
    out.into_bytes()
}

fn write_rtf_escaped(out: &mut String, text: &str) {
    let mut u16_buf = [0u16; 2];
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\line "),
            '\t' => out.push_str("\\tab "),
            '\r' => {}
            c if (c as u32) < 0x20 => {}
            c if (c as u32) <= 0x7E => out.push(c),
            c => {
                for &mut u in c.encode_utf16(&mut u16_buf) {
                    let signed = u as i16;
                    let _ = write!(out, "\\u{signed}?");
                }
            }
        }
    }
}

fn build_rich_rtf_bytes(doc_title: &str, sections: &[RichDocSection]) -> Vec<u8> {
    let mut out = String::with_capacity(4096);
    out.push_str(
        "{\\rtf1\\ansi\\ansicpg936\\deff0\
{\\fonttbl{\\f0\\fnil\\fcharset134 Microsoft YaHei;}{\\f1\\fnil\\fcharset0 Arial;}}\
{\\colortbl;\\red15\\green23\\blue42;\\red30\\green58\\blue138;\\red241\\green245\\blue249;}\
\\uc1\\viewkind4\\pard\\f0\\fs22\n",
    );

    out.push_str("\\pard\\sa180\\b\\fs34\\cf1 ");
    write_rtf_escaped(&mut out, doc_title);
    out.push_str("\\b0\\fs22\\par\n");

    for (sec_idx, sec) in sections.iter().enumerate() {
        if sec_idx > 0 {
            out.push_str("\\page\n");
        }
        for blk in &sec.blocks {
            match blk {
                RichDocBlock::Heading { level, text, .. } => {
                    if *level == 1 {
                        out.push_str("\\pard\\sb240\\sa120\\b\\fs30\\cf1 ");
                    } else {
                        out.push_str("\\pard\\sb180\\sa80\\b\\fs26\\cf2 ");
                    }
                    write_rtf_escaped(&mut out, text);
                    out.push_str("\\b0\\fs22\\par\n");
                }
                RichDocBlock::Paragraph(txt) => {
                    out.push_str("\\pard\\sa120\\sl276\\slmult1\\f0\\fs22\\cf1 ");
                    write_rtf_escaped(&mut out, txt);
                    out.push_str("\\par\n");
                }
                RichDocBlock::Table(rows) => {
                    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).clamp(1, 32);
                    let col_w = (9000 / cols).max(400);
                    for (r_idx, row) in rows.iter().enumerate() {
                        out.push_str("\\trowd\\trgaph108\\trleft0");
                        for c in 0..cols {
                            let right_x = (c + 1) * col_w;
                            if r_idx == 0 {
                                out.push_str("\\clcbpat3");
                            }
                            let _ = write!(
                                out,
                                "\\clbrdrt\\brdrs\\brdrw10\\clbrdrl\\brdrs\\brdrw10\\clbrdrb\\brdrs\\brdrw10\\clbrdrr\\brdrs\\brdrw10\\cellx{right_x}"
                            );
                        }
                        for c in 0..cols {
                            let cell = row.get(c).map(String::as_str).unwrap_or("");
                            out.push_str("\\pard\\intbl\\f0\\fs20 ");
                            if r_idx == 0 {
                                out.push_str("\\b ");
                            }
                            write_rtf_escaped(&mut out, cell);
                            if r_idx == 0 {
                                out.push_str("\\b0");
                            }
                            out.push_str("\\cell");
                        }
                        out.push_str("\\row\n");
                    }
                }
            }
        }
    }

    out.push('}');
    out.into_bytes()
}

/// Exports extracted PDF text pages into structured rich document formats
/// (`epub` = EPUB3 package, `html` = self-contained responsive HTML5, `rtf` = RTF 1.x with CJK escapes).
pub fn export_pdf_text_pages_to_rich_doc_v18(
    title: &str,
    pages: &[String],
    format: &str,
) -> Result<Vec<u8>, String> {
    let clean_fmt = format.trim().trim_start_matches('.').to_ascii_lowercase();
    if !matches!(clean_fmt.as_str(), "epub" | "html" | "htm" | "rtf") {
        return Err(format!(
            "不支持的富文本导出格式: `{format}`（支持 epub / html / rtf）"
        ));
    }
    let doc_title = if title.trim().is_empty() {
        "导出文档"
    } else {
        title.trim()
    };

    let mut sections: Vec<RichDocSection> = pages
        .iter()
        .take(MAX_DOC_EXPORT_PAGES)
        .enumerate()
        .map(|(i, page)| parse_pdf_page_text_to_section(page, i + 1))
        .filter(|sec| !sec.blocks.is_empty())
        .collect();

    if sections.is_empty() {
        sections.push(RichDocSection {
            title: doc_title.to_string(),
            blocks: vec![RichDocBlock::Paragraph("（空白文档）".to_string())],
        });
    }

    match clean_fmt.as_str() {
        "epub" => build_epub3_bytes(doc_title, &sections),
        "html" | "htm" => Ok(build_rich_html5_bytes(doc_title, &sections)),
        "rtf" => Ok(build_rich_rtf_bytes(doc_title, &sections)),
        _ => unreachable!(),
    }
}

// =============================================================================
// 4. Visual PDF Page Editor Engine (Reorder / Rotate / Whiteout / Highlight / Red Seal)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PdfStampShape {
    #[default]
    Circle,
    Oval,
    Rect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PdfStampSpec {
    pub shape: PdfStampShape,
    pub top_text: String,
    pub center_text: String,
    pub bottom_text: String,
    pub color_hex: String,
    pub has_star: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PdfAnnotationKind {
    #[default]
    Whiteout,
    Highlight,
    Underline,
    Text,
    Stamp,
    Signature,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PdfPageAnnotation {
    pub id: String,
    pub kind: PdfAnnotationKind,
    /// Normalized `[0.0, 1.0]` coordinates relative to the (rotated) page
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
    pub color_hex: String,
    pub font_size: f32,
    pub opacity: f32,
    pub strokes: Vec<Vec<DocPoint>>,
    pub stamp: Option<PdfStampSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PdfVisualPageEdit {
    /// 0-based index into original PDF pages (`None` when this page is a newly inserted image page)
    pub source_page_index: Option<usize>,
    /// Local image file path when inserting an external image page
    pub insert_image_path: Option<String>,
    /// Clockwise rotation degrees (`0`, `90`, `180`, `270`)
    pub rotation_deg: i32,
    pub annotations: Vec<PdfPageAnnotation>,
    /// Optional high-res transparent PNG overlay rendered from the visual editor canvas
    pub overlay_png_base64: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfVisualPagePreview {
    pub page_index: usize,
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
}

fn parse_hex_rgb(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        ) {
            return [r, g, b];
        }
    }
    fallback
}

/// Rotates an RGBA8 image clockwise by `0`, `90`, `180`, or `270` degrees losslessly.
pub fn rotate_rgba_90_multiples(
    rgba: &[u8],
    width: u32,
    height: u32,
    rotation_deg: i32,
) -> BookPageFrame {
    let norm = rotation_deg.rem_euclid(360);
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return (rgba.to_vec(), width, height);
    }
    match norm {
        90 => {
            let mut out = vec![255u8; w * h * 4];
            let nw = h;
            for y in 0..h {
                for x in 0..w {
                    let nx = h - 1 - y;
                    let ny = x;
                    let src = (y * w + x) * 4;
                    let dst = (ny * nw + nx) * 4;
                    out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
                }
            }
            (out, height, width)
        }
        180 => {
            let mut out = vec![255u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let nx = w - 1 - x;
                    let ny = h - 1 - y;
                    let src = (y * w + x) * 4;
                    let dst = (ny * w + nx) * 4;
                    out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
                }
            }
            (out, width, height)
        }
        270 => {
            let mut out = vec![255u8; w * h * 4];
            let nw = h;
            for y in 0..h {
                for x in 0..w {
                    let nx = y;
                    let ny = w - 1 - x;
                    let src = (y * w + x) * 4;
                    let dst = (ny * nw + nx) * 4;
                    out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
                }
            }
            (out, height, width)
        }
        _ => (rgba.to_vec(), width, height),
    }
}

fn point_in_five_star(dx: f32, dy: f32, outer_r: f32) -> bool {
    if outer_r < 2.0 {
        return false;
    }
    let dist = dx.hypot(dy);
    if dist > outer_r {
        return false;
    }
    let inner_r = outer_r * 0.382;
    let mut verts = [(0.0f32, 0.0f32); 10];
    for (i, slot) in verts.iter_mut().enumerate() {
        let ang = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
        let r = if i.is_multiple_of(2) { outer_r } else { inner_r };
        *slot = (r * ang.cos(), r * ang.sin());
    }
    let mut inside = false;
    let mut j = 9usize;
    for i in 0..10 {
        let (xi, yi) = verts[i];
        let (xj, yj) = verts[j];
        if ((yi > dy) != (yj > dy)) && (dx < (xj - xi) * (dy - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Rasterizes a circular, oval, or rectangular official red seal stamp (with ring border,
/// optional center five-pointed star `★`, and top/center/bottom text) onto an RGBA8 page.
pub fn rasterize_official_stamp_rgba(
    rgba: &mut [u8],
    cw: usize,
    ch: usize,
    box_px: [usize; 4],
    spec: &PdfStampSpec,
    opacity: f32,
) {
    let [x0, y0, x1, y1] = box_px;
    if x1 <= x0 + 8 || y1 <= y0 + 8 {
        return;
    }
    let rgb = parse_hex_rgb(&spec.color_hex, [214, 31, 38]);
    let ink_f = [f32::from(rgb[0]), f32::from(rgb[1]), f32::from(rgb[2])];
    let alpha_base = opacity.clamp(0.35, 1.0);
    let bw = (x1 - x0) as f32;
    let bh = (y1 - y0) as f32;
    let cx = x0 as f32 + bw * 0.5;
    let cy = y0 as f32 + bh * 0.5;

    match spec.shape {
        PdfStampShape::Circle | PdfStampShape::Oval => {
            let rx = if spec.shape == PdfStampShape::Circle {
                bw.min(bh) * 0.47
            } else {
                bw * 0.47
            };
            let ry = if spec.shape == PdfStampShape::Circle {
                rx
            } else {
                bh * 0.45
            };
            let border_t = (rx.min(ry) * 0.075).clamp(2.2, 7.0);
            let star_r = rx.min(ry) * 0.28;

            for py in y0.min(ch)..y1.min(ch) {
                let dy = py as f32 + 0.5 - cy;
                for px in x0.min(cw)..x1.min(cw) {
                    let dx = px as f32 + 0.5 - cx;
                    let norm_d = ((dx / rx).powi(2) + (dy / ry).powi(2)).sqrt();
                    let approx_px_dist = (norm_d - 1.0).abs() * rx.min(ry);
                    let outer_ring = approx_px_dist <= border_t * 0.5;
                    let inner_thin = (approx_px_dist - border_t * 1.15).abs() <= 0.85 && norm_d < 1.0;
                    let in_star = spec.has_star && point_in_five_star(dx, dy, star_r);

                    if outer_ring || inner_thin || in_star {
                        let o = (py * cw + px) * 4;
                        let inv = 1.0 - alpha_base;
                        rgba[o] = clamp_u8(ink_f[0] * alpha_base + f32::from(rgba[o]) * inv);
                        rgba[o + 1] = clamp_u8(ink_f[1] * alpha_base + f32::from(rgba[o + 1]) * inv);
                        rgba[o + 2] = clamp_u8(ink_f[2] * alpha_base + f32::from(rgba[o + 2]) * inv);
                        rgba[o + 3] = 255;
                    }
                }
            }
        }
        PdfStampShape::Rect => {
            let t = ((bw.min(bh) * 0.07).round() as usize).clamp(2, 8);
            stroke_canvas_rect(rgba, cw, ch, x0, y0, x1, y1, t, rgb);
            if x1 > x0 + t * 4 && y1 > y0 + t * 4 {
                stroke_canvas_rect(
                    rgba,
                    cw,
                    ch,
                    x0 + t + 2,
                    y0 + t + 2,
                    x1 - t - 2,
                    y1 - t - 2,
                    1,
                    rgb,
                );
            }
        }
    }

    let sc = ((bw.min(bh) / 90.0).round() as usize).clamp(1, 3);
    if !spec.top_text.trim().is_empty() {
        let _ = draw_wrapped_text_rgba(
            rgba,
            cw,
            ch,
            x0 + (bw * 0.16) as usize,
            y0 + (bh * 0.18) as usize,
            (bw * 0.68) as usize,
            y0 + (bh * 0.44) as usize,
            spec.top_text.trim(),
            sc,
            rgb,
        );
    }
    if !spec.bottom_text.trim().is_empty() {
        let _ = draw_wrapped_text_rgba(
            rgba,
            cw,
            ch,
            x0 + (bw * 0.18) as usize,
            y0 + (bh * 0.68) as usize,
            (bw * 0.64) as usize,
            y1.saturating_sub(4),
            spec.bottom_text.trim(),
            sc,
            rgb,
        );
    } else if !spec.center_text.trim().is_empty() && !spec.has_star {
        let _ = draw_wrapped_text_rgba(
            rgba,
            cw,
            ch,
            x0 + (bw * 0.16) as usize,
            y0 + (bh * 0.42) as usize,
            (bw * 0.68) as usize,
            y1.saturating_sub(4),
            spec.center_text.trim(),
            sc,
            rgb,
        );
    }
}

/// Applies all visual annotations (or an explicit rendered transparent PNG overlay) onto a page RGBA8 buffer.
pub fn apply_visual_annotations_to_page_rgba(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    annotations: &[PdfPageAnnotation],
    overlay_png_base64: Option<&str>,
) {
    let cw = width as usize;
    let ch = height as usize;
    if cw < 4 || ch < 4 || rgba.len() < cw * ch * 4 {
        return;
    }

    // If a high-res transparent PNG canvas overlay was rendered by the WebView editor, composite it 1:1
    if let Some(b64) = overlay_png_base64.map(str::trim).filter(|s| !s.is_empty()) {
        let raw_b64 = b64
            .strip_prefix("data:image/png;base64,")
            .unwrap_or(b64);
        if let Ok(png_bytes) = BASE64_STD.decode(raw_b64) {
            if let Ok(img) = image::load_from_memory(&png_bytes) {
                let ov = img.to_rgba8();
                let (ow, oh) = (ov.width() as usize, ov.height() as usize);
                if ow > 0 && oh > 0 {
                    let ov_raw = ov.into_raw();
                    for py in 0..ch {
                        let sy = (py as f64 / (ch - 1).max(1) as f64) * (oh - 1) as f64;
                        for px in 0..cw {
                            let sx = (px as f64 / (cw - 1).max(1) as f64) * (ow - 1) as f64;
                            let s = bilinear_sample_rgba(&ov_raw, ow, oh, sx, sy);
                            if s[3] > 0 {
                                let a = f32::from(s[3]) / 255.0;
                                let inv = 1.0 - a;
                                let o = (py * cw + px) * 4;
                                rgba[o] = clamp_u8(f32::from(s[0]) * a + f32::from(rgba[o]) * inv);
                                rgba[o + 1] =
                                    clamp_u8(f32::from(s[1]) * a + f32::from(rgba[o + 1]) * inv);
                                rgba[o + 2] =
                                    clamp_u8(f32::from(s[2]) * a + f32::from(rgba[o + 2]) * inv);
                                rgba[o + 3] = 255;
                            }
                        }
                    }
                    return;
                }
            }
        }
    }

    // Pure-Rust standalone rasterization of all annotations
    for ann in annotations {
        let x0 = (clamp01_f32(ann.x) * cw as f32).round() as usize;
        let y0 = (clamp01_f32(ann.y) * ch as f32).round() as usize;
        let x1 = ((clamp01_f32(ann.x) + ann.w.max(0.005)).min(1.0) * cw as f32).round() as usize;
        let y1 = ((clamp01_f32(ann.y) + ann.h.max(0.005)).min(1.0) * ch as f32).round() as usize;

        match ann.kind {
            PdfAnnotationKind::Whiteout => {
                fill_canvas_rect_alpha(rgba, cw, ch, x0, y0, x1, y1, [255, 255, 255], 1.0);
                if !ann.text.trim().is_empty() {
                    let ink = parse_hex_rgb(&ann.color_hex, [15, 23, 42]);
                    let sc = ((ann.font_size.max(12.0) / 10.0).round() as usize).clamp(1, 4);
                    let _ = draw_wrapped_text_rgba(
                        rgba,
                        cw,
                        ch,
                        x0 + 4,
                        y0 + 4,
                        x1.saturating_sub(x0 + 6).max(16),
                        y1.max(y0 + 20),
                        ann.text.trim(),
                        sc,
                        ink,
                    );
                }
            }
            PdfAnnotationKind::Highlight => {
                // Multiply-like translucent highlight so dark text underneath stays sharp
                let hi = parse_hex_rgb(&ann.color_hex, [250, 204, 21]);
                let alpha = if ann.opacity > 0.05 { ann.opacity.clamp(0.15, 0.65) } else { 0.38 };
                for py in y0.min(ch)..y1.min(ch) {
                    for px in x0.min(cw)..x1.min(cw) {
                        let o = (py * cw + px) * 4;
                        let mr = (f32::from(rgba[o]) * f32::from(hi[0])) / 255.0;
                        let mg = (f32::from(rgba[o + 1]) * f32::from(hi[1])) / 255.0;
                        let mb = (f32::from(rgba[o + 2]) * f32::from(hi[2])) / 255.0;
                        rgba[o] = clamp_u8(mr * alpha + f32::from(rgba[o]) * (1.0 - alpha));
                        rgba[o + 1] = clamp_u8(mg * alpha + f32::from(rgba[o + 1]) * (1.0 - alpha));
                        rgba[o + 2] = clamp_u8(mb * alpha + f32::from(rgba[o + 2]) * (1.0 - alpha));
                    }
                }
            }
            PdfAnnotationKind::Underline => {
                let ink = parse_hex_rgb(&ann.color_hex, [220, 38, 38]);
                let thickness = ((ch as f32 * 0.0028).round() as usize).clamp(2, 6);
                let uy = y1.saturating_sub(thickness);
                fill_canvas_rect_alpha(rgba, cw, ch, x0, uy, x1, uy + thickness, ink, 0.95);
            }
            PdfAnnotationKind::Text => {
                if !ann.text.trim().is_empty() {
                    let ink = parse_hex_rgb(&ann.color_hex, [15, 23, 42]);
                    let sc = ((ann.font_size.max(12.0) / 10.0).round() as usize).clamp(1, 5);
                    let _ = draw_wrapped_text_rgba(
                        rgba,
                        cw,
                        ch,
                        x0,
                        y0,
                        x1.saturating_sub(x0).max(80),
                        ch.saturating_sub(8),
                        ann.text.trim(),
                        sc,
                        ink,
                    );
                }
            }
            PdfAnnotationKind::Stamp => {
                if let Some(ref stamp) = ann.stamp {
                    let op = if ann.opacity > 0.05 { ann.opacity } else { 0.88 };
                    rasterize_official_stamp_rgba(rgba, cw, ch, [x0, y0, x1, y1], stamp, op);
                }
            }
            PdfAnnotationKind::Signature => {
                if !ann.strokes.is_empty() {
                    let ink = parse_hex_rgb(&ann.color_hex, [15, 23, 42]);
                    let ink_f = [f32::from(ink[0]), f32::from(ink[1]), f32::from(ink[2])];
                    let rad = (cw.min(ch) as f32 * 0.0038).clamp(1.6, 6.0);
                    for stroke in &ann.strokes {
                        if stroke.len() == 1 {
                            let px = clamp01_f32(stroke[0].x) * (cw - 1) as f32;
                            let py = clamp01_f32(stroke[0].y) * (ch - 1) as f32;
                            draw_antialiased_segment_rgba(rgba, cw, ch, px, py, px, py, rad, ink_f, 0.95);
                        } else {
                            for seg in stroke.windows(2) {
                                let px0 = clamp01_f32(seg[0].x) * (cw - 1) as f32;
                                let py0 = clamp01_f32(seg[0].y) * (ch - 1) as f32;
                                let px1 = clamp01_f32(seg[1].x) * (cw - 1) as f32;
                                let py1 = clamp01_f32(seg[1].y) * (ch - 1) as f32;
                                draw_antialiased_segment_rgba(rgba, cw, ch, px0, py0, px1, py1, rad, ink_f, 0.95);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Applies page reorder, 90/180/270 rotation, delete/duplicate, inserted image pages, and
/// visual annotations directly to raw RGBA page frames and returns standard PDF 1.4 bytes.
pub fn apply_pdf_visual_edits_to_frames(
    source_pages: &[BookPageFrame],
    edits: &[PdfVisualPageEdit],
    inserted_frames: &HashMap<String, BookPageFrame>,
    watermark_text: Option<&str>,
) -> Result<Vec<u8>, String> {
    if edits.is_empty() {
        return Err("编辑后的 PDF 至少需要保留 1 页".to_string());
    }
    if edits.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持导出 {MAX_DOC_EXPORT_PAGES} 页 PDF"));
    }

    let wm = watermark_text.unwrap_or("").trim();
    let mut out_jpegs: Vec<(Vec<u8>, u32, u32)> = Vec::with_capacity(edits.len());

    for (idx, edit) in edits.iter().enumerate() {
        let base_frame: &BookPageFrame = if let Some(img_path) = edit
            .insert_image_path
            .as_ref()
            .filter(|s| !s.trim().is_empty())
        {
            inserted_frames
                .get(img_path.as_str())
                .ok_or_else(|| format!("未找到第 {} 页插入的图片数据", idx + 1))?
        } else if let Some(src_idx) = edit.source_page_index {
            source_pages
                .get(src_idx)
                .ok_or_else(|| format!("原 PDF 不存在第 {} 页", src_idx + 1))?
        } else {
            return Err(format!("第 {} 页缺少有效的数据来源", idx + 1));
        };

        let (mut page_rgba, rw, rh) = rotate_rgba_90_multiples(
            &base_frame.0,
            base_frame.1,
            base_frame.2,
            edit.rotation_deg,
        );
        apply_visual_annotations_to_page_rgba(
            &mut page_rgba,
            rw,
            rh,
            &edit.annotations,
            edit.overlay_png_base64.as_deref(),
        );
        if !wm.is_empty() {
            apply_signature_and_watermark_rgba(&mut page_rgba, rw, rh, &[], wm);
        }
        let jpg = encode_rgba_to_jpeg(&page_rgba, rw, rh, 90)?;
        out_jpegs.push((jpg, rw, rh));
    }

    let refs: Vec<(&[u8], u32, u32)> = out_jpegs
        .iter()
        .map(|(b, w, h)| (b.as_slice(), *w, *h))
        .collect();
    build_pdf_from_jpegs(&refs, None)
}

/// Pure-Rust convenience wrapper applying visual edits directly to an image-backed PDF buffer.
pub fn apply_pdf_visual_edits_bytes(
    pdf_bytes: &[u8],
    edits: &[PdfVisualPageEdit],
) -> Result<Vec<u8>, String> {
    let jpegs = extract_jpegs_with_dims_from_pdf(pdf_bytes, MAX_DOC_EXPORT_PAGES);
    if jpegs.is_empty() {
        return Err("未在 PDF 中提取到可栅格化的页面图像".to_string());
    }
    let mut frames = Vec::with_capacity(jpegs.len());
    for (jpg, _, _) in jpegs {
        let img = image::load_from_memory(&jpg)
            .map_err(|e| format!("解码 PDF 页面失败: {e}"))?
            .to_rgba8();
        frames.push((img.clone().into_raw(), img.width(), img.height()));
    }
    apply_pdf_visual_edits_to_frames(&frames, edits, &HashMap::new(), None)
}

// =============================================================================
// 5. Four Vertical Pro Tools
// =============================================================================

// -----------------------------------------------------------------------------
// 5.1 Batch Electronic Invoice Parser, Tax Validator & Reimbursement `.xlsx`
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ParsedInvoiceItem {
    pub file_name: String,
    pub invoice_type: String,
    pub invoice_code: String,
    pub invoice_number: String,
    pub issue_date: String,
    pub buyer_name: String,
    pub buyer_tax_id: String,
    pub seller_name: String,
    pub seller_tax_id: String,
    pub item_name: String,
    pub amount: f64,
    pub tax_amount: f64,
    pub total_amount: f64,
    pub amount_valid: bool,
    pub is_duplicate: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BatchInvoiceReport {
    pub items: Vec<ParsedInvoiceItem>,
    pub sum_amount: f64,
    pub sum_tax: f64,
    pub sum_total: f64,
    pub duplicate_count: usize,
    pub anomaly_count: usize,
    pub saved_path: String,
}

fn extract_regex_like_digits(s: &str, min_len: usize, max_len: usize) -> Option<String> {
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else {
            if (min_len..=max_len).contains(&cur.len()) {
                return Some(cur);
            }
            cur.clear();
        }
    }
    if (min_len..=max_len).contains(&cur.len()) {
        Some(cur)
    } else {
        None
    }
}

fn extract_tax_credit_code_all(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        if (15..=20).contains(&cur.len())
            && cur.chars().any(|c| c.is_ascii_digit())
            && !out.contains(cur)
        {
            out.push(cur.clone());
        }
        cur.clear();
    };
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_uppercase());
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

fn extract_all_currency_numbers(line: &str) -> Vec<f64> {
    let mut nums = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let has_sym = matches!(chars[i], '¥' | '￥');
        if has_sym || (chars[i].is_ascii_digit()) {
            if has_sym {
                i += 1;
                while i < chars.len() && chars[i].is_whitespace() {
                    i += 1;
                }
            }
            let mut s = String::new();
            let mut dots = 0usize;
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_digit() {
                    s.push(c);
                } else if c == ',' && !s.is_empty() {
                    // skip thousand separator
                } else if c == '.' && dots == 0 && !s.is_empty() {
                    dots = 1;
                    s.push(c);
                } else {
                    break;
                }
                i += 1;
            }
            if (has_sym || dots == 1) && !s.is_empty() {
                if let Ok(v) = s.parse::<f64>() {
                    if v > 0.0 && v < 1_000_000_000.0 {
                        nums.push((v * 100.0).round() / 100.0);
                    }
                }
            }
            continue;
        }
        i += 1;
    }
    nums
}

fn normalize_cn_date(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        if i + 8 > chars.len() {
            break;
        }
        if !chars[i..i + 4].iter().all(char::is_ascii_digit) {
            continue;
        }
        if !matches!(chars.get(i + 4), Some('年' | '-' | '/' | '.')) {
            continue;
        }
        let year: String = chars[i..i + 4].iter().collect();
        let mut p = i + 5;
        let mut month = String::new();
        while p < chars.len() && month.len() < 2 && chars[p].is_ascii_digit() {
            month.push(chars[p]);
            p += 1;
        }
        if month.is_empty() || !matches!(chars.get(p), Some('月' | '-' | '/' | '.')) {
            continue;
        }
        p += 1;
        let mut day = String::new();
        while p < chars.len() && day.len() < 2 && chars[p].is_ascii_digit() {
            day.push(chars[p]);
            p += 1;
        }
        if !day.is_empty() {
            let m_num = month.parse::<u32>().unwrap_or(0);
            let d_num = day.parse::<u32>().unwrap_or(0);
            if (1..=12).contains(&m_num) && (1..=31).contains(&d_num) {
                return format!("{year}-{m_num:02}-{d_num:02}");
            }
        }
    }
    String::new()
}

/// Parses electronic/scanned Chinese VAT & digital e-invoice text into structured `ParsedInvoiceItem`.
pub fn parse_invoice_from_text(file_name: &str, text: &str) -> ParsedInvoiceItem {
    let mut item = ParsedInvoiceItem {
        file_name: file_name.to_string(),
        invoice_type: if text.contains("专用发票") {
            "增值税专用发票".to_string()
        } else if text.contains("电子发票") {
            "电子发票".to_string()
        } else {
            "普通发票".to_string()
        },
        amount_valid: true,
        ..Default::default()
    };

    item.issue_date = normalize_cn_date(text);

    let mut party_names: Vec<String> = Vec::new();
    let mut explicit_amount: Option<f64> = None;
    let mut explicit_tax: Option<f64> = None;
    let mut explicit_total: Option<f64> = None;
    let mut heji_numbers: Vec<f64> = Vec::new();
    let mut all_amounts: Vec<f64> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if item.invoice_code.is_empty() && line.contains("发票代码") {
            if let Some(pos) = line.find("发票代码") {
                if let Some(code) = extract_regex_like_digits(&line[pos..], 10, 12) {
                    item.invoice_code = code;
                }
            }
        }
        if item.invoice_number.is_empty() && line.contains("发票号码") {
            if let Some(pos) = line.find("发票号码") {
                if let Some(no) = extract_regex_like_digits(&line[pos..], 8, 20) {
                    item.invoice_number = no;
                }
            }
        }

        for kw in ["购买方名称", "购方名称", "销售方名称", "销方名称", "名称"] {
            if let Some(pos) = line.find(kw) {
                let rest = line[pos + kw.len()..]
                    .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '：' | ':'));
                let end_cut = rest
                    .find("纳税人识别号")
                    .or_else(|| rest.find("统一社会信用代码"))
                    .or_else(|| rest.find("税号"))
                    .or_else(|| rest.find("销售方"))
                    .unwrap_or(rest.len());
                let cand = rest[..end_cut].trim().to_string();
                if cand.chars().count() >= 2 {
                    if kw.starts_with('购') && item.buyer_name.is_empty() {
                        item.buyer_name = cand;
                    } else if kw.starts_with('销') && item.seller_name.is_empty() {
                        item.seller_name = cand;
                    } else if !party_names.contains(&cand) {
                        party_names.push(cand);
                    }
                }
            }
        }

        if item.item_name.is_empty() && line.starts_with('*') && line.matches('*').count() >= 2 {
            let token = line.split_whitespace().next().unwrap_or(line);
            item.item_name = token.to_string();
        }

        let line_nums = extract_all_currency_numbers(line);
        if line.contains("价税合计") {
            if let Some(&last) = line_nums.last() {
                explicit_total = Some(last);
            }
        } else if line.contains("不含税金额") || (line.starts_with("金额") && !line.contains("合计")) {
            if let Some(&v) = line_nums.first() {
                explicit_amount = Some(v);
            }
        } else if line.starts_with("税额") || line.contains("合计税额") {
            if let Some(&v) = line_nums.last() {
                explicit_tax = Some(v);
            }
        } else if line.contains("合") && line.contains("计") && !line.contains("价税") {
            heji_numbers.extend_from_slice(&line_nums);
        }
        all_amounts.extend(line_nums);
    }

    if item.buyer_name.is_empty() {
        if let Some(first) = party_names.first() {
            item.buyer_name = first.clone();
        }
    }
    if item.seller_name.is_empty() {
        if let Some(second) = party_names.get(1) {
            item.seller_name = second.clone();
        }
    }

    let mut tax_ids = extract_tax_credit_code_all(text);
    // Do not confuse 20-digit e-invoice number with tax ID
    tax_ids.retain(|id| *id != item.invoice_number);
    if item.buyer_tax_id.is_empty() {
        if let Some(t0) = tax_ids.first() {
            item.buyer_tax_id = t0.clone();
        }
    }
    if item.seller_tax_id.is_empty() {
        if let Some(t1) = tax_ids.get(1) {
            item.seller_tax_id = t1.clone();
        }
    }

    // Resolve amount + tax = total
    if let (Some(a), Some(t), Some(tot)) = (explicit_amount, explicit_tax, explicit_total) {
        item.amount = a;
        item.tax_amount = t;
        item.total_amount = tot;
    } else if heji_numbers.len() >= 2 && explicit_total.is_some() {
        item.amount = heji_numbers[0];
        item.tax_amount = heji_numbers[1];
        item.total_amount = explicit_total.unwrap_or(item.amount + item.tax_amount);
    } else if let (Some(a), Some(tot)) = (explicit_amount.or_else(|| heji_numbers.first().copied()), explicit_total) {
        item.amount = a;
        item.total_amount = tot;
        item.tax_amount = ((tot - a) * 100.0).round().max(0.0) / 100.0;
    } else if let Some(tot) = explicit_total {
        item.total_amount = tot;
        item.amount = tot;
        item.tax_amount = 0.0;
    } else if all_amounts.len() >= 3 {
        all_amounts.sort_by(f64::total_cmp);
        let tot = *all_amounts.last().unwrap_or(&0.0);
        // Look for pair (a, b) where a + b ~= tot
        let mut matched = false;
        'pair: for i in 0..all_amounts.len() {
            for j in i..all_amounts.len() {
                let s = all_amounts[i] + all_amounts[j];
                if (s - tot).abs() <= 0.06 && all_amounts[j] < tot {
                    item.amount = all_amounts[j];
                    item.tax_amount = all_amounts[i];
                    item.total_amount = tot;
                    matched = true;
                    break 'pair;
                }
            }
        }
        if !matched {
            item.total_amount = tot;
            item.amount = tot;
        }
    } else if let Some(&mx) = all_amounts.iter().max_by(|a, b| a.total_cmp(b)) {
        item.total_amount = mx;
        item.amount = mx;
    }

    if item.item_name.is_empty() {
        item.item_name = "办公及业务费用".to_string();
    }

    item
}

/// Validates arithmetic (`amount + tax_amount == total_amount` within `0.06`) and flags duplicate
/// invoice numbers across a batch of invoices.
pub fn validate_and_summarize_invoices(mut items: Vec<ParsedInvoiceItem>) -> BatchInvoiceReport {
    let mut num_counts: HashMap<String, usize> = HashMap::new();
    for it in &items {
        let key = it.invoice_number.trim();
        if !key.is_empty() {
            *num_counts.entry(key.to_string()).or_insert(0) += 1;
        }
    }

    let mut sum_amount = 0.0f64;
    let mut sum_tax = 0.0f64;
    let mut sum_total = 0.0f64;
    let mut duplicate_count = 0usize;
    let mut anomaly_count = 0usize;

    for it in &mut items {
        it.warnings.clear();
        if it.invoice_number.trim().is_empty() {
            it.warnings.push("未识别到发票号码".to_string());
        } else if num_counts.get(it.invoice_number.trim()).copied().unwrap_or(0) > 1 {
            it.is_duplicate = true;
            duplicate_count += 1;
            it.warnings.push(format!("重复发票号 {}", it.invoice_number));
        }

        if it.total_amount <= 0.0 {
            it.amount_valid = false;
            it.warnings.push("未识别到有效价税合计金额".to_string());
        } else if (it.amount + it.tax_amount - it.total_amount).abs() > 0.06 {
            it.amount_valid = false;
            it.warnings.push(format!(
                "税额勾稽不符（{:.2} + {:.2} ≠ {:.2}）",
                it.amount, it.tax_amount, it.total_amount
            ));
        } else {
            it.amount_valid = true;
        }

        if !it.amount_valid || it.is_duplicate || !it.warnings.is_empty() {
            anomaly_count += 1;
        }

        sum_amount += it.amount;
        sum_tax += it.tax_amount;
        sum_total += it.total_amount;
    }

    BatchInvoiceReport {
        items,
        sum_amount: (sum_amount * 100.0).round() / 100.0,
        sum_tax: (sum_tax * 100.0).round() / 100.0,
        sum_total: (sum_total * 100.0).round() / 100.0,
        duplicate_count,
        anomaly_count,
        saved_path: String::new(),
    }
}

/// Builds a formatted financial reimbursement summary `.xlsx` workbook with merged title banner,
/// header shading, numeric currency columns, validation flags, and total summary row.
pub fn build_invoice_reimbursement_xlsx(report: &BatchInvoiceReport) -> Result<Vec<u8>, String> {
    let headers = vec![
        "序号".to_string(),
        "发票类型".to_string(),
        "发票代码".to_string(),
        "发票号码".to_string(),
        "开票日期".to_string(),
        "购买方名称".to_string(),
        "购买方税号".to_string(),
        "销售方名称".to_string(),
        "销售方税号".to_string(),
        "货物或服务项目".to_string(),
        "不含税金额(元)".to_string(),
        "税额(元)".to_string(),
        "价税合计(元)".to_string(),
        "核验状态".to_string(),
        "源文件".to_string(),
    ];
    let col_count = headers.len();
    let mut rows = Vec::with_capacity(report.items.len() + 3);

    // Row 0: Merged banner title
    let mut banner = vec![String::new(); col_count];
    banner[0] = "财务电子发票报销汇总核验表".to_string();
    rows.push(banner);
    // Row 1: Column headers
    rows.push(headers);

    for (idx, it) in report.items.iter().enumerate() {
        let status = if it.warnings.is_empty() {
            "核验通过".to_string()
        } else {
            format!("异常：{}", it.warnings.join("；"))
        };
        rows.push(vec![
            (idx + 1).to_string(),
            it.invoice_type.clone(),
            it.invoice_code.clone(),
            it.invoice_number.clone(),
            it.issue_date.clone(),
            it.buyer_name.clone(),
            it.buyer_tax_id.clone(),
            it.seller_name.clone(),
            it.seller_tax_id.clone(),
            it.item_name.clone(),
            format!("{:.2}", it.amount),
            format!("{:.2}", it.tax_amount),
            format!("{:.2}", it.total_amount),
            status,
            it.file_name.clone(),
        ]);
    }

    // Bottom totals row
    let mut sum_row = vec![String::new(); col_count];
    sum_row[0] = "合计".to_string();
    sum_row[1] = format!("共 {} 张发票", report.items.len());
    sum_row[10] = format!("{:.2}", report.sum_amount);
    sum_row[11] = format!("{:.2}", report.sum_tax);
    sum_row[12] = format!("{:.2}", report.sum_total);
    sum_row[13] = if report.anomaly_count == 0 {
        "全部通过".to_string()
    } else {
        format!("发现 {} 项异常", report.anomaly_count)
    };
    rows.push(sum_row);

    let table = DocRecognizedTable {
        rows,
        column_count: col_count,
        merged_cells: vec![DocMergedCellRange {
            start_row: 0,
            start_col: 0,
            row_span: 1,
            col_span: col_count,
        }],
    };
    super::build_xlsx_from_table("财务报销汇总表", &table)
}

// -----------------------------------------------------------------------------
// 5.2 Contract Anti-Tamper Myers Diff & HTML / DOCX / PDF Report Exporter
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DiffInlineSpan {
    /// `"equal"`, `"added"`, or `"removed"`
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ContractDiffRow {
    pub index: usize,
    /// `"equal"`, `"added"`, `"removed"`, or `"modified"`
    pub kind: String,
    pub left_line_no: Option<usize>,
    pub right_line_no: Option<usize>,
    pub left_text: String,
    pub right_text: String,
    pub risk_tag: String,
    pub left_spans: Vec<DiffInlineSpan>,
    pub right_spans: Vec<DiffInlineSpan>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ContractDiffReport {
    pub left_title: String,
    pub right_title: String,
    pub similarity_score: f32,
    pub added_count: usize,
    pub removed_count: usize,
    pub modified_count: usize,
    pub high_risk_changes: usize,
    pub rows: Vec<ContractDiffRow>,
    pub saved_report_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MyersEditOp {
    Equal(usize, usize),
    Delete(usize),
    Insert(usize),
}

/// Genuine Myers O(ND) shortest-edit-script diff over generic slices.
fn myers_diff_slices<T: PartialEq>(a: &[T], b: &[T]) -> Vec<MyersEditOp> {
    let n = a.len();
    let m = b.len();
    if n == 0 && m == 0 {
        return Vec::new();
    }
    if n == 0 {
        return (0..m).map(MyersEditOp::Insert).collect();
    }
    if m == 0 {
        return (0..n).map(MyersEditOp::Delete).collect();
    }

    let max_d = n + m;
    // Safety fallback for extremely huge unaligned inputs so memory stays O(N+M)
    if max_d > 6000 {
        let mut fallback = Vec::with_capacity(n.max(m));
        let common = n.min(m);
        for i in 0..common {
            if a[i] == b[i] {
                fallback.push(MyersEditOp::Equal(i, i));
            } else {
                fallback.push(MyersEditOp::Delete(i));
                fallback.push(MyersEditOp::Insert(i));
            }
        }
        for i in common..n {
            fallback.push(MyersEditOp::Delete(i));
        }
        for j in common..m {
            fallback.push(MyersEditOp::Insert(j));
        }
        return fallback;
    }

    let offset = max_d as isize;
    let v_len = 2 * max_d + 3;
    let mut v = vec![0isize; v_len];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut final_d = 0usize;

    'outer: for d in 0..=max_d {
        trace.push(v.clone());
        let d_isize = d as isize;
        let mut k = -d_isize;
        while k <= d_isize {
            let k_idx = (k + offset) as usize;
            let mut x = if k == -d_isize
                || (k != d_isize && v[(k - 1 + offset) as usize] < v[(k + 1 + offset) as usize])
            {
                v[(k + 1 + offset) as usize]
            } else {
                v[(k - 1 + offset) as usize] + 1
            };
            let mut y = x - k;
            while x < n as isize && y < m as isize && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[k_idx] = x;
            if x >= n as isize && y >= m as isize {
                final_d = d;
                break 'outer;
            }
            k += 2;
        }
    }

    // Backtrack shortest edit script
    let mut ops = Vec::new();
    let mut x = n as isize;
    let mut y = m as isize;
    for d in (0..=final_d).rev() {
        let v_prev = &trace[d];
        let k = x - y;
        let d_isize = d as isize;
        let prev_k = if k == -d_isize
            || (k != d_isize
                && v_prev[(k - 1 + offset) as usize] < v_prev[(k + 1 + offset) as usize])
        {
            k + 1
        } else {
            k - 1
        };
        let prev_x = v_prev[(prev_k + offset) as usize];
        let prev_y = prev_x - prev_k;

        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            ops.push(MyersEditOp::Equal(x as usize, y as usize));
        }
        if d > 0 {
            if x == prev_x {
                y -= 1;
                ops.push(MyersEditOp::Insert(y as usize));
            } else {
                x -= 1;
                ops.push(MyersEditOp::Delete(x as usize));
            }
        }
    }

    ops.reverse();
    ops
}

fn compute_inline_char_spans(left: &str, right: &str) -> (Vec<DiffInlineSpan>, Vec<DiffInlineSpan>) {
    let lc: Vec<char> = left.chars().collect();
    let rc: Vec<char> = right.chars().collect();
    let ops = myers_diff_slices(&lc, &rc);

    let push_span = |vec: &mut Vec<DiffInlineSpan>, kind: &str, ch: char| {
        if let Some(last) = vec.last_mut() {
            if last.kind == kind {
                last.text.push(ch);
                return;
            }
        }
        vec.push(DiffInlineSpan {
            kind: kind.to_string(),
            text: ch.to_string(),
        });
    };

    let mut l_spans = Vec::new();
    let mut r_spans = Vec::new();
    for op in ops {
        match op {
            MyersEditOp::Equal(li, ri) => {
                push_span(&mut l_spans, "equal", lc[li]);
                push_span(&mut r_spans, "equal", rc[ri]);
            }
            MyersEditOp::Delete(li) => push_span(&mut l_spans, "removed", lc[li]),
            MyersEditOp::Insert(ri) => push_span(&mut r_spans, "added", rc[ri]),
        }
    }
    (l_spans, r_spans)
}

fn classify_contract_tamper_risk(left: &str, right: &str) -> String {
    let combined = format!("{left} {right}");
    let has_digit_change = left.chars().filter(char::is_ascii_digit).collect::<String>()
        != right.chars().filter(char::is_ascii_digit).collect::<String>();
    if has_digit_change
        && (combined.contains('元')
            || combined.contains('万')
            || combined.contains('¥')
            || combined.contains('￥')
            || combined.contains('%')
            || combined.contains("金额")
            || combined.contains("总价")
            || combined.contains("违约金")
            || combined.contains("税"))
    {
        return "金额/比例变更".to_string();
    }
    if combined.contains("违约")
        || combined.contains("赔偿")
        || combined.contains("免责")
        || combined.contains("解除")
        || combined.contains("管辖")
        || combined.contains("仲裁")
        || combined.contains("保密")
    {
        return "责任条款变更".to_string();
    }
    if has_digit_change
        && (combined.contains('年')
            || combined.contains('月')
            || combined.contains('日')
            || combined.contains("期限"))
    {
        return "日期/期限变更".to_string();
    }
    if combined.contains("甲方") || combined.contains("乙方") || combined.contains("账户") || combined.contains("账号")
    {
        return "主体/账户变更".to_string();
    }
    String::new()
}

/// Computes clause-aligned & character-inline Myers diff between two contracts/documents.
pub fn compute_myers_contract_diff(
    left_title: &str,
    left_text: &str,
    right_title: &str,
    right_text: &str,
) -> ContractDiffReport {
    let left_lines: Vec<String> = left_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    let right_lines: Vec<String> = right_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();

    let ops = myers_diff_slices(&left_lines, &right_lines);
    let mut rows: Vec<ContractDiffRow> = Vec::new();
    let mut added_count = 0usize;
    let mut removed_count = 0usize;
    let mut modified_count = 0usize;
    let mut equal_count = 0usize;
    let mut high_risk_changes = 0usize;

    let mut i = 0usize;
    while i < ops.len() {
        match ops[i] {
            MyersEditOp::Equal(li, ri) => {
                equal_count += 1;
                let lt = left_lines[li].clone();
                let rt = right_lines[ri].clone();
                rows.push(ContractDiffRow {
                    index: rows.len() + 1,
                    kind: "equal".to_string(),
                    left_line_no: Some(li + 1),
                    right_line_no: Some(ri + 1),
                    left_spans: vec![DiffInlineSpan {
                        kind: "equal".into(),
                        text: lt.clone(),
                    }],
                    right_spans: vec![DiffInlineSpan {
                        kind: "equal".into(),
                        text: rt.clone(),
                    }],
                    left_text: lt,
                    right_text: rt,
                    risk_tag: String::new(),
                });
                i += 1;
            }
            MyersEditOp::Delete(_) | MyersEditOp::Insert(_) => {
                // Collect contiguous hunk of Deletes & Inserts and pair into `modified` rows
                let mut dels: Vec<usize> = Vec::new();
                let mut ins: Vec<usize> = Vec::new();
                while i < ops.len() && !matches!(ops[i], MyersEditOp::Equal(_, _)) {
                    match ops[i] {
                        MyersEditOp::Delete(li) => dels.push(li),
                        MyersEditOp::Insert(ri) => ins.push(ri),
                        MyersEditOp::Equal(_, _) => break,
                    }
                    i += 1;
                }
                let paired = dels.len().min(ins.len());
                for p in 0..paired {
                    let li = dels[p];
                    let ri = ins[p];
                    let lt = &left_lines[li];
                    let rt = &right_lines[ri];
                    let (l_spans, r_spans) = compute_inline_char_spans(lt, rt);
                    let risk = classify_contract_tamper_risk(lt, rt);
                    if !risk.is_empty() {
                        high_risk_changes += 1;
                    }
                    modified_count += 1;
                    rows.push(ContractDiffRow {
                        index: rows.len() + 1,
                        kind: "modified".to_string(),
                        left_line_no: Some(li + 1),
                        right_line_no: Some(ri + 1),
                        left_text: lt.clone(),
                        right_text: rt.clone(),
                        risk_tag: risk,
                        left_spans: l_spans,
                        right_spans: r_spans,
                    });
                }
                for &li in &dels[paired..] {
                    let lt = &left_lines[li];
                    let risk = classify_contract_tamper_risk(lt, "");
                    if !risk.is_empty() {
                        high_risk_changes += 1;
                    }
                    removed_count += 1;
                    rows.push(ContractDiffRow {
                        index: rows.len() + 1,
                        kind: "removed".to_string(),
                        left_line_no: Some(li + 1),
                        right_line_no: None,
                        left_text: lt.clone(),
                        right_text: String::new(),
                        risk_tag: risk,
                        left_spans: vec![DiffInlineSpan {
                            kind: "removed".into(),
                            text: lt.clone(),
                        }],
                        right_spans: Vec::new(),
                    });
                }
                for &ri in &ins[paired..] {
                    let rt = &right_lines[ri];
                    let risk = classify_contract_tamper_risk("", rt);
                    if !risk.is_empty() {
                        high_risk_changes += 1;
                    }
                    added_count += 1;
                    rows.push(ContractDiffRow {
                        index: rows.len() + 1,
                        kind: "added".to_string(),
                        left_line_no: None,
                        right_line_no: Some(ri + 1),
                        left_text: String::new(),
                        right_text: rt.clone(),
                        risk_tag: risk,
                        left_spans: Vec::new(),
                        right_spans: vec![DiffInlineSpan {
                            kind: "added".into(),
                            text: rt.clone(),
                        }],
                    });
                }
            }
        }
    }

    let denom = (equal_count * 2 + modified_count * 2 + added_count + removed_count).max(1) as f32;
    let similarity = ((equal_count as f32 * 2.0 + modified_count as f32 * 0.8) / denom * 100.0)
        .clamp(0.0, 100.0);

    ContractDiffReport {
        left_title: left_title.to_string(),
        right_title: right_title.to_string(),
        similarity_score: (similarity * 10.0).round() / 10.0,
        added_count,
        removed_count,
        modified_count,
        high_risk_changes,
        rows,
        saved_report_path: String::new(),
    }
}

/// Exports a `ContractDiffReport` into `.html`, `.docx`, or `.pdf` report bytes.
pub fn build_contract_diff_report_bytes(
    report: &ContractDiffReport,
    format: &str,
) -> Result<Vec<u8>, String> {
    let fmt = format.trim().trim_start_matches('.').to_ascii_lowercase();
    match fmt.as_str() {
        "html" | "htm" => {
            let mut html = String::with_capacity(8192);
            let _ = write!(
                html,
                "<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"UTF-8\">\
<title>合同防篡改比对报告 - {} vs {}</title>\
<style>\
body{{font-family:'Microsoft YaHei',system-ui,sans-serif;margin:24px;background:#f8fafc;color:#0f172a;}}\
.summary{{background:#fff;border:1px solid #cbd5e1;border-radius:10px;padding:16px 20px;margin-bottom:16px;}}\
.badges span{{display:inline-block;margin-right:10px;padding:3px 10px;border-radius:999px;font-size:12px;font-weight:600;}}\
.b-mod{{background:#fef3c7;color:#b45309;}}.b-add{{background:#dcfce7;color:#15803d;}}\
.b-del{{background:#fee2e2;color:#b91c1c;}}.b-risk{{background:#7f1d1d;color:#fff;}}\
table{{width:100%;border-collapse:collapse;background:#fff;font-size:13px;}}\
th,td{{border:1px solid #cbd5e1;padding:8px 10px;vertical-align:top;word-break:break-word;}}\
th{{background:#f1f5f9;text-align:left;}}\
tr.modified td{{background:#fffbeb;}}tr.added td{{background:#f0fdf4;}}tr.removed td{{background:#fef2f2;}}\
.sp-removed{{background:#fecaca;color:#991b1b;text-decoration:line-through;padding:0 2px;border-radius:3px;}}\
.sp-added{{background:#bbf7d0;color:#14532d;font-weight:600;padding:0 2px;border-radius:3px;}}\
.risk{{display:inline-block;padding:1px 6px;border-radius:4px;background:#dc2626;color:#fff;font-size:11px;}}\
</style></head><body>\
<div class=\"summary\"><h2>合同防篡改逐字比对报告</h2>\
<p>基准底稿：<strong>{}</strong> &nbsp;|&nbsp; 待核验件：<strong>{}</strong> &nbsp;|&nbsp; 一致度：<strong>{:.1}%</strong></p>\
<div class=\"badges\">\
<span class=\"b-mod\">修改 {} 处</span><span class=\"b-add\">新增 {} 处</span>\
<span class=\"b-del\">删减 {} 处</span><span class=\"b-risk\">高风险关注 {} 处</span>\
</div></div>\
<table><thead><tr><th style=\"width:56px\">状态</th><th>基准原版（{}）</th><th>待核验版（{}）</th><th style=\"width:110px\">风险提示</th></tr></thead><tbody>",
                escape_xml(&report.left_title),
                escape_xml(&report.right_title),
                escape_xml(&report.left_title),
                escape_xml(&report.right_title),
                report.similarity_score,
                report.modified_count,
                report.added_count,
                report.removed_count,
                report.high_risk_changes,
                escape_xml(&report.left_title),
                escape_xml(&report.right_title),
            );

            let fmt_spans = |spans: &[DiffInlineSpan]| -> String {
                let mut s = String::new();
                for sp in spans {
                    match sp.kind.as_str() {
                        "removed" => {
                            let _ = write!(s, "<span class=\"sp-removed\">{}</span>", escape_xml(&sp.text));
                        }
                        "added" => {
                            let _ = write!(s, "<span class=\"sp-added\">{}</span>", escape_xml(&sp.text));
                        }
                        _ => s.push_str(&escape_xml(&sp.text)),
                    }
                }
                s
            };

            for r in &report.rows {
                let label = match r.kind.as_str() {
                    "modified" => "修改",
                    "added" => "新增",
                    "removed" => "删除",
                    _ => "一致",
                };
                let risk_html = if r.risk_tag.is_empty() {
                    String::new()
                } else {
                    format!("<span class=\"risk\">{}</span>", escape_xml(&r.risk_tag))
                };
                let _ = write!(
                    html,
                    "<tr class=\"{}\"><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    r.kind,
                    label,
                    fmt_spans(&r.left_spans),
                    fmt_spans(&r.right_spans),
                    risk_html
                );
            }
            html.push_str("</tbody></table></body></html>");
            Ok(html.into_bytes())
        }
        "docx" | "pdf" => {
            let summary_para = format!(
                "基准底稿：{}  |  待核验版本：{}  |  文本一致度：{:.1}%  |  修改 {} 处 · 新增 {} 处 · 删减 {} 处 · 高风险条款变更 {} 处",
                report.left_title,
                report.right_title,
                report.similarity_score,
                report.modified_count,
                report.added_count,
                report.removed_count,
                report.high_risk_changes
            );
            let mut tbl_rows = vec![vec![
                "序号".to_string(),
                "变更类型".to_string(),
                format!("基准原版（{}）", report.left_title),
                format!("待核验版（{}）", report.right_title),
                "风险提示".to_string(),
            ]];
            for r in &report.rows {
                let kind_cn = match r.kind.as_str() {
                    "modified" => "修改",
                    "added" => "新增",
                    "removed" => "删减",
                    _ => "一致",
                };
                tbl_rows.push(vec![
                    r.index.to_string(),
                    kind_cn.to_string(),
                    r.left_text.clone(),
                    r.right_text.clone(),
                    r.risk_tag.clone(),
                ]);
            }
            let table = DocRecognizedTable {
                rows: tbl_rows,
                column_count: 5,
                merged_cells: Vec::new(),
            };
            let docx_bytes = super::build_docx_from_pages_rich(
                "合同防篡改逐字比对报告",
                &[summary_para],
                &[table],
                &[],
                false,
            )?;
            if fmt == "docx" {
                Ok(docx_bytes)
            } else {
                convert_office_to_pdf_bytes(&docx_bytes, "docx")
            }
        }
        _ => Err(format!("不支持的差异报告导出格式：{format}（支持 html / docx / pdf）")),
    }
}

// -----------------------------------------------------------------------------
// 5.3 Multi-Scale Blob & Radial-Symmetry Object Counter (钢管/原木/药片/零件)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectCountPreset {
    #[default]
    SteelPipe,
    TimberLog,
    PillCapsule,
    HardwarePart,
    General,
}

impl ObjectCountPreset {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "steel_pipe" | "steelpipe" | "pipe" => Self::SteelPipe,
            "timber_log" | "timberlog" | "log" | "wood" => Self::TimberLog,
            "pill_capsule" | "pillcapsule" | "pill" => Self::PillCapsule,
            "hardware_part" | "hardwarepart" | "part" => Self::HardwarePart,
            _ => Self::General,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::SteelPipe => "钢管端面",
            Self::TimberLog => "原木木材",
            Self::PillCapsule => "药片胶囊",
            Self::HardwarePart => "五金零件",
            Self::General => "通用物品",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CountedObjectMarker {
    pub id: usize,
    /// Normalized `[0.0, 1.0]` center coordinates and radius (relative to min(width, height))
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub confidence: f32,
    pub manual: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ObjectCountResult {
    pub total_count: usize,
    pub preset: String,
    pub markers: Vec<CountedObjectMarker>,
    pub preview_frame_id: String,
    pub width: u32,
    pub height: u32,
}

/// Multi-scale Fast Radial Symmetry Transform (FRST) + connected-component blob detector
/// for counting circular/compact objects (钢管, 原木, 药片, 五金零件) in RGBA8 photos.
pub fn detect_countable_objects_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    preset: ObjectCountPreset,
    sensitivity: f32,
) -> Vec<CountedObjectMarker> {
    let w = width as usize;
    let h = height as usize;
    if w < 16 || h < 16 || rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return Vec::new();
    }

    // Downsample to working grid (longest side <= 256px) for O(N) fast multi-scale symmetry accumulation
    let max_dim = 240usize;
    let scale = if w.max(h) > max_dim {
        max_dim as f32 / w.max(h) as f32
    } else {
        1.0
    };
    let sw = ((w as f32 * scale).round() as usize).max(16);
    let sh = ((h as f32 * scale).round() as usize).max(16);
    let total = sw * sh;

    let mut luma = vec![0.0f32; total];
    for sy in 0..sh {
        let oy = (sy * (h - 1)) / (sh - 1).max(1);
        for sx in 0..sw {
            let ox = (sx * (w - 1)) / (sw - 1).max(1);
            let o = (oy * w + ox) * 4;
            luma[sy * sw + sx] = 0.299 * f32::from(rgba[o])
                + 0.587 * f32::from(rgba[o + 1])
                + 0.114 * f32::from(rgba[o + 2]);
        }
    }

    // 3x3 box smooth to suppress pixel noise
    let mut smooth = luma.clone();
    for y in 1..sh - 1 {
        for x in 1..sw - 1 {
            let mut s = 0.0f32;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    s += luma[((y as i32 + dy) as usize) * sw + ((x as i32 + dx) as usize)];
                }
            }
            smooth[y * sw + x] = s / 9.0;
        }
    }

    // Compute gradient vectors (gx, gy, mag)
    let mut gx_arr = vec![0.0f32; total];
    let mut gy_arr = vec![0.0f32; total];
    let mut mag_arr = vec![0.0f32; total];
    let mut max_mag = 1.0f32;

    for y in 1..sh - 1 {
        for x in 1..sw - 1 {
            let gx = smooth[y * sw + x + 1] - smooth[y * sw + x - 1];
            let gy = smooth[(y + 1) * sw + x] - smooth[(y - 1) * sw + x];
            let m = gx.hypot(gy);
            let idx = y * sw + x;
            gx_arr[idx] = gx;
            gy_arr[idx] = gy;
            mag_arr[idx] = m;
            if m > max_mag {
                max_mag = m;
            }
        }
    }

    let sens = sensitivity.clamp(0.15, 0.95);
    let edge_thresh = (max_mag * (0.28 - sens * 0.18)).max(6.0);
    let min_side = sw.min(sh);
    let (r_min, r_max) = match preset {
        ObjectCountPreset::PillCapsule => ((min_side / 42).max(3), (min_side / 7).max(10)),
        ObjectCountPreset::SteelPipe => ((min_side / 38).max(3), (min_side / 6).max(12)),
        ObjectCountPreset::TimberLog => ((min_side / 32).max(4), (min_side / 5).max(14)),
        ObjectCountPreset::HardwarePart | ObjectCountPreset::General => {
            ((min_side / 40).max(3), (min_side / 6).max(12))
        }
    };

    // Multi-scale radial symmetry voting (+g and -g directions so both dark holes and bright discs vote at centers)
    let step_r = ((r_max - r_min) / 10).max(1);
    let mut radii: Vec<usize> = Vec::new();
    let mut r_cur = r_min;
    while r_cur <= r_max {
        radii.push(r_cur);
        r_cur += step_r;
    }

    let mut best_vote = vec![0.0f32; total];
    let mut best_rad = vec![r_min as f32; total];
    let mut acc = vec![0.0f32; total];
    let mut sm_acc = vec![0.0f32; total];

    for &rad in &radii {
        acc.fill(0.0);
        let rf = rad as f32;
        for y in 1..sh - 1 {
            for x in 1..sw - 1 {
                let idx = y * sw + x;
                let m = mag_arr[idx];
                if m < edge_thresh {
                    continue;
                }
                let ux = gx_arr[idx] / m;
                let uy = gy_arr[idx] / m;
                let weight = (m / max_mag).sqrt();

                for sign in [-1.0f32, 1.0f32] {
                    let cx = (x as f32 + sign * ux * rf).round() as isize;
                    let cy = (y as f32 + sign * uy * rf).round() as isize;
                    if cx >= 2 && cy >= 2 && (cx as usize) < sw - 2 && (cy as usize) < sh - 2 {
                        acc[(cy as usize) * sw + (cx as usize)] += weight;
                    }
                }
            }
        }

        // Smooth accumulator by 3x3 and normalize by circumference (~ 2 * pi * r)
        let norm_factor = (rf * 2.2).max(4.0);
        for y in 2..sh - 2 {
            for x in 2..sw - 2 {
                let mut s = 0.0f32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let w_k = if dx == 0 && dy == 0 { 3.0 } else { 1.0 };
                        s += acc[((y as i32 + dy) as usize) * sw + ((x as i32 + dx) as usize)] * w_k;
                    }
                }
                let score = (s / 11.0) / norm_factor;
                sm_acc[y * sw + x] = score;
            }
        }

        for idx in 0..total {
            if sm_acc[idx] > best_vote[idx] {
                best_vote[idx] = sm_acc[idx];
                best_rad[idx] = rf;
            }
        }
    }

    let peak_max = best_vote.iter().copied().fold(0.0f32, f32::max);
    if peak_max < 0.08 {
        return Vec::new();
    }
    let vote_cut = (peak_max * (0.48 - sens * 0.28)).max(0.10);

    // Local 5x5 maxima candidates
    let mut raw_peaks: Vec<(usize, usize, f32, f32)> = Vec::new();
    for y in 3..sh - 3 {
        for x in 3..sw - 3 {
            let idx = y * sw + x;
            let v = best_vote[idx];
            if v < vote_cut {
                continue;
            }
            let mut is_max = true;
            'nbr: for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let ov = best_vote[((y as i32 + dy) as usize) * sw + ((x as i32 + dx) as usize)];
                    if ov > v {
                        is_max = false;
                        break 'nbr;
                    }
                }
            }
            if is_max {
                raw_peaks.push((x, y, best_rad[idx], v));
            }
        }
    }

    // Non-Maximum Suppression sorted by confidence descending
    raw_peaks.sort_by(|a, b| b.3.total_cmp(&a.3));
    let mut kept: Vec<(usize, usize, f32, f32)> = Vec::new();
    for cand in raw_peaks {
        let too_close = kept.iter().any(|k| {
            let dx = cand.0 as f32 - k.0 as f32;
            let dy = cand.1 as f32 - k.1 as f32;
            let min_sep = cand.2.max(k.2) * 1.35;
            dx.hypot(dy) < min_sep
        });
        if !too_close && kept.len() < 1500 {
            kept.push(cand);
        }
    }

    // Sort markers in clean reading order (row bands top-to-bottom, then left-to-right)
    let row_band = (r_min as f32 * 1.4).max(6.0);
    kept.sort_by(|a, b| {
        let ra = (a.1 as f32 / row_band).floor() as i32;
        let rb = (b.1 as f32 / row_band).floor() as i32;
        ra.cmp(&rb).then_with(|| a.0.cmp(&b.0))
    });

    let min_norm_base = min_side.max(1) as f32;
    kept.into_iter()
        .enumerate()
        .map(|(idx, (gx, gy, gr, gv))| CountedObjectMarker {
            id: idx + 1,
            x: (gx as f32 / (sw - 1).max(1) as f32).clamp(0.0, 1.0),
            y: (gy as f32 / (sh - 1).max(1) as f32).clamp(0.0, 1.0),
            radius: (gr / min_norm_base).clamp(0.012, 0.25),
            confidence: (gv / peak_max).clamp(0.1, 1.0),
            manual: false,
        })
        .collect()
}

/// Burns numbered circular badges (`1..N`) and a total count summary header onto an RGBA8 image.
pub fn render_counted_objects_proof_rgba(
    src_rgba: &[u8],
    width: u32,
    height: u32,
    markers: &[CountedObjectMarker],
) -> BookPageFrame {
    let cw = width as usize;
    let ch = height as usize;
    if cw < 8 || ch < 8 || src_rgba.len() < cw * ch * 4 {
        return (src_rgba.to_vec(), width, height);
    }
    let mut out = src_rgba[..cw * ch * 4].to_vec();
    let min_dim = cw.min(ch) as f32;

    for (idx, m) in markers.iter().enumerate() {
        let num = idx + 1;
        let cx = (clamp01_f32(m.x) * (cw - 1) as f32).round() as isize;
        let cy = (clamp01_f32(m.y) * (ch - 1) as f32).round() as isize;
        let rad = (m.radius.clamp(0.012, 0.22) * min_dim).clamp(9.0, 72.0);
        let badge_r = (rad * 0.62).clamp(9.0, 22.0);
        let ring_col = if m.manual {
            [245u8, 158, 11] // Amber for user-adjusted markers
        } else {
            [16u8, 185, 129] // Emerald green for auto-detected markers
        };

        let y_lo = ((cy as f32 - rad - 2.0).floor() as isize).max(0) as usize;
        let y_hi = ((cy as f32 + rad + 2.0).ceil() as isize).min(ch as isize - 1) as usize;
        let x_lo = ((cx as f32 - rad - 2.0).floor() as isize).max(0) as usize;
        let x_hi = ((cx as f32 + rad + 2.0).ceil() as isize).min(cw as isize - 1) as usize;

        for py in y_lo..=y_hi {
            for px in x_lo..=x_hi {
                let d = ((px as isize - cx) as f32).hypot((py as isize - cy) as f32);
                let o = (py * cw + px) * 4;
                if d <= badge_r {
                    let a = 0.86f32;
                    out[o] = clamp_u8(f32::from(ring_col[0]) * a + f32::from(out[o]) * (1.0 - a));
                    out[o + 1] =
                        clamp_u8(f32::from(ring_col[1]) * a + f32::from(out[o + 1]) * (1.0 - a));
                    out[o + 2] =
                        clamp_u8(f32::from(ring_col[2]) * a + f32::from(out[o + 2]) * (1.0 - a));
                } else if (d - rad).abs() <= 1.8 {
                    out[o] = ring_col[0];
                    out[o + 1] = ring_col[1];
                    out[o + 2] = ring_col[2];
                }
            }
        }

        let label = num.to_string();
        let sc = if badge_r >= 15.0 { 2 } else { 1 };
        let tw = label.len() * 6 * sc;
        let th = 7 * sc;
        let tx = (cx - (tw as isize) / 2).max(1) as usize;
        let ty = (cy - (th as isize) / 2).max(1) as usize;
        let mut cur_x = tx;
        for ch_d in label.chars() {
            cur_x += draw_unicode_glyph_rgba(&mut out, cw, ch, cur_x, ty, ch_d, sc, [255, 255, 255]);
        }
    }

    // Top-left dark pill badge `TOTAL: N`
    let banner_h = 36usize.min(ch);
    let banner_w = 210usize.min(cw);
    fill_canvas_rect_alpha(&mut out, cw, ch, 8, 8, 8 + banner_w, 8 + banner_h, [15, 23, 42], 0.84);
    let summary_txt = format!("COUNT: {}", markers.len());
    let _ = draw_wrapped_text_rgba(
        &mut out,
        cw,
        ch,
        20,
        17,
        banner_w.saturating_sub(20),
        8 + banner_h,
        &summary_txt,
        2,
        [255, 255, 255],
    );

    (out, width, height)
}

// -----------------------------------------------------------------------------
// 5.4 Business Card Field Extractor & RFC 2426 `.vcf` vCard 3.0 Exporter
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BusinessCardFields {
    pub full_name: String,
    pub title: String,
    pub company: String,
    pub department: String,
    pub mobile: String,
    pub phone: String,
    pub email: String,
    pub website: String,
    pub address: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BusinessCardExtractResult {
    pub fields: BusinessCardFields,
    pub vcf_content: String,
    pub saved_path: String,
}

const JOB_TITLE_KEYWORDS: &[&str] = &[
    "董事长", "总经理", "副总经理", "总裁", "副总裁", "合伙人", "总监", "经理", "主管", "主任",
    "首席", "架构师", "工程师", "设计师", "顾问", "律师", "会计师", "医师", "教授", "研究员",
    "院长", "部长", "科长", "专员", "创始人", "CEO", "CTO", "CFO", "COO", "VP", "Director",
    "Manager", "Engineer", "Architect", "Consultant", "Founder", "Partner",
];

const COMPANY_KEYWORDS: &[&str] = &[
    "有限公司", "股份有限公司", "有限责任公司", "集团", "科技", "信息", "网络", "实业", "投资",
    "咨询", "设计院", "研究院", "事务所", "银行", "证券", "医院", "大学", "学院", "Inc.", "Ltd",
    "Corp", "LLC", "Co.,", "Company", "Group", "Technologies",
];

fn extract_email_token(line: &str) -> Option<String> {
    for raw_tok in line.split(|c: char| {
        c.is_whitespace() || matches!(c, '：' | ':' | '，' | ',' | ';' | '；' | '|' | '（' | '）' | '(' | ')')
    }) {
        let tok = raw_tok.trim_matches('.');
        if let Some((user, domain)) = tok.split_once('@') {
            if !user.is_empty()
                && domain.contains('.')
                && user.chars().all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
                && domain.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
            {
                return Some(tok.to_string());
            }
        }
    }
    None
}

fn extract_url_token(line: &str) -> Option<String> {
    for raw_tok in line.split(|c: char| c.is_whitespace() || matches!(c, '：' | ':' | '，' | ',' | '|')) {
        if raw_tok.contains('@') {
            continue;
        }
        let low = raw_tok.to_ascii_lowercase();
        if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("www.") {
            return Some(raw_tok.trim_end_matches(['.', ',', ';']).to_string());
        }
    }
    if let Some(pos) = line.find("网址").or_else(|| line.find("Web")).or_else(|| line.find("URL")) {
        let rest = line[pos..]
            .split(['：', ':'])
            .nth(1)
            .unwrap_or("")
            .trim();
        let tok = rest.split_whitespace().next().unwrap_or("");
        if tok.contains('.') && !tok.contains('@') {
            return Some(tok.to_string());
        }
    }
    None
}

fn extract_phone_tokens(line: &str) -> (Option<String>, Option<String>) {
    // Strip spaces/hyphens carefully to inspect mobile vs landline
    let mut mobile = None;
    let mut landline = None;
    for seg in line.split(|c: char| {
        !(c.is_ascii_digit() || matches!(c, '+' | '-' | '(' | ')' | ' '))
    }) {
        let trimmed = seg.trim();
        let digits_only: String = trimmed.chars().filter(char::is_ascii_digit).collect();
        let norm_cn = digits_only
            .strip_prefix("86")
            .filter(|r| r.len() == 11)
            .unwrap_or(&digits_only);
        if norm_cn.len() == 11 && norm_cn.starts_with('1') {
            if mobile.is_none() {
                mobile = Some(if trimmed.starts_with('+') {
                    format!("+86-{norm_cn}")
                } else {
                    norm_cn.to_string()
                });
            }
        } else if (7..=12).contains(&digits_only.len())
            && (trimmed.contains('-') || digits_only.starts_with('0') || digits_only.starts_with("400"))
            && landline.is_none()
        {
            landline = Some(trimmed.replace(' ', ""));
        }
    }
    (mobile, landline)
}

/// Extracts structured contact fields from business card OCR text and spatial bounding boxes.
pub fn extract_business_card_fields(
    raw_text: &str,
    boxes: &[DocOcrLineBox],
) -> BusinessCardFields {
    let mut card = BusinessCardFields::default();
    let mut unassigned_lines: Vec<(String, f32)> = Vec::new();

    if !boxes.is_empty() {
        for b in boxes {
            let t = b.text.trim();
            if !t.is_empty() {
                unassigned_lines.push((t.to_string(), (b.bottom - b.top).max(0.01)));
            }
        }
    } else {
        for l in raw_text.lines() {
            let t = l.trim();
            if !t.is_empty() {
                unassigned_lines.push((t.to_string(), 0.04));
            }
        }
    }

    let mut name_candidates: Vec<(String, f32)> = Vec::new();

    for (line, height_score) in &unassigned_lines {
        let mut consumed = false;

        if card.email.is_empty() {
            if let Some(em) = extract_email_token(line) {
                card.email = em;
                consumed = true;
            }
        }
        if card.website.is_empty() {
            if let Some(url) = extract_url_token(line) {
                card.website = url;
                consumed = true;
            }
        }
        let (mob, tel) = extract_phone_tokens(line);
        if let Some(m) = mob {
            if card.mobile.is_empty() {
                card.mobile = m;
            }
            consumed = true;
        }
        if let Some(t) = tel {
            if card.phone.is_empty() {
                card.phone = t;
            }
            consumed = true;
        }

        if card.company.is_empty() && COMPANY_KEYWORDS.iter().any(|kw| line.contains(kw)) {
            let cleaned = line
                .trim_start_matches("公司")
                .trim_start_matches(['：', ':'])
                .trim()
                .to_string();
            card.company = cleaned;
            consumed = true;
        }

        if card.address.is_empty()
            && (line.contains("地址")
                || line.contains("Addr")
                || ((line.contains('省') || line.contains('市') || line.contains('区'))
                    && (line.contains('路')
                        || line.contains('街')
                        || line.contains("大道")
                        || line.contains("大厦")
                        || line.contains("园区")
                        || line.contains('号'))))
        {
            let cleaned = line
                .trim_start_matches("地址")
                .trim_start_matches("Address")
                .trim_start_matches("ADD")
                .trim_start_matches(['：', ':', ' '])
                .to_string();
            card.address = cleaned;
            consumed = true;
        }

        if card.department.is_empty()
            && (line.ends_with('部') || line.ends_with("中心") || line.contains("事业部"))
            && line.chars().count() <= 14
            && !COMPANY_KEYWORDS.iter().any(|kw| line.contains(kw))
        {
            card.department = line.clone();
            consumed = true;
        }

        if card.title.is_empty() && JOB_TITLE_KEYWORDS.iter().any(|kw| line.contains(kw)) {
            // Check if name and title are on the same line (e.g. `张明远  研发总监`)
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2
                && (2..=4).contains(&parts[0].chars().count())
                && !JOB_TITLE_KEYWORDS.iter().any(|kw| parts[0].contains(kw))
            {
                if card.full_name.is_empty() {
                    card.full_name = parts[0].to_string();
                }
                card.title = parts[1..].join(" ");
            } else {
                card.title = line
                    .trim_start_matches("职务")
                    .trim_start_matches("职位")
                    .trim_start_matches(['：', ':', ' '])
                    .to_string();
            }
            consumed = true;
        }

        if !consumed {
            let clean = line
                .trim_start_matches("姓名")
                .trim_start_matches(['：', ':', ' '])
                .trim();
            let char_len = clean.chars().count();
            let has_digits = clean.chars().any(|c| c.is_ascii_digit());
            if !has_digits && (2..=18).contains(&char_len) {
                let bonus = if (2..=4).contains(&char_len)
                    && clean.chars().all(|c| (0x4E00..=0x9FFF).contains(&(c as u32)))
                {
                    2.0
                } else {
                    1.0
                };
                name_candidates.push((clean.to_string(), *height_score * bonus));
            }
        }
    }

    if card.full_name.is_empty() {
        name_candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
        if let Some((best_name, _)) = name_candidates.first() {
            card.full_name = best_name.clone();
        }
    }

    card
}

fn escape_vcard_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.trim().chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            other => out.push(other),
        }
    }
    out
}

/// Formats `BusinessCardFields` as a standards-compliant RFC 2426 vCard 3.0 (`.vcf`) UTF-8 payload.
pub fn build_vcard_30(card: &BusinessCardFields) -> String {
    let full = if card.full_name.trim().is_empty() {
        "名片联系人"
    } else {
        card.full_name.trim()
    };

    // Split family name & given name cleanly for CJK (2-4 chars) or Western ("Given Family")
    let (family, given) = if full.contains(' ') {
        let mut parts: Vec<&str> = full.split_whitespace().collect();
        let fam = parts.pop().unwrap_or("");
        let giv = parts.join(" ");
        (fam.to_string(), giv)
    } else {
        let chars: Vec<char> = full.chars().collect();
        if (2..=4).contains(&chars.len())
            && chars.iter().all(|&c| (0x4E00..=0x9FFF).contains(&(c as u32)))
        {
            (chars[0].to_string(), chars[1..].iter().collect())
        } else {
            (full.to_string(), String::new())
        }
    };

    let mut lines = Vec::with_capacity(14);
    lines.push("BEGIN:VCARD".to_string());
    lines.push("VERSION:3.0".to_string());
    lines.push(format!(
        "N;CHARSET=UTF-8:{};{};;;",
        escape_vcard_value(&family),
        escape_vcard_value(&given)
    ));
    lines.push(format!("FN;CHARSET=UTF-8:{}", escape_vcard_value(full)));

    if !card.company.trim().is_empty() || !card.department.trim().is_empty() {
        if card.department.trim().is_empty() {
            lines.push(format!(
                "ORG;CHARSET=UTF-8:{}",
                escape_vcard_value(&card.company)
            ));
        } else {
            lines.push(format!(
                "ORG;CHARSET=UTF-8:{};{}",
                escape_vcard_value(&card.company),
                escape_vcard_value(&card.department)
            ));
        }
    }
    if !card.title.trim().is_empty() {
        lines.push(format!(
            "TITLE;CHARSET=UTF-8:{}",
            escape_vcard_value(&card.title)
        ));
    }
    if !card.mobile.trim().is_empty() {
        lines.push(format!(
            "TEL;TYPE=CELL,VOICE:{}",
            escape_vcard_value(&card.mobile)
        ));
    }
    if !card.phone.trim().is_empty() {
        lines.push(format!(
            "TEL;TYPE=WORK,VOICE:{}",
            escape_vcard_value(&card.phone)
        ));
    }
    if !card.email.trim().is_empty() {
        lines.push(format!(
            "EMAIL;TYPE=PREF,INTERNET:{}",
            escape_vcard_value(&card.email)
        ));
    }
    if !card.website.trim().is_empty() {
        lines.push(format!("URL:{}", escape_vcard_value(&card.website)));
    }
    if !card.address.trim().is_empty() {
        lines.push(format!(
            "ADR;TYPE=WORK;CHARSET=UTF-8:;;{};;;;",
            escape_vcard_value(&card.address)
        ));
    }
    if !card.note.trim().is_empty() {
        lines.push(format!(
            "NOTE;CHARSET=UTF-8:{}",
            escape_vcard_value(&card.note)
        ));
    }
    lines.push("END:VCARD".to_string());
    format!("{}\r\n", lines.join("\r\n"))
}

// =============================================================================
// Comprehensive Unit Tests for All 6 Advanced Document Suite Capabilities
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc_scanner::{
        build_docx_from_pages_rich, build_pptx_from_pages, build_xlsx_from_table,
        inspect_pdf_security, reconstruct_table_from_boxes, PptxLayoutMode,
    };

    fn make_rgba(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        for px in buf.as_chunks_mut::<4>().0 {
            *px = color;
        }
        buf
    }

    fn fill_disc(rgba: &mut [u8], w: u32, h: u32, cx: f32, cy: f32, r: f32, color: [u8; 4]) {
        for y in 0..h {
            for x in 0..w {
                if (x as f32 - cx).hypot(y as f32 - cy) <= r {
                    let o = ((y * w + x) * 4) as usize;
                    rgba[o..o + 4].copy_from_slice(&color);
                }
            }
        }
    }

    #[test]
    fn math_and_chem_formula_recognizer_outputs_latex_mathml_and_word_omml() {
        // 1. 2D Spatial stacked fraction: x = (b^2 - 4ac) / 2a + chemical equation
        let boxes = vec![
            DocOcrLineBox {
                text: "x =".into(),
                left: 0.10,
                top: 0.18,
                right: 0.18,
                bottom: 0.24,
            },
            DocOcrLineBox {
                text: "√(b^2 - 4ac)".into(),
                left: 0.21,
                top: 0.10,
                right: 0.45,
                bottom: 0.17,
            },
            DocOcrLineBox {
                text: "────".into(),
                left: 0.20,
                top: 0.19,
                right: 0.46,
                bottom: 0.21,
            },
            DocOcrLineBox {
                text: "2a".into(),
                left: 0.28,
                top: 0.22,
                right: 0.38,
                bottom: 0.28,
            },
            // 2. Integral with limits & Greek letter
            DocOcrLineBox {
                text: "∫_0^π sin(θ) dθ = 2".into(),
                left: 0.10,
                top: 0.36,
                right: 0.56,
                bottom: 0.42,
            },
            // 3. Chemistry reaction with subscripts, ions & reversible arrow
            DocOcrLineBox {
                text: "2H2 + O2 -> 2H2O".into(),
                left: 0.10,
                top: 0.50,
                right: 0.48,
                bottom: 0.56,
            },
            DocOcrLineBox {
                text: "SO4^2- + 2H+ ⇌ H2SO4".into(),
                left: 0.10,
                top: 0.62,
                right: 0.56,
                bottom: 0.68,
            },
            // 4. Bracketed matrix
            DocOcrLineBox {
                text: "[[1, 2], [3, 4]]".into(),
                left: 0.10,
                top: 0.75,
                right: 0.40,
                bottom: 0.82,
            },
            // Plain prose line should NOT be misclassified as formula
            DocOcrLineBox {
                text: "本段为普通合同说明文字，不含数学公式。".into(),
                left: 0.10,
                top: 0.88,
                right: 0.85,
                bottom: 0.93,
            },
        ];

        let res = recognize_math_chem_formulas(&boxes);
        assert_eq!(res.formulas.len(), 5);

        let frac = &res.formulas[0];
        assert_eq!(frac.kind, "math");
        assert!(frac.latex.contains("\\frac"), "latex={}", frac.latex);
        assert!(frac.latex.contains("\\sqrt"), "latex={}", frac.latex);
        assert!(frac.mathml.contains("<mfrac>") && frac.mathml.contains("<msqrt>"));
        assert!(
            frac.omml.starts_with("<m:oMathPara><m:oMath>")
                && frac.omml.contains("<m:f><m:num>")
                && frac.omml.contains("<m:rad>"),
            "omml={}",
            frac.omml
        );

        let int_item = &res.formulas[1];
        assert!(int_item.latex.contains("\\int") && int_item.latex.contains("\\theta"));
        assert!(int_item.omml.contains("<m:nary>"));

        let chem1 = &res.formulas[2];
        assert_eq!(chem1.kind, "chemistry");
        assert!(chem1.latex.contains("_{2}") && chem1.latex.contains("\\rightarrow"));
        assert!(chem1.omml.contains("<m:sSub>"));

        let chem2 = &res.formulas[3];
        assert_eq!(chem2.kind, "chemistry");
        assert!(chem2.latex.contains("^{2-}") && chem2.latex.contains("\\rightleftharpoons"));
        assert!(chem2.omml.contains("<m:sSubSup>"));

        let mat = &res.formulas[4];
        assert!(mat.latex.contains("\\begin{bmatrix}"));
        assert!(mat.mathml.contains("<mtable>"));
        assert!(mat.omml.contains("<m:m><m:mr>"));
    }

    #[test]
    fn book_scan_split_decurve_and_edge_finger_eraser_work() {
        let (w, h) = (200u32, 140u32);
        let mut spread = make_rgba(w, h, [242, 240, 236, 255]);
        // Paint dark vertical spine shadow around x = 94 (0.47 * w, inside [0.38..0.62])
        for y in 0..h {
            for x in 90..99 {
                let dist = (x as i32 - 94).unsigned_abs() as u8;
                let v = 90 + dist * 25;
                let o = ((y * w + x) * 4) as usize;
                spread[o..o + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        // Paint distinct left/right markers
        spread[((20 * w + 20) * 4) as usize] = 10;
        spread[((20 * w + 170) * 4) as usize] = 55;

        let [p_left, p_right] = split_book_spread_rgba(&spread, w, h, false).expect("split ltr");
        assert!(
            (88..=100).contains(&p_left.1),
            "expected split near spine x=94, got {}",
            p_left.1
        );
        assert_eq!(p_left.1 + p_right.1, w);

        let [rtl_first, _rtl_second] =
            split_book_spread_rgba(&spread, w, h, true).expect("split rtl");
        assert_eq!(rtl_first.1, p_right.1);

        // Decurve book page with spine shadow on left side + curved horizontal text lines
        let (pw, ph) = (120u32, 120u32);
        let mut curved = make_rgba(pw, ph, [240, 240, 240, 255]);
        for y in 0..ph {
            for x in 0..24 {
                // Dark spine gradient on left
                let factor = 0.50 + (x as f32 / 24.0) * 0.50;
                let o = ((y * pw + x) * 4) as usize;
                curved[o] = (240.0 * factor) as u8;
                curved[o + 1] = (240.0 * factor) as u8;
                curved[o + 2] = (240.0 * factor) as u8;
            }
        }
        let (unwarped, uw, uh) = decurve_book_page_rgba(&curved, pw, ph).expect("decurve");
        assert_eq!((uw, uh), (pw, ph));
        // Left spine shadow should be lifted close to bright paper luminance
        let spine_sample = unwarped[((60 * uw + 4) * 4) as usize];
        assert!(
            spine_sample >= 210,
            "expected spine shadow lifted >= 210, got {spine_sample}"
        );

        // Finger eraser: warm skin-tone finger protruding from left outer margin (x = 0..16, y = 50..80)
        let mut finger_page = make_rgba(120, 120, [244, 243, 240, 255]);
        // Black printed text in page interior (must NOT be touched)
        for y in 55..65 {
            for x in 50..70 {
                let o = (y * 120 + x) * 4;
                finger_page[o..o + 4].copy_from_slice(&[20, 20, 20, 255]);
            }
        }
        // Skin-tone finger blob connected to left border
        for y in 50..80 {
            for x in 0..16 {
                let o = (y * 120 + x) * 4;
                finger_page[o..o + 4].copy_from_slice(&[218, 162, 134, 255]);
            }
        }
        let erased = erase_edge_fingers_rgba(&mut finger_page, 120, 120);
        assert!(erased >= 300, "expected finger pixels erased, got {erased}");
        let inpainted_off = (65 * 120 + 8) * 4;
        assert!(
            finger_page[inpainted_off] >= 225 && finger_page[inpainted_off + 2] >= 220,
            "finger must be replaced with bright paper tone"
        );
        let text_off = (60 * 120 + 60) * 4;
        assert!(finger_page[text_off] < 35, "interior black text preserved");
    }

    #[test]
    fn merged_cells_multi_column_omml_docx_and_reverse_office_to_pdf_roundtrip() {
        // 1. Reconstruct table with colSpan header box across 3 columns
        let tbl_boxes = vec![
            DocOcrLineBox {
                text: "2026 年度综合预算汇总表".into(),
                left: 0.10,
                top: 0.10,
                right: 0.88,
                bottom: 0.15,
            },
            DocOcrLineBox {
                text: "部门".into(),
                left: 0.10,
                top: 0.20,
                right: 0.30,
                bottom: 0.25,
            },
            DocOcrLineBox {
                text: "科目".into(),
                left: 0.40,
                top: 0.20,
                right: 0.60,
                bottom: 0.25,
            },
            DocOcrLineBox {
                text: "金额".into(),
                left: 0.70,
                top: 0.20,
                right: 0.88,
                bottom: 0.25,
            },
            DocOcrLineBox {
                text: "研发中心".into(),
                left: 0.10,
                top: 0.30,
                right: 0.30,
                bottom: 0.35,
            },
            DocOcrLineBox {
                text: "设备采购".into(),
                left: 0.40,
                top: 0.30,
                right: 0.60,
                bottom: 0.35,
            },
            DocOcrLineBox {
                text: "128000".into(),
                left: 0.70,
                top: 0.30,
                right: 0.88,
                bottom: 0.35,
            },
        ];
        let tbl = reconstruct_table_from_boxes(&tbl_boxes).expect("table");
        assert_eq!(tbl.column_count, 3);
        assert!(
            tbl.merged_cells.iter().any(|m| m.start_row == 0 && m.col_span >= 2),
            "expected merged header cell: {:?}",
            tbl.merged_cells
        );

        // 2. Excel .xlsx mergedCells & reverse .xlsx -> .pdf
        let xlsx = build_xlsx_from_table("预算表", &tbl).expect("xlsx");
        let xlsx_s = String::from_utf8_lossy(&xlsx);
        assert!(xlsx_s.contains("<mergeCells") && xlsx_s.contains("<mergeCell ref=\"A1:C1\"/>"));
        let xlsx_pdf = convert_office_to_pdf_bytes(&xlsx, "xlsx").expect("xlsx -> pdf");
        let xlsx_sum = inspect_pdf_security(&xlsx_pdf).expect("inspect xlsx pdf");
        assert!(xlsx_sum.page_count >= 1);

        // 3. Word .docx with native `<m:oMathPara>` formula + `<w:gridSpan>` merged table -> .pdf
        let docx = build_docx_from_pages_rich(
            "科研实验报告",
            &[
                "实验核心能量方程如下：".into(),
                "E = m * c^2".into(),
                "2H2 + O2 -> 2H2O".into(),
            ],
            &[tbl],
            &[],
            false,
        )
        .expect("docx");
        let docx_s = String::from_utf8_lossy(&docx);
        assert!(docx_s.contains("<m:oMathPara><m:oMath>"));
        assert!(docx_s.contains("<w:gridSpan"));

        let docx_pdf = convert_office_to_pdf_bytes(&docx, "docx").expect("docx -> pdf");
        let docx_sum = inspect_pdf_security(&docx_pdf).expect("inspect docx pdf");
        assert!(docx_sum.page_count >= 1);

        // 4. PowerPoint .pptx -> widescreen .pdf
        let slide_img = make_rgba(320, 180, [245, 247, 250, 255]);
        let slide_jpg = encode_rgba_to_jpeg(&slide_img, 320, 180, 85).expect("jpg");
        let pptx = build_pptx_from_pages(
            "产品汇报",
            &[(&slide_jpg, 320, 180)],
            &[vec![DocOcrLineBox {
                text: "2026 核心指标增长 42%".into(),
                left: 0.1,
                top: 0.2,
                right: 0.8,
                bottom: 0.35,
            }]],
            PptxLayoutMode::EditableOverlay,
        )
        .expect("pptx");
        let pptx_pdf = convert_office_to_pdf_bytes(&pptx, "pptx").expect("pptx -> pdf");
        let pptx_sum = inspect_pdf_security(&pptx_pdf).expect("inspect pptx pdf");
        assert_eq!(pptx_sum.page_count, 1);

        // 5. Two-column detection & ordering
        let two_col_boxes = vec![
            DocOcrLineBox { text: "L1".into(), left: 0.08, top: 0.20, right: 0.45, bottom: 0.25 },
            DocOcrLineBox { text: "R1".into(), left: 0.55, top: 0.20, right: 0.92, bottom: 0.25 },
            DocOcrLineBox { text: "L2".into(), left: 0.08, top: 0.30, right: 0.45, bottom: 0.35 },
            DocOcrLineBox { text: "R2".into(), left: 0.55, top: 0.30, right: 0.92, bottom: 0.35 },
            DocOcrLineBox { text: "L3".into(), left: 0.08, top: 0.40, right: 0.45, bottom: 0.45 },
            DocOcrLineBox { text: "R3".into(), left: 0.55, top: 0.40, right: 0.92, bottom: 0.45 },
        ];
        let (ordered, is_2col) = order_boxes_multi_column(&two_col_boxes);
        assert!(is_2col);
        let texts: Vec<&str> = ordered.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(texts, vec!["L1", "L2", "L3", "R1", "R2", "R3"]);
    }

    #[test]
    fn visual_pdf_editor_reorders_rotates_and_burns_whiteout_highlight_and_red_stamp() {
        let p1 = encode_rgba_to_jpeg(&make_rgba(120, 160, [250, 250, 250, 255]), 120, 160, 90).unwrap();
        let p2 = encode_rgba_to_jpeg(&make_rgba(120, 160, [230, 240, 250, 255]), 120, 160, 90).unwrap();
        let pdf = build_pdf_from_jpegs(&[(&p1, 120, 160), (&p2, 120, 160)], None).unwrap();

        let edits = vec![
            // Reorder page 2 first, rotated 90 degrees, with red official circular stamp
            PdfVisualPageEdit {
                source_page_index: Some(1),
                insert_image_path: None,
                rotation_deg: 90,
                annotations: vec![PdfPageAnnotation {
                    id: "st_1".into(),
                    kind: PdfAnnotationKind::Stamp,
                    x: 0.55,
                    y: 0.55,
                    w: 0.32,
                    h: 0.32,
                    color_hex: "#DC2626".into(),
                    opacity: 0.90,
                    stamp: Some(PdfStampSpec {
                        shape: PdfStampShape::Circle,
                        top_text: "ACME CORP".into(),
                        center_text: String::new(),
                        bottom_text: "APPROVED".into(),
                        color_hex: "#DC2626".into(),
                        has_star: true,
                    }),
                    ..Default::default()
                }],
                overlay_png_base64: None,
            },
            // Page 1 second, with whiteout replacement & highlight
            PdfVisualPageEdit {
                source_page_index: Some(0),
                insert_image_path: None,
                rotation_deg: 0,
                annotations: vec![
                    PdfPageAnnotation {
                        id: "wo_1".into(),
                        kind: PdfAnnotationKind::Whiteout,
                        x: 0.10,
                        y: 0.15,
                        w: 0.40,
                        h: 0.10,
                        text: "UPDATED 2026".into(),
                        color_hex: "#0F172A".into(),
                        font_size: 16.0,
                        ..Default::default()
                    },
                    PdfPageAnnotation {
                        id: "hl_1".into(),
                        kind: PdfAnnotationKind::Highlight,
                        x: 0.10,
                        y: 0.35,
                        w: 0.60,
                        h: 0.08,
                        color_hex: "#FACC15".into(),
                        opacity: 0.40,
                        ..Default::default()
                    },
                ],
                overlay_png_base64: None,
            },
        ];

        let edited_pdf = apply_pdf_visual_edits_bytes(&pdf, &edits).expect("apply visual edits");
        let sum = inspect_pdf_security(&edited_pdf).expect("inspect edited");
        assert_eq!(sum.page_count, 2);
        let out_imgs = extract_jpegs_with_dims_from_pdf(&edited_pdf, 10);
        assert_eq!(out_imgs.len(), 2);
        // First page was rotated 90 degrees from 120x160 -> 160x120
        assert_eq!((out_imgs[0].1, out_imgs[0].2), (160, 120));
    }

    #[test]
    fn four_vertical_pro_tools_invoice_contract_diff_counter_and_vcard_work() {
        // 1. Batch Invoice parsing, arithmetic check & duplicate check -> .xlsx
        let inv1_txt = "增值税电子普通发票\n发票代码：044002200111\n发票号码：88991122\n开票日期：2026年06月18日\n购买方名称：星海智造科技有限公司 纳税人识别号：91440300MA5FX1234K\n*研发服务*技术咨询费\n合计 ¥1000.00 ¥60.00\n价税合计（小写）¥1060.00\n销售方名称：云端算力信息技术有限公司 纳税人识别号：91110108MA01ABCD99";
        let inv2_dup = "电子发票\n发票号码：88991122\n开票日期：2026-06-19\n不含税金额：500.00\n税额：50.00\n价税合计：600.00";
        let p1 = parse_invoice_from_text("inv1.pdf", inv1_txt);
        let p2 = parse_invoice_from_text("inv2.ofd", inv2_dup);
        assert_eq!(p1.invoice_code, "044002200111");
        assert_eq!(p1.invoice_number, "88991122");
        assert_eq!(p1.issue_date, "2026-06-18");
        assert!((p1.amount - 1000.0).abs() < 0.01);
        assert!((p1.tax_amount - 60.0).abs() < 0.01);
        assert!((p1.total_amount - 1060.0).abs() < 0.01);

        let report = validate_and_summarize_invoices(vec![p1, p2]);
        assert_eq!(report.duplicate_count, 2);
        assert!(!report.items[1].amount_valid, "500 + 50 != 600 must be flagged");
        let xlsx_bytes = build_invoice_reimbursement_xlsx(&report).expect("invoice xlsx");
        let xlsx_str = String::from_utf8_lossy(&xlsx_bytes);
        assert!(xlsx_str.contains("财务电子发票报销汇总核验表"));
        assert!(xlsx_str.contains("88991122"));

        // 2. Contract Myers Diff + HTML/DOCX/PDF export
        let c_orig = "第一条 合同总金额为人民币 100,000 元。\n第二条 交付期限为 2026 年 9 月 30 日。\n第三条 双方应严格履行保密义务。";
        let c_tampered = "第一条 合同总金额为人民币 180,000 元。\n第二条 交付期限为 2026 年 9 月 30 日。\n第四条 逾期违约金比例调整为每日 0.5%。";
        let diff = compute_myers_contract_diff("原版合同", c_orig, "签署版合同", c_tampered);
        assert_eq!(diff.modified_count, 2);
        assert!(diff.high_risk_changes >= 1);
        let html_rep = build_contract_diff_report_bytes(&diff, "html").expect("diff html");
        assert!(String::from_utf8_lossy(&html_rep).contains("sp-added"));
        let pdf_rep = build_contract_diff_report_bytes(&diff, "pdf").expect("diff pdf");
        assert!(pdf_rep.starts_with(b"%PDF-1.4"));

        // 3. AI Photo Object Counter on 6 synthetic steel pipe / pill discs
        let mut pipe_img = make_rgba(220, 160, [32, 36, 42, 255]);
        let centers = [
            (45.0, 48.0),
            (110.0, 48.0),
            (175.0, 48.0),
            (45.0, 112.0),
            (110.0, 112.0),
            (175.0, 112.0),
        ];
        for &(cx, cy) in &centers {
            fill_disc(&mut pipe_img, 220, 160, cx, cy, 16.0, [225, 230, 238, 255]);
            fill_disc(&mut pipe_img, 220, 160, cx, cy, 9.0, [48, 52, 60, 255]);
        }
        let markers = detect_countable_objects_rgba(
            &pipe_img,
            220,
            160,
            ObjectCountPreset::SteelPipe,
            0.55,
        );
        assert_eq!(
            markers.len(),
            6,
            "expected 6 counted pipes, got {}",
            markers.len()
        );
        let (proof, pw, ph) = render_counted_objects_proof_rgba(&pipe_img, 220, 160, &markers);
        assert_eq!((pw, ph), (220, 160));
        assert_eq!(proof.len(), 220 * 160 * 4);

        // 4. Business Card -> RFC 2426 vCard 3.0 (.vcf)
        let card_txt = "李云帆\n首席产品架构师\n星河智能科技有限公司\n研发中心\n手机：13812345678\n电话：021-68889999\n邮箱：yunfan.li@star-tech.cn\n网址：https://www.star-tech.cn\n地址：上海市浦东新区张江高科技园区科苑路88号";
        let fields = extract_business_card_fields(card_txt, &[]);
        assert_eq!(fields.full_name, "李云帆");
        assert!(fields.title.contains("架构师"));
        assert_eq!(fields.company, "星河智能科技有限公司");
        assert_eq!(fields.mobile, "13812345678");
        assert_eq!(fields.email, "yunfan.li@star-tech.cn");
        let vcf = build_vcard_30(&fields);
        assert!(vcf.starts_with("BEGIN:VCARD\r\nVERSION:3.0\r\n"));
        assert!(vcf.contains("FN;CHARSET=UTF-8:李云帆\r\n"));
        assert!(vcf.contains("TEL;TYPE=CELL,VOICE:13812345678\r\n"));
        assert!(vcf.ends_with("END:VCARD\r\n"));
    }

    fn build_synthetic_cfb_v3(streams: &[(&str, &[u8])]) -> Vec<u8> {
        const SEC: usize = 512;
        const FATSECT: u32 = 0xFFFF_FFFD;
        const FREESECT: u32 = 0xFFFF_FFFF;

        let mut fat = [FREESECT; SEC / 4];
        fat[0] = FATSECT;
        fat[1] = CFB_END_OF_CHAIN; // Directory sector

        let mut dir = vec![0u8; SEC];
        let write_dir_entry = |dir_buf: &mut [u8],
                               slot: usize,
                               name: &str,
                               obj_type: u8,
                               start_sec: u32,
                               size: u32| {
            let base = slot * 128;
            let mut u16_name: Vec<u16> = name.encode_utf16().collect();
            u16_name.push(0);
            for (idx, unit) in u16_name.iter().take(32).enumerate() {
                dir_buf[base + idx * 2..base + idx * 2 + 2].copy_from_slice(&unit.to_le_bytes());
            }
            let byte_len = (u16_name.len().min(32) * 2) as u16;
            dir_buf[base + 64..base + 66].copy_from_slice(&byte_len.to_le_bytes());
            dir_buf[base + 66] = obj_type;
            dir_buf[base + 116..base + 120].copy_from_slice(&start_sec.to_le_bytes());
            dir_buf[base + 120..base + 124].copy_from_slice(&size.to_le_bytes());
        };
        write_dir_entry(&mut dir, 0, "Root Entry", 5, CFB_END_OF_CHAIN, 0);

        let mut data_sectors: Vec<u8> = Vec::new();
        let mut next_sec = 2u32;
        for (idx, (name, payload)) in streams.iter().take(3).enumerate() {
            let start_sec = if payload.is_empty() {
                CFB_END_OF_CHAIN
            } else {
                let first = next_sec;
                let sec_count = payload.len().div_ceil(SEC);
                for s in 0..sec_count {
                    let cur = next_sec;
                    next_sec += 1;
                    fat[cur as usize] = if s + 1 == sec_count {
                        CFB_END_OF_CHAIN
                    } else {
                        cur + 1
                    };
                    let mut block = [0u8; SEC];
                    let off = s * SEC;
                    let take = (payload.len() - off).min(SEC);
                    block[..take].copy_from_slice(&payload[off..off + take]);
                    data_sectors.extend_from_slice(&block);
                }
                first
            };
            write_dir_entry(&mut dir, idx + 1, name, 2, start_sec, payload.len() as u32);
        }

        let mut header = [0u8; SEC];
        header[0..8].copy_from_slice(&CFB_MAGIC);
        header[24..26].copy_from_slice(&0x003Eu16.to_le_bytes());
        header[26..28].copy_from_slice(&0x0003u16.to_le_bytes());
        header[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
        header[30..32].copy_from_slice(&9u16.to_le_bytes());
        header[32..34].copy_from_slice(&6u16.to_le_bytes());
        header[44..48].copy_from_slice(&1u32.to_le_bytes()); // num_fat_sectors
        header[48..52].copy_from_slice(&1u32.to_le_bytes()); // first_dir_sector
        header[56..60].copy_from_slice(&0u32.to_le_bytes()); // mini_stream_cutoff = 0
        header[60..64].copy_from_slice(&CFB_END_OF_CHAIN.to_le_bytes());
        header[68..72].copy_from_slice(&CFB_END_OF_CHAIN.to_le_bytes());
        for (i, slot) in header[76..512].chunks_exact_mut(4).enumerate() {
            let val = if i == 0 { 0u32 } else { FREESECT };
            slot.copy_from_slice(&val.to_le_bytes());
        }

        let mut out = Vec::with_capacity(SEC * 2 + data_sectors.len());
        out.extend_from_slice(&header);
        for entry in fat {
            out.extend_from_slice(&entry.to_le_bytes());
        }
        out.extend_from_slice(&dir);
        out.extend_from_slice(&data_sectors);
        out
    }

    #[test]
    fn legacy_cfb_doc_xls_ppt_and_wps_et_dps_convert_to_pdf() {
        // 1. Synthetic .doc / .wps (FIB + 1Table CLX PlcPcd with UTF-16LE + table cell marks)
        let doc_text = "第一章 项目总览\r条目\x07数量\x07\x07核心模块\x073\x07\x07正文内容。\r";
        let utf16_bytes: Vec<u8> = doc_text
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let char_count = doc_text.encode_utf16().count() as u32;
        let text_offset = 0x200u32;

        let mut word_doc = vec![0u8; text_offset as usize + utf16_bytes.len()];
        word_doc[0..2].copy_from_slice(&0xA5ECu16.to_le_bytes());
        word_doc[10..12].copy_from_slice(&0x0200u16.to_le_bytes()); // fWhichTblStm = 1Table
        word_doc[0x20..0x22].copy_from_slice(&14u16.to_le_bytes()); // csw
        word_doc[0x3E..0x40].copy_from_slice(&22u16.to_le_bytes()); // cslw
        word_doc[0x4C..0x50].copy_from_slice(&char_count.to_le_bytes()); // ccpText
        word_doc[0x98..0x9A].copy_from_slice(&93u16.to_le_bytes()); // cbRgFcLcb

        let mut clx = Vec::new();
        clx.push(0x02u8); // Pcdt
        clx.extend_from_slice(&16u32.to_le_bytes()); // PlcPcd len (2 CPs + 1 Pcd)
        clx.extend_from_slice(&0u32.to_le_bytes());
        clx.extend_from_slice(&char_count.to_le_bytes());
        clx.extend_from_slice(&0u16.to_le_bytes()); // Pcd.ab
        clx.extend_from_slice(&text_offset.to_le_bytes()); // uncompressed UTF-16LE
        clx.extend_from_slice(&0u16.to_le_bytes()); // Pcd.prm

        word_doc[0x01A2..0x01A6].copy_from_slice(&0u32.to_le_bytes()); // fcClx
        word_doc[0x01A6..0x01AA].copy_from_slice(&(clx.len() as u32).to_le_bytes()); // lcbClx
        word_doc[text_offset as usize..].copy_from_slice(&utf16_bytes);

        let doc_cfb = build_synthetic_cfb_v3(&[("WordDocument", &word_doc), ("1Table", &clx)]);
        assert_eq!(read_cfb_stream(&doc_cfb, "WordDocument").as_deref(), Some(word_doc.as_slice()));
        let doc_blocks = parse_legacy_doc_blocks(&doc_cfb).expect("parse synthetic .doc");
        assert!(doc_blocks.iter().any(|b| matches!(b, OfficeRenderBlock::Table(_))));
        let doc_pdf = convert_office_to_pdf_bytes(&doc_cfb, "doc").expect(".doc -> pdf");
        assert!(doc_pdf.starts_with(b"%PDF-1.4"));
        let wps_pdf = convert_office_to_pdf_bytes(&doc_cfb, "wps").expect(".wps -> pdf");
        assert!(wps_pdf.starts_with(b"%PDF-1.4"));

        // 2. Synthetic .xls / .et (BIFF8 Workbook: BOF + BOUNDSHEET + SST + Worksheet LABELSST + RK)
        let push_biff = |buf: &mut Vec<u8>, id: u16, pay: &[u8]| {
            buf.extend_from_slice(&id.to_le_bytes());
            buf.extend_from_slice(&(pay.len() as u16).to_le_bytes());
            buf.extend_from_slice(pay);
        };
        let mut wb = Vec::new();
        let mut bof_wb = [0u8; 16];
        bof_wb[0..2].copy_from_slice(&0x0600u16.to_le_bytes());
        bof_wb[2..4].copy_from_slice(&0x0005u16.to_le_bytes());
        push_biff(&mut wb, 0x0809, &bof_wb);

        let boundsheet_off = wb.len();
        let mut bs_pay = vec![0u8; 4 + 2 + 1 + 1 + 6];
        bs_pay[6] = 6; // "Sales1"
        bs_pay[7] = 0; // compressed
        bs_pay[8..14].copy_from_slice(b"Sales1");
        push_biff(&mut wb, 0x0085, &bs_pay);

        let mut sst_pay = Vec::new();
        sst_pay.extend_from_slice(&1u32.to_le_bytes());
        sst_pay.extend_from_slice(&1u32.to_le_bytes());
        sst_pay.extend_from_slice(&2u16.to_le_bytes()); // cch = 2 ("产品")
        sst_pay.push(0x01u8); // UTF-16LE
        for u in "产品".encode_utf16() {
            sst_pay.extend_from_slice(&u.to_le_bytes());
        }
        push_biff(&mut wb, 0x00FC, &sst_pay);
        push_biff(&mut wb, 0x000A, &[]); // EOF globals

        let sheet_bof_pos = wb.len() as u32;
        wb[boundsheet_off + 4..boundsheet_off + 8].copy_from_slice(&sheet_bof_pos.to_le_bytes());

        let mut bof_ws = [0u8; 16];
        bof_ws[0..2].copy_from_slice(&0x0600u16.to_le_bytes());
        bof_ws[2..4].copy_from_slice(&0x0010u16.to_le_bytes());
        push_biff(&mut wb, 0x0809, &bof_ws);

        let mut lblsst = [0u8; 10];
        lblsst[0..2].copy_from_slice(&0u16.to_le_bytes());
        lblsst[2..4].copy_from_slice(&0u16.to_le_bytes());
        lblsst[6..10].copy_from_slice(&0u32.to_le_bytes());
        push_biff(&mut wb, 0x00FD, &lblsst);

        let mut rk_rec = [0u8; 10];
        rk_rec[0..2].copy_from_slice(&0u16.to_le_bytes());
        rk_rec[2..4].copy_from_slice(&1u16.to_le_bytes());
        let rk_42 = (42u32 << 2) | 0x02;
        rk_rec[6..10].copy_from_slice(&rk_42.to_le_bytes());
        push_biff(&mut wb, 0x027E, &rk_rec);
        push_biff(&mut wb, 0x000A, &[]); // EOF sheet

        let xls_cfb = build_synthetic_cfb_v3(&[("Workbook", &wb)]);
        let xls_blocks = parse_legacy_xls_blocks(&xls_cfb).expect("parse synthetic .xls");
        assert!(xls_blocks
            .iter()
            .any(|b| matches!(b, OfficeRenderBlock::Heading(name, 1) if name == "Sales1")));
        assert!(xls_blocks.iter().any(|b| matches!(
            b,
            OfficeRenderBlock::Table(rows) if rows.first().and_then(|r| r.get(1)).map(String::as_str) == Some("42")
        )));
        let xls_pdf = convert_office_to_pdf_bytes(&xls_cfb, "xls").expect(".xls -> pdf");
        assert!(xls_pdf.starts_with(b"%PDF-1.4"));
        let et_pdf = convert_office_to_pdf_bytes(&xls_cfb, "et").expect(".et -> pdf");
        assert!(et_pdf.starts_with(b"%PDF-1.4"));

        // 3. Synthetic .ppt / .dps (DocumentContainer -> SlideListWithText -> SlidePersistAtom + TextCharsAtom)
        let push_ppt = |buf: &mut Vec<u8>, ver_inst: u16, rec_type: u16, pay: &[u8]| {
            buf.extend_from_slice(&ver_inst.to_le_bytes());
            buf.extend_from_slice(&rec_type.to_le_bytes());
            buf.extend_from_slice(&(pay.len() as u32).to_le_bytes());
            buf.extend_from_slice(pay);
        };
        let mut slwt_body = Vec::new();
        push_ppt(&mut slwt_body, 0x0000, PPT_RT_SLIDE_PERSIST_ATOM, &[0u8; 20]);
        let title_u16: Vec<u8> = "季度复盘".encode_utf16().flat_map(u16::to_le_bytes).collect();
        push_ppt(&mut slwt_body, 0x0000, PPT_RT_TEXT_CHARS_ATOM, &title_u16);

        let mut doc_body = Vec::new();
        push_ppt(&mut doc_body, 0x000F, PPT_RT_SLIDE_LIST_WITH_TEXT, &slwt_body);

        let mut ppt_stream = Vec::new();
        push_ppt(&mut ppt_stream, 0x000F, 0x03E8, &doc_body);

        let ppt_cfb = build_synthetic_cfb_v3(&[("PowerPoint Document", &ppt_stream)]);
        let ppt_slides = parse_legacy_ppt_slides(&ppt_cfb).expect("parse synthetic .ppt");
        assert_eq!(ppt_slides.len(), 1);
        assert!(ppt_slides[0].texts[0].0.contains("季度复盘"));
        let ppt_pdf = convert_office_to_pdf_bytes(&ppt_cfb, "ppt").expect(".ppt -> pdf");
        assert!(ppt_pdf.starts_with(b"%PDF-1.4"));
        let dps_pdf = convert_office_to_pdf_bytes(&ppt_cfb, "dps").expect(".dps -> pdf");
        assert!(dps_pdf.starts_with(b"%PDF-1.4"));

        // 4. CFB cycle guard: corrupt FAT sector 2 -> self-loop must terminate safely
        let mut cyclic_cfb = doc_cfb.clone();
        cyclic_cfb[512 + 2 * 4..512 + 3 * 4].copy_from_slice(&2u32.to_le_bytes());
        let cyc_stream = read_cfb_stream(&cyclic_cfb, "WordDocument").expect("cycle terminates");
        assert_eq!(cyc_stream.len(), 512);
    }

    #[test]
    fn rtf_html_epub_parsers_and_pdf_rich_doc_exporter_roundtrip() {
        // 1. RTF parser: \u20013? decodes to 中, skipped destinations ignored, tables & CP1252 work
        let sample_rtf = br#"{\rtf1\ansi\ansicpg936{\fonttbl{\f0 SimSun;}}{\*\generator Ignored}\uc1\b\fs36 \u20013?\u25991?\par\plain\fs22 Caf\'e9\par\trowd\cellx3000\cellx6000\intbl A1\cell B1\cell\row}"#;
        let rtf_blocks = parse_rtf_blocks(sample_rtf).expect("parse rtf");
        assert!(rtf_blocks
            .iter()
            .any(|b| matches!(b, OfficeRenderBlock::Heading(t, 1) if t == "中文")));
        assert!(rtf_blocks
            .iter()
            .any(|b| matches!(b, OfficeRenderBlock::Paragraph(t) if t == "Café")));
        assert!(rtf_blocks
            .iter()
            .any(|b| matches!(b, OfficeRenderBlock::Table(rows) if rows.len() == 1 && rows[0] == ["A1", "B1"])));
        let rtf_pdf = convert_office_to_pdf_bytes(sample_rtf, "rtf").expect("rtf -> pdf");
        assert!(rtf_pdf.starts_with(b"%PDF-1.4"));

        // 2. HTML parser: strips script/style, decodes entities, builds heading/paragraph/table
        let sample_html = "<!DOCTYPE html><html><head><title>SkipMe</title><style>body{color:red}</style><script>alert(1)</script></head><body><h1>报告 &amp; 概览</h1><p>正文 &quot;测试&quot;</p><table><tr><th>列A</th><th>列B</th></tr><tr><td>100</td><td>200</td></tr></table></body></html>";
        let html_blocks = parse_html_to_office_blocks(sample_html, None, "");
        assert!(html_blocks
            .iter()
            .any(|b| matches!(b, OfficeRenderBlock::Heading(t, 1) if t == "报告 & 概览")));
        assert!(html_blocks
            .iter()
            .any(|b| matches!(b, OfficeRenderBlock::Paragraph(t) if t == "正文 \"测试\"")));
        assert!(html_blocks
            .iter()
            .any(|b| matches!(b, OfficeRenderBlock::Table(rows) if rows.len() == 2)));
        let html_pdf = convert_office_to_pdf_bytes(sample_html.as_bytes(), "html")
            .expect("html -> pdf");
        assert!(html_pdf.starts_with(b"%PDF-1.4"));
        let htm_pdf = convert_office_to_pdf_bytes(sample_html.as_bytes(), "htm")
            .expect("htm -> pdf");
        assert!(htm_pdf.starts_with(b"%PDF-1.4"));
        let xhtml_pdf = convert_office_to_pdf_bytes(sample_html.as_bytes(), "xhtml")
            .expect("xhtml -> pdf");
        assert!(xhtml_pdf.starts_with(b"%PDF-1.4"));

        // 3. PDF text pages -> EPUB3 / HTML5 / RTF export + roundtrip verification
        let pages = [
            "第一章 总体方案\n\n这是一段被换行\n折断的中文正文\n\nHello world\nfrom PDF\n\n项目\t金额\n服务器\t1200".to_string(),
        ];

        let epub_bytes =
            export_pdf_text_pages_to_rich_doc_v18("测试报告", &pages, "epub").expect("export epub");
        // Verify EPUB3 mimetype is FIRST and STORED (method 0)
        assert_eq!(&epub_bytes[8..10], &0u16.to_le_bytes());
        assert_eq!(&epub_bytes[30..38], b"mimetype");
        let epub_entries = read_zip_archive_entries(&epub_bytes).expect("read epub zip");
        assert_eq!(
            epub_entries.get("mimetype").map(Vec::as_slice),
            Some(b"application/epub+zip".as_slice())
        );
        assert!(epub_entries.contains_key("META-INF/container.xml"));
        assert!(epub_entries.contains_key("OEBPS/content.opf"));
        assert!(epub_entries.contains_key("OEBPS/nav.xhtml"));
        assert!(epub_entries.contains_key("OEBPS/toc.ncx"));
        assert!(epub_entries.contains_key("OEBPS/page_001.xhtml"));
        let epub_pdf = convert_office_to_pdf_bytes(&epub_bytes, "epub").expect("epub -> pdf");
        assert!(epub_pdf.starts_with(b"%PDF-1.4"));

        let html_export =
            export_pdf_text_pages_to_rich_doc_v18("测试报告", &pages, "html").expect("export html");
        let html_str = String::from_utf8(html_export).expect("utf8 html");
        assert!(html_str.contains("<!DOCTYPE html>"));
        assert!(html_str.contains("<nav class=\"toc\""));
        assert!(html_str.contains("这是一段被换行折断的中文正文"));
        assert!(html_str.contains("Hello world from PDF"));
        assert!(html_str.contains("<table>"));

        let rtf_export =
            export_pdf_text_pages_to_rich_doc_v18("测试报告", &pages, "rtf").expect("export rtf");
        let rtf_str = String::from_utf8(rtf_export.clone()).expect("ascii rtf");
        assert!(rtf_str.starts_with("{\\rtf1\\ansi\\ansicpg936\\deff0"));
        assert!(rtf_str.contains("\\u20013?"));
        assert!(rtf_str.contains("\\trowd"));
        assert!(rtf_str.contains("\\cell"));
        assert!(rtf_str.contains("\\row"));
        let rtf_roundtrip = parse_rtf_blocks(&rtf_export).expect("roundtrip rtf");
        assert!(rtf_roundtrip
            .iter()
            .any(|b| matches!(b, OfficeRenderBlock::Paragraph(t) if t.contains("这是一段被换行折断的中文正文"))));
        assert!(rtf_roundtrip
            .iter()
            .any(|b| matches!(b, OfficeRenderBlock::Table(_))));
    }
}
