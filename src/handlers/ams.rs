//! One function per MathJax `AmsMethods` handler that is not an alias of a `BaseMethods` one.

use super::{Flowing, eqn_rows, eqn_table, push, with_atom};
use crate::ErrorKind;
use crate::ParseError;
use crate::node::*;
use crate::parser::*;
use crate::token::*;
use std::borrow::Cow;

fn empty_base(node: &Node) -> bool {
    matches!(&node.kind, NodeKind::Identifier { content, .. } if content.is_empty())
}

/// Splits a `\sideset` argument into leading scripts on an empty base and the rest.
fn split_side_set(node: Node) -> (Option<Node>, Option<Node>) {
    let mut items = contents(node);
    let scripts = match items.first().map(|n| &n.kind) {
        Some(NodeKind::Script { base, .. }) if empty_base(base) => Some(items.remove(0)),
        _ => None,
    };
    (scripts, (!items.is_empty()).then(|| group(items)))
}

fn scripts_of(node: Node) -> (Option<Box<Node>>, Option<Box<Node>>) {
    match node.kind {
        NodeKind::Script { sub, sup, .. } => (sub, sup),
        _ => (None, None),
    }
}

fn with_base(node: Node, base: Node) -> Node {
    let (sub, sup) = scripts_of(node);
    Node::new(NodeKind::Script { base: Box::new(base), sub, sup })
}

fn positive_integer(p: &mut TexParser, name: &str) -> Result<usize, ParseError> {
    let n = p.text_arg()?;
    n.trim().parse().map_err(|_| p.error(ErrorKind::PositiveIntegerArg(format!("\\begin{{{name}}}"))))
}

pub(crate) fn handle_operator_name(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let star = p.reader.read_star();
    let text = p.text_arg()?;
    let mut sub = p.nested(text.trim());
    sub.env.font = Some(FontStyle::Normal);
    sub.env.italic_font = None;
    sub.env.multi_letter = true;
    sub.env.operator_letters = true;
    let mut body = sub.parse_all()?;
    let single = body.len() == 1 && matches!(body[0].kind, NodeKind::Identifier { .. });
    let node = match body.pop() {
        Some(node) if single && !star => Node { atom: Some(AtomKind::Operator), ..node },
        last => {
            body.extend(last);
            with_atom(AtomKind::Operator, NodeKind::Op { body, limits: star, movable_limits: true })
        }
    };
    if !star && p.peek()? == Some(Lexeme::Word("limits".into())) {
        p.next()?;
    }
    push(list, node)
}

pub(crate) fn handle_declare_op(p: &mut TexParser, _: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let star = if p.reader.read_star() { "*" } else { "" };
    let name = p.reader.read_macro_name()?;
    let op = p.text_arg()?;
    p.reader.define_macro(name, &format!("\\operatorname{star}{{{op}}}"), p.pos);
    Ok(Flow::Continue)
}

pub(crate) fn genfrac(p: &mut TexParser, list: &mut Vec<Node>, name: &str, args: &[Arg]) -> Flowing {
    let text = |p: &mut TexParser, i: usize| match str_arg(args, i) {
        Some(s) => Ok(s.to_string()),
        None => p.text_arg().map(|s| s.trim().to_string()),
    };
    let fence = |p: &TexParser, key: String| -> Result<Option<Cow<'static, str>>, ParseError> {
        if key.is_empty() {
            return Ok(None);
        }
        let delimiter = p.delimiter_entry(&key).ok_or_else(|| p.error(ErrorKind::MissingDelimiter))?;
        Ok((!delimiter.content.is_empty()).then_some(Cow::Borrowed(delimiter.content)))
    };
    let open = text(p, 0)?;
    let open = fence(p, open)?;
    let close = text(p, 1)?;
    let close = fence(p, close)?;
    let thick = text(p, 2)?;
    let thickness = if thick.is_empty() { None } else { Some(p.length(&thick)?) };
    let style = match text(p, 3)?.as_str() {
        "" => None,
        "0" => Some(MathStyle::Display),
        "1" => Some(MathStyle::Text),
        "2" => Some(MathStyle::Script),
        "3" => Some(MathStyle::ScriptScript),
        _ => return Err(p.error(ErrorKind::BadMathStyle(format!("\\{name}")))),
    };
    let numerator = Box::new(p.parse_arg()?);
    let denominator = Box::new(p.parse_arg()?);
    let frac = Node::new(NodeKind::Frac { numerator, denominator, thickness, open, close, align: None });
    push(list, match style {
        Some(style) => Node::new(NodeKind::Style { style, body: vec![frac] }),
        None => frac,
    })
}

