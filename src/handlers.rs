//! One function per MathJax `BaseMethods` handler, referenced from the generated tables.

use crate::ErrorKind;
use crate::ParseError;
use crate::node::*;
use crate::parser::*;
use crate::token::*;
use std::borrow::Cow;

pub(crate) mod ams;

type Flowing = Result<Flow, ParseError>;

/// `cmex10` height plus depth over .85, as in MathJax.

const PRIMES: [&str; 4] = ["\u{2032}", "\u{2033}", "\u{2034}", "\u{2057}"];

fn push(list: &mut Vec<Node>, node: Node) -> Flowing {
    list.push(node);
    Ok(Flow::Continue)
}

fn with_atom(atom: AtomKind, kind: NodeKind) -> Node {
    Node { atom: Some(atom), kind, raw_pos: 0 }
}

fn fix_movable_limits(node: &mut Node) {
    if let NodeKind::Operator { movable_limits, .. } | NodeKind::Op { movable_limits, .. } = &mut node.kind {
        *movable_limits = false;
    }
}

fn empty_base() -> Node {
    Node::new(NodeKind::Identifier { content: Cow::Borrowed(""), font: FontStyle::Italic })
}

fn hex_char(hex: &str) -> String {
    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).map(String::from).unwrap_or_default()
}

fn script(p: &mut TexParser, list: &mut Vec<Node>, sup: bool) -> Flowing {
    let base = list.pop().unwrap_or_else(empty_base);
    let arg = Box::new(p.parse_arg()?);
    let double = || p.error(if sup { ErrorKind::DoubleExponent } else { ErrorKind::DoubleSubscripts });
    let Node { atom, kind, raw_pos } = base;
    let kind = match kind {
        NodeKind::Script { base, sub, sup: Some(prime) }
            if sup && matches!(&prime.kind, NodeKind::Operator { content, .. } if PRIMES.contains(&content.as_ref())) =>
        {
            NodeKind::Script { base, sub, sup: Some(Box::new(Node::row(vec![*prime, *arg]))) }
        }
        NodeKind::Script { base, sub, sup: None } if sup => NodeKind::Script { base, sub, sup: Some(arg) },
        NodeKind::Script { base, sub: None, sup: upper } if !sup => NodeKind::Script { base, sub: Some(arg), sup: upper },
        NodeKind::UnderOver { base, under, over: None, scripts: true } if sup => {
            NodeKind::UnderOver { base, under, over: Some(arg), scripts: true }
        }
        NodeKind::UnderOver { base, under: None, over, scripts: true } if !sup => {
            NodeKind::UnderOver { base, under: Some(arg), over, scripts: true }
        }
        NodeKind::Script { .. } | NodeKind::UnderOver { scripts: true, .. } => return Err(double()),
        kind => {
            let base = Box::new(Node { atom, kind, raw_pos });
            let (lower, upper) = if sup { (None, Some(arg)) } else { (Some(arg), None) };
            if matches!(base.kind, NodeKind::Operator { limits: true, .. } | NodeKind::Op { limits: true, .. }) {
                NodeKind::UnderOver { base, under: lower, over: upper, scripts: true }
            } else {
                NodeKind::Script { base, sub: lower, sup: upper }
            }
        }
    };
    push(list, Node { atom, kind, raw_pos })
}

pub(crate) fn open(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let saved = p.env.clone();
    p.env.in_table = false;
    let result = p.parse_list(false);
    p.env = saved;
    match result? {
        (body, Stop::Close) => push(list, with_atom(AtomKind::Ord, NodeKind::Row(body))),
        (_, Stop::Eof) => Err(p.error(ErrorKind::MissingCloseBrace)),
        (_, stop) => Err(p.misplaced(&stop)),
    }
}

pub(crate) fn close(_: &mut TexParser, _: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    Ok(Flow::Stop(Stop::Close))
}

pub(crate) fn bar(_: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    let mut node = operator(name.to_string(), false);
    node.atom = Some(AtomKind::Ord);
    push(list, node)
}

pub(crate) fn tilde(_: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    push(list, Node::new(NodeKind::Text { content: Cow::Borrowed("\u{a0}"), font: FontStyle::Normal }))
}

pub(crate) fn space(_: &mut TexParser, _: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    Ok(Flow::Continue)
}

pub(crate) fn comment(_: &mut TexParser, _: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    Ok(Flow::Continue)
}

pub(crate) fn hash(p: &mut TexParser, _: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    Err(p.error(ErrorKind::CantUseHash))
}

pub(crate) fn superscript(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    script(p, list, true)
}

pub(crate) fn subscript(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    script(p, list, false)
}

