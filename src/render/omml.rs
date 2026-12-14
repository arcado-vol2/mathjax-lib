use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::slice::from_ref;

use super::common::*;
use super::{Render, RenderError, Rendered};
use crate::Formula;
use crate::node::{Align, AtomKind, FontStyle, Length, Line, MathStyle, Node, NodeKind, Table};

const TAG_GAP: f32 = 2.0;

/// Application the formula is inserted into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OmmlHost {
    Word,
    PowerPoint,
}

#[derive(Debug, Clone, Copy)]
struct Ctx {
    style: MathStyle,
    /// Relative to the formula, without the scaling the host applies itself.
    size: f32,
    /// Part of `size` that comes from style commands.
    style_scale: f32,
    /// How many times the host shrinks the content.
    host_level: u8,
    hidden: bool,
    /// Inside `m:eqArr`, where `&` and `#` are markup.
    array: bool,
    /// The node is the whole display equation, so `#` numbering works.
    native_number: bool,
}

impl Ctx {
    fn child(self, inc: u8) -> Self {
        let style = [MathStyle::Text, MathStyle::Script, MathStyle::ScriptScript][(depth_of(self.style) + inc).min(2) as usize];
        Self { style, host_level: (self.host_level + inc).min(2), ..self }
    }
}

/// Renders to Office Math Markup Language; constructs without an exact equivalent are approximated.
#[derive(Debug, Clone)]
pub struct OMML {
    host: OmmlHost,
    font_size: f32,
    display: bool,
    counter: Cell<u32>,
    labels: RefCell<HashMap<String, String>>,
}

impl OMML {
    /// Display formula, `font_size` is in points.
    pub fn new(host: OmmlHost, font_size: f32) -> Self {
        Self { host, font_size, display: true, counter: Cell::new(0), labels: RefCell::new(HashMap::new()) }
    }

    /// Inline formula, `font_size` is in points.
    pub fn inline(host: OmmlHost, font_size: f32) -> Self {
        Self { display: false, ..Self::new(host, font_size) }
    }

    fn run_props(&self, bold: bool, italic: bool, ctx: Ctx) -> String {
        let pt = self.font_size * ctx.size;
        match self.host {
            OmmlHost::Word => format!(
                "<w:rPr><w:rFonts w:ascii=\"Cambria Math\" w:hAnsi=\"Cambria Math\"/>{}{}<w:sz w:val=\"{2}\"/><w:szCs w:val=\"{2}\"/></w:rPr>",
                if bold { "<w:b/>" } else { "" },
                if italic { "<w:i/>" } else { "" },
                ((pt * 2.0).round() as u32).clamp(2, 3276)
            ),
            OmmlHost::PowerPoint => format!(
                "<a:rPr lang=\"en-US\" sz=\"{}\" b=\"{}\" i=\"{}\">{}<a:latin typeface=\"Cambria Math\"/></a:rPr>",
                ((pt * 100.0).round() as u32).clamp(100, 400_000),
                bold as u8,
                italic as u8,
                if ctx.hidden { "<a:noFill/>" } else { "" }
            ),
        }
    }

    fn ctrl(&self, ctx: Ctx) -> String {
        format!("<m:ctrlPr>{}</m:ctrlPr>", self.run_props(false, true, ctx))
    }

    fn run(&self, text: &str, font: FontStyle, text_mode: bool, ctx: Ctx) -> String {
        let text: String = text.chars().filter(|&c| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}')).collect();
        if text.is_empty() {
            return text;
        }
        let (script, style) = match font {
            FontStyle::Normal | FontStyle::OldStyle => ("", "p"),
            FontStyle::Bold => ("", "b"),
            FontStyle::Italic | FontStyle::MathItalic => ("", "i"),
            FontStyle::BoldItalic => ("", "bi"),
            FontStyle::DoubleStruck => ("double-struck", "p"),
            FontStyle::Fraktur => ("fraktur", "p"),
            FontStyle::BoldFraktur => ("fraktur", "b"),
            FontStyle::Script | FontStyle::Calligraphic => ("script", "p"),
            FontStyle::BoldScript | FontStyle::BoldCalligraphic => ("script", "b"),
            FontStyle::SansSerif => ("sans-serif", "p"),
            FontStyle::BoldSansSerif => ("sans-serif", "b"),
            FontStyle::SansSerifItalic => ("sans-serif", "i"),
            FontStyle::SansSerifBoldItalic => ("sans-serif", "bi"),
            FontStyle::Monospace => ("monospace", "p"),
        };
        let literal = if ctx.array && text.contains(['&', '#']) { "<m:lit/>" } else { "" };
        let props = match script {
            "" if text_mode => "<m:nor/>".to_string(),
            "" => format!("<m:sty m:val=\"{style}\"/>"),
            _ => format!("<m:scr m:val=\"{script}\"/><m:sty m:val=\"{style}\"/>"),
        };
        format!(
            "<m:r><m:rPr>{literal}{props}</m:rPr>{}<m:t xml:space=\"preserve\">{}</m:t></m:r>",
            self.run_props(style.starts_with('b'), style.ends_with('i'), ctx),
            escape_to_ml(&text)
        )
    }

    fn math(&self, text: &str, font: FontStyle, ctx: Ctx) -> String {
        self.run(text, font, false, ctx)
    }

    fn text(&self, text: &str, font: FontStyle, ctx: Ctx) -> String {
        self.run(&text.replace(' ', "\u{a0}"), font, true, ctx)
    }

    /// `&` or `#` with its special meaning in `m:eqArr`.
    fn markup(&self, c: &str, ctx: Ctx) -> String {
        self.math(c, FontStyle::Normal, Ctx { array: false, ..ctx })
    }

    fn spaces(&self, width: f32, ctx: Ctx) -> String {
        const SPACES: [(f32, char); 7] = [
            (1.0, '\u{2003}'),
            (0.5, '\u{2002}'),
            (1.0 / 3.0, '\u{2004}'),
            (0.25, '\u{2005}'),
            (4.0 / 18.0, '\u{205F}'),
            (1.0 / 6.0, '\u{2006}'),
            (1.0 / 18.0, '\u{200A}'),
        ];
        let mut rest = width.min(100.0);
        let mut text = String::new();
        for (w, c) in SPACES {
            while rest >= w - 0.02 {
                text.push(c);
                rest -= w;
            }
        }
        self.math(&text, FontStyle::Normal, ctx)
    }

    /// Word shows a dotted placeholder for an empty argument.
    fn filled(&self, content: String, ctx: Ctx) -> String {
        if content.is_empty() { self.math("\u{200B}", FontStyle::Normal, ctx) } else { content }
    }

    fn arg(&self, node: &Node, ctx: Ctx) -> Result<String, RenderError> {
        Ok(self.filled(self.list(from_ref(node), ctx)?, ctx))
    }

    fn opt_arg(&self, node: Option<&Node>, ctx: Ctx) -> Result<String, RenderError> {
        node.map_or_else(|| Ok(self.filled(String::new(), ctx)), |n| self.arg(n, ctx))
    }