pub(crate) fn c_frac(p: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    let align = match p.optional_text()?.as_deref().map(str::trim) {
        None | Some("") => None,
        Some("l") => Some(Align::Left),
        Some("r") => Some(Align::Right),
        Some(_) => return Err(p.error(ErrorKind::IllegalAlign(format!("\\{name}")))),
    };
    let (num, den) = (p.text_arg()?, p.text_arg()?);
    let numerator = Box::new(group(p.sub_parse(&format!("\\strut\\textstyle{{{num}}}"))?));
    let denominator = Box::new(group(p.sub_parse(&format!("\\strut\\textstyle{{{den}}}"))?));
    push(list, Node::new(NodeKind::Frac { numerator, denominator, thickness: None, open: None, close: None, align }))
}

pub(crate) fn x_arrow(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let arrow = char::from_u32(num_arg(args, 0).unwrap_or_default() as u32).unwrap_or_default();
    let (l, r) = (num_arg(args, 1).unwrap_or_default() / 18.0, num_arg(args, 2).unwrap_or_default() / 18.0);
    let space = |w: f32| Node::new(NodeKind::Space { width: Length::em(w), no_break: false });
    let pad = |body: Node| Box::new(Node::row(vec![space(l), body, space(r)]));
    let below = p.optional_text()?;
    let over = Some(pad(p.parse_arg()?));
    let under = match below {
        Some(text) => Some(pad(group(p.sub_parse(&text)?))),
        None => None,
    };
    let base = Box::new(operator(arrow.to_string(), true));
    push(list, with_atom(AtomKind::Relation, NodeKind::UnderOver { base, under, over, scripts: false }))
}

pub(crate) fn side_set(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let (pre, pre_rest) = split_side_set(p.parse_arg()?);
    let (mut post, post_rest) = split_side_set(p.parse_arg()?);
    let base = p.parse_arg()?;
    let mut body = Vec::new();
    let main = match (pre, pre_rest) {
        (Some(pre), None) => {
            let (pre_sub, pre_sup) = scripts_of(pre);
            let (post_sub, post_sup) = post.take().map_or((None, None), scripts_of);
            Node::new(NodeKind::Multiscripts { base: Box::new(base), pre_sub, pre_sup, post_sub, post_sup })
        }
        (pre, rest) => {
            if let Some(rest) = rest {
                if let Some(pre) = pre {
                    let phantom = NodeKind::Phantom { body: Box::new(base.clone()), keep_width: false, keep_height: true };
                    body.push(with_base(pre, Node::new(phantom)));
                }
                body.push(rest);
            }
            base
        }
    };
    body.push(match post {
        Some(post) => with_base(post, main),
        None => main,
    });
    body.extend(post_rest);
    push(list, with_atom(AtomKind::Operator, NodeKind::Op { body, limits: true, movable_limits: true }))
}

pub(crate) fn multi_integral(p: &mut TexParser, _: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let integral = str_arg(args, 0).unwrap_or_default();
    let integral = if p.peek()? == Some(Lexeme::Word("limits".into())) {
        Cow::Owned(format!("\\!\\!\\mathop{{\\,\\,{integral}}}"))
    } else {
        Cow::Borrowed(integral)
    };
    p.reader.insert_macro(&integral, 0, None, p.pos)?;
    Ok(Flow::Continue)
}

pub(crate) fn handle_tag(p: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    let star = p.reader.read_star();
    let text = p.text_arg()?.trim().to_string();
    if list.iter().any(|node| matches!(node.kind, NodeKind::Tag { .. })) {
        return Err(p.error(ErrorKind::MultipleCommand(format!("\\{name}"))));
    }
    push(list, Node::new(NodeKind::Tag { text, star }))
}