pub(crate) fn prime(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let base = list.pop().unwrap_or_else(empty_base);
    let mut count = 1;
    while matches!(p.peek()?, Some(Lexeme::Char(_, '\'' | '\u{2019}'))) {
        p.next()?;
        count += 1;
    }
    let primes = PRIMES.get(count - 1).map_or_else(|| PRIMES[0].repeat(count), |s| s.to_string());
    let prime = Box::new(operator(primes, false));
    let Node { atom, kind, raw_pos } = base;
    let kind = match kind {
        NodeKind::Script { base, sub, sup: None } => NodeKind::Script { base, sub, sup: Some(prime) },
        NodeKind::Script { .. } | NodeKind::UnderOver { over: Some(_), scripts: true, .. } => {
            return Err(p.error(ErrorKind::DoubleExponentPrime));
        }
        kind => NodeKind::Script { base: Box::new(Node { atom, kind, raw_pos }), sub: None, sup: Some(prime) },
    };
    push(list, Node { atom, kind, raw_pos })
}

pub(crate) fn entry(p: &mut TexParser, _: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    if p.env.in_table { Ok(Flow::Stop(Stop::Cell)) } else { Err(p.misplaced(&Stop::Cell)) }
}

pub(crate) fn math_font(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let saved = p.env.clone();
    p.env.font = font_arg(args, 0);
    p.env.italic_font = font_arg(args, 1);
    p.env.multi_letter = true;
    let result = p.parse_arg();
    p.env = saved;
    push(list, with_atom(AtomKind::Ord, NodeKind::Row(contents(result?))))
}

pub(crate) fn set_font(p: &mut TexParser, _: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    p.env.font = font_arg(args, 0);
    Ok(Flow::Continue)
}

pub(crate) fn set_style(_: &mut TexParser, _: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    Ok(Flow::Wrap(Wrap::Style(match str_arg(args, 0) {
        Some("D") => MathStyle::Display,
        Some("S") => MathStyle::Script,
        Some("SS") => MathStyle::ScriptScript,
        _ => MathStyle::Text,
    })))
}

pub(crate) fn set_size(_: &mut TexParser, _: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    Ok(Flow::Wrap(Wrap::Size(num_arg(args, 0).unwrap_or(1.0))))
}

pub(crate) fn spacer(_: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    push(list, Node::new(NodeKind::Space { width: Length::em(num_arg(args, 0).unwrap_or(0.0)), no_break: false }))
}

pub(crate) fn discretionary_times(_: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    push(list, operator("\u{2062}", false))
}

pub(crate) fn allow_break(_: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    push(list, Node::new(NodeKind::Break(LineBreak::Allow)))
}

pub(crate) fn break_line(_: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    push(list, Node::new(NodeKind::Break(LineBreak::Newline)))
}

pub(crate) fn linebreak(_: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let kind = match args.first() {
        Some(Arg::Break(kind)) => *kind,
        _ => LineBreak::Good,
    };
    push(list, Node::new(NodeKind::Break(kind)))
}

pub(crate) fn left_right(p: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    let delimiter = p.delimiter(false)?;
    match name {
        "right" => return Ok(Flow::Stop(Stop::Right(delimiter))),
        "middle" => return Ok(Flow::Stop(Stop::Middle(delimiter))),
        _ => {}
    }
    let saved = p.env.clone();
    p.env.in_table = false;
    let mut body = Vec::new();
    let close = loop {
        let (part, stop) = match p.parse_list(false) {
            Ok(parsed) => parsed,
            Err(e) => {
                p.env = saved;
                return Err(e);
            }
        };
        body.extend(part);
        match stop {
            Stop::Middle(middle) => {
                let mut node = operator(middle.unwrap_or_default(), true);
                node.atom = Some(AtomKind::Relation);
                body.push(node);
            }
            Stop::Right(close) => break close,
            stop => {
                p.env = saved;
                return Err(match stop {
                    Stop::Eof => p.error(ErrorKind::MissingRight),
                    stop => p.misplaced(&stop),
                });
            }
        }
    };
    p.env = saved;
    push(list, with_atom(AtomKind::Inner, NodeKind::Fenced { open: delimiter, close, body }))
}

pub(crate) fn named_fn(_: &mut TexParser, list: &mut Vec<Node>, name: &str, args: &[Arg]) -> Flowing {
    let content = str_arg(args, 0).unwrap_or(name).to_string();
    push(list, with_atom(AtomKind::Operator, NodeKind::Identifier { content: content.into(), font: FontStyle::Normal }))
}

pub(crate) fn named_op(_: &mut TexParser, list: &mut Vec<Node>, name: &str, args: &[Arg]) -> Flowing {
    let content = str_arg(args, 0).unwrap_or(name).replace("&thinsp;", "\u{2006}");
    push(
        list,
        with_atom(
            AtomKind::Operator,
            NodeKind::Operator {
                content: content.into(),
                font: FontStyle::Normal,
                stretchy: false,
                large: false,
                limits: true,
                movable_limits: true,
            },
        ),
    )
}