    fn delimited(&self, open: Option<&str>, sep: &str, close: Option<&str>, parts: Vec<String>, ctx: Ctx) -> String {
        let parts: String = parts.into_iter().map(|p| format!("<m:e>{}</m:e>", self.filled(p, ctx))).collect();
        format!(
            "<m:d><m:dPr><m:begChr m:val=\"{}\"/><m:sepChr m:val=\"{}\"/><m:endChr m:val=\"{}\"/>{}</m:dPr>{parts}</m:d>",
            escape_to_ml(open.unwrap_or("")),
            escape_to_ml(sep),
            escape_to_ml(close.unwrap_or("")),
            self.ctrl(ctx)
        )
    }

    fn bar(&self, pos: &str, content: String, ctx: Ctx) -> String {
        format!("<m:bar><m:barPr><m:pos m:val=\"{pos}\"/>{}</m:barPr><m:e>{}</m:e></m:bar>", self.ctrl(ctx), self.filled(content, ctx))
    }

    fn border_box(&self, props: &str, content: String, ctx: Ctx) -> String {
        format!("<m:borderBox><m:borderBoxPr>{props}{}</m:borderBoxPr><m:e>{}</m:e></m:borderBox>", self.ctrl(ctx), self.filled(content, ctx))
    }

    /// `zero` drops the width, the height and the depth.
    fn phantom(&self, content: String, show: bool, zero: [bool; 3], ctx: Ctx) -> String {
        let mut props = format!("<m:show m:val=\"{}\"/>", show as u8);
        for (zero, name) in zero.into_iter().zip(["Wid", "Asc", "Desc"]) {
            if zero {
                props += &format!("<m:zero{name} m:val=\"1\"/>");
            }
        }
        format!("<m:phant><m:phantPr>{props}{}</m:phantPr><m:e>{}</m:e></m:phant>", self.ctrl(ctx), self.filled(content, ctx))
    }

    fn eq_array(&self, rows: Vec<String>, base: &str, native_number: bool, ctx: Ctx) -> String {
        let dist = if native_number { "<m:maxDist m:val=\"1\"/>" } else { "" };
        let rows: String = rows.into_iter().map(|r| format!("<m:e>{}</m:e>", self.filled(r, ctx))).collect();
        format!("<m:eqArr><m:eqArrPr><m:baseJc m:val=\"{base}\"/>{dist}{}</m:eqArrPr>{rows}</m:eqArr>", self.ctrl(ctx))
    }

    fn number(&self, number: &(String, bool), native: bool, ctx: Ctx) -> String {
        let before = if native { self.markup("#", ctx) } else { self.spaces(TAG_GAP, ctx) };
        before + &self.text(&number_text(number), FontStyle::Normal, ctx)
    }

    fn next_number(&self) -> u32 {
        self.counter.set(self.counter.get() + 1);
        self.counter.get()
    }