pub(crate) fn handle_shove(p: &mut TexParser, list: &mut Vec<Node>, name: &str, args: &[Arg]) -> Flowing {
    if !p.env.multline {
        return Err(p.error(ErrorKind::CommandOnlyAllowedInEnv(format!("\\{name}"), "multline".into())));
    }
    if !list.is_empty() {
        return Err(p.error(ErrorKind::CommandAtBeginningOfLine(format!("\\{name}"))));
    }
    let align = match args.first() {
        Some(Arg::Align(align)) => *align,
        _ => Align::Center,
    };
    push(list, Node::new(NodeKind::Shove(align)))
}

pub(crate) fn ams_eqn_array(p: &mut TexParser, name: &str, args: &[Arg]) -> Result<Node, ParseError> {
    let valign = p.optional_valign()?;
    let table = eqn_table(p, bool_arg(args, 0), str_arg(args, 2).unwrap_or_default(), str_arg(args, 4))?;
    eqn_rows(p, Table { valign, ..table }, name)
}

pub(crate) fn align_at(p: &mut TexParser, name: &str, args: &[Arg]) -> Result<Node, ParseError> {
    let valign = if bool_arg(args, 1) { None } else { p.optional_valign()? };
    let count = positive_integer(p, name)?;
    let table = eqn_table(p, bool_arg(args, 0), &"rl".repeat(count), Some("0em"))?;
    eqn_rows(p, Table { valign, ..table }, name)
}

pub(crate) fn multline(p: &mut TexParser, name: &str, args: &[Arg]) -> Result<Node, ParseError> {
    let table = Table {
        columns: vec![Column { align: Align::Center, width: None }],
        row_spacing: Length::em(0.5),
        display: true,
        numbered: bool_arg(args, 0),
        multline: true,
        full_width: true,
        ..Table::default()
    };
    let saved = std::mem::replace(&mut p.env.multline, true);
    let node = p.table(table, Some(name));
    p.env.multline = saved;
    let node = node?;
    if let NodeKind::Table(t) = &node.kind
        && t.rows.iter().any(|row| row.len() != 1)
    {
        return Err(p.error(ErrorKind::ExtraAlignTab));
    }
    Ok(node)
}

/// Shared by `flalign` and `xalignat`: pairs of cells separated by empty filler cells.
fn flalign_rows(p: &mut TexParser, name: &str, numbered: bool, padded: bool, align: &str, pairs: Option<usize>) -> Result<Node, ParseError> {
    let table = Table { column_spacing: vec![Length::em(0.0)], full_width: true, ..eqn_table(p, numbered, align, None)? };
    let mut node = p.table(table, Some(name))?;
    let NodeKind::Table(t) = &mut node.kind else { return Ok(node) };
    let filler = || Node::row(Vec::new());
    for row in &mut t.rows {
        if let Some(n) = pairs {
            if row.len() > n {
                return Err(p.error(ErrorKind::ExtraAlignTab));
            }
            row.resize_with(n, filler);
        }
        let mut cells = std::mem::take(row).into_iter().peekable();
        if padded {
            row.push(filler());
        }
        while let Some(cell) = cells.next() {
            row.push(cell);
            row.extend(cells.next());
            if cells.peek().is_some() || padded {
                row.push(filler());
            }
        }
    }
    let n = t.rows.iter().map(Vec::len).max().unwrap_or(0);
    t.columns = t.columns.iter().cycle().take(n).cloned().collect();
    Ok(node)
}

pub(crate) fn flalign_array(p: &mut TexParser, name: &str, args: &[Arg]) -> Result<Node, ParseError> {
    flalign_rows(p, name, bool_arg(args, 0), bool_arg(args, 1), str_arg(args, 3).unwrap_or("rlc"), None)
}

pub(crate) fn xalign_at(p: &mut TexParser, name: &str, args: &[Arg]) -> Result<Node, ParseError> {
    let count = positive_integer(p, name)?;
    let padded = bool_arg(args, 1);
    flalign_rows(p, name, bool_arg(args, 0), padded, if padded { "crl" } else { "rlc" }, Some(2 * count))
}
