use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::slice::from_ref;

use super::font::{Construction, Glyph, MathConstant as K, MathFont, STIX_TWO_MATH};
use super::opdict::{INFIX, OpDef, POSTFIX, PREFIX, RANGES};
use super::{Render, RenderError, Rendered};
use crate::Formula;
use crate::node::{Align, AtomKind, FontStyle, Length, Line, LineBreak, MathStyle, Node, NodeKind, P_HEIGHT, Table, Unit};

const ROW_ITALIC_CORRECTION: bool = true;
const RULE: f32 = 0.06;
const FRAME_PADDING: f32 = 0.26;
const FRAME_SPACING: (f32, f32) = (0.4, 0.2155);
const NULL_DELIMITER: f32 = 0.12;
const TAG_GAP: f32 = 2.0;
const LINE_GAP: f32 = 0.25;
const MULTLINE_INDENT: f32 = 1.0;
const FALLBACK: Glyph = Glyph { advance: 0.5, ascent: 0.7, descent: 0.0, italic: 0.0, top_accent: None };
const SPACING: [[i8; 8]; 8] = [
    [0, 1, -2, -3, 0, 0, 0, -1],
    [1, 1, 0, -3, 0, 0, 0, -1],
    [-2, -2, 0, 0, -2, 0, 0, -2],
    [-3, -3, 0, 0, -3, 0, 0, -3],
    [0, 0, 0, 0, 0, 0, 0, 0],
    [0, 1, -2, -3, 0, 0, 0, -1],
    [-1, -1, 0, -1, -1, -1, -1, -1],
    [-1, 1, -2, -3, -1, 0, -1, -1],
];
const HOLES: [(u32, char); 24] = [
    (0x1D455, 'ℎ'), (0x1D49D, 'ℬ'), (0x1D4A0, 'ℰ'), (0x1D4A1, 'ℱ'), (0x1D4A3, 'ℋ'), (0x1D4A4, 'ℐ'),
    (0x1D4A7, 'ℒ'), (0x1D4A8, 'ℳ'), (0x1D4AD, 'ℛ'), (0x1D4BA, 'ℯ'), (0x1D4BC, 'ℊ'), (0x1D4C4, 'ℴ'),
    (0x1D506, 'ℭ'), (0x1D50B, 'ℌ'), (0x1D50C, 'ℑ'), (0x1D515, 'ℜ'), (0x1D51D, 'ℨ'), (0x1D53A, 'ℂ'),
    (0x1D53F, 'ℍ'), (0x1D545, 'ℕ'), (0x1D547, 'ℙ'), (0x1D548, 'ℚ'), (0x1D549, 'ℝ'), (0x1D551, 'ℤ'),
];
const GREEK_EXTRA: [(char, u32); 9] =
    [('ϴ', 17), ('∇', 25), ('∂', 51), ('ϵ', 52), ('ϑ', 53), ('ϰ', 54), ('ϕ', 55), ('ϱ', 56), ('ϖ', 57)];

/// Box of a laid out node in em of the formula's font size.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct BoxSize {
    width: f32,
    height: f32,
    depth: f32,
    italic: f32,
}

/// Layout state inherited by children: TeX style, font size relative to the formula and cramped style.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ctx {
    style: MathStyle,
    size: f32,
    cramped: bool,
}

enum Stretch {
    No,
    Fit(char, bool),
    Sized(char, f32),
    Other,
}

pub struct MathML<'f> {
    display: bool,
    font: &'f dyn MathFont,
    counter: Cell<u32>,
    labels: RefCell<HashMap<String, String>>,
    missing: RefCell<Vec<char>>,
}

impl MathML<'static> {
    pub fn new() -> Self {
        Self::with_font(&STIX_TWO_MATH, true)
    }

    pub fn inline() -> Self {
        Self::with_font(&STIX_TWO_MATH, false)
    }
}

impl Default for MathML<'static> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'f> MathML<'f> {
    pub fn with_font(font: &'f dyn MathFont, display: bool) -> Self {
        Self { display, font, counter: Cell::new(0), labels: RefCell::new(HashMap::new()), missing: RefCell::new(Vec::new()) }
    }

    pub fn font(&self) -> &dyn MathFont {
        self.font
    }
}

fn em(v: f32) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "0" || s == "-0" { "0".into() } else { format!("{s}em") }
}

fn len(l: &Length, ctx: Ctx) -> f32 {
    l.value * match l.unit {
            Unit::Em => 1.0,
            Unit::Ex => 0.431,
            Unit::Pt => 0.1,
            Unit::Pc => 1.2,
            Unit::Mu => 1.0 / 18.0,
            Unit::Px => 1.0 / 16.0 / ctx.size,
            Unit::In => 6.0 / ctx.size,
            Unit::Cm => 6.0 / 2.54 / ctx.size,
            Unit::Mm => 0.6 / 2.54 / ctx.size,
        }
}

fn escape_to_ml(s: &str) -> Cow<'_, str> {
    if !s.contains(['&', '<', '>', '"']) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(s.chars().fold(String::new(), |mut o, c| {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
        o
    }))
}

fn to_math_alnum(s: &str, font: FontStyle) -> Cow<'_, str> {
    let (upper, lower, digit, greek, dotless) = match font {
        FontStyle::Bold => (0x1D400, 0x1D41A, Some(0x1D7CE), Some(0x1D6A8), None),
        FontStyle::Italic | FontStyle::MathItalic => (0x1D434, 0x1D44E, None, Some(0x1D6E2), Some(0x1D6A4)),
        FontStyle::BoldItalic => (0x1D468, 0x1D482, None, Some(0x1D71C), None),
        FontStyle::Script | FontStyle::Calligraphic => (0x1D49C, 0x1D4B6, None, None, None),
        FontStyle::BoldScript | FontStyle::BoldCalligraphic => (0x1D4D0, 0x1D4EA, None, None, None),
        FontStyle::Fraktur => (0x1D504, 0x1D51E, None, None, None),
        FontStyle::DoubleStruck => (0x1D538, 0x1D552, Some(0x1D7D8), None, None),
        FontStyle::BoldFraktur => (0x1D56C, 0x1D586, None, None, None),
        FontStyle::SansSerif => (0x1D5A0, 0x1D5BA, Some(0x1D7E2), None, None),
        FontStyle::BoldSansSerif => (0x1D5D4, 0x1D5EE, Some(0x1D7EC), Some(0x1D756), None),
        FontStyle::SansSerifItalic => (0x1D608, 0x1D622, None, None, None),
        FontStyle::SansSerifBoldItalic => (0x1D63C, 0x1D656, None, Some(0x1D790), None),
        FontStyle::Monospace => (0x1D670, 0x1D68A, Some(0x1D7F6), None, None),
        FontStyle::Normal | FontStyle::OldStyle => return Cow::Borrowed(s),
    };
    Cow::Owned(
        s.chars()
            .map(|c| {
                let cp = c as u32;
                let mapped = match c {
                    'A'..='Z' => Some(upper + cp - 0x41),
                    'a'..='z' => Some(lower + cp - 0x61),
                    '0'..='9' => digit.map(|d| d + cp - 0x30),
                    '\u{391}'..='\u{3A9}' => greek.map(|g| g + cp - 0x391),
                    '\u{3B1}'..='\u{3C9}' => greek.map(|g| g + 26 + cp - 0x3B1),
                    'ı' => dotless,
                    'ȷ' => dotless.map(|d| d + 1),
                    _ => GREEK_EXTRA.iter().find(|e| e.0 == c).and_then(|e| greek.map(|g| g + e.1)),
                };
                mapped.map_or(c, |m| HOLES.iter().find(|h| h.0 == m).map_or_else(|| char::from_u32(m).unwrap_or(c), |h| h.1))
            })
            .collect(),
    )
}

fn op_def(s: &str) -> Option<OpDef> {
    INFIX.get(s).or_else(|| PREFIX.get(s)).or_else(|| POSTFIX.get(s)).copied()
}

fn op_class(s: &str) -> Option<AtomKind> {
    match op_def(s) {
        Some(d) => d.class,
        None => {
            let cp = s.chars().next().map_or(0, |c| c as u32);
            RANGES.iter().find(|r| r.0 <= cp && cp <= r.1).map_or(Some(AtomKind::Relation), |r| r.2)
        }
    }
}

fn symmetric_of(s: &str) -> bool {
    op_def(s).is_some_and(|d| d.symmetric)
}

fn mo_to_ml(content: &str, stretchy: bool, symmetric: bool, large: bool, movable: bool, extra: &str) -> String {
    format!(
        "<mo lspace=\"0\" rspace=\"0\" stretchy=\"{stretchy}\" symmetric=\"{symmetric}\" largeop=\"{large}\" movablelimits=\"{movable}\"{extra}>{}</mo>",
        escape_to_ml(content)
    )
}

fn sized_mo_to_ml(content: &str, size: f32) -> String {
    mo_to_ml(content, true, true, false, false, &format!(" minsize=\"{0}\" maxsize=\"{0}\"", em(size)))
}

fn align_to_ml(align: &Align) -> &'static str {
    match align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
        Align::Top => "top",
        Align::Middle => "middle",
        Align::Bottom => "bottom",
    }
}

fn lines_to_css(lines: [Line; 4]) -> String {
    let parts: Vec<String> = lines
        .iter()
        .zip(["top", "right", "bottom", "left"])
        .filter_map(|(line, side)| {
            let vertical = side == "right" || side == "left";
            let size = if vertical { format!("{} 100%", em(RULE)) } else { format!("100% {}", em(RULE)) };
            let image = match line {
                Line::None => return None,
                Line::Solid => "linear-gradient(currentColor,currentColor)".to_string(),
                Line::Dashed => format!(
                    "repeating-linear-gradient(to {},currentColor 0 0.3em,transparent 0 0.5em)",
                    if vertical { "bottom" } else { "right" }
                ),
            };
            Some(format!("{image} {side}/{size} no-repeat"))
        })
        .collect();
    if parts.is_empty() { String::new() } else { format!("background:{};", parts.join(",")) }
}

fn raise_to_ml(inner: &str, v: f32, b: &mut BoxSize, size: f32) -> String {
    b.height = (b.height + v).max(0.0);
    b.depth = (b.depth - v).max(0.0);
    format!("<mpadded voffset=\"{}\" height=\"{}\" depth=\"{}\">{inner}</mpadded>", em(v / size), em(b.height / size), em(b.depth / size))
}

fn glyph_box(g: Glyph, size: f32) -> BoxSize {
    BoxSize { width: g.advance * size, height: g.ascent * size, depth: g.descent * size, italic: g.italic * size }
}