    fn lines(&self, lines: &[&[Node]], align: Align, shifts: [Option<Length>; 3], ctx: Ctx) -> Result<String, RenderError> {
        let inner = Ctx { array: true, native_number: false, ..ctx };
        let mut rows = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let shift = match i {
                0 => shifts[0],
                i if i + 1 == lines.len() => shifts[2].or(shifts[1]),
                _ => shifts[1],
            };
            let row = self.spaces(shift.map_or(0.0, |s| len(&s, ctx.size)), inner) + &self.list(line, inner)?;
            rows.push(match align {
                Align::Left => self.markup("&", inner) + &row,
                Align::Right => row + &self.markup("&", inner),
                _ => row,
            });
        }
        Ok(self.eq_array(rows, "center", false, ctx))
    }

    /// Renders a row; `m:nary` and `m:func` contain their operand and stay open until its end.
    fn list(&self, nodes: &[Node], ctx: Ctx) -> Result<String, RenderError> {
        use AtomKind::*;
        let classes = atom_classes(nodes);
        let operand_end = |start: usize, limit: usize, function: bool| {
            let (mut depth, mut unclosed) = (0, None);
            for i in start..limit {
                let stop = match classes[i] {
                    Some(Binary | Relation | Punct) => true,
                    Some(Close) => depth == 0,
                    Some(Operator) => function && i > start,
                    _ => matches!(&nodes[i].kind, NodeKind::Space { width, .. } if len(width, ctx.size) >= 1.0),
                };
                if stop && depth == 0 {
                    return i;
                }
                if stop {
                    unclosed = unclosed.or(Some(i));
                }
                match classes[i] {
                    Some(Open) => depth += 1,
                    Some(Close) => depth -= 1,
                    _ => continue,
                }
                if depth == 0 {
                    unclosed = None;
                    if function {
                        return i + 1;
                    }
                }
            }
            unclosed.unwrap_or(limit)
        };
        let mut out = String::new();
        let mut open: Vec<(usize, usize, &str)> = Vec::new();
        let mut skip = false;
        for i in 0..=nodes.len() {
            while let Some((_, start, close)) = open.pop_if(|o| o.0 == i) {
                if out.len() == start {
                    out += &self.filled(String::new(), ctx);
                }
                out += close;
            }
            let Some(node) = nodes.get(i) else { break };
            if matches!(node.kind, NodeKind::Nonscript) {
                skip = true;
                continue;
            }
            if std::mem::take(&mut skip) && matches!(node.kind, NodeKind::Space { .. }) && is_script(ctx.style) {
                continue;
            }
            let limit = open.last().map_or(nodes.len(), |o| o.0);
            let (base, sub, sup, limits) = match &node.kind {
                NodeKind::Script { base, sub, sup } => (&**base, sub.as_deref(), sup.as_deref(), false),
                NodeKind::UnderOver { base, under, over, scripts: true } => {
                    (&**base, under.as_deref(), over.as_deref(), ctx.style == MathStyle::Display || !is_movable(base))
                }
                _ => (node, None, None, false),
            };
            match &base.kind {
                NodeKind::Operator { content, large, .. } if content.chars().count() == 1 && (*large || op_def(content).is_some_and(|d| d.largeop)) => {
                    write!(
                        out,
                        "<m:nary><m:naryPr><m:chr m:val=\"{}\"/><m:limLoc m:val=\"{}\"/><m:subHide m:val=\"{}\"/><m:supHide m:val=\"{}\"/>{}</m:naryPr><m:sub>{}</m:sub><m:sup>{}</m:sup><m:e>",
                        escape_to_ml(content),
                        if limits { "undOvr" } else { "subSup" },
                        sub.is_none() as u8,
                        sup.is_none() as u8,
                        self.ctrl(ctx),
                        self.opt_arg(sub, ctx.child(1))?,
                        self.opt_arg(sup, ctx.child(1))?
                    )?;
                    open.push((operand_end(i + 1, limit, false), out.len(), "</m:e></m:nary>"));
                }
                _ => {
                    let content = self.node(node, ctx)?;
                    let end = if node.atom == Some(Operator) { operand_end(i + 1, limit, true) } else { i + 1 };
                    if end == i + 1 {
                        out += &content;
                    } else {
                        write!(out, "<m:func><m:funcPr>{}</m:funcPr><m:fName>{}</m:fName><m:e>", self.ctrl(ctx), self.filled(content, ctx))?;
                        open.push((end, out.len(), "</m:e></m:func>"));
                    }
                }
            }
        }
        Ok(out)
    }

    fn node(&self, node: &Node, ctx: Ctx) -> Result<String, RenderError> {
        let native = ctx.native_number;
        let ctx = Ctx { native_number: false, ..ctx };
        let restyle = |style: MathStyle| {
            // Script scales of Cambria Math, which Office applies.
            let scale = |level: u8| [1.0, 0.73, 0.6][level as usize];
            let style_scale = scale(depth_of(style)) / scale(ctx.host_level);
            Ctx { style, size: ctx.size / ctx.style_scale * style_scale, style_scale, ..ctx }
        };
        let out = match &node.kind {
            NodeKind::Row(body) | NodeKind::Op { body, .. } => self.list(body, ctx)?,
            NodeKind::Identifier { content, font } | NodeKind::Number { content, font } | NodeKind::Operator { content, font, .. } => {
                self.math(content, *font, ctx)
            }
            NodeKind::Text { content, font } => self.text(content, *font, ctx),
            NodeKind::Space { width, .. } => self.spaces(len(width, ctx.size), ctx),
            NodeKind::Frac { numerator, denominator, thickness, open, close, .. } => {
                // Office keeps the size of nested fractions in display formulas.
                let inner = ctx.child((ctx.style != MathStyle::Display) as u8);
                let inner = if self.display { Ctx { host_level: ctx.host_level, ..inner } } else { inner };
                let frac = format!(
                    "<m:f><m:fPr><m:type m:val=\"{}\"/>{}</m:fPr><m:num>{}</m:num><m:den>{}</m:den></m:f>",
                    if thickness.is_none_or(|t| t.value > 0.0) { "bar" } else { "noBar" },
                    self.ctrl(ctx),
                    self.arg(numerator, inner)?,
                    self.arg(denominator, inner)?
                );
                if open.is_some() || close.is_some() { self.delimited(open.as_deref(), "", close.as_deref(), vec![frac], ctx) } else { frac }
            }
            NodeKind::Root { radicand, index, .. } => format!(
                "<m:rad><m:radPr><m:degHide m:val=\"{}\"/>{}</m:radPr><m:deg>{}</m:deg><m:e>{}</m:e></m:rad>",
                index.is_none() as u8,
                self.ctrl(ctx),
                self.opt_arg(index.as_deref(), ctx.child(2))?,
                self.arg(radicand, ctx)?
            ),
            NodeKind::Script { base, sub, sup } => self.scripts(self.node(base, ctx)?, sub.as_deref(), sup.as_deref(), ctx)?,
            NodeKind::Multiscripts { base, pre_sub, pre_sup, post_sub, post_sup } => format!(
                "<m:sPre><m:sPrePr>{}</m:sPrePr><m:sub>{}</m:sub><m:sup>{}</m:sup><m:e>{}</m:e></m:sPre>",
                self.ctrl(ctx),
                self.opt_arg(pre_sub.as_deref(), ctx.child(1))?,
                self.opt_arg(pre_sup.as_deref(), ctx.child(1))?,
                self.scripts(self.arg(base, ctx)?, post_sub.as_deref(), post_sup.as_deref(), ctx)?
            ),
            NodeKind::UnderOver { base, under, over, .. } if ctx.style != MathStyle::Display && is_movable(base) => {
                self.scripts(self.node(base, ctx)?, under.as_deref(), over.as_deref(), ctx)?
            }
            NodeKind::UnderOver { base, under, over, .. } => {
                let stretchy = |node: &Node| match &node.kind {
                    NodeKind::Operator { content, stretchy: true, .. } => Some(content.clone()),
                    _ => None,
                };
                let group = |chr: &str, pos: &str, baseline: &str, content: String| {
                    format!(
                        "<m:groupChr><m:groupChrPr><m:chr m:val=\"{}\"/><m:pos m:val=\"{pos}\"/><m:vertJc m:val=\"{baseline}\"/>{}</m:groupChrPr><m:e>{content}</m:e></m:groupChr>",
                        escape_to_ml(chr),
                        self.ctrl(ctx)
                    )
                };
                let (mut under, mut over) = (under.as_deref(), over.as_deref());
                let mut out = match stretchy(base) {
                    Some(arrow) if over.is_some() => group(&arrow, "bot", "bot", self.opt_arg(over.take(), ctx.child(1))?),
                    Some(arrow) if under.is_some() => group(&arrow, "top", "top", self.opt_arg(under.take(), ctx.child(1))?),
                    _ => self.filled(self.node(base, ctx)?, ctx),
                };
                for (mark, pos, baseline, tag) in [(over, "top", "bot", "limUpp"), (under, "bot", "top", "limLow")] {
                    let Some(mark) = mark else { continue };
                    out = match stretchy(mark).as_deref() {
                        Some("\u{2015}") => self.bar(pos, out, ctx),
                        Some(chr) => group(chr, pos, baseline, out),
                        None => format!("<m:{tag}><m:{tag}Pr>{}</m:{tag}Pr><m:e>{out}</m:e><m:lim>{}</m:lim></m:{tag}>", self.ctrl(ctx), self.arg(mark, ctx.child(1))?),
                    };
                }
                out
            }
            NodeKind::Accent { base, accent, .. } => {
                let mark = match accent.as_ref() {
                    "`" => "\u{300}",
                    "\u{B4}" => "\u{301}",
                    "^" => "\u{302}",
                    "~" => "\u{303}",
                    "\u{AF}" => "\u{305}",
                    "\u{2D8}" => "\u{306}",
                    "\u{2D9}" => "\u{307}",
                    "\u{A8}" => "\u{308}",
                    "\u{2DA}" => "\u{30A}",
                    "\u{2C7}" => "\u{30C}",
                    "\u{2192}" => "\u{20D7}",
                    other => other,
                };
                format!("<m:acc><m:accPr><m:chr m:val=\"{}\"/>{}</m:accPr><m:e>{}</m:e></m:acc>", escape_to_ml(mark), self.ctrl(ctx), self.arg(base, ctx)?)
            }
            NodeKind::Fenced { open, close, body } => {
                let middle = |n: &Node| match &n.kind {
                    NodeKind::Operator { content, stretchy: true, .. } if n.atom == Some(AtomKind::Relation) => Some(content.clone()),
                    _ => None,
                };
                let mut seps: Vec<_> = body.iter().filter_map(middle).collect();
                let mut parts = body.split(|n| middle(n).is_some()).map(|part| self.list(part, ctx)).collect::<Result<Vec<_>, _>>()?;
                // `m:d` has a single separator, so a tail with another one is nested.
                while let Some(sep) = seps.last().cloned() {
                    let count = seps.iter().rev().take_while(|s| **s == sep).count();
                    if count == seps.len() {
                        break;
                    }
                    let tail = parts.split_off(parts.len() - count - 1);
                    seps.truncate(seps.len() - count);
                    parts.push(self.delimited(None, &sep, None, tail, ctx));
                }
                self.delimited(open.as_deref(), seps.first().map_or("", |s| s), close.as_deref(), parts, ctx)
            }
            NodeKind::BigDelimiter { content: None, .. } => String::new(),
            // PowerPoint shows the content of `m:phant`.
            NodeKind::BigDelimiter { content: Some(content), size } if self.host == OmmlHost::PowerPoint => {
                self.math(content, FontStyle::Normal, Ctx { size: ctx.size * size, ..ctx })
            }
            NodeKind::BigDelimiter { content: Some(content), size } => {
                // Font size that makes the delimiter around the bar `size` tall.
                let bar = self.math("|", FontStyle::Normal, Ctx { size: ctx.size * (size + 0.5) / 1.5, ..ctx });
                let strut = vec![self.phantom(bar, false, [true, false, false], ctx)];
                if node.atom == Some(AtomKind::Close) {
                    self.delimited(None, "", Some(content), strut, ctx)
                } else {
                    self.delimited(Some(content), "", None, strut, ctx)
                }
            }
            NodeKind::Not(body) if self.host == OmmlHost::Word => {
                let hidden: String = ["Top", "Bot", "Left", "Right"].iter().map(|side| format!("<m:hide{side} m:val=\"1\"/>")).collect();
                self.border_box(&format!("{hidden}<m:strikeBLTR m:val=\"1\"/>"), self.arg(body, ctx)?, ctx)
            }
            NodeKind::Not(body) => {
                // PowerPoint has no strike, so the slash goes over the first character.
                fn strike(node: &mut Node) -> bool {
                    match &mut node.kind {
                        NodeKind::Row(body) => body.first_mut().is_some_and(strike),
                        NodeKind::Identifier { content, .. } | NodeKind::Number { content, .. } | NodeKind::Operator { content, .. } if !content.is_empty() => {
                            let end = content.chars().next().map_or(0, char::len_utf8);
                            content.to_mut().insert(end, '\u{338}');
                            true
                        }
                        _ => false,
                    }
                }
                let mut body = body.clone();
                let slash = if strike(&mut body) { String::new() } else { self.math("\u{29F8}", FontStyle::Normal, ctx) };
                slash + &self.list(from_ref(&*body), ctx)?
            }
            NodeKind::Style { style, body } => self.list(body, restyle(*style))?,
            NodeKind::Size { scale, body } => self.list(body, Ctx { size: ctx.size * scale, ..ctx })?,
            NodeKind::Choice(body) => {
                let i = match ctx.style {
                    MathStyle::Display => 0,
                    MathStyle::Text => 1,
                    MathStyle::Script => 2,
                    MathStyle::ScriptScript => 3,
                };
                self.list(from_ref(&body[i]), ctx)?
            }
            NodeKind::Phantom { keep_width: false, keep_height: true, .. } if self.host == OmmlHost::PowerPoint => String::new(),
            NodeKind::Phantom { body, .. } if self.host == OmmlHost::PowerPoint => self.list(from_ref(&**body), Ctx { hidden: true, ..ctx })?,
            NodeKind::Phantom { body, keep_width, keep_height } => {
                let flat = *keep_width && !keep_height;
                self.phantom(self.arg(body, ctx)?, false, [!keep_width && *keep_height, flat, flat], ctx)
            }
            NodeKind::Smash { body, height, depth } => {
                let both = height == depth;
                self.phantom(self.arg(body, ctx)?, true, [false, both || *height, both || *depth], ctx)
            }
            NodeKind::Lap { body, .. } => self.phantom(self.arg(body, ctx)?, true, [true, false, false], ctx),
            NodeKind::Shift { body, .. } => self.list(from_ref(&**body), ctx)?,
            NodeKind::Rule { width, blank: true, .. } => self.spaces(len(width, ctx.size), ctx),
            NodeKind::Rule { width, height, depth, .. } => {
                let (width, height) = (len(width, ctx.size), len(height, ctx.size) + len(depth, ctx.size));
                if width <= 0.0 || height <= 0.0 {
                    return Ok(String::new());
                }
                let size = height.max(1.0 / (self.font_size * ctx.size));
                let blocks = width / (0.6 * size);
                let text = if blocks < 1.0 {
                    // U+2588..U+258F are left blocks from 8/8 to 1/8 wide.
                    char::from_u32(0x2590 - ((blocks * 8.0).round() as u32).clamp(1, 8)).map_or(String::new(), String::from)
                } else {
                    "\u{2588}".repeat((blocks.round() as usize).min(500))
                };
                self.text(&text, FontStyle::Normal, Ctx { size: ctx.size * size, ..ctx })
            }
            NodeKind::Boxed { body, frame, .. } => {
                let content = self.list(body, ctx)?;
                if *frame { self.border_box("", content, ctx) } else { content }
            }
            NodeKind::Table(table) => self.table(table, native, ctx)?,
            NodeKind::Equation { body, numbered, display } => {
                let number = marks(body).number(*numbered, || self.next_number());
                let native = native && number.is_some();
                let ctx = restyle(if *display { MathStyle::Display } else { MathStyle::Text });
                let inner = Ctx { array: ctx.array || native, ..ctx };
                let lines = split_lines(body);
                let mut content = if lines.len() > 1 { self.lines(&lines, Align::Center, [None; 3], inner)? } else { self.list(body, inner)? };
                if let Some(number) = number {
                    content += &self.number(&number, native, inner);
                }
                if native { self.eq_array(vec![content], "center", true, ctx) } else { content }
            }
            NodeKind::IndentAlign { body, first, shift, last, align } => {
                let lines = split_lines(body);
                if lines.len() > 1 {
                    self.lines(&lines, align.first().copied().unwrap_or(Align::Center), [*first, *shift, *last], ctx)?
                } else {
                    self.spaces(first.map_or(0.0, |f| len(&f, ctx.size)), ctx) + &self.list(body, ctx)?
                }
            }
            NodeKind::HLine(_) | NodeKind::HFill | NodeKind::Break(_) | NodeKind::BreakAlign { .. } | NodeKind::Nonscript | NodeKind::Label(_) | NodeKind::NoTag
            | NodeKind::Tag { .. } | NodeKind::Shove(_) => String::new(),
            NodeKind::Ref { label, eq } => {
                let text = match (self.labels.borrow().get(label), eq) {
                    (Some(n), true) => format!("({n})"),
                    (Some(n), false) => n.to_string(),
                    (None, _) => "???".to_string(),
                };
                self.text(&text, FontStyle::Normal, ctx)
            }
            NodeKind::Token { tag, attrs, text } => {
                let space = |name: &str| {
                    let width = attrs.iter().find(|(k, _)| k == name).and_then(|(_, v)| Length::parse(v)).map_or(0.0, |l| len(&l, ctx.size));
                    self.spaces(width, ctx)
                };
                let default = if tag == "mi" && text.chars().count() == 1 { FontStyle::Italic } else { FontStyle::Normal };
                let font = token_font(attrs).unwrap_or(default);
                match tag.as_str() {
                    "mglyph" => return Err(RenderError::Unsupported("mglyph".into())),
                    "mspace" => space("width"),
                    "ms" => self.text(&format!("\"{text}\""), font, ctx),
                    "mtext" => self.text(text, font, ctx),
                    "mo" => space("lspace") + &self.math(text, font, ctx) + &space("rspace"),
                    _ => self.math(text, font, ctx),
                }
            }
        };
        let operator = matches!(node.atom, Some(AtomKind::Binary | AtomKind::Relation)) && matches!(node.kind, NodeKind::Row(_) | NodeKind::UnderOver { .. });
        if !operator || out.is_empty() {
            return Ok(out);
        }
        Ok(match self.host {
            OmmlHost::Word => format!("<m:box><m:boxPr><m:opEmu m:val=\"1\"/>{}</m:boxPr><m:e>{out}</m:e></m:box>", self.ctrl(ctx)),
            // PowerPoint ignores `m:opEmu`.
            OmmlHost::PowerPoint if is_script(ctx.style) => out,
            OmmlHost::PowerPoint => {
                let space = self.spaces(if node.atom == Some(AtomKind::Binary) { 4.0 } else { 5.0 } / 18.0, ctx);
                format!("{space}{out}{space}")
            }
        })
    }

    fn scripts(&self, base: String, sub: Option<&Node>, sup: Option<&Node>, ctx: Ctx) -> Result<String, RenderError> {
        let tag = match (sub, sup) {
            (Some(_), Some(_)) => "sSubSup",
            (Some(_), None) => "sSub",
            (None, Some(_)) => "sSup",
            (None, None) => return Ok(base),
        };
        let mut out = format!("<m:{tag}><m:{tag}Pr>{}</m:{tag}Pr><m:e>{}</m:e>", self.ctrl(ctx), self.filled(base, ctx));
        for (script, name) in [(sub, "sub"), (sup, "sup")] {
            if let Some(script) = script {
                write!(out, "<m:{name}>{}</m:{name}>", self.arg(script, ctx.child(1))?)?;
            }
        }
        write!(out, "</m:{tag}>")?;
        Ok(out)
    }

    fn table(&self, table: &Table, native: bool, ctx: Ctx) -> Result<String, RenderError> {
        let ncols = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if ncols == 0 {
            return Ok(String::new());
        }
        let has = |line: Option<&Line>| line.is_some_and(|l| *l != Line::None);
        let last_row = table.rows.len() - 1;
        let [top, right, bottom, left] = table.frame.map(|l| l != Line::None);
        let bottom = bottom || has(table.row_lines.get(last_row));
        let framed = top || right || bottom || left;
        let lined = framed || table.column_lines.iter().chain(&table.row_lines).any(|l| has(Some(l)));
        let align = |c: usize| table.columns.get(c).map_or(Align::Center, |col| col.align);
        let base = match table.valign {
            Some(Align::Top) => "top",
            Some(Align::Bottom) => "bottom",
            _ => "center",
        };

        // Columns without the empty fillers of `flalign`.
        let used: Vec<usize> = (0..ncols)
            .filter(|&c| align(c) != Align::Center || table.rows.iter().any(|r| r.get(c).is_some_and(|n| !matches!(&n.kind, NodeKind::Row(v) if v.is_empty()))))
            .collect();
        let repeats = |pattern: &[Align]| used.iter().zip(pattern.iter().cycle()).all(|(&c, a)| align(c) == *a);
        let pairs = repeats(&[Align::Right, Align::Left]);
        let equations = table.display && !lined && (used.len() <= 1 || pairs || repeats(&[Align::Right, Align::Center, Align::Left]));

        // PowerPoint centers all matrix columns, `m:eqArr` can align them left and right.
        let aligned = self.host == OmmlHost::PowerPoint && !equations && !lined && (0..ncols).all(|c| align(c) != Align::Center);

        let native = native && equations;
        let inner = Ctx { style: if table.display { MathStyle::Display } else { MathStyle::Text }, array: ctx.array || equations || aligned, ..ctx };
        let mut rows = Vec::new();
        for (row, m) in table.rows.iter().zip(table_marks(table)) {
            let number = m.number(table.numbered, || self.next_number());
            rows.push((row.iter().map(|cell| self.list(from_ref(cell), inner)).collect::<Result<Vec<_>, _>>()?, number));
        }
        let tagged = rows.iter().any(|r| r.1.is_some());

        let gap = table.column_spacing.first().map_or(0.0, |l| len(l, ctx.size));
        let mut parts = Vec::new();
        if equations {
            let rows = rows.into_iter().map(|(cells, number)| {
                let mut out = String::new();
                for (i, &c) in used.iter().enumerate() {
                    if i > 0 && (pairs || i % 3 != 2) {
                        out += &self.markup("&", inner);
                    }
                    out += cells.get(c).map_or("", |s| s);
                }
                out + &number.map_or(String::new(), |n| self.number(&n, native, inner))
            });
            parts.push(self.eq_array(rows.collect(), base, native && tagged, ctx));
        } else if aligned {
            let rows = rows.into_iter().map(|(cells, number)| {
                let mut out = String::new();
                for c in 0..ncols {
                    if c > 0 {
                        out += &(self.markup("&", inner) + &self.spaces(gap, inner));
                    }
                    let (cell, point) = (cells.get(c).map_or("", |s| s), self.markup("&", inner));
                    out += &if align(c) == Align::Right { format!("{cell}{point}") } else { format!("{point}{cell}") };
                }
                out + &number.map_or(String::new(), |n| self.number(&n, false, inner))
            });
            parts.push(self.eq_array(rows.collect(), base, false, ctx));
        } else {
            let gap = gap * ctx.size * self.font_size * 20.0;
            let mut start = 0;
            for end in 1..=ncols {
                if end < ncols && !has(table.column_lines.get(end - 1)) {
                    continue;
                }
                let numbers = tagged && end == ncols;
                let mut out = format!(
                    "<m:m><m:mPr><m:baseJc m:val=\"{base}\"/><m:plcHide m:val=\"1\"/><m:cGpRule m:val=\"3\"/><m:cGp m:val=\"{}\"/><m:mcs>",
                    (gap.round() as u32).min(31680)
                );
                for a in (start..end).map(align).chain(numbers.then_some(Align::Left)) {
                    let jc = match a {
                        Align::Center => "center",
                        Align::Right => "right",
                        _ => "left",
                    };
                    write!(out, "<m:mc><m:mcPr><m:count m:val=\"1\"/><m:mcJc m:val=\"{jc}\"/></m:mcPr></m:mc>")?;
                }
                write!(out, "</m:mcs>{}</m:mPr>", self.ctrl(ctx))?;
                for (r, (cells, number)) in rows.iter().enumerate() {
                    out += "<m:mr>";
                    for c in start..end {
                        let mut cell = cells.get(c).cloned().unwrap_or_default();
                        if r < last_row && has(table.row_lines.get(r)) {
                            cell = self.bar("bot", cell, inner);
                        }
                        write!(out, "<m:e>{}</m:e>", self.filled(cell, inner))?;
                    }
                    if numbers {
                        let number = number.as_ref().map_or(String::new(), |n| self.text(&number_text(n), FontStyle::Normal, inner));
                        write!(out, "<m:e>{}</m:e>", self.filled(number, inner))?;
                    }
                    out += "</m:mr>";
                }
                out += "</m:m>";
                parts.push(out);
                start = end;
            }
        }
        if framed {
            let full = top && right && bottom && left;
            let side = |shown: bool| (shown && !full).then_some("|");
            let mut content = if parts.len() > 1 || !full && (left || right) { self.delimited(side(left), "|", side(right), parts, ctx) } else { parts.concat() };
            if full {
                content = self.border_box("", content, ctx);
            } else {
                for (shown, pos) in [(top, "top"), (bottom, "bot")] {
                    if shown {
                        content = self.bar(pos, content, ctx);
                    }
                }
            }
            parts = vec![content];
        }
        Ok(if parts.len() > 1 || table.open.is_some() || table.close.is_some() {
            self.delimited(table.open.as_deref(), "|", table.close.as_deref(), parts, ctx)
        } else {
            parts.concat()
        })
    }
}