#[allow(clippy::ptr_arg)]
pub(crate) fn limits(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let flag = bool_arg(args, 0);
    let misplaced = |p: &TexParser| p.error(ErrorKind::MisplacedLimits);
    let Some(last) = list.last_mut() else { return Err(misplaced(p)) };
    let is_op = |node: &Node| {
        node.atom == Some(AtomKind::Operator) || matches!(node.kind, NodeKind::Operator { .. } | NodeKind::Op { .. })
    };
    let set = |node: &mut Node| match &mut node.kind {
        NodeKind::Operator { limits, movable_limits, .. } | NodeKind::Op { limits, movable_limits, .. } => {
            *limits = flag;
            *movable_limits = false;
        }
        _ => {
            let inner = std::mem::replace(node, empty_base());
            *node = with_atom(
                AtomKind::Operator,
                NodeKind::Op { body: vec![inner], limits: flag, movable_limits: false },
            );
        }
    };
    let kind = std::mem::replace(&mut last.kind, NodeKind::Row(Vec::new()));
    last.kind = match kind {
        NodeKind::Script { mut base, sub, sup } if is_op(&base) => {
            set(&mut base);
            if flag { NodeKind::UnderOver { base, under: sub, over: sup, scripts: true } } else { NodeKind::Script { base, sub, sup } }
        }
        NodeKind::UnderOver { mut base, under, over, scripts: true } if is_op(&base) => {
            set(&mut base);
            if flag { NodeKind::UnderOver { base, under, over, scripts: true } } else { NodeKind::Script { base, sub: under, sup: over } }
        }
        kind => {
            last.kind = kind;
            if !is_op(last) {
                return Err(misplaced(p));
            }
            set(last);
            return Ok(Flow::Continue);
        }
    };
    Ok(Flow::Continue)
}

pub(crate) fn over(p: &mut TexParser, _: &mut Vec<Node>, name: &str, args: &[Arg]) -> Flowing {
    let mut open = str_arg(args, 0).map(Cow::Borrowed);
    let mut close = str_arg(args, 1).map(Cow::Borrowed);
    let mut thickness = None;
    if open.is_some() || close.is_some() {
        thickness = Some(Length::em(0.0));
    } else if name.ends_with("withdelims") {
        open = p.delimiter(false)?;
        close = p.delimiter(false)?;
    }
    if name.starts_with("above") {
        thickness = Some(p.dimen()?);
    } else if name.starts_with("atop") {
        thickness = Some(Length::em(0.0));
    }
    Ok(Flow::Infix(Infix { open, close, thickness }))
}

pub(crate) fn frac(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let numerator = Box::new(p.parse_arg()?);
    let denominator = Box::new(p.parse_arg()?);
    push(list, Node::new(NodeKind::Frac { numerator, denominator, thickness: None, open: None, close: None, align: None }))
}

pub(crate) fn sqrt(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let saved = (p.in_root, p.root_up.take(), p.root_left.take());
    p.in_root = true;
    let index = p.parse_optional();
    let (up, left) = (p.root_up.take(), p.root_left.take());
    (p.in_root, p.root_up, p.root_left) = saved;
    let index = index?.map(Box::new);
    let radicand = Box::new(p.parse_arg()?);
    push(list, Node::new(NodeKind::Root { radicand, index, up, left }))
}

pub(crate) fn root(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let source = p.reader.read_up_to("of")?;
    let mut sub = p.nested(&source);
    sub.in_root = true;
    let index = Some(Box::new(group(sub.parse_all()?)));
    let radicand = Box::new(p.parse_arg()?);
    push(list, Node::new(NodeKind::Root { radicand, index, up: sub.root_up, left: sub.root_left }))
}

pub(crate) fn move_root(p: &mut TexParser, _: &mut Vec<Node>, name: &str, args: &[Arg]) -> Flowing {
    if !p.in_root {
        return Err(p.error(ErrorKind::Misplaced(format!("\\{name}"))));
    }
    if if str_arg(args, 0) == Some("upRoot") { p.root_up.is_some() } else { p.root_left.is_some() } {
        return Err(p.error(ErrorKind::MultipleMoveRoot));
    }
    let n: i32 = p.text_arg()?.trim().parse().map_err(|_| p.error(ErrorKind::IntegerArg))?;
    let shift = Some(Length::em(n as f32 / 15.0));
    if str_arg(args, 0) == Some("upRoot") { p.root_up = shift } else { p.root_left = shift }
    Ok(Flow::Continue)
}

pub(crate) fn accent(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let mut base = p.parse_arg()?;
    fix_movable_limits(&mut base);
    let accent = hex_char(str_arg(args, 0).unwrap_or_default()).into();
    push(list, with_atom(AtomKind::Ord, NodeKind::Accent { base: Box::new(base), accent, stretchy: bool_arg(args, 1) }))
}

pub(crate) fn under_over(p: &mut TexParser, list: &mut Vec<Node>, name: &str, args: &[Arg]) -> Flowing {
    let mark = Some(Box::new(operator(hex_char(str_arg(args, 0).unwrap_or_default()), true)));
    let base = Box::new(p.parse_arg()?);
    let (under, over) = if name.starts_with("over") { (None, mark) } else { (mark, None) };
    let node = Node::new(NodeKind::UnderOver { base, under, over, scripts: false });
    if bool_arg(args, 1) {
        return push(list, with_atom(AtomKind::Ord, NodeKind::Op { body: vec![node], limits: true, movable_limits: false }));
    }
    push(list, node)
}

