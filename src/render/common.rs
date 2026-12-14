use std::borrow::Cow;
use std::collections::HashMap;
use std::slice::from_ref;

use super::opdict::{INFIX, OpDef, POSTFIX, PREFIX, RANGES};
use crate::node::{AtomKind, FontStyle, Length, LineBreak, MathStyle, Node, NodeKind, Table, Unit};

pub(super) fn len(l: &Length, size: f32) -> f32 {
    l.value * match l.unit {
            Unit::Em => 1.0,
            Unit::Ex => 0.431,
            Unit::Pt => 0.1,
            Unit::Pc => 1.2,
            Unit::Mu => 1.0 / 18.0,
            Unit::Px => 1.0 / 16.0 / size,
            Unit::In => 6.0 / size,
            Unit::Cm => 6.0 / 2.54 / size,
            Unit::Mm => 0.6 / 2.54 / size,
        }
}

pub(super) fn escape_to_ml(s: &str) -> Cow<'_, str> {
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

pub(super) fn op_def(s: &str) -> Option<OpDef> {
    INFIX.get(s).or_else(|| PREFIX.get(s)).or_else(|| POSTFIX.get(s)).copied()
}

pub(super) fn depth_of(style: MathStyle) -> u8 {
    match style {
        MathStyle::Display | MathStyle::Text => 0,
        MathStyle::Script => 1,
        MathStyle::ScriptScript => 2,
    }
}

pub(super) fn is_script(style: MathStyle) -> bool {
    depth_of(style) > 0
}

pub(super) fn atom_classes(nodes: &[Node]) -> Vec<Option<AtomKind>> {
    fn class_of(node: &Node) -> Option<AtomKind> {
        fn op_class(s: &str) -> Option<AtomKind> {
            match op_def(s) {
                Some(d) => d.class,
                None => {
                    let cp = s.chars().next().map_or(0, |c| c as u32);
                    RANGES.iter().find(|r| r.0 <= cp && cp <= r.1).map_or(Some(AtomKind::Relation), |r| r.2)
                }
            }
        }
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

pub(super) fn core_op(node: &Node) -> Option<&Node> {
    fn space_like(node: &Node) -> bool {
        match &node.kind {
            NodeKind::Space { .. } | NodeKind::Text { .. } => true,
            NodeKind::Token { tag, .. } => tag == "mtext" || tag == "mspace",
            _ => false,
        }
    }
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

pub(super) fn is_movable(node: &Node) -> bool {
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
pub(super) struct Marks {
    pub notag: bool,
    pub labels: Vec<String>,
    /// Text of `\tag` and whether it is starred.
    pub tag: Option<(String, bool)>,
}

impl Marks {
    fn merge(mut self, other: Marks) -> Self {
        self.notag |= other.notag;
        self.labels.extend(other.labels);
        self.tag = self.tag.or(other.tag);
        self
    }

    /// The equation number and whether it is shown as is: the `\tag` text, or the next number when `numbered`.
    pub fn number(&self, numbered: bool, next: impl FnOnce() -> u32) -> Option<(String, bool)> {
        match &self.tag {
            Some(tag) => Some(tag.clone()),
            None => (numbered && !self.notag).then(|| (next().to_string(), false)),
        }
    }
}

pub(super) fn number_text((text, star): &(String, bool)) -> String {
    if *star { text.clone() } else { format!("({text})") }
}

pub(super) fn marks(nodes: &[Node]) -> Marks {
    nodes.iter().fold(Marks::default(), |m, n| match &n.kind {
        NodeKind::NoTag => Marks { notag: true, ..m },
        NodeKind::Label(l) => m.merge(Marks { labels: vec![l.clone()], ..Marks::default() }),
        NodeKind::Tag { text, star } => m.merge(Marks { tag: Some((text.clone(), *star)), ..Marks::default() }),
        NodeKind::Row(v) | NodeKind::Style { body: v, .. } | NodeKind::Size { body: v, .. } => m.merge(marks(v)),
        _ => m,
    })
}

/// Marks of each row; `multline` gets one number for all rows, on its last row (first with the tag on the left).
pub(super) fn table_marks(t: &Table) -> Vec<Marks> {
    let mut rows: Vec<Marks> = t.rows.iter().map(|row| marks(row)).collect();
    if t.multline && !rows.is_empty() {
        let all = rows.drain(..).fold(Marks::default(), Marks::merge);
        rows = t.rows.iter().map(|_| Marks { notag: true, ..Marks::default() }).collect();
        let i = if t.tag_left { 0 } else { rows.len() - 1 };
        rows[i] = all;
    }
    rows
}

pub(super) fn collect_labels(nodes: &[Node], n: &mut u32, map: &mut HashMap<String, String>) {
    fn add_labels(m: Marks, numbered: bool, n: &mut u32, map: &mut HashMap<String, String>) {
        let next = || {
            *n += 1;
            *n
        };
        if let Some((text, _)) = m.number(numbered, next) {
            m.labels.into_iter().for_each(|l| _ = map.entry(l).or_insert_with(|| text.clone()));
        }
    }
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

pub(super) fn split_lines(nodes: &[Node]) -> Vec<&[Node]> {
    nodes.split(|n| matches!(n.kind, NodeKind::Break(LineBreak::Newline))).collect()
}

pub(super) fn token_font(attrs: &[(String, String)]) -> Option<FontStyle> {
    attrs.iter().find(|(k, _)| k == "mathvariant").map(|(_, v)| match v.as_str() {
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
    })
}