fn space_box(width: f32) -> BoxSize {
    BoxSize { width, ..Default::default() }
}

fn combine(items: &[(BoxSize, bool)]) -> BoxSize {
    let (mut w, mut pic, mut h, mut d) = (0f32, 0f32, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for (b, embellished) in items {
        let slanted = ROW_ITALIC_CORRECTION && !embellished && b.italic != 0.0;
        if !slanted {
            w += pic;
        }
        w += b.width;
        h = h.max(b.height);
        d = d.max(b.depth);
        pic = if slanted { b.italic } else { 0.0 };
    }
    BoxSize { width: w + pic, height: if h.is_finite() { h } else { 0.0 }, depth: if d.is_finite() { d } else { 0.0 }, italic: pic }
}

fn depth_of(style: MathStyle) -> u8 {
    match style {
        MathStyle::Display | MathStyle::Text => 0,
        MathStyle::Script => 1,
        MathStyle::ScriptScript => 2,
    }
}

fn is_script(style: MathStyle) -> bool {
    depth_of(style) > 0
}

fn class_of(node: &Node) -> Option<AtomKind> {
    if node.atom.is_some() {
        return node.atom;
    }
    match &node.kind {
        NodeKind::Space { .. }
        | NodeKind::Break(_)
        | NodeKind::Label(_)
        | NodeKind::NoTag
        | NodeKind::Tag { .. }
        | NodeKind::Shove(_)
        | NodeKind::Nonscript
        | NodeKind::HFill
        | NodeKind::HLine(_)
        | NodeKind::BreakAlign { .. } => None,
        NodeKind::Operator { content, .. } => op_class(content),
        NodeKind::Token { tag, text, .. } if tag == "mo" => op_class(text),
        NodeKind::Token { tag, .. } if tag == "mspace" => None,
        NodeKind::Op { .. } => Some(AtomKind::Operator),
        NodeKind::Fenced { .. } | NodeKind::Frac { open: Some(_), .. } | NodeKind::Frac { close: Some(_), .. } => {
            Some(AtomKind::Inner)
        }
        NodeKind::Script { base, .. } | NodeKind::Multiscripts { base, .. } | NodeKind::UnderOver { base, .. } => {
            class_of(base).or(Some(AtomKind::Ord))
        }
        _ => Some(AtomKind::Ord),
    }
}

fn atom_classes(nodes: &[Node]) -> Vec<Option<AtomKind>> {
    use AtomKind::*;
    let mut classes: Vec<_> = nodes.iter().map(class_of).collect();
    let mut prev: Option<usize> = None;
    for i in 0..classes.len() {
        if classes[i].is_none() {
            continue;
        }
        if classes[i] == Some(Binary) && prev.is_none_or(|p| matches!(classes[p], Some(Binary | Operator | Relation | Open | Punct))) {
            classes[i] = Some(Ord);
        }
        if matches!(classes[i], Some(Relation | Close | Punct)) && prev.is_some_and(|p| classes[p] == Some(Binary)) {
            classes[prev.unwrap()] = Some(Ord);
        }
        prev = Some(i);
    }
    if let Some(p) = prev.filter(|&p| classes[p] == Some(Binary)) {
        classes[p] = Some(Ord);
    }
    classes
}

fn tex_space(left: AtomKind, right: AtomKind, style: MathStyle) -> f32 {
    let index = |a: AtomKind| match a {
        AtomKind::Ord => 0,
        AtomKind::Operator => 1,
        AtomKind::Binary => 2,
        AtomKind::Relation => 3,
        AtomKind::Open => 4,
        AtomKind::Close => 5,
        AtomKind::Punct => 6,
        AtomKind::Inner => 7,
    };
    let v = SPACING[index(left)][index(right)];
    if v < 0 && is_script(style) {
        return 0.0;
    }
    [0.0, 3.0, 4.0, 5.0][v.unsigned_abs() as usize]
}

fn space_like(node: &Node) -> bool {
    match &node.kind {
        NodeKind::Space { .. } | NodeKind::Text { .. } => true,
        NodeKind::Token { tag, .. } => tag == "mtext" || tag == "mspace",
        _ => false,
    }
}

fn core_op(node: &Node) -> Option<&Node> {
    match &node.kind {
        NodeKind::Operator { .. } | NodeKind::BigDelimiter { .. } => Some(node),
        NodeKind::Token { tag, .. } if tag == "mo" => Some(node),
        NodeKind::Script { base, .. } | NodeKind::UnderOver { base, .. } => core_op(base),
        NodeKind::Frac { numerator, .. } => core_op(numerator),
        NodeKind::Row(nodes) => {
            let mut rest = nodes.iter().filter(|n| !space_like(n));
            match (rest.next(), rest.next()) {
                (Some(n), None) => core_op(n),
                _ => None,
            }
        }
        _ => None,
    }
}

fn is_large(node: &Node) -> bool {
    core_op(node).is_some_and(|n| match &n.kind {
        NodeKind::Operator { content, large, .. } => *large || op_def(content).is_some_and(|d| d.largeop),
        _ => false,
    })
}

fn is_movable(node: &Node) -> bool {
    match &node.kind {
        NodeKind::Op { movable_limits, .. } => *movable_limits,
        _ => core_op(node).is_some_and(|n| match &n.kind {
            NodeKind::Operator { movable_limits, .. } => *movable_limits,
            NodeKind::Token { attrs, .. } => attrs.iter().any(|(k, v)| k == "movablelimits" && v == "true"),
            _ => false,
        }),
    }
}

/// Tagging commands found in one equation or table row.
#[derive(Debug, Default)]
struct Marks {
    notag: bool,
    labels: Vec<String>,
    /// Text of `\tag` and whether it is starred.
    tag: Option<(String, bool)>,
}

impl Marks {
    fn merge(mut self, other: Marks) -> Self {
        self.notag |= other.notag;
        self.labels.extend(other.labels);
        self.tag = self.tag.or(other.tag);
        self
    }

    /// The equation number and whether it is shown as is: the `\tag` text, or the next number when `numbered`.
    fn number(&self, numbered: bool, next: impl FnOnce() -> u32) -> Option<(String, bool)> {
        match &self.tag {
            Some(tag) => Some(tag.clone()),
            None => (numbered && !self.notag).then(|| (next().to_string(), false)),
        }
    }
}

fn number_text((text, star): &(String, bool)) -> String {
    if *star { text.clone() } else { format!("({text})") }
}

fn marks(nodes: &[Node]) -> Marks {
    nodes.iter().fold(Marks::default(), |m, n| match &n.kind {
        NodeKind::NoTag => Marks { notag: true, ..m },
        NodeKind::Label(l) => m.merge(Marks { labels: vec![l.clone()], ..Marks::default() }),
        NodeKind::Tag { text, star } => m.merge(Marks { tag: Some((text.clone(), *star)), ..Marks::default() }),
        NodeKind::Row(v) | NodeKind::Style { body: v, .. } | NodeKind::Size { body: v, .. } => m.merge(marks(v)),
        _ => m,
    })
}

/// Marks of each row; `multline` gets one number for all rows, on its last row (first with the tag on the left).
fn table_marks(t: &Table) -> Vec<Marks> {
    let mut rows: Vec<Marks> = t.rows.iter().map(|row| marks(row)).collect();
    if t.multline && !rows.is_empty() {
        let all = rows.drain(..).fold(Marks::default(), Marks::merge);
        rows = t.rows.iter().map(|_| Marks { notag: true, ..Marks::default() }).collect();
        let i = if t.tag_left { 0 } else { rows.len() - 1 };
        rows[i] = all;
    }
    rows
}

fn add_labels(m: Marks, numbered: bool, n: &mut u32, map: &mut HashMap<String, String>) {
    let next = || {
        *n += 1;
        *n
    };
    if let Some((text, _)) = m.number(numbered, next) {
        m.labels.into_iter().for_each(|l| _ = map.entry(l).or_insert_with(|| text.clone()));
    }
}

fn collect_labels(nodes: &[Node], n: &mut u32, map: &mut HashMap<String, String>) {
    for node in nodes {
        match &node.kind {
            NodeKind::Table(t) => {
                for (row, m) in t.rows.iter().zip(table_marks(t)) {
                    add_labels(m, t.numbered, n, map);
                    collect_labels(row, n, map);
                }
            }
            NodeKind::Equation { body, numbered, .. } => {
                add_labels(marks(body), *numbered, n, map);
                collect_labels(body, n, map);
            }
            NodeKind::Row(v)
            | NodeKind::Op { body: v, .. }
            | NodeKind::Fenced { body: v, .. }
            | NodeKind::Style { body: v, .. }
            | NodeKind::Size { body: v, .. }
            | NodeKind::Boxed { body: v, .. }
            | NodeKind::IndentAlign { body: v, .. } => collect_labels(v, n, map),
            NodeKind::Frac { numerator: a, denominator: b, .. } => collect_labels(&[(**a).clone(), (**b).clone()], n, map),
            NodeKind::Choice(c) => collect_labels(&c[..], n, map),
            NodeKind::Root { radicand: b, .. }
            | NodeKind::Script { base: b, .. }
            | NodeKind::Multiscripts { base: b, .. }
            | NodeKind::UnderOver { base: b, .. }
            | NodeKind::Accent { base: b, .. }
            | NodeKind::Not(b)
            | NodeKind::Phantom { body: b, .. }
            | NodeKind::Smash { body: b, .. }
            | NodeKind::Lap { body: b, .. }
            | NodeKind::Shift { body: b, .. } => collect_labels(from_ref(b), n, map),
            _ => {}
        }
    }
}

fn split_lines(nodes: &[Node]) -> Vec<&[Node]> {
    nodes.split(|n| matches!(n.kind, NodeKind::Break(LineBreak::Newline))).collect()
}

impl MathML<'_> {
    fn write(&self, node: &Node, out: &mut String, ctx: Ctx) -> Result<BoxSize, RenderError> {
        let s = ctx.size;
        Ok(match &node.kind {
            NodeKind::Row(row) => {
                out.push_str("<mrow>");
                let b = self.write_list(row, out, ctx, None, None)?;
                out.push_str("</mrow>");
                b
            }
            NodeKind::Identifier { content, font } => {
                let text = to_math_alnum(content, *font);
                let normal = if text.chars().count() == 1 && (*font == FontStyle::Normal || text == *content) { " mathvariant=\"normal\"" } else { "" };
                write!(out, "<mi{normal}>{}</mi>", escape_to_ml(&text))?;
                self.text_box(&text, ctx)
            }
            NodeKind::Number { content, font } => {
                let text = to_math_alnum(content, *font);
                write!(out, "<mn>{}</mn>", escape_to_ml(&text))?;
                self.text_box(&text, ctx)
            }
            NodeKind::Text { content, font } => {
                let text = to_math_alnum(content, *font).replace(' ', "\u{a0}");
                let tag = if *font == FontStyle::MathItalic { "mi" } else { "mtext" };
                write!(out, "<{tag}>{}</{tag}>", escape_to_ml(&text))?;
                self.text_box(&text, ctx)
            }
            NodeKind::Operator { content, font, stretchy, large, limits: _, movable_limits } => {
                let text = to_math_alnum(content, *font);
                let large = *large || op_def(&text).is_some_and(|d| d.largeop);
                out.push_str(&mo_to_ml(&text, *stretchy, symmetric_of(&text), large, *movable_limits, ""));
                if large && ctx.style == MathStyle::Display { self.large_op(&text, ctx) } else { self.text_box(&text, ctx) }
            }
            NodeKind::Op { body, .. } => {
                out.push_str("<mrow>");
                let b = self.write_list(body, out, ctx, None, None)?;
                out.push_str("</mrow>");
                b
            }
            NodeKind::Space { width, .. } => {
                let w = len(width, ctx);
                if w < 0.0 {
                    write!(out, "<mspace width=\"0\" style=\"margin-left:{}\"></mspace>", em(w))?;
                } else {
                    write!(out, "<mspace width=\"{}\"></mspace>", em(w))?;
                }
                space_box(w * s)
            }
            NodeKind::Frac { numerator, denominator, thickness, open, close, align } => {
                let display = ctx.style == MathStyle::Display;
                let delim = if display { 1.45 } else { 0.85 } * P_HEIGHT;
                out.push_str("<mrow>");
                match open {
                    Some(o) => out.push_str(&sized_mo_to_ml(o, delim)),
                    None => write!(out, "<mspace width=\"{}\"></mspace>", em(NULL_DELIMITER))?,
                }
                match thickness {
                    Some(t) => write!(out, "<mfrac linethickness=\"{}\" style=\"padding-inline:0\">", em(len(t, ctx).max(0.0)))?,
                    None => out.push_str("<mfrac style=\"padding-inline:0\">"),
                }
                let inc = if display { 0 } else { 1 };
                let (mut num_ml, mut den_ml) = (String::new(), String::new());
                let num = self.sub(numerator, &mut num_ml, ctx, inc, false)?;
                let den = self.sub(denominator, &mut den_ml, ctx, inc, true)?;
                if let Some(align) = align {
                    let size = self.child_ctx(ctx, inc, false).0.size;
                    let w = num.width.max(den.width);
                    for (ml, b) in [(&mut num_ml, num), (&mut den_ml, den)] {
                        let l = if *align == Align::Right { w - b.width } else { 0.0 };
                        *ml = format!("<mpadded width=\"{}\" lspace=\"{}\">{ml}</mpadded>", em(w / size), em(l / size));
                    }
                }
                out.push_str(&num_ml);
                out.push_str(&den_ml);
                out.push_str("</mfrac>");
                match close {
                    Some(c) => out.push_str(&sized_mo_to_ml(c, delim)),
                    None => write!(out, "<mspace width=\"{}\"></mspace>", em(NULL_DELIMITER))?,
                }
                out.push_str("</mrow>");
                let k = |c| self.k(c, ctx);
                let t = thickness.map_or(k(K::FractionRuleThickness), |t| len(&t, ctx).max(0.0) * s);
                let a = k(K::AxisHeight);
                let (u, v) = if t > 0.0 {
                    let (up, gn, down, gd) = if display {
                        (K::FractionNumeratorDisplayStyleShiftUp, K::FractionNumDisplayStyleGapMin, K::FractionDenominatorDisplayStyleShiftDown, K::FractionDenomDisplayStyleGapMin)
                    } else {
                        (K::FractionNumeratorShiftUp, K::FractionNumeratorGapMin, K::FractionDenominatorShiftDown, K::FractionDenominatorGapMin)
                    };
                    (k(up).max(a + t / 2.0 + k(gn) + num.depth), k(down).max(t / 2.0 + k(gd) + den.height - a))
                } else {
                    let (up, down, gap) = if display {
                        (K::StackTopDisplayStyleShiftUp, K::StackBottomDisplayStyleShiftDown, K::StackDisplayStyleGapMin)
                    } else {
                        (K::StackTopShiftUp, K::StackBottomShiftDown, K::StackGapMin)
                    };
                    let (mut u, mut v) = (k(up), k(down));
                    let delta = k(gap) - ((v - den.height) + (u - num.depth));
                    if delta > 0.0 {
                        u += delta / 2.0;
                        v += delta - delta / 2.0;
                    }
                    (u, v)
                };
                let bar = t > 0.0;
                let frac = BoxSize {
                    width: num.width.max(den.width),
                    height: (u + num.height).max(den.height - v).max(if bar { a + t / 2.0 } else { f32::MIN }),
                    depth: (num.depth - u).max(v + den.depth).max(if bar { t / 2.0 - a } else { f32::MIN }).max(0.0),
                    italic: 0.0,
                };
                let side = |d: &Option<Cow<'static, str>>| match d.as_deref() {
                    Some(d) => self.stretch_char(d, true).map_or_else(|| self.text_box(d, ctx), |c| self.stretch_v(c, frac.height, frac.depth, true, Some(delim * s), Some(delim * s), ctx)),
                    None => space_box(NULL_DELIMITER * s),
                };
                combine(&[(side(open), open.is_some()), (frac, false), (side(close), close.is_some())])
            }
            NodeKind::Root { radicand, index, up, left } => {
                let inner = Ctx { cramped: true, ..ctx };
                let base = match index {
                    Some(_) => {
                        out.push_str("<mroot>");
                        self.write(radicand, out, inner)?
                    }
                    None => {
                        out.push_str("<msqrt>");
                        self.write_list(from_ref(&**radicand), out, inner, None, None)?
                    }
                };
                let idx = match index {
                    Some(index) => {
                        let ictx = self.child_ctx(inner, 2, true).0;
                        let mut tmp = String::new();
                        let ib = self.sub(index, &mut tmp, inner, 2, true)?;
                        if up.is_none() && left.is_none() {
                            out.push_str(&tmp);
                            Some(ib)
                        } else {
                            let dy = up.map_or(0.0, |u| len(&u, ictx));
                            let dx = left.map_or(0.0, |l| len(&l, ictx));
                            let b = BoxSize { width: (ib.width + dx * ictx.size).max(0.0), height: (ib.height + dy * ictx.size).max(0.0), depth: (ib.depth - dy * ictx.size).max(0.0), italic: 0.0 };
                            write!(
                                out,
                                "<mpadded width=\"{}\" height=\"{}\" depth=\"{}\" voffset=\"{}\">{tmp}</mpadded>",
                                em(b.width / ictx.size),
                                em(b.height / ictx.size),
                                em(b.depth / ictx.size),
                                em(dy)
                            )?;
                            Some(b)
                        }
                    }
                    None => None,
                };
                out.push_str(if index.is_some() { "</mroot>" } else { "</msqrt>" });
                let k = |c| self.k(c, ctx);
                let gap = k(if ctx.style == MathStyle::Display { K::RadicalDisplayStyleVerticalGap } else { K::RadicalVerticalGap });
                let (t, extra) = (k(K::RadicalRuleThickness), k(K::RadicalExtraAscender));
                let g = glyph_box(self.shape('\u{221A}', (t + gap + base.height + base.depth) / s, true).unwrap_or_default(), s);
                let height = base.height.max(base.height + gap + t + extra);
                let sq = BoxSize { width: g.width + base.width, height, depth: base.depth.max(g.height + g.depth + extra - height), italic: 0.0 };
                match idx {
                    None => sq,
                    Some(i) => {
                        let (before, after) = (k(K::RadicalKernBeforeDegree).max(0.0), k(K::RadicalKernAfterDegree).max(-i.width));
                        let raise = self.font.constant(K::RadicalDegreeBottomRaisePercent) * (sq.height + sq.depth);
                        BoxSize {
                            width: before + i.width + after + sq.width,
                            height: (raise - sq.depth + i.height).max(sq.height),
                            depth: (sq.depth - raise + i.depth).max(sq.depth),
                            italic: 0.0,
                        }
                    }
                }
            }
            NodeKind::Script { base, sub, sup } => self.write_scripts(base, sub.as_deref(), sup.as_deref(), out, ctx)?,
            NodeKind::Multiscripts { base, pre_sub, pre_sup, post_sub, post_sup } => {
                self.write_multiscripts(base, [pre_sub.as_deref(), pre_sup.as_deref()], [post_sub.as_deref(), post_sup.as_deref()], out, ctx)?
            }
            NodeKind::UnderOver { base, under, over, .. } => {
                if ctx.style != MathStyle::Display && is_movable(base) {
                    self.write_scripts(base, under.as_deref(), over.as_deref(), out, ctx)?
                } else {
                    self.write_limits(base, under.as_deref(), over.as_deref(), false, out, ctx)?
                }
            }
            NodeKind::Accent { base, accent, stretchy } => {
                let mark = Node::new(NodeKind::Operator { content: accent.clone(), font: FontStyle::Normal, stretchy: *stretchy, large: false, limits: false, movable_limits: false });
                self.write_limits(base, None, Some(&mark), true, out, ctx)?
            }
            NodeKind::Fenced { open, close, body } => {
                out.push_str("<mrow>");
                let b = self.write_list(body, out, ctx, open.as_deref(), close.as_deref())?;
                out.push_str("</mrow>");
                b
            }
            NodeKind::BigDelimiter { content, size } => {
                let text = content.as_deref().unwrap_or("");
                out.push_str(&sized_mo_to_ml(text, *size));
                self.text_box(text, ctx)
            }
            NodeKind::Not(content) => {
                out.push_str("<mrow><mpadded width=\"0\"><mtext>\u{29F8}</mtext></mpadded>");
                let slash = BoxSize { width: 0.0, ..self.text_box("\u{29F8}", ctx) };
                let b = self.write(content, out, ctx)?;
                out.push_str("</mrow>");
                combine(&[(slash, false), (b, core_op(content).is_some())])
            }
            NodeKind::Style { style, body } => {
                let (display, level) = match style {
                    MathStyle::Display => (true, 0),
                    MathStyle::Text => (false, 0),
                    MathStyle::Script => (false, 1),
                    MathStyle::ScriptScript => (false, 2),
                };
                write!(out, "<mstyle displaystyle=\"{display}\" scriptlevel=\"{level}\">")?;
                let b = self.write_list(body, out, self.restyle(ctx, *style), None, None)?;
                out.push_str("</mstyle>");
                b
            }
            NodeKind::Size { scale, body } => {
                write!(out, "<mstyle mathsize=\"{}\">", em(*scale))?;
                let b = self.write_list(body, out, Ctx { size: s * scale, ..ctx }, None, None)?;
                out.push_str("</mstyle>");
                b
            }
            NodeKind::Choice(body) => {
                let i = match ctx.style {
                    MathStyle::Display => 0,
                    MathStyle::Text => 1,
                    MathStyle::Script => 2,
                    MathStyle::ScriptScript => 3,
                };
                self.write(&body[i], out, ctx)?
            }
            NodeKind::Phantom { body, keep_width, keep_height } => {
                let attrs = match (keep_width, keep_height) {
                    (true, false) => " height=\"0\" depth=\"0\"",
                    (false, true) => " width=\"0\"",
                    _ => "",
                };
                if !attrs.is_empty() {
                    write!(out, "<mpadded{attrs}>")?;
                }
                out.push_str("<mphantom>");
                let b = self.write_list(from_ref(&**body), out, ctx, None, None)?;
                out.push_str("</mphantom>");
                if !attrs.is_empty() {
                    out.push_str("</mpadded>");
                }
                match (keep_width, keep_height) {
                    (true, false) => BoxSize { height: 0.0, depth: 0.0, ..b },
                    (false, true) => BoxSize { width: 0.0, italic: 0.0, ..b },
                    _ => b,
                }
            }
            NodeKind::Smash { body, height, depth } => {
                let (h0, d0) = match (height, depth) {
                    (true, false) => (true, false),
                    (false, true) => (false, true),
                    _ => (true, true),
                };
                write!(out, "<mpadded{}{}>", if h0 { " height=\"0\"" } else { "" }, if d0 { " depth=\"0\"" } else { "" })?;
                let b = self.write_list(from_ref(&**body), out, ctx, None, None)?;
                out.push_str("</mpadded>");
                BoxSize { height: if h0 { 0.0 } else { b.height }, depth: if d0 { 0.0 } else { b.depth }, ..b }
            }
            NodeKind::Lap { body, left } => {
                let mut tmp = String::new();
                let b = self.write_list(from_ref(&**body), &mut tmp, ctx, None, None)?;
                if *left {
                    write!(out, "<mpadded width=\"0\"><mrow style=\"margin-left:{}\">{tmp}</mrow></mpadded>", em(-b.width / s))?;
                } else {
                    write!(out, "<mpadded width=\"0\">{tmp}</mpadded>")?;
                }
                BoxSize { width: 0.0, italic: 0.0, ..b }
            }
            NodeKind::Shift { body, dx, dy } => {
                let mut tmp = String::new();
                let mut b = self.write_list(from_ref(&**body), &mut tmp, ctx, None, None)?;
                b.italic = 0.0;
                if let Some(dx) = dx {
                    let x = len(dx, ctx);
                    tmp = format!("<mrow style=\"margin-left:{};margin-right:{}\">{tmp}</mrow>", em(x), em(-x));
                }
                if let Some(dy) = dy {
                    tmp = raise_to_ml(&tmp, len(dy, ctx) * s, &mut b, s);
                }
                out.push_str(&tmp);
                b
            }
            NodeKind::Rule { width, height, depth, raise, blank } => {
                let (w, h, d) = (len(width, ctx).max(0.0), len(height, ctx).max(0.0), len(depth, ctx).max(0.0));
                let bg = if *blank { "" } else { " mathbackground=\"currentColor\"" };
                let space = format!("<mspace width=\"{}\" height=\"{}\" depth=\"{}\"{bg}></mspace>", em(w), em(h), em(d));
                let mut b = BoxSize { width: w * s, height: h * s, depth: d * s, italic: 0.0 };
                match raise {
                    Some(r) => out.push_str(&raise_to_ml(&space, len(r, ctx) * s, &mut b, s)),
                    None => out.push_str(&space),
                }
                b
            }
            NodeKind::Boxed { body, width, align, frame } => {
                let mut tmp = String::new();
                let mut b = self.write_list(body, &mut tmp, ctx, None, None)?;
                let mut wrapped = false;
                if let Some(w) = width {
                    let w = len(w, ctx) * s;
                    let l = match align {
                        Some(Align::Left) => 0.0,
                        Some(Align::Right) => w - b.width,
                        _ => (w - b.width) / 2.0,
                    }
                    .max(0.0);
                    tmp = format!("<mpadded width=\"{}\" lspace=\"{}\">{tmp}</mpadded>", em(w / s), em(l / s));
                    b = BoxSize { width: w, italic: 0.0, ..b };
                    wrapped = true;
                }
                if matches!(align, Some(Align::Middle)) || (width.is_none() && matches!(align, Some(Align::Center))) {
                    let v = self.k(K::AxisHeight, ctx) - (b.height - b.depth) / 2.0;
                    tmp = raise_to_ml(&tmp, v, &mut b, s);
                    wrapped = true;
                }
                if *frame {
                    write!(out, "<mrow style=\"padding:{};{}\">{tmp}</mrow>", em(FRAME_PADDING), lines_to_css([Line::Solid; 4]))?;
                    let p = FRAME_PADDING * s;
                    b = BoxSize { width: b.width + 2.0 * p, height: b.height + p, depth: b.depth + p, italic: 0.0 };
                } else if wrapped {
                    out.push_str(&tmp);
                } else {
                    write!(out, "<mrow>{tmp}</mrow>")?;
                }
                b
            }
            NodeKind::Table(table) => self.write_table(table, out, ctx)?,
            NodeKind::Equation { body, numbered, display } => {
                let c = self.restyle(ctx, if *display { MathStyle::Display } else { MathStyle::Text });
                let m = marks(body);
                let number = m.number(*numbered, || self.next_number());
                write!(out, "<mstyle displaystyle=\"{display}\" scriptlevel=\"0\">")?;
                let lines = split_lines(body);
                let b = if lines.len() > 1 { self.write_lines(&lines, &[Align::Center], [None; 3], out, c)? } else { self.write_list(body, out, c, None, None)? };
                let b = match number {
                    Some(n) => {
                        let text = number_text(&n);
                        let id = m.labels.first().map_or(String::new(), |l| format!(" id=\"mjx-eqn:{}\"", escape_to_ml(l)));
                        write!(out, "<mspace width=\"{}\"></mspace><mtext{id}>{text}</mtext>", em(TAG_GAP))?;
                        combine(&[(b, false), (space_box(TAG_GAP * c.size), false), (self.text_box(&text, c), false)])
                    }
                    None => b,
                };
                out.push_str("</mstyle>");
                b
            }
            NodeKind::IndentAlign { body, first, shift, last, align } => {
                let lines = split_lines(body);
                if lines.len() > 1 {
                    self.write_lines(&lines, align, [*first, *shift, *last], out, ctx)?
                } else {
                    out.push_str("<mrow>");
                    let indent = first.map_or(0.0, |f| len(&f, ctx));
                    if indent != 0.0 {
                        write!(out, "<mspace width=\"{}\"></mspace>", em(indent))?;
                    }
                    let b = self.write_list(body, out, ctx, None, None)?;
                    out.push_str("</mrow>");
                    combine(&[(space_box(indent * s), false), (b, false)])
                }
            }
            NodeKind::HLine(_) | NodeKind::HFill | NodeKind::Break(_) | NodeKind::BreakAlign { .. } | NodeKind::Nonscript | NodeKind::Label(_) | NodeKind::NoTag
            | NodeKind::Tag { .. } | NodeKind::Shove(_) => BoxSize::default(),
            NodeKind::Ref { label, eq } => {
                let text = match (self.labels.borrow().get(label), eq) {
                    (Some(n), true) => format!("({n})"),
                    (Some(n), false) => n.to_string(),
                    (None, _) => "???".to_string(),
                };
                write!(out, "<mrow href=\"#mjx-eqn:{}\"><mtext>{text}</mtext></mrow>", escape_to_ml(label))?;
                self.text_box(&text, ctx)
            }
            NodeKind::Token { tag, attrs, text } => {
                let font = attrs.iter().find(|(k, _)| k == "mathvariant").map_or(FontStyle::Normal, |(_, v)| match v.as_str() {
                    "bold" => FontStyle::Bold,
                    "italic" => FontStyle::Italic,
                    "bold-italic" => FontStyle::BoldItalic,
                    "double-struck" => FontStyle::DoubleStruck,
                    "fraktur" => FontStyle::Fraktur,
                    "bold-fraktur" => FontStyle::BoldFraktur,
                    "script" => FontStyle::Script,
                    "bold-script" => FontStyle::BoldScript,
                    "sans-serif" => FontStyle::SansSerif,
                    "bold-sans-serif" => FontStyle::BoldSansSerif,
                    "sans-serif-italic" => FontStyle::SansSerifItalic,
                    "sans-serif-bold-italic" => FontStyle::SansSerifBoldItalic,
                    "monospace" => FontStyle::Monospace,
                    _ => FontStyle::Normal,
                });
                let attr = |name: &str| attrs.iter().find(|(k, _)| k == name).and_then(|(_, v)| Length::parse(v)).map_or(0.0, |l| len(&l, ctx));
                let mut rendered: String = attrs
                    .iter()
                    .filter(|(k, v)| k != "mathvariant" || v == "normal")
                    .map(|(k, v)| format!(" {}=\"{}\"", escape_to_ml(k), escape_to_ml(v)))
                    .collect();
                let content = to_math_alnum(text, font);
                match tag.as_str() {
                    "mspace" => {
                        write!(out, "<mspace{rendered}></mspace>")?;
                        BoxSize { width: attr("width") * s, height: attr("height") * s, depth: attr("depth") * s, italic: 0.0 }
                    }
                    "mglyph" => {
                        write!(out, "<mglyph{rendered}></mglyph>")?;
                        BoxSize { width: attr("width") * s, height: attr("height") * s, ..Default::default() }
                    }
                    "ms" => {
                        let quoted = format!("\"{}\"", content.replace(' ', "\u{a0}"));
                        write!(out, "<mtext{rendered}>{}</mtext>", escape_to_ml(&quoted))?;
                        self.text_box(&quoted, ctx)
                    }
                    "mo" => {
                        for name in ["lspace", "rspace"] {
                            if !attrs.iter().any(|(k, _)| k == name) {
                                write!(rendered, " {name}=\"0\"")?;
                            }
                        }
                        write!(out, "<mo{rendered}>{}</mo>", escape_to_ml(&content))?;
                        let b = self.text_box(&content, ctx);
                        BoxSize { width: b.width + (attr("lspace") + attr("rspace")) * s, ..b }
                    }
                    _ => {
                        write!(out, "<{tag}{rendered}>{}</{tag}>", escape_to_ml(&content))?;
                        self.text_box(&content, ctx)
                    }
                }
            }
        })
    }

    fn k(&self, c: K, ctx: Ctx) -> f32 {
        self.font.constant(c) * ctx.size
    }

    fn scale(&self, depth: u8) -> f32 {
        let pick = |c: K, fallback: f32| Some(self.font.constant(c)).filter(|v| *v > 0.0).unwrap_or(fallback);
        match depth {
            0 => 1.0,
            1 => pick(K::ScriptPercentScaleDown, 0.71),
            _ => pick(K::ScriptScriptPercentScaleDown, 0.5041),
        }
    }

    fn restyle(&self, ctx: Ctx, style: MathStyle) -> Ctx {
        Ctx { style, size: ctx.size * self.scale(depth_of(style)) / self.scale(depth_of(ctx.style)), ..ctx }
    }

    fn child_ctx(&self, ctx: Ctx, inc: u8, cramped: bool) -> (Ctx, bool) {
        let d = depth_of(ctx.style);
        let style = [MathStyle::Text, MathStyle::Script, MathStyle::ScriptScript][(d + inc).min(2) as usize];
        (Ctx { cramped: ctx.cramped || cramped, ..self.restyle(ctx, style) }, d + inc > 2)
    }

    fn sub(&self, node: &Node, out: &mut String, ctx: Ctx, inc: u8, cramped: bool) -> Result<BoxSize, RenderError> {
        let (c, clamp) = self.child_ctx(ctx, inc, cramped);
        if !clamp {
            return self.write(node, out, c);
        }
        out.push_str("<mstyle scriptlevel=\"2\">");
        let b = self.write_list(from_ref(node), out, c, None, None)?;
        out.push_str("</mstyle>");
        Ok(b)
    }

    fn next_number(&self) -> u32 {
        self.counter.set(self.counter.get() + 1);
        self.counter.get()
    }

    fn glyph(&self, c: char) -> Glyph {
        match self.font.glyph_id(c) {
            Some(id) => self.font.glyph(id),
            None => {
                if !c.is_whitespace() && !self.missing.borrow().contains(&c) {
                    self.missing.borrow_mut().push(c);
                }
                FALLBACK
            }
        }
    }

    fn text_box(&self, s: &str, ctx: Ctx) -> BoxSize {
        let (mut w, mut h, mut d, mut n, mut italic) = (0f32, f32::NEG_INFINITY, f32::NEG_INFINITY, 0, 0f32);
        for c in s.chars() {
            let g = self.glyph(c);
            w += g.advance;
            if g.ascent != 0.0 || g.descent != 0.0 {
                h = h.max(g.ascent);
                d = d.max(g.descent);
            }
            n += 1;
            italic = g.italic;
        }
        let (h, d) = if h.is_finite() { (h, d) } else { (0.0, 0.0) };
        glyph_box(Glyph { advance: w, ascent: h, descent: d, italic: if n == 1 { italic } else { 0.0 }, top_accent: None }, ctx.size)
    }

    fn stretch_char(&self, s: &str, vertical: bool) -> Option<char> {
        let mut chars = s.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return None };
        self.font.construction(self.font.glyph_id(c)?, vertical).map(|_| c)
    }

    fn shape(&self, c: char, target: f32, vertical: bool) -> Option<Glyph> {
        let id = self.font.glyph_id(c)?;
        let g = self.font.glyph(id);
        let Some(con) = self.font.construction(id, vertical) else { return Some(g) };
        if (if vertical { g.ascent + g.descent } else { g.advance }) >= target {
            return Some(g);
        }
        let mut last = g;
        for &(v, advance) in &con.variants {
            last = self.font.glyph(v);
            if advance >= target {
                return Some(last);
            }
        }
        Some(self.assemble(&con, target, vertical).unwrap_or(last))
    }

    fn assemble(&self, con: &Construction, target: f32, vertical: bool) -> Option<Glyph> {
        let parts = &con.parts;
        let omin = self.font.min_connector_overlap();
        let n_ext = parts.iter().filter(|p| p.extender).count() as f32;
        let n_non = parts.len() as f32 - n_ext;
        let s_ext: f32 = parts.iter().filter(|p| p.extender).map(|p| p.full).sum();
        let s_non: f32 = parts.iter().filter(|p| !p.extender).map(|p| p.full).sum();
        let s_ext_free = s_ext - omin * n_ext;
        if n_ext == 0.0 || s_ext_free <= 0.0 || parts.windows(2).any(|w| w[0].end < omin || w[1].start < omin) {
            return None;
        }
        let r = ((target - s_non + omin * (n_non - 1.0)) / s_ext_free).ceil().max(0.0);
        let count = n_non + r * n_ext;
        let full = s_non + r * s_ext;
        let connectors = parts.iter().skip(1).map(|p| p.start).chain(parts.iter().rev().skip(1).map(|p| p.end)).fold(f32::INFINITY, f32::min);
        let overlap = if count > 1.0 { ((full - target) / (count - 1.0)).min(connectors) } else { 0.0 };
        let size = full - overlap * (count - 1.0);
        let glyphs: Vec<Glyph> = parts.iter().map(|p| self.font.glyph(p.glyph)).collect();
        let max = |f: fn(&Glyph) -> f32| glyphs.iter().map(f).fold(0.0, f32::max);
        Some(if vertical {
            Glyph { advance: max(|g| g.advance), ascent: size, descent: 0.0, italic: con.italic, top_accent: None }
        } else {
            Glyph { advance: size, ascent: max(|g| g.ascent), descent: max(|g| g.descent), italic: con.italic, top_accent: None }
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn stretch_v(&self, c: char, ua: f32, ud: f32, symmetric: bool, min: Option<f32>, max: Option<f32>, ctx: Ctx) -> BoxSize {
        let s = ctx.size;
        let a = self.k(K::AxisHeight, ctx);
        let g0 = self.glyph(c);
        let (mut ta, mut td) = if symmetric {
            let m = (ua - a).max(ud + a);
            (m + a, m - a)
        } else {
            (ua, ud)
        };
        let minsize = min.unwrap_or((g0.ascent + g0.descent) * s).max(0.0);
        let maxsize = max.unwrap_or(f32::INFINITY).max(minsize);
        let t = ta + td;
        if t <= 0.0 {
            ta = minsize / 2.0 + a;
            td = minsize - ta;
        } else if t < minsize {
            ta = ((ta - a) * minsize / t + a).max(0.0);
            td = minsize - ta;
        } else if t > maxsize {
            ta = ((ta - a) * maxsize / t + a).max(0.0);
            td = maxsize - ta;
        }
        let g = self.shape(c, (ta + td) / s, true).unwrap_or(g0);
        let delta = ((g.ascent - g.descent) * s - (ta - td)) / 2.0;
        BoxSize { width: g.advance * s, height: g.ascent * s - delta, depth: g.descent * s + delta, italic: g.italic * s }
    }

    fn large_op(&self, s: &str, ctx: Ctx) -> BoxSize {
        let mut chars = s.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return self.text_box(s, ctx) };
        let Some(g) = self.shape(c, self.font.constant(K::DisplayOperatorMinHeight), true) else { return self.text_box(s, ctx) };
        let delta = if symmetric_of(s) { ((g.ascent - g.descent) - 2.0 * self.font.constant(K::AxisHeight)) / 2.0 } else { 0.0 };
        glyph_box(Glyph { ascent: g.ascent - delta, descent: g.descent + delta, ..g }, ctx.size)
    }

    fn write_list(&self, nodes: &[Node], out: &mut String, ctx: Ctx, open: Option<&str>, close: Option<&str>) -> Result<BoxSize, RenderError> {
        let fence = |s: &str, out: &mut String| {
            out.push_str(&mo_to_ml(s, true, symmetric_of(s), false, false, ""));
            (self.text_box(s, ctx), true, self.stretch_char(s, true).map_or(Stretch::Other, |c| Stretch::Fit(c, symmetric_of(s))))
        };
        let mut items: Vec<(BoxSize, bool, Stretch)> = Vec::new();
        let mut prev = open.map(|_| AtomKind::Open);
        let mut skip = false;
        if let Some(open) = open {
            items.push(fence(open, out));
        }
        let classes = atom_classes(nodes).into_iter().chain(close.map(|_| Some(AtomKind::Close)));
        for (node, class) in nodes.iter().map(Some).chain(close.map(|_| None)).zip(classes) {
            if let (Some(p), Some(c)) = (prev, class) {
                let mu = tex_space(p, c, ctx.style);
                if mu > 0.0 {
                    write!(out, "<mspace width=\"{}\"></mspace>", em(mu / 18.0))?;
                    items.push((space_box(mu / 18.0 * ctx.size), false, Stretch::No));
                }
            }
            let Some(node) = node else { break };
            if matches!(node.kind, NodeKind::Nonscript) {
                skip = true;
                continue;
            }
            if std::mem::take(&mut skip) && matches!(node.kind, NodeKind::Space { .. }) && is_script(ctx.style) {
                continue;
            }
            prev = class.or(prev);
            let before = out.len();
            let b = self.write(node, out, ctx)?;
            if out.len() == before {
                continue;
            }
            let stretch = match &node.kind {
                NodeKind::Operator { content, stretchy: true, .. } => match self.stretch_char(content, true) {
                    Some(c) => Stretch::Fit(c, symmetric_of(content)),
                    None if self.stretch_char(content, false).is_some() => Stretch::No,
                    None => Stretch::Other,
                },
                NodeKind::BigDelimiter { content: Some(c), size } => {
                    self.stretch_char(c, true).map_or(Stretch::Other, |ch| Stretch::Sized(ch, size * ctx.size))
                }
                NodeKind::BigDelimiter { .. } => Stretch::Other,
                _ => Stretch::No,
            };
            items.push((b, core_op(node).is_some(), stretch));
        }
        if let Some(close) = close {
            items.push(fence(close, out));
        }
        let (h, d) = items
            .iter()
            .filter(|i| matches!(i.2, Stretch::No))
            .fold(None, |acc: Option<(f32, f32)>, i| Some(acc.map_or((i.0.height, i.0.depth), |(h, d)| (h.max(i.0.height), d.max(i.0.depth)))))
            .unwrap_or((0.0, 0.0));
        for item in &mut items {
            match item.2 {
                Stretch::Fit(c, symmetric) => item.0 = self.stretch_v(c, h, d, symmetric, None, None, ctx),
                Stretch::Sized(c, size) => item.0 = self.stretch_v(c, h, d, true, Some(size), Some(size), ctx),
                _ => {}
            }
        }
        Ok(combine(&items.iter().map(|i| (i.0, i.1)).collect::<Vec<_>>()))
    }

    fn write_scripts(&self, base: &Node, sub: Option<&Node>, sup: Option<&Node>, out: &mut String, ctx: Ctx) -> Result<BoxSize, RenderError> {
        let tag = match (sub, sup) {
            (Some(_), Some(_)) => "msubsup",
            (Some(_), None) => "msub",
            _ => "msup",
        };
        write!(out, "<{tag}>")?;
        let b = self.write(base, out, ctx)?;
        let sb = sub.map(|s| self.sub(s, out, ctx, 1, true)).transpose()?;
        let pb = sup.map(|s| self.sub(s, out, ctx, 1, false)).transpose()?;
        write!(out, "</{tag}>")?;
        let k = |c| self.k(c, ctx);
        let large = is_large(base);
        let (v, u) = self.script_shifts(b, sb, pb, ctx);
        let sas = k(K::SpaceAfterScript);
        let sub_w = sb.map_or(0.0, |s| b.width - if large { b.italic } else { 0.0 } + s.width + sas);
        let sup_w = pb.map_or(0.0, |p| b.width + if large { 0.0 } else { b.italic } + p.width + sas);
        Ok(BoxSize {
            width: sub_w.max(sup_w),
            height: b.height.max(pb.map_or(f32::MIN, |p| p.height + u)).max(sb.map_or(f32::MIN, |s| s.height - v)),
            depth: b.depth.max(sb.map_or(f32::MIN, |s| s.depth + v)).max(pb.map_or(f32::MIN, |p| p.depth - u)),
            italic: 0.0,
        })
    }

    /// Subscript shift down and superscript shift up for a base box.
    fn script_shifts(&self, b: BoxSize, sb: Option<BoxSize>, pb: Option<BoxSize>, ctx: Ctx) -> (f32, f32) {
        let k = |c| self.k(c, ctx);
        let mut v = sb.map_or(0.0, |s| k(K::SubscriptShiftDown).max(s.height - k(K::SubscriptTopMax)).max(k(K::SubscriptBaselineDropMin) + b.depth));
        let up = if ctx.cramped { K::SuperscriptShiftUpCramped } else { K::SuperscriptShiftUp };
        let mut u = pb.map_or(0.0, |p| k(up).max(k(K::SuperscriptBottomMin) + p.depth).max(b.height - k(K::SuperscriptBaselineDropMax)));
        if let (Some(s), Some(p)) = (sb, pb) {
            let gap_min = k(K::SubSuperscriptGapMin);
            let gap = (v - s.height) + (u - p.depth);
            if gap < gap_min {
                let delta = k(K::SuperscriptBottomMaxWithSubscript) - (u - p.depth);
                if delta > 0.0 {
                    u += delta.min(gap_min - gap);
                }
                let delta = gap_min - ((v - s.height) + (u - p.depth));
                if delta > 0.0 {
                    v += delta;
                }
            }
        }
        (v, u)
    }

    fn write_multiscripts(&self, base: &Node, pre: [Option<&Node>; 2], post: [Option<&Node>; 2], out: &mut String, ctx: Ctx) -> Result<BoxSize, RenderError> {
        out.push_str("<mmultiscripts>");
        let b = self.write(base, out, ctx)?;
        let pair = |[sub, sup]: [Option<&Node>; 2], out: &mut String| -> Result<[Option<BoxSize>; 2], RenderError> {
            let mut script = |n: Option<&Node>, cramped| match n {
                Some(n) => self.sub(n, out, ctx, 1, cramped).map(Some),
                None => {
                    out.push_str("<none></none>");
                    Ok(None)
                }
            };
            Ok([script(sub, true)?, script(sup, false)?])
        };
        let post = pair(post, out)?;
        out.push_str("<mprescripts></mprescripts>");
        let pre = pair(pre, out)?;
        out.push_str("</mmultiscripts>");
        let sas = self.k(K::SpaceAfterScript, ctx);
        let (mut width, mut height, mut depth) = (b.width, b.height, b.depth);
        for [sb, pb] in [pre, post] {
            let (v, u) = self.script_shifts(b, sb, pb, ctx);
            if sb.is_some() || pb.is_some() {
                width += sb.map_or(0.0, |s| s.width).max(pb.map_or(0.0, |p| p.width)) + sas;
            }
            height = height.max(pb.map_or(f32::MIN, |p| p.height + u)).max(sb.map_or(f32::MIN, |s| s.height - v));
            depth = depth.max(sb.map_or(f32::MIN, |s| s.depth + v)).max(pb.map_or(f32::MIN, |p| p.depth - u));
        }
        Ok(BoxSize { width, height, depth, italic: 0.0 })
    }

    fn write_limits(&self, base: &Node, under: Option<&Node>, over: Option<&Node>, accent: bool, out: &mut String, ctx: Ctx) -> Result<BoxSize, RenderError> {
        let (tag, attrs) = match (under, over) {
            (Some(_), Some(_)) => ("munderover", format!(" accent=\"{accent}\" accentunder=\"false\"")),
            (Some(_), None) => ("munder", " accentunder=\"false\"".to_string()),
            _ => ("mover", format!(" accent=\"{accent}\"")),
        };
        write!(out, "<{tag}{attrs}>")?;
        let bctx = Ctx { cramped: ctx.cramped || accent, ..ctx };
        let over_inc = if accent { 0 } else { 1 };
        let mut b = self.write(base, out, bctx)?;
        let mut ub = under.map(|u| self.sub(u, out, ctx, 1, false)).transpose()?;
        let mut ob = over.map(|o| self.sub(o, out, ctx, over_inc, false)).transpose()?;
        write!(out, "</{tag}>")?;
        let stretchy = |n: Option<&Node>| match n.map(|n| &n.kind) {
            Some(NodeKind::Operator { content, stretchy: true, .. }) => self.stretch_char(content, false),
            _ => None,
        };
        let (bs, us, os) = (stretchy(Some(base)), stretchy(under), stretchy(over));
        let t = [(bs, Some(b)), (us, ub), (os, ob)]
            .iter()
            .filter_map(|(s, x)| x.filter(|_| s.is_none()).map(|x| x.width))
            .fold(0.0, f32::max);
        let stretch_h = |c: char, ctx: Ctx| glyph_box(self.shape(c, t / ctx.size, false).unwrap_or_default(), ctx.size);
        if let Some(c) = bs {
            b = stretch_h(c, bctx);
        }
        if let Some(c) = us {
            ub = Some(stretch_h(c, self.child_ctx(ctx, 1, false).0));
        }
        if let Some(c) = os {
            ob = Some(stretch_h(c, self.child_ctx(ctx, over_inc, false).0));
        }
        let k = |c| self.k(c, ctx);
        let large = is_large(base);
        let loic = if large { b.italic } else { 0.0 };
        let (mut left, mut right, mut height, mut depth) = (-b.width / 2.0, b.width / 2.0, b.height, b.depth);
        if let Some(u) = ub {
            let (shift, extra) = if large {
                (k(K::LowerLimitBaselineDropMin).max(k(K::LowerLimitGapMin) + u.height), 0.0)
            } else if bs.is_some() {
                (k(K::StretchStackBottomShiftDown).max(k(K::StretchStackGapAboveMin) + u.height), 0.0)
            } else {
                (k(K::UnderbarVerticalGap) + u.height, k(K::UnderbarExtraDescender))
            };
            let y = b.depth + shift;
            depth = depth.max(y + u.depth + extra);
            height = height.max(u.height - y);
            left = left.min(-u.width / 2.0 - loic / 2.0);
            right = right.max(u.width / 2.0 - loic / 2.0);
        }
        if let Some(o) = ob {
            let (shift, extra) = if large {
                (k(K::UpperLimitBaselineRiseMin).max(k(K::UpperLimitGapMin) + o.depth), 0.0)
            } else if bs.is_some() {
                (k(K::StretchStackTopShiftUp).max(k(K::StretchStackGapBelowMin) + o.depth), 0.0)
            } else if accent {
                ((k(K::AccentBaseHeight) - b.height).max(0.0) + o.depth, k(K::OverbarExtraAscender))
            } else {
                (k(K::OverbarVerticalGap) + o.depth, k(K::OverbarExtraAscender))
            };
            let y = b.height + shift;
            height = height.max(y + o.height + extra);
            depth = depth.max(o.depth - y);
            let attachment = match over.map(|n| &n.kind) {
                Some(NodeKind::Operator { content, .. }) if os.is_none() && content.chars().count() == 1 => {
                    let c = content.chars().next().unwrap();
                    self.font.glyph_id(c).and_then(|id| self.font.glyph(id).top_accent).map(|a| a * self.child_ctx(ctx, over_inc, false).0.size)
                }
                _ => None,
            }
            .unwrap_or(o.width / 2.0);
            left = left.min(loic / 2.0 - attachment);
            right = right.max(loic / 2.0 - attachment + o.width);
        }
        Ok(BoxSize { width: right - left, height, depth, italic: 0.0 })
    }

    fn write_lines(&self, lines: &[&[Node]], align: &[Align], shifts: [Option<Length>; 3], out: &mut String, ctx: Ctx) -> Result<BoxSize, RenderError> {
        write!(out, "<mtable displaystyle=\"{}\">", ctx.style == MathStyle::Display)?;
        let (mut width, mut height) = (0f32, 0f32);
        let n = lines.len();
        for (i, line) in lines.iter().enumerate() {
            let last = i == n - 1 && i > 0;
            let a = if i == 0 { align.first() } else if last && align.len() > 2 { align.get(2) } else { align.get(1).or(align.first()) };
            let shift = if i == 0 { shifts[0] } else if last && shifts[2].is_some() { shifts[2] } else { shifts[1].or(shifts[0]) };
            let shift = shift.map_or(0.0, |s| len(&s, ctx));
            let top = if i == 0 { 0.0 } else { LINE_GAP };
            write!(
                out,
                "<mtr><mtd style=\"text-align:{};padding:{} 0 0 {}\">",
                a.map_or("center", align_to_ml),
                em(top),
                em(shift)
            )?;
            let b = self.write_list(line, out, ctx, None, None)?;
            out.push_str("</mtd></mtr>");
            width = width.max(b.width + shift * ctx.size);
            height += top * ctx.size + b.height + b.depth;
        }
        out.push_str("</mtable>");
        let a = self.k(K::AxisHeight, ctx);
        Ok(BoxSize { width, height: height / 2.0 + a, depth: height / 2.0 - a, italic: 0.0 })
    }

    fn write_table(&self, table: &Table, out: &mut String, ctx: Ctx) -> Result<BoxSize, RenderError> {
        let rows = &table.rows;
        let last_row = rows.len().saturating_sub(1);
        let ncols = table.columns.len().max(rows.iter().map(Vec::len).max().unwrap_or(0));
        let has = |l: Line| l != Line::None;
        let frame = table.frame;
        let bottom = if has(frame[2]) { frame[2] } else { table.row_lines.get(last_row).copied().unwrap_or(Line::None) };
        let col_gap = |i: usize| table.column_spacing.get(i).or(table.column_spacing.last()).map_or(0.0, |l| len(l, ctx));
        let row_gap = |i: usize| len(&table.row_spacing, ctx) + table.row_gaps.get(i).copied().flatten().map_or(0.0, |g| len(&g, ctx));
        let cctx = Ctx { style: if table.display { MathStyle::Display } else { MathStyle::Text }, ..ctx };
        let s = ctx.size;
        let frame_css = lines_to_css([frame[0], frame[1], bottom, frame[3]]);
        let width_css = if table.full_width { "width:100%;" } else { "" };
        let frame_attr = if frame_css.is_empty() && width_css.is_empty() { String::new() } else { format!(" style=\"{width_css}{frame_css}\"") };
        let mut body = format!("<mtable displaystyle=\"{}\"{frame_attr}>", table.display);
        let row_marks = table_marks(table);
        let tagged = table.numbered || row_marks.iter().any(|m| m.tag.is_some());
        let indent = if table.multline { MULTLINE_INDENT } else { 0.0 };
        let mut col_w = vec![0f32; ncols + tagged as usize];
        let mut row_metrics: Vec<(f32, f32)> = Vec::new();
        let mut table_valign: Vec<Align> = Vec::new();
        for ((r, row), m) in rows.iter().enumerate().zip(row_marks) {
            let number = m.number(table.numbered, || self.next_number());
            let pt = if r == 0 { if has(frame[0]) { FRAME_SPACING.1 } else { 0.0 } } else { row_gap(r - 1) / 2.0 };
            let pb = if r == last_row { if has(bottom) { FRAME_SPACING.1 } else { 0.0 } } else { row_gap(r) / 2.0 };
            let mut cells: Vec<(BoxSize, bool)> = Vec::new();
            let mut row_valign: Vec<Align> = Vec::new();
            let mut tag = String::new();
            if tagged {
                let text = number.as_ref().map_or(String::new(), number_text);
                let id = m.labels.first().filter(|_| number.is_some()).map_or(String::new(), |l| format!(" id=\"mjx-eqn:{}\"", escape_to_ml(l)));
                let (pr, pl, a) = if table.tag_left { (TAG_GAP, 0.0, "left") } else { (0.0, TAG_GAP, "right") };
                write!(tag, "<mtd{id} style=\"text-align:{a};padding:{} {} {} {}\"><mtext>{text}</mtext></mtd>", em(pt), em(pr), em(pb), em(pl))?;
                let b = self.text_box(&text, cctx);
                let i = if table.tag_left { 0 } else { ncols };
                col_w[i] = col_w[i].max(b.width + TAG_GAP * s);
                cells.push((b, true));
            }
            body.push_str("<mtr>");
            if table.tag_left {
                body.push_str(&tag);
            }
            for c in 0..ncols {
                let items: &[Node] = match row.get(c) {
                    Some(Node { kind: NodeKind::Row(v), .. }) => v,
                    Some(n) => from_ref(n),
                    None => &[],
                };
                let mut cell_valign = None;
                for item in items {
                    if let NodeKind::BreakAlign { kind, align } = &item.kind {
                        match *kind {
                            'c' => cell_valign = align.first().copied(),
                            'r' => row_valign = align.clone(),
                            _ => table_valign = align.clone(),
                        }
                    }
                }
                let content: Vec<&Node> = items.iter().filter(|n| !matches!(n.kind, NodeKind::BreakAlign { .. } | NodeKind::Shove(_))).collect();
                let fill = |n: Option<&&Node>| n.is_some_and(|n| matches!(n.kind, NodeKind::HFill));
                let shove = items.iter().find_map(|n| match n.kind {
                    NodeKind::Shove(align) => Some(align),
                    _ => None,
                });
                let multline = match r {
                    _ if !table.multline => None,
                    0 => Some(Align::Left),
                    r if r == last_row => Some(Align::Right),
                    _ => None,
                };
                let align = match (fill(content.first()), fill(content.last())) {
                    (true, true) => "center",
                    (true, false) => "right",
                    (false, true) => "left",
                    _ => shove.or(multline).or(table.columns.get(c).map(|col| col.align)).map_or("center", |a| align_to_ml(&a)),
                };
                let valign = cell_valign.or(row_valign.get(c).copied()).or(table_valign.get(r).copied());
                let pl = if c == 0 { indent + if has(frame[3]) { FRAME_SPACING.0 } else { 0.0 } } else { col_gap(c - 1) / 2.0 };
                let pr = if c + 1 == ncols { indent + if has(frame[1]) { FRAME_SPACING.0 } else { 0.0 } } else { col_gap(c) / 2.0 };
                let lines = [
                    Line::None,
                    if c + 1 < ncols { table.column_lines.get(c).copied().unwrap_or(Line::None) } else { Line::None },
                    if r < last_row { table.row_lines.get(r).copied().unwrap_or(Line::None) } else { Line::None },
                    Line::None,
                ];
                let width = table.columns.get(c).and_then(|col| col.width).map(|w| len(&w, ctx));
                let va = valign.map_or(String::new(), |v| format!("vertical-align:{};", if v == Align::Center { "middle" } else { align_to_ml(&v) }));
                let wcss = width.map_or(String::new(), |w| format!("width:{};", em(w)));
                write!(body, "<mtd style=\"text-align:{align};padding:{} {} {} {};{}{wcss}{va}\">", em(pt), em(pr), em(pb), em(pl), lines_to_css(lines))?;
                let b = self.write_list(items, &mut body, cctx, None, None)?;
                body.push_str("</mtd>");
                let i = c + (tagged && table.tag_left) as usize;
                col_w[i] = col_w[i].max(b.width.max(width.unwrap_or(0.0) * s) + (pl + pr) * s);
                cells.push((b, valign.is_none()));
            }
            if !table.tag_left {
                body.push_str(&tag);
            }
            body.push_str("</mtr>");
            let (pt, pb) = (pt * s, pb * s);
            let base = cells.iter().filter(|c| c.1);
            let a = base.clone().map(|c| pt + c.0.height).fold(0.0, f32::max);
            let d = base.map(|c| c.0.depth + pb).fold(0.0, f32::max);
            let other = cells.iter().filter(|c| !c.1).map(|c| pt + c.0.height + c.0.depth + pb).fold(0.0, f32::max);
            row_metrics.push((a, (a + d).max(other).max(pt + pb)));
        }
        body.push_str("</mtable>");
        let total: f32 = row_metrics.iter().map(|m| m.1).sum();
        let axis = self.k(K::AxisHeight, ctx);
        let mut b = BoxSize { width: col_w.iter().sum(), height: total / 2.0 + axis, depth: total / 2.0 - axis, italic: 0.0 };
        let baseline = |r: usize| row_metrics[..r].iter().map(|m| m.1).sum::<f32>() + row_metrics[r].0;
        let shift = match table.valign {
            Some(Align::Top) if !row_metrics.is_empty() => Some(baseline(0) - b.height),
            Some(Align::Bottom) if !row_metrics.is_empty() => Some(baseline(row_metrics.len() - 1) - b.height),
            _ => None,
        };
        if let Some(v) = shift {
            body = raise_to_ml(&body, v, &mut b, s);
        }
        if table.open.is_none() && table.close.is_none() {
            out.push_str(&body);
            return Ok(b);
        }
        let mut items = vec![(b, false)];
        out.push_str("<mrow>");
        for (i, fence) in [&table.open, &table.close].into_iter().enumerate() {
            let Some(f) = fence else {
                if i == 0 {
                    out.push_str(&body);
                }
                continue;
            };
            out.push_str(&mo_to_ml(f, true, symmetric_of(f), false, false, ""));
            let fb = self.stretch_char(f, true).map_or_else(|| self.text_box(f, ctx), |c| self.stretch_v(c, b.height, b.depth, symmetric_of(f), None, None, ctx));
            items.push((fb, true));
            if i == 0 {
                out.push_str(&body);
            }
        }
        out.push_str("</mrow>");
        Ok(combine(&items))
    }
}

impl Render for MathML<'_> {
    type Output = String;

    fn render(&self, formula: &Formula) -> Result<Rendered<Self::Output>, RenderError> {
        let tagged = [Node::new(NodeKind::Equation { body: formula.0.clone(), numbered: false, display: self.display })];
        let nodes = if marks(&formula.0).tag.is_some() { &tagged[..] } else { formula.0.as_slice() };
        self.counter.set(0);
        self.missing.borrow_mut().clear();
        let mut labels = HashMap::new();
        collect_labels(nodes, &mut 0, &mut labels);
        *self.labels.borrow_mut() = labels;
        let ctx = Ctx { style: if self.display { MathStyle::Display } else { MathStyle::Text }, size: 1.0, cramped: false };
        let mut inner = String::new();
        let lines = split_lines(nodes);
        let b = if lines.len() > 1 {
            self.write_lines(&lines, &[Align::Center], [None; 3], &mut inner, ctx)?
        } else {
            self.write_list(nodes, &mut inner, ctx, None, None)?
        };
        let round = |v: f32| (v.max(0.0) * 10000.0).round() / 10000.0;
        let (width, height, depth) = (round(b.width), round(b.height), round(b.depth));
        let data = format!(
            "<math xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"{}\" style=\"font-family:'{}',math;font-kerning:none;font-variant-ligatures:none;font-feature-settings:'ssty' 0\"><mpadded width=\"{}\" height=\"{}\" depth=\"{}\">{inner}<mspace width=\"0\"></mspace></mpadded></math>",
            if self.display { "block" } else { "inline" },
            escape_to_ml(self.font.family()),
            em(width),
            em(height),
            em(depth)
        );
        Ok(Rendered { data, width, height, depth, missing: self.missing.take() })
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{Formula, ParseError, Parser, STIX_TWO_MATH};

    fn parse(tex: &str) -> Result<Formula, ParseError> {
        Parser::default().parse(tex)
    }

    fn render(tex: &str) -> Rendered<String> {
        let nodes = parse(tex).unwrap_or_else(|e| panic!("{tex}: {e}"));
        MathML::new().render(&nodes).unwrap_or_else(|e| panic!("{tex}: {e:?}"))
    }

    fn balanced(ml: &str) -> bool {
        let mut stack = Vec::new();
        let mut rest = ml;
        while let Some(i) = rest.find('<') {
            let end = rest[i..].find('>').map(|e| i + e).unwrap();
            let tag = &rest[i + 1..end];
            if let Some(name) = tag.strip_prefix('/') {
                if stack.pop() != Some(name.to_string()) {
                    return false;
                }
            } else if !tag.ends_with('/') {
                stack.push(tag.split_whitespace().next().unwrap().to_string());
            }
            rest = &rest[end + 1..];
        }
        stack.is_empty()
    }

    fn glyph(c: char) -> Glyph {
        STIX_TWO_MATH.glyph(STIX_TWO_MATH.glyph_id(c).unwrap())
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 2e-4
    }

    #[test]
    fn output_is_core_only() {
        for tex in [
            r"\fbox{a}\makebox[2em][r]{b}",
            r"\begin{array}{c|l}\hline a&b\\\hline c&d\end{array}",
            r"\mathbf{x}\mathbb{R}\mathfrak{g}\mathcal{L}\mathsf{s}\mathtt{t}",
            r"a\\b\goodbreak c",
            r"\begin{indentalign}[1em]{l}x\\y\end{indentalign}",
            r"\begin{eqnarray}a&=&b\\c&=&d\end{eqnarray}",
            r"\llap{x}\rlap{y}\moveleft 2pt x\raise 2pt y",
        ] {
            let ml = render(tex).data;
            for bad in ["menclose", "mlabeledtr", "columnalign", "rowlines", "columnlines", "linebreak", "indentalign", "mpspace", "width=\"-", "1width", "mathvariant=\"bold", "mathvariant=\"italic"] {
                assert!(!ml.contains(bad), "{tex}: `{bad}` in {ml}");
            }
            assert!(balanced(&ml), "{tex}: {ml}");
        }
    }

    #[test]
    fn every_handler_renders() {
        for name in crate::packages::base::MACROS.keys().chain(crate::packages::base::SYMBOLS.keys()) {
            for tex in [format!("\\{name}"), format!("x\\{name}{{a}}{{b}}"), format!("\\matrix{{\\{name}{{a}} & b \\cr c}}")] {
                let Ok(nodes) = parse(&tex) else { continue };
                for renderer in [MathML::new(), MathML::inline()] {
                    let r = renderer.render(&nodes).unwrap();
                    assert!(balanced(&r.data), "{tex}: {}", r.data);
                    assert!(r.width.is_finite() && r.height.is_finite() && r.depth.is_finite(), "{tex}");
                }
            }
        }
        for env in crate::packages::base::ENVIRONMENTS.keys() {
            let tex = format!("\\begin{{{env}}}[t]{{cc}}a&b\\\\c\\end{{{env}}}");
            if let Ok(nodes) = parse(&tex) {
                assert!(balanced(&MathML::new().render(&nodes).unwrap().data), "{tex}");
            }
        }
    }

    #[test]
    fn every_ams_handler_renders() {
        let parser = Parser::new(&[crate::Package::Ams]);
        let tables = &crate::packages::ams::TABLES;
        for name in tables.macros.keys().chain(tables.symbols.keys()) {
            for tex in [format!("\\{name}"), format!("x\\{name}{{a}}{{b}}"), format!("\\{name}{{_1^2}}{{_3}}{{a}}{{b}}"), format!("\\{name}{{(}}{{)}}{{0}}{{1}}{{a}}{{b}}")] {
                let Ok(nodes) = parser.parse(&tex) else { continue };
                for renderer in [MathML::new(), MathML::inline()] {
                    let r = renderer.render(&nodes).unwrap();
                    assert!(balanced(&r.data), "{tex}: {}", r.data);
                    assert!(r.width.is_finite() && r.height.is_finite() && r.depth.is_finite(), "{tex}");
                }
            }
        }
        for env in tables.environments.keys() {
            for tex in [
                format!("\\begin{{{env}}}a&b\\\\c&d\\tag{{x}}\\end{{{env}}}"),
                format!("\\begin{{{env}}}{{2}}a&b\\\\c\\end{{{env}}}"),
                format!("\\begin{{{env}}}a\\\\\\shoveright b\\\\c\\end{{{env}}}"),
            ] {
                if let Ok(nodes) = parser.parse(&tex) {
                    let r = MathML::new().render(&nodes).unwrap();
                    assert!(balanced(&r.data), "{tex}: {}", r.data);
                    assert!(r.width.is_finite() && r.height.is_finite(), "{tex}");
                }
            }
        }
    }

    #[test]
    fn ams_output() {
        let parser = Parser::new(&[crate::Package::Ams]);
        let ml = |tex: &str| MathML::new().render(&parser.parse(tex).unwrap()).unwrap().data;
        assert!(ml(r"\sideset{_1}{^2}\sum").contains("<mprescripts></mprescripts>"));
        assert!(ml(r"\cfrac[r]{1}{xxx}").contains("lspace="));
        let out = ml(r"\begin{align}a&=b\tag{A}\\c&=d\label{e}\end{align}\eqref{e}");
        assert!(out.contains("<mtext>(A)</mtext>") && out.contains("<mtext>(1)</mtext>"), "{out}");
        assert!(ml(r"x\tag*{T}").contains("<mtext>T</mtext>"));
        let out = ml(r"\begin{multline}a\\b\\c\end{multline}");
        assert!(out.contains("width:100%") && out.contains("text-align:left") && out.contains("text-align:right"), "{out}");
        assert_eq!(out.matches("<mtext>(1)</mtext>").count(), 1, "{out}");
    }

    #[test]
    fn token_size_is_ink_box() {
        let r = render("x");
        let g = glyph('𝑥');
        assert!(r.data.contains("<mi>𝑥</mi>"));
        assert!(close(r.width, g.advance + g.italic) && close(r.height, g.ascent) && close(r.depth, g.descent.max(0.0)), "{r:?} {g:?}");
        assert!(render(r"\mathrm{d}").data.contains("<mi mathvariant=\"normal\">d</mi>"));
    }

    #[test]
    fn fraction_size_follows_core() {
        let r = render(r"\frac12");
        let k = |c| STIX_TWO_MATH.constant(c);
        let (one, two) = (glyph('1'), glyph('2'));
        let (a, t) = (k(K::AxisHeight), k(K::FractionRuleThickness));
        let u = k(K::FractionNumeratorDisplayStyleShiftUp).max(a + t / 2.0 + k(K::FractionNumDisplayStyleGapMin) + one.descent);
        let v = k(K::FractionDenominatorDisplayStyleShiftDown).max(t / 2.0 + k(K::FractionDenomDisplayStyleGapMin) + two.ascent - a);
        assert!(close(r.width, one.advance.max(two.advance) + 2.0 * NULL_DELIMITER), "{r:?}");
        assert!(close(r.height, u + one.ascent), "{r:?}");
        assert!(close(r.depth, v + two.descent), "{r:?}");
    }

    #[test]
    fn spacing_between_atoms() {
        let ml = render("a+b=c").data;
        assert_eq!(ml.matches("<mspace width=\"0.2222em\">").count(), 2, "{ml}");
        assert_eq!(ml.matches("<mspace width=\"0.2778em\">").count(), 2, "{ml}");
        assert!(!render("-a").data.contains("0.2222em"));
        assert!(!render("x^{a+b}").data.contains("0.2222em"));
    }

    #[test]
    fn boxes() {
        assert!(render(r"\fbox{a}").data.contains("background:linear-gradient"));
        let ml = render(r"\makebox[2em][r]{a}").data;
        assert!(!ml.contains("background") && ml.contains("<mpadded width=\"2em\" lspace=\""), "{ml}");
        assert!(close(render(r"\makebox[2em]{a}").width, 2.0));
    }

    #[test]
    fn tables() {
        let ml = render(r"\begin{array}{c|l}\hline a&b\\\hline c&d\end{array}").data;
        assert!(ml.contains("text-align:left") && ml.contains("right/0.06em 100%") && ml.contains("bottom/100% 0.06em"), "{ml}");
        let ml = render(r"\pmatrix{1&2\\3&4}").data;
        assert!(ml.starts_with("<math") && ml.contains("<mrow><mo lspace=\"0\" rspace=\"0\" stretchy=\"true\" symmetric=\"true\""), "{ml}");
        let ml = render(r"\matrix{\hfill a & b\hfill\cr c&d}").data;
        assert!(ml.contains("text-align:right") && ml.contains("text-align:left"), "{ml}");
    }

    #[test]
    fn numbering_and_refs() {
        let ml = render(r"\ref{b}\begin{eqnarray}a\label{a}\\b\nonumber\\c\label{b}\end{eqnarray}").data;
        assert!(ml.contains("<mtext>2</mtext>") && ml.contains("id=\"mjx-eqn:b\"") && ml.contains("(1)") && !ml.contains("(3)"), "{ml}");
        let ml = render(r"\begin{equation}x\label{e}\end{equation}\ref{e}\ref{z}").data;
        assert!(ml.contains("<mtext id=\"mjx-eqn:e\">(1)</mtext>") && ml.contains("???"), "{ml}");
    }

    #[test]
    fn breaks_and_nonscript() {
        let ml = render(r"a\\b").data;
        assert_eq!(ml.matches("<mtr>").count(), 2, "{ml}");
        assert!(!render(r"x^{a\nonscript\;b}").data.contains("0.2778em"));
        assert!(render(r"a\nonscript\;b").data.contains("0.2778em"));
    }

    #[test]
    fn mml_token() {
        let ml = render(r#"\mmlToken{mi}[mathvariant="bold"]{x}\mmlToken{mo}{<}"#).data;
        assert!(ml.contains("<mi>𝐱</mi>") && ml.contains("<mo lspace=\"0\" rspace=\"0\">&lt;</mo>"), "{ml}");
    }

    #[test]
    fn stretched_fence_covers_content() {
        let plain = render(r"\frac{a}{b}");
        let fenced = render(r"\left(\frac{a}{b}\right)");
        assert!(fenced.height >= plain.height && fenced.depth >= plain.depth, "{plain:?} {fenced:?}");
        assert!(fenced.width > plain.width);
    }
}