pub(crate) fn overset(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let over = Some(Box::new(p.parse_arg()?));
    let mut base = p.parse_arg()?;
    fix_movable_limits(&mut base);
    push(list, Node::new(NodeKind::UnderOver { base: Box::new(base), under: None, over, scripts: false }))
}

pub(crate) fn underset(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let under = Some(Box::new(p.parse_arg()?));
    let mut base = p.parse_arg()?;
    fix_movable_limits(&mut base);
    push(list, Node::new(NodeKind::UnderOver { base: Box::new(base), under, over: None, scripts: false }))
}

pub(crate) fn overunderset(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let over = Some(Box::new(p.parse_arg()?));
    let under = Some(Box::new(p.parse_arg()?));
    let mut base = p.parse_arg()?;
    fix_movable_limits(&mut base);
    push(list, Node::new(NodeKind::UnderOver { base: Box::new(base), under, over, scripts: false }))
}

pub(crate) fn tex_atom(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let class = match args.first() {
        Some(Arg::Atom(class)) => *class,
        _ => AtomKind::Ord,
    };
    let body = contents(p.parse_arg()?);
    let kind = match class {
        AtomKind::Operator => NodeKind::Op { body, limits: true, movable_limits: true },
        _ => NodeKind::Row(body),
    };
    push(list, with_atom(class, kind))
}

pub(crate) fn vbox(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let source = p.text_arg()?;
    let mut sub = p.nested(&source);
    let body = sub.parse_all()?;
    let align = match str_arg(args, 0) {
        Some("top") => Align::Top,
        Some("center") => Align::Center,
        _ => Align::Bottom,
    };
    push(list, with_atom(AtomKind::Ord, NodeKind::Boxed { body, width: sub.env.hsize, align: Some(align), frame: false }))
}

pub(crate) fn hsize(p: &mut TexParser, _: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    if p.peek()? == Some(Lexeme::Char(Code::Other, '=')) {
        p.next()?;
    }
    p.env.hsize = Some(p.dimen()?);
    Ok(Flow::Continue)
}

pub(crate) fn par_box(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let align = match p.optional_text()?.as_deref().map(str::trim) {
        None | Some("c") => Align::Center,
        Some("t") => Align::Top,
        Some("b") => Align::Bottom,
        Some("m") => Align::Middle,
        Some(other) => return Err(p.error(ErrorKind::BadAlignment(other.into()))),
    };
    let width = Some(p.dimen()?);
    let text = p.text_arg()?;
    let body = p.internal_math(&text, None)?;
    push(list, Node::new(NodeKind::Boxed { body, width, align: Some(align), frame: false }))
}

pub(crate) fn break_align(p: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    if !p.env.in_table || !list.is_empty() {
        return Err(p.error(ErrorKind::Misplaced(format!("\\{name}"))));
    }
    let kind = match p.text_arg()?.trim() {
        "c" => 'c',
        "r" => 'r',
        "t" => 't',
        other => return Err(p.error(ErrorKind::BadAlignment(other.into()))),
    };
    let text = p.text_arg()?;
    let align = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            't' => Ok(Align::Top),
            'b' => Ok(Align::Bottom),
            'm' => Ok(Align::Middle),
            'c' => Ok(Align::Center),
            _ => Err(p.error(ErrorKind::BadAlignment(text.clone()))),
        })
        .collect::<Result<Vec<_>, ParseError>>()?;
    if kind == 'c' && align.len() > 1 {
        return Err(p.error(ErrorKind::BadAlignment(text)));
    }
    push(list, Node::new(NodeKind::BreakAlign { kind, align }))
}

pub(crate) fn hbox(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let text = p.text_arg()?;
    list.extend(p.internal_math(&text, font_arg(args, 1))?);
    Ok(Flow::Continue)
}

pub(crate) fn fbox(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let text = p.text_arg()?;
    let body = p.internal_math(&text, None)?;
    push(list, Node::new(NodeKind::Boxed { body, width: None, align: None, frame: true }))
}

pub(crate) fn frame_box(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let width = p.optional_length()?;
    let align = match p.optional_text()?.as_deref().map(str::trim) {
        Some("l") => Align::Left,
        Some("r") => Align::Right,
        _ => Align::Center,
    };
    let text = p.text_arg()?;
    let body = p.internal_math(&text, None)?;
    push(list, with_atom(AtomKind::Ord, NodeKind::Boxed { body, width, align: width.map(|_| align), frame: true }))
}

pub(crate) fn make_box(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let width = p.optional_length()?;
    let align = match p.optional_text()?.as_deref().map(|s| s.trim().to_lowercase()).as_deref() {
        Some("l") => Some(Align::Left),
        Some("r") => Some(Align::Right),
        _ => Some(Align::Center),
    };
    let text = p.text_arg()?;
    let body = p.internal_math(&text, None)?;
    push(list, Node::new(NodeKind::Boxed { body, width, align, frame: false }))
}