impl Render for OMML {
    type Output = String;

    fn render(&self, formula: &Formula) -> Result<Rendered<Self::Output>, RenderError> {
        const MATH: &str = "xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"";
        let tagged = [Node::new(NodeKind::Equation { body: formula.0.clone(), numbered: false, display: self.display })];
        let nodes = if marks(&formula.0).tag.is_some() { &tagged[..] } else { formula.0.as_slice() };
        self.counter.set(0);
        let mut labels = HashMap::new();
        collect_labels(nodes, &mut 0, &mut labels);
        *self.labels.borrow_mut() = labels;
        let ctx = Ctx {
            style: if self.display { MathStyle::Display } else { MathStyle::Text },
            size: 1.0,
            style_scale: 1.0,
            host_level: 0,
            hidden: false,
            array: false,
            native_number: self.display && self.host == OmmlHost::Word && nodes.len() == 1,
        };
        let lines = split_lines(nodes);
        let content = if lines.len() > 1 { self.lines(&lines, Align::Center, [None; 3], ctx)? } else { self.list(nodes, ctx)? };
        let math = format!("<m:oMath>{}</m:oMath>", self.filled(content, ctx));
        let math = if self.display { format!("<m:oMathPara>{math}</m:oMathPara>") } else { math };
        let data = match self.host {
            OmmlHost::Word => math.replacen('>', &format!(" {MATH} xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">"), 1),
            OmmlHost::PowerPoint => format!(
                "<a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" {MATH} xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{math}</a14:m>"
            ),
        };
        Ok(Rendered { data, size: None, missing: Vec::new() })
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{Package, Parser};

    fn try_render(renderer: &OMML, tex: &str) -> Result<String, RenderError> {
        let formula = Parser::new(&[Package::Ams]).parse(tex).unwrap_or_else(|e| panic!("{tex}: {e}"));
        renderer.render(&formula).map(|r| r.data)
    }

    fn word(tex: &str) -> String {
        try_render(&OMML::new(OmmlHost::Word, 11.0), tex).unwrap()
    }

    /// Output without run and control properties.
    fn plain(tex: &str) -> String {
        let mut out = word(tex);
        for tag in ["w:rPr", "m:rPr", "m:ctrlPr"] {
            let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
            while let Some(start) = out.find(&open) {
                let end = start + out[start..].find(&close).unwrap() + close.len();
                out.replace_range(start..end, "");
            }
        }
        out.replace(" xml:space=\"preserve\"", "").replace("<m:r><m:t>", "[").replace("</m:t></m:r>", "]")
    }

    /// Checks nesting, the order of property elements and that no argument is empty.
    fn check(ml: &str) {
        const ORDER: [(&str, &[&str]); 18] = [
            ("m:rPr", &["m:lit", "m:nor", "m:scr", "m:sty"]),
            ("w:rPr", &["w:rFonts", "w:b", "w:i", "w:sz", "w:szCs"]),
            ("m:fPr", &["m:type", "m:ctrlPr"]),
            ("m:f", &["m:fPr", "m:num", "m:den"]),
            ("m:radPr", &["m:degHide", "m:ctrlPr"]),
            ("m:rad", &["m:radPr", "m:deg", "m:e"]),
            ("m:naryPr", &["m:chr", "m:limLoc", "m:grow", "m:subHide", "m:supHide", "m:ctrlPr"]),
            ("m:nary", &["m:naryPr", "m:sub", "m:sup", "m:e"]),
            ("m:dPr", &["m:begChr", "m:sepChr", "m:endChr", "m:grow", "m:shp", "m:ctrlPr"]),
            ("m:mPr", &["m:baseJc", "m:plcHide", "m:rSpRule", "m:cGpRule", "m:rSp", "m:cSp", "m:cGp", "m:mcs", "m:ctrlPr"]),
            ("m:eqArrPr", &["m:baseJc", "m:maxDist", "m:objDist", "m:rSpRule", "m:rSp", "m:ctrlPr"]),
            ("m:groupChrPr", &["m:chr", "m:pos", "m:vertJc", "m:ctrlPr"]),
            ("m:borderBoxPr", &["m:hideTop", "m:hideBot", "m:hideLeft", "m:hideRight", "m:strikeH", "m:strikeV", "m:strikeBLTR", "m:strikeTLBR", "m:ctrlPr"]),
            ("m:phantPr", &["m:show", "m:zeroWid", "m:zeroAsc", "m:zeroDesc", "m:transp", "m:ctrlPr"]),
            ("m:sSubSup", &["m:sSubSupPr", "m:e", "m:sub", "m:sup"]),
            ("m:sPre", &["m:sPrePr", "m:sub", "m:sup", "m:e"]),
            ("m:limLow", &["m:limLowPr", "m:e", "m:lim"]),
            ("m:func", &["m:funcPr", "m:fName", "m:e"]),
        ];
        let mut stack: Vec<(&str, Option<usize>, bool)> = Vec::new();
        let mut rest = ml;
        while let Some(start) = rest.find('<') {
            let end = start + rest[start..].find('>').unwrap();
            let tag = &rest[start + 1..end];
            rest = &rest[end + 1..];
            if let Some(name) = tag.strip_prefix('/') {
                let (open, _, filled) = stack.pop().unwrap();
                assert_eq!(open, name, "{ml}");
                assert!(filled || name == "m:t", "empty {name}: {ml}");
                continue;
            }
            let name = tag.trim_end_matches('/').split(' ').next().unwrap();
            if let Some((parent, last, filled)) = stack.last_mut() {
                *filled = true;
                if let Some((_, order)) = ORDER.iter().find(|o| o.0 == *parent) {
                    let i = order.iter().position(|n| *n == name);
                    assert!(i.is_some() && i > *last, "{name} in {parent}: {ml}");
                    *last = i;
                }
            }
            if !tag.ends_with('/') {
                stack.push((name, None, false));
            }
        }
        assert!(stack.is_empty(), "{ml}");
    }

    #[test]
    fn every_handler_renders() {
        let renderers =
            [OmmlHost::Word, OmmlHost::PowerPoint].map(|h| [OMML::new(h, 11.0), OMML::inline(h, 11.0)]);
        for (parser, tables) in [(Parser::default(), &crate::packages::base::TABLES), (Parser::new(&[Package::Ams]), &crate::packages::ams::TABLES)] {
            let commands = tables.macros.keys().chain(tables.symbols.keys()).flat_map(|name| {
                [
                    format!("\\{name}"),
                    format!("x\\{name}{{a}}{{b}}"),
                    format!("\\matrix{{\\{name}{{a}} & b \\cr c}}"),
                    format!("\\{name}{{1em}}{{2em}}{{3em}}"),
                    format!("\\{name}{{_1^2}}{{_3}}{{a}}{{b}}"),
                    format!("\\{name}{{(}}{{)}}{{0}}{{1}}{{a}}{{b}}"),
                ]
            });
            let environments = tables.environments.keys().flat_map(|env| {
                [
                    format!("\\begin{{{env}}}a&b\\\\c&d\\tag{{x}}\\end{{{env}}}"),
                    format!("\\begin{{{env}}}[t]{{cc}}a&b\\\\c\\end{{{env}}}"),
                    format!("\\begin{{{env}}}{{2}}a&b\\\\c\\end{{{env}}}"),
                    format!("\\begin{{{env}}}a\\\\\\shoveright b\\\\c\\end{{{env}}}"),
                    format!("\\begin{{{env}}}\\end{{{env}}}"),
                ]
            });
            for tex in commands.chain(environments) {
                let Ok(formula) = parser.parse(&tex) else { continue };
                for renderer in renderers.iter().flatten() {
                    check(&renderer.render(&formula).unwrap_or_else(|e| panic!("{tex}: {e:?}")).data);
                }
            }
        }
    }

    #[test]
    fn hosts() {
        let ml = word("x");
        assert!(ml.starts_with("<m:oMathPara xmlns:m=") && ml.contains("xmlns:w=") && ml.contains("<w:sz w:val=\"22\"/>"), "{ml}");
        let ml = try_render(&OMML::inline(OmmlHost::Word, 10.5), "x").unwrap();
        assert!(ml.starts_with("<m:oMath xmlns:m=") && ml.contains("<w:sz w:val=\"21\"/>"), "{ml}");
        let ml = try_render(&OMML::new(OmmlHost::PowerPoint, 18.0), r"\frac{a}{b}").unwrap();
        assert!(ml.starts_with("<a14:m ") && ml.contains("<m:oMathPara>") && ml.contains("sz=\"1800\"") && !ml.contains("w:"), "{ml}");
    }

    #[test]
    fn fonts_and_sizes() {
        assert!(word(r"\mathbf{x}").contains("<m:sty m:val=\"b\"/></m:rPr><w:rPr><w:rFonts w:ascii=\"Cambria Math\" w:hAnsi=\"Cambria Math\"/><w:b/>"));
        assert!(word(r"\mathbb{R}").contains("<m:scr m:val=\"double-struck\"/><m:sty m:val=\"p\"/>"));
        assert!(word(r"\text{a b}").contains("<m:nor/>") && plain(r"\text{a b}").contains("[a\u{a0}b]"));
        assert!(word(r"\Huge x").contains(&format!("<w:sz w:val=\"{}\"/>", (22.0f32 * 2.074).round())));
        assert!(word(r"\scriptstyle x").contains("<w:sz w:val=\"16\"/>"));
        assert!(!word(r"x^{\scriptstyle y}").contains("<w:sz w:val=\"15\"/>"));
        check(&try_render(&OMML::new(OmmlHost::Word, f32::NAN), r"\rule{1em}{1em}x").unwrap());
    }

    #[test]
    fn operands() {
        assert!(plain(r"\sum_{i}^{n} a b + c").contains("<m:limLoc m:val=\"undOvr\"/><m:subHide m:val=\"0\"/><m:supHide m:val=\"0\"/></m:naryPr><m:sub>[i]</m:sub><m:sup>[n]</m:sup><m:e>[a][b]</m:e></m:nary>[+][c]"));
        assert!(plain(r"\int_0^1 f").contains("<m:limLoc m:val=\"subSup\"/>"));
        assert!(plain(r"\sum").contains("<m:e>[\u{200B}]</m:e></m:nary>"));
        assert!(plain(r"\sum (a+b) c=d").contains("<m:e>[(][a][+][b][)][c]</m:e></m:nary>[=]"));
        assert!(plain(r"\sum (a+b").contains("<m:e>[(][a]</m:e></m:nary>[+]"));
        assert!(plain(r"\sin x\cos y").contains("<m:fName>[sin]</m:fName><m:e>[x]</m:e></m:func><m:func>"));
        assert!(plain(r"\sin -x").contains("<m:e>[\u{2212}][x]</m:e></m:func>"));
        assert!(plain(r"\sum\sin x").contains("<m:e>[x]</m:e></m:func></m:e></m:nary>"));
        assert!(plain(r"\lim_{x}f").contains("<m:fName><m:limLow>"));
        let inline = try_render(&OMML::inline(OmmlHost::Word, 11.0), r"\lim_{x}f\sum_i x").unwrap();
        assert!(!inline.contains("limLow") && !inline.contains("undOvr"), "{inline}");
        check(&word(&r"\sum".repeat(3000)));
    }

    #[test]
    fn structures() {
        assert!(plain(r"\binom{n}{k}").contains("<m:begChr m:val=\"(\"/><m:sepChr m:val=\"\"/><m:endChr m:val=\")\"/></m:dPr><m:e><m:f><m:fPr><m:type m:val=\"noBar\"/>"));
        assert!(plain(r"\sqrt[3]{x}").contains("<m:degHide m:val=\"0\"/></m:radPr><m:deg>[3]</m:deg><m:e>[x]</m:e>"));
        assert!(plain(r"\hat x").contains("<m:chr m:val=\"\u{302}\"/>"));
        assert!(plain(r"\overline{x}").contains("<m:bar><m:barPr><m:pos m:val=\"top\"/>"));
        assert!(plain(r"\underbrace{x}_n").contains("<m:limLow><m:limLowPr></m:limLowPr><m:e><m:groupChr>"));
        assert!(plain(r"\xrightarrow[a]{b}").contains("<m:opEmu m:val=\"1\"/></m:boxPr><m:e><m:limLow>"));
        assert!(plain(r"\sideset{_1^2}{_3^4}\sum").contains("<m:sPre>"));
        assert!(plain(r"\left(a\middle|b\middle|c\right)").contains("<m:sepChr m:val=\"|\"/><m:endChr m:val=\")\"/></m:dPr><m:e>[a]</m:e><m:e>[b]</m:e><m:e>[c]</m:e></m:d>"));
        assert_eq!(plain(r"\left(a\middle|b\middle/c\right)").matches("<m:d>").count(), 2);
        assert!(plain(r"\not{ab}").contains("strikeBLTR"));
        assert!(plain(r"\hphantom{x}").contains("<m:show m:val=\"0\"/><m:zeroAsc m:val=\"1\"/><m:zeroDesc m:val=\"1\"/>"));
    }

    #[test]
    fn approximations() {
        assert!(plain(r"a\,b\;c\!d").contains("[a][\u{2006}][b][\u{2005}][c][d]"));
        assert!(plain(r"\raise 2pt x\moveleft 2pt y").contains("[x][y]"));
        assert!(plain(r"\rule{1em}{0.5em}").contains("[\u{2588}\u{2588}\u{2588}]"));
        assert!(plain(r"\rule{0.1em}{2em}").contains("[\u{258F}]"));
        assert!(plain(r"\rule{100000em}{1pt}").len() < 3000);
        assert!(matches!(try_render(&OMML::new(OmmlHost::Word, 11.0), r"\mmlToken{mglyph}{x}"), Err(RenderError::Unsupported(_))));
    }

    #[test]
    fn tables() {
        let ml = plain(r"\begin{array}{c|l}\hline a&b\\\hline c&d\end{array}");
        assert_eq!((ml.matches("<m:m>").count(), ml.matches("<m:bar>").count()), (2, 3), "{ml}");
        assert!(ml.contains("<m:pos m:val=\"top\"/></m:barPr><m:e><m:d><m:dPr><m:begChr m:val=\"\"/><m:sepChr m:val=\"|\"/>"), "{ml}");
        let ml = plain(r"\begin{array}{|c|}\hline a\\\hline\end{array}");
        assert!(ml.contains("<m:borderBox>") && !ml.contains("<m:bar>") && !ml.contains("<m:d>"), "{ml}");
        assert!(plain(r"\begin{array}{|c}a\end{array}").contains("<m:begChr m:val=\"|\"/><m:sepChr m:val=\"|\"/><m:endChr m:val=\"\"/>"));
        let ml = plain(r"\begin{aligned}a&=b&c&=d\\&=e\end{aligned}");
        assert!(ml.contains("<m:e>[a][&amp;][=][b][&amp;][c][&amp;][=][d]</m:e><m:e>[&amp;][=][e]"), "{ml}");
        assert!(plain(r"\begin{eqnarray*}a&=&b\end{eqnarray*}").contains("<m:e>[a][&amp;][=][b]</m:e>"));
        assert!(plain(r"\begin{flalign*}a&=b&c&=d\end{flalign*}").contains("<m:e>[a][&amp;][=][b][&amp;][c][&amp;][=][d]</m:e>"));
        assert!(plain(r"\begin{cases}a&b\end{cases}").contains("<m:begChr m:val=\"{\"/><m:sepChr m:val=\"|\"/><m:endChr m:val=\"\"/></m:dPr><m:e><m:m>"));
        assert_eq!(plain(r"a\\b").matches("<m:eqArr>").count(), 1);
        assert!(plain(r"\begin{array}[b]{c}a\end{array}").contains("<m:baseJc m:val=\"bottom\"/>"));
    }

    #[test]
    fn numbering() {
        let ml = plain(r"\begin{align}a&=b\tag{A}\\c&=d\label{e}\end{align}");
        assert!(ml.contains("<m:maxDist m:val=\"1\"/>") && ml.contains("[b][#][(A)]") && ml.contains("[d][#][(1)]"), "{ml}");
        assert!(plain(r"x\tag*{T}").contains("<m:e>[x][#][T]</m:e></m:eqArr>"));
        assert!(plain(r"\begin{equation}x\label{e}\end{equation}\eqref{e}\ref{z}").contains("[x][\u{2003}\u{2003}][(1)][(1)][???]"));
        let ml = try_render(&OMML::new(OmmlHost::PowerPoint, 18.0), r"\begin{equation}x\end{equation}").unwrap();
        assert!(!ml.contains('#') && !ml.contains("maxDist") && ml.contains("(1)"), "{ml}");
        assert_eq!(plain(r"\begin{multline}a\\b\\c\end{multline}").matches("[(1)]").count(), 1);
    }

    #[test]
    fn nested_fractions_keep_size() {
        let ml = word(r"\cfrac{1}{1+\cfrac{1}{1+\cfrac{1}{x}}}");
        assert_eq!(ml.matches("<w:sz ").count(), ml.matches("<w:sz w:val=\"22\"/>").count(), "{ml}");
        assert!(word(r"x^{\textstyle y}").contains("<w:sz w:val=\"30\"/>"));
        let ml = try_render(&OMML::inline(OmmlHost::Word, 11.0), r"\cfrac{1}{1+\cfrac{1}{x}}").unwrap();
        assert!(ml.contains("<w:sz w:val=\"30\"/>") && ml.contains("<w:sz w:val=\"37\"/>"), "{ml}");
    }

    #[test]
    fn powerpoint_replacements() {
        let ppt = |tex: &str| try_render(&OMML::new(OmmlHost::PowerPoint, 10.0), tex).unwrap();
        let big = ppt(r"\Bigg(x");
        assert!(!big.contains("m:phant") && big.contains("sz=\"2471\""), "{big}");
        assert!(!ppt(r"\phantom{\frac{a}{b}}").replace("<a:noFill/><a:latin", "").contains("<a:latin"));
        assert!(!ppt(r"\vphantom{a}b").contains(">a<"));
        assert!(ppt(r"\not{ab}").contains(">a\u{338}</m:t>"));
        assert!(ppt(r"A\stackrel{b}{=}C").matches("\u{2005}").count() == 2);
        let cases = ppt(r"\begin{cases}a&b\\c&d\end{cases}");
        assert!(!cases.contains("<m:m>") && cases.matches("&amp;").count() == 6, "{cases}");
    }

    #[test]
    fn special_characters() {
        assert!(word("a<b").contains(">&lt;</m:t>"));
        assert!(!word(r"\&").contains("<m:lit/>"));
        assert_eq!(word(r"\begin{aligned}a&\&\end{aligned}").matches("<m:lit/>").count(), 1);
        assert!(!word("\\text{a\u{1}b}").contains('\u{1}'));
        check(&word(""));
    }
}