pub(crate) fn strut(_: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    push(
        list,
        Node::new(NodeKind::Rule {
            width: Length::em(0.0),
            height: Length { value: 8.6, unit: Unit::Pt },
            depth: Length { value: 3.0, unit: Unit::Pt },
            raise: None,
            blank: true,
        }),
    )
}

pub(crate) fn phantom(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let body = Box::new(p.parse_arg()?);
    let vertical = num_arg(args, 0) == Some(1.0);
    let horizontal = num_arg(args, 1) == Some(1.0);
    push(list, with_atom(AtomKind::Ord, NodeKind::Phantom { body, keep_width: !vertical, keep_height: !horizontal }))
}

pub(crate) fn smash(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let (height, depth) = match p.optional_text()?.as_deref().map(str::trim) {
        Some("b") => (false, true),
        Some("t") => (true, false),
        _ => (true, true),
    };
    let body = Box::new(p.parse_arg()?);
    push(list, with_atom(AtomKind::Ord, NodeKind::Smash { body, height, depth }))
}

pub(crate) fn lap(p: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    let body = Box::new(p.parse_arg()?);
    push(list, with_atom(AtomKind::Ord, NodeKind::Lap { body, left: name == "llap" }))
}

pub(crate) fn raise_lower(p: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    let mut dy = p.dimen()?;
    if name == "lower" {
        dy.value = -dy.value;
    }
    let body = Box::new(p.parse_arg()?);
    push(list, Node::new(NodeKind::Shift { body, dx: None, dy: Some(dy) }))
}

pub(crate) fn move_left_right(p: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    let mut dx = p.dimen()?;
    if name == "moveleft" {
        dx.value = -dx.value;
    }
    let body = Box::new(p.parse_arg()?);
    push(list, Node::new(NodeKind::Shift { body, dx: Some(dx), dy: None }))
}

pub(crate) fn hskip(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let width = p.dimen()?;
    push(list, Node::new(NodeKind::Space { width, no_break: bool_arg(args, 0) }))
}

pub(crate) fn nonscript(_: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    push(list, Node::new(NodeKind::Nonscript))
}

pub(crate) fn rule(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let (width, height, depth) = (p.dimen()?, p.dimen()?, p.dimen()?);
    push(list, Node::new(NodeKind::Rule { width, height, depth, raise: None, blank: str_arg(args, 0) == Some("blank") }))
}

pub(crate) fn latex_rule(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let raise = p.optional_length()?;
    let (width, height) = (p.dimen()?, p.dimen()?);
    push(list, Node::new(NodeKind::Rule { width, height, depth: Length::em(0.0), raise, blank: false }))
}

pub(crate) fn make_big(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let class = match args.first() {
        Some(Arg::Atom(class)) => *class,
        _ => AtomKind::Ord,
    };
    let size = num_arg(args, 1).unwrap_or(1.0) * P_HEIGHT;
    let content = p.delimiter(true)?;
    push(list, with_atom(class, NodeKind::BigDelimiter { content, size }))
}

pub(crate) fn build_rel(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let source = p.reader.read_up_to("over")?;
    let over = Some(Box::new(group(p.sub_parse(&source)?)));
    let base = Box::new(p.parse_arg()?);
    push(list, with_atom(AtomKind::Relation, NodeKind::UnderOver { base, under: None, over, scripts: false }))
}

pub(crate) fn not(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let mut node = p.parse_arg()?;
    let remap = match &node.kind {
        NodeKind::Operator { content, .. } | NodeKind::Identifier { content, .. } => p.not_remap(content),
        _ => None,
    };
    match &mut node.kind {
        NodeKind::Operator { content, .. } | NodeKind::Identifier { content, .. } if remap.is_some() =>
            *content = Cow::Borrowed(remap.unwrap_or_default()),
        NodeKind::Operator { content, .. } | NodeKind::Identifier { content, .. } if content.chars().count() == 1 =>
            *content = Cow::Owned(format!("{content}\u{338}")),
        _ => 
            node = Node { atom: node.atom, kind: NodeKind::Not(Box::new(node)), raw_pos: 0 },
    }
    push(list, node)
}

pub(crate) fn dots(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let binary = |c: char| "+-=<>*:".contains(c) || ('\u{2190}'..='\u{22ff}').contains(&c);
    let centered = match p.peek()? {
        Some(Lexeme::Char(_, c)) => binary(c),
        Some(Lexeme::Word(name)) => matches!(
            p.symbol(&name).map(|node| &node.kind),
            Some(NodeKind::Operator { content, large: false, .. }) if content.chars().next().is_some_and(binary)
        ),
        _ => false,
    };
    push(list, operator(if centered { "\u{22ef}" } else { "\u{2026}" }, false))
}

pub(crate) fn matrix(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    if p.next()? != Some(Lexeme::Char(Code::GBegin, '{')) {
        return Err(p.error(ErrorKind::MissingArgument));
    }
    let non_empty = |i| str_arg(args, i).filter(|s| !s.is_empty()).map(Cow::Borrowed);
    let mut table = Table { open: non_empty(0), close: non_empty(1), ..Table::default() };
    if let Some(align) = str_arg(args, 2) {
        table.columns = align
            .split_whitespace()
            .map(|a| Column {
                align: match a {
                    "left" => Align::Left,
                    "right" => Align::Right,
                    _ => Align::Center,
                },
                width: None,
            })
            .collect();
    }
    if let Some(spacing) = str_arg(args, 3) {
        table.column_spacing = spacing.split_whitespace().map(|s| p.length(s)).collect::<Result<_, ParseError>>()?;
    }
    if let Some(spacing) = str_arg(args, 4) {
        table.row_spacing = p.length(spacing)?;
    }
    table.display = str_arg(args, 5) == Some("D");
    table.cases = bool_arg(args, 6);
    table.numbered = str_arg(args, 7).is_some();
    table.tag_left = str_arg(args, 7) == Some("left");
    let node = p.table(table, None)?;
    push(list, node)
}

pub(crate) fn cr(p: &mut TexParser, _: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    if p.env.in_table { Ok(Flow::Stop(Stop::Row(None))) } else { Err(p.error(ErrorKind::Misplaced("\\cr".into()))) }
}

pub(crate) fn cr_latex(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let mut gap = None;
    if !bool_arg(args, 0) {
        if p.reader.at_char('*') {
            p.reader.read_star();
        }
        if p.reader.at_char('[') {
            gap = p.optional_length()?;
        }
    }
    if p.env.in_table {
        return Ok(Flow::Stop(Stop::Row(gap)));
    }
    push(list, Node::new(NodeKind::Break(LineBreak::Newline)))
}

pub(crate) fn hline(p: &mut TexParser, list: &mut Vec<Node>, name: &str, args: &[Arg]) -> Flowing {
    if !p.env.in_table || !list.is_empty() {
        return Err(p.error(ErrorKind::Misplaced(format!("\\{name}"))));
    }
    push(list, Node::new(NodeKind::HLine(if str_arg(args, 0) == Some("dashed") { Line::Dashed } else { Line::Solid })))
}

pub(crate) fn hfill(p: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    if !p.env.in_table {
        return Err(p.error(ErrorKind::Misplaced(format!("\\{name}"))));
    }
    push(list, Node::new(NodeKind::HFill))
}

pub(crate) fn new_column_type(p: &mut TexParser, _: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let name = p.text_arg()?;
    let count = p.optional_text()?.unwrap_or_else(|| "0".into());
    let template = p.text_arg()?;
    let mut chars = name.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return Err(p.error(ErrorKind::BadColumn(name)));
    };
    let count = count.trim().parse().map_err(|_| p.error(ErrorKind::IntegerArg))?;
    p.column_types.insert(c, (count, template));
    Ok(Flow::Continue)
}

pub(crate) fn begin_end(p: &mut TexParser, list: &mut Vec<Node>, name: &str, _: &[Arg]) -> Flowing {
    let env = p.text_arg()?.trim().to_string();
    if env.contains('\\') {
        return Err(p.error(ErrorKind::InvalidEnvironment(env)));
    }
    if name == "end" {
        return Ok(Flow::Stop(Stop::End(env)));
    }
    let handler = p.environment(&env).ok_or_else(|| p.error(ErrorKind::UnknownEnvironment(env.clone())))?;
    let node = (handler.run)(p, &env, handler.args)?;
    push(list, node)
}

pub(crate) fn equation(p: &mut TexParser, name: &str, args: &[Arg]) -> Result<Node, ParseError> {
    let numbered = bool_arg(args, 0);
    let display = !matches!(args.get(1), Some(Arg::Bool(false)));
    let body = p.parse_env(name)?;
    Ok(Node::new(NodeKind::Equation { body, numbered, display }))
}

pub(crate) fn aligned_array(p: &mut TexParser, name: &str, args: &[Arg]) -> Result<Node, ParseError> {
    let valign = p.optional_valign()?;
    let mut table = Table { valign, display: str_arg(args, 0) == Some("D"), ..Table::default() };
    let mut spec: Vec<char> = p.text_arg()?.chars().collect();
    let mut i = 0;
    let mut expansions = 0;
    let braced = |spec: &[char], i: &mut usize| -> Option<String> {
        while spec.get(*i).is_some_and(|c| c.is_whitespace()) {
            *i += 1;
        }
        if spec.get(*i) != Some(&'{') {
            return None;
        }
        let start = *i + 1;
        let mut depth = 0;
        while let Some(&c) = spec.get(*i) {
            match c {
                '{' => depth += 1,
                '}' if depth == 1 => {
                    *i += 1;
                    return Some(spec[start..*i - 1].iter().collect());
                }
                '}' => depth -= 1,
                _ => {}
            }
            *i += 1;
        }
        None
    };
    while i < spec.len() {
        let c = spec[i];
        i += 1;
        let bad = |p: &TexParser| p.error(ErrorKind::BadColumn(c.to_string()));
        match c {
            'l' | 'c' | 'r' => table.columns.push(Column {
                align: match c {
                    'l' => Align::Left,
                    'r' => Align::Right,
                    _ => Align::Center,
                },
                width: None,
            }),
            'p' | 'm' | 'b' | 'X' => {
                let width = braced(&spec, &mut i).ok_or_else(|| bad(p))?;
                let align = match c {
                    'p' => Align::Top,
                    'b' => Align::Bottom,
                    _ => Align::Middle,
                };
                let width = if c == 'X' { None } else { Some(p.length(&width)?) };
                table.columns.push(Column { align, width });
            }
            'w' | 'W' => {
                let align = braced(&spec, &mut i).ok_or_else(|| bad(p))?;
                let width = braced(&spec, &mut i).ok_or_else(|| bad(p))?;
                let align = match align.trim() {
                    "l" => Align::Left,
                    "r" => Align::Right,
                    _ => Align::Center,
                };
                table.columns.push(Column { align, width: Some(p.length(&width)?) });
            }
            '|' | ':' => {
                let line = if c == '|' { Line::Solid } else { Line::Dashed };
                match table.columns.len() {
                    0 => table.frame[3] = line,
                    n => {
                        table.column_lines.resize(n, Line::None);
                        table.column_lines[n - 1] = line;
                    }
                }
            }
            '@' | '!' | '>' | '<' => {
                braced(&spec, &mut i).ok_or_else(|| bad(p))?;
            }
            '*' => {
                let count: usize = braced(&spec, &mut i).and_then(|n| n.trim().parse().ok()).ok_or_else(|| bad(p))?;
                let body: Vec<char> = braced(&spec, &mut i).ok_or_else(|| bad(p))?.chars().collect();
                expansions += 1;
                if expansions > 100 || count * body.len() > 1000 {
                    return Err(bad(p));
                }
                spec.splice(i..i, body.repeat(count));
            }
            c if c.is_whitespace() => {}
            c => {
                let (count, template) = p.column_types.get(&c).cloned().ok_or_else(|| bad(p))?;
                let mut body = template;
                for n in 1..=count {
                    let arg = braced(&spec, &mut i).ok_or_else(|| bad(p))?;
                    body = body.replace(&format!("#{n}"), &arg);
                }
                expansions += 1;
                if expansions > 100 {
                    return Err(bad(p));
                }
                spec.splice(i..i, body.chars());
            }
        }
    }
    if table.column_lines.len() == table.columns.len() && !table.columns.is_empty() {
        table.frame[1] = table.column_lines.pop().unwrap_or(Line::None);
    }
    p.table(table, Some(name))
}

/// Columns from the `l`, `c` and `r` letters of `spec`.
pub(crate) fn columns(spec: &str) -> Vec<Column> {
    spec.chars()
        .filter_map(|c| match c {
            'l' => Some(Align::Left),
            'c' => Some(Align::Center),
            'r' => Some(Align::Right),
            _ => None,
        })
        .map(|align| Column { align, width: None })
        .collect()
}

pub(crate) fn eqn_table(p: &TexParser, numbered: bool, align: &str, spacing: Option<&str>) -> Result<Table, ParseError> {
    let column_spacing = spacing.unwrap_or("1em").split_whitespace().map(|s| p.length(s)).collect::<Result<_, ParseError>>()?;
    Ok(Table {
        columns: columns(align),
        column_spacing,
        row_spacing: Length { value: 3.0, unit: Unit::Pt },
        display: true,
        numbered,
        ..Table::default()
    })
}

/// Parses the rows and repeats the column pattern up to the longest row, as MathJax's `EqnArrayItem` does.
pub(crate) fn eqn_rows(p: &mut TexParser, table: Table, name: &str) -> Result<Node, ParseError> {
    let mut node = p.table(table, Some(name))?;
    if let NodeKind::Table(t) = &mut node.kind {
        let n = t.rows.iter().map(Vec::len).max().unwrap_or(0);
        if t.columns.len() > 1 && n > 0 {
            t.columns = t.columns.iter().cycle().take(n).cloned().collect();
        }
        if t.column_spacing.len() > 1 && n > 1 {
            t.column_spacing = t.column_spacing.iter().cycle().take(n - 1).copied().collect();
        }
    }
    Ok(node)
}

pub(crate) fn eqn_array(p: &mut TexParser, name: &str, args: &[Arg]) -> Result<Node, ParseError> {
    let table = eqn_table(p, bool_arg(args, 0), str_arg(args, 2).unwrap_or("rcl"), str_arg(args, 4))?;
    eqn_rows(p, table, name)
}

/// Matrix-like environments: `matrix`, `pmatrix`, `cases`, `subarray` and others.
pub(crate) fn array(p: &mut TexParser, name: &str, args: &[Arg]) -> Result<Node, ParseError> {
    let align = match str_arg(args, 2) {
        Some(align) => align.to_string(),
        None => p.text_arg()?,
    };
    let fence = |p: &TexParser, i: usize| -> Result<Option<Cow<'static, str>>, ParseError> {
        let Some(key) = str_arg(args, i) else { return Ok(None) };
        let delimiter = p.delimiter_entry(key).ok_or_else(|| p.error(ErrorKind::MissingDelimiter))?;
        Ok((!delimiter.content.is_empty()).then_some(Cow::Borrowed(delimiter.content)))
    };
    let column_spacing = str_arg(args, 3).unwrap_or("1em").split_whitespace().map(|s| p.length(s)).collect::<Result<_, ParseError>>()?;
    let table = Table {
        columns: columns(&align),
        column_spacing,
        row_spacing: p.length(str_arg(args, 4).unwrap_or("4pt"))?,
        open: fence(p, 0)?,
        close: fence(p, 1)?,
        display: str_arg(args, 5) == Some("D"),
        ..Table::default()
    };
    let node = p.table(table, Some(name))?;
    Ok(match str_arg(args, 5) {
        Some("S") => Node::new(NodeKind::Style { style: MathStyle::Script, body: vec![node] }),
        _ => node,
    })
}

pub(crate) fn indent_align(p: &mut TexParser, name: &str, _: &[Arg]) -> Result<Node, ParseError> {
    let first = p.optional_length()?;
    let shift = p.optional_length()?;
    let last = p.optional_length()?;
    let lcr = p.text_arg()?;
    let mut align = lcr
        .trim()
        .chars()
        .map(|c| match c {
            'l' => Ok(Align::Left),
            'c' => Ok(Align::Center),
            'r' => Ok(Align::Right),
            _ => Err(p.error(ErrorKind::BadAlignment(lcr.clone()))),
        })
        .collect::<Result<Vec<_>, ParseError>>()?;
    if align.len() > 3 {
        return Err(p.error(ErrorKind::BadAlignment(lcr)));
    }
    if align.len() == 1 {
        align.push(align[0]);
    }
    let body = p.parse_env(name)?;
    Ok(Node::new(NodeKind::IndentAlign { body, first, shift: shift.or(first), last, align }))
}

pub(crate) fn handle_no_tag(_: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    push(list, Node::new(NodeKind::NoTag))
}

pub(crate) fn handle_label(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let label = p.text_arg()?;
    if label.is_empty() {
        return Ok(Flow::Continue);
    }
    push(list, Node::new(NodeKind::Label(label)))
}

pub(crate) fn handle_ref(p: &mut TexParser, list: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let label = p.text_arg()?;
    push(list, Node::new(NodeKind::Ref { label, eq: bool_arg(args, 0) }))
}

pub(crate) fn macro_template(p: &mut TexParser, _: &mut Vec<Node>, _: &str, args: &[Arg]) -> Flowing {
    let template = str_arg(args, 0).unwrap_or_default();
    let count = num_arg(args, 1).unwrap_or(0.0) as usize;
    p.reader.insert_macro(template, count, str_arg(args, 2), p.pos)?;
    Ok(Flow::Continue)
}

pub(crate) fn math_choice(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let choices = [p.parse_arg()?, p.parse_arg()?, p.parse_arg()?, p.parse_arg()?];
    push(list, Node::new(NodeKind::Choice(Box::new(choices))))
}

pub(crate) fn mml_token(p: &mut TexParser, list: &mut Vec<Node>, _: &str, _: &[Arg]) -> Flowing {
    let tag = p.text_arg()?.trim().to_string();
    let attr_text = p.optional_text()?.unwrap_or_default();
    let text = p.text_arg()?;
    if !["mi", "mn", "mo", "ms", "mtext", "mspace", "mglyph"].contains(&tag.as_str()) {
        return Err(p.error(ErrorKind::NotMathMLToken(tag)));
    }
    let mut attrs = Vec::new();
    let mut rest = attr_text.trim_start();
    while !rest.is_empty() {
        let name_len = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        let invalid = || p.error(ErrorKind::InvalidMathMLAttr(rest.split(['=', ' ']).next().unwrap_or("").into()));
        let after = rest[name_len..].trim_start();
        if name_len == 0 || !after.starts_with('=') {
            return Err(invalid());
        }
        let value_part = after[1..].trim_start();
        let (value, tail) = match value_part.chars().next() {
            Some(q @ ('"' | '\'')) => {
                let end = value_part[1..].find(q).ok_or_else(invalid)? + 1;
                (&value_part[1..end], &value_part[end + 1..])
            }
            _ => {
                let end = value_part.find([' ', ',', '\n']).unwrap_or(value_part.len());
                (&value_part[..end], &value_part[end..])
            }
        };
        attrs.push((rest[..name_len].to_string(), value.to_string()));
        rest = tail.trim_start().trim_start_matches(',').trim_start();
    }
    push(list, Node::new(NodeKind::Token { tag, attrs, text }))
}
