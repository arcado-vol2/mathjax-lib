use crate::node::*;
use crate::packages::Tables;
use crate::token::*;
use crate::{ErrorKind, ParseError};
use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;


#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arg {
    Null,
    Bool(bool),
    Num(f32),
    Str(&'static str),
    Atom(AtomKind),
    Font(FontStyle),
    Break(LineBreak),
    Align(Align),
}

pub fn str_arg(args: &[Arg], i: usize) -> Option<&'static str> {
    match args.get(i) {
        Some(Arg::Str(s)) => Some(s),
        _ => None,
    }
}

pub fn num_arg(args: &[Arg], i: usize) -> Option<f32> {
    match args.get(i) {
        Some(Arg::Num(n)) => Some(*n),
        _ => None,
    }
}

pub fn bool_arg(args: &[Arg], i: usize) -> bool {
    matches!(args.get(i), Some(Arg::Bool(true)))
}

pub fn font_arg(args: &[Arg], i: usize) -> Option<FontStyle> {
    match args.get(i) {
        Some(Arg::Font(f)) => Some(*f),
        _ => None,
    }
}

pub struct Handler {
    pub run: fn(&mut TexParser, &mut Vec<Node>, &str, &'static [Arg]) -> Result<Flow, ParseError>,
    pub args: &'static [Arg],
}

pub struct EnvHandler {
    pub run: fn(&mut TexParser, &str, &'static [Arg]) -> Result<Node, ParseError>,
    pub args: &'static [Arg],
}

pub struct Delimiter {
    pub content: &'static str,
    pub atom: Option<AtomKind>,
}

/// What a handler asks the list being parsed to do next.
#[derive(Debug)]
pub enum Flow {
    Continue,
    Stop(Stop),
    /// Wrap the rest of the current list.
    Wrap(Wrap),
    /// Everything parsed so far becomes the numerator.
    Infix(Infix),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    Eof,
    Close,
    Bracket,
    Right(Option<Cow<'static, str>>),
    Middle(Option<Cow<'static, str>>),
    End(String),
    Cell,
    Row(Option<Length>),
}

#[derive(Debug)]
pub enum Wrap {
    Style(MathStyle),
    Size(f32),
}

#[derive(Debug)]
pub struct Infix {
    pub open: Option<Cow<'static, str>>,
    pub close: Option<Cow<'static, str>>,
    pub thickness: Option<Length>,
}

/// State scoped to a brace group.
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub font: Option<FontStyle>,
    pub italic_font: Option<FontStyle>,
    pub multi_letter: bool,
    /// `-` and `*` are letters, as inside `\operatorname`.
    pub operator_letters: bool,
    pub in_table: bool,
    /// Inside `multline`, where `\shoveleft` and `\shoveright` are allowed.
    pub multline: bool,
    pub hsize: Option<Length>,
}

pub struct TexParser {
    pub reader: Reader,
    /// Packages in the order they were added; later ones take precedence.
    pub packages: Rc<[&'static Tables]>,
    pub pos: usize,
    pub env: Env,
    pub in_root: bool,
    pub root_up: Option<Length>,
    pub root_left: Option<Length>,
    pub column_types: HashMap<char, (usize, String)>,
}

pub fn group(mut nodes: Vec<Node>) -> Node {
    if nodes.len() == 1 { nodes.pop().unwrap() } else { Node::row(nodes) }
}

pub fn contents(node: Node) -> Vec<Node> {
    match node.kind {
        NodeKind::Row(nodes) if node.atom.is_none() || node.atom == Some(AtomKind::Ord) => nodes,
        _ => vec![node],
    }
}

pub fn operator(content: impl Into<Cow<'static, str>>, stretchy: bool) -> Node {
    Node::new(NodeKind::Operator {
        content: content.into(),
        font: FontStyle::Normal,
        stretchy,
        large: false,
        limits: false,
        movable_limits: false,
    })
}

impl TexParser {
    pub fn new(src: &str, packages: Rc<[&'static Tables]>) -> Self {
        Self {
            reader: Reader::new(src),
            packages,
            pos: 0,
            env: Env::default(),
            in_root: false,
            root_up: None,
            root_left: None,
            column_types: HashMap::new(),
        }
    }

    /// A parser over `src` that inherits macros and fonts and reports positions at the current command.
    pub fn nested(&self, src: &str) -> Self {
        Self {
            reader: self.reader.nested(src, self.pos),
            pos: self.pos,
            env: Env { in_table: false, ..self.env.clone() },
            column_types: self.column_types.clone(),
            ..Self::new("", self.packages.clone())
        }
    }

    fn lookup<T>(&self, find: impl Fn(&'static Tables) -> Option<&'static T>) -> Option<&'static T> {
        self.packages.iter().rev().find_map(|tables| find(tables))
    }

    pub fn symbol(&self, name: &str) -> Option<&'static Node> {
        self.lookup(|t| t.symbols.get(name))
    }

    pub fn macro_handler(&self, name: &str) -> Option<&'static Handler> {
        self.lookup(|t| t.macros.get(name))
    }

    pub fn delimiter_entry(&self, key: &str) -> Option<&'static Delimiter> {
        self.lookup(|t| t.delimiters.get(key))
    }

    pub fn environment(&self, name: &str) -> Option<&'static EnvHandler> {
        self.lookup(|t| t.environments.get(name))
    }

    pub fn special(&self, c: char) -> Option<&'static Handler> {
        self.lookup(|t| t.special.get(&c))
    }

    pub fn not_remap(&self, content: &str) -> Option<&'static str> {
        self.lookup(|t| t.not_remap.get(content)).copied()
    }

    pub fn error(&self, kind: ErrorKind) -> ParseError {
        ParseError { kind, pos: self.pos }
    }

    pub fn misplaced(&self, stop: &Stop) -> ParseError {
        self.error(match stop {
            Stop::Eof => ErrorKind::MissingArgument,
            Stop::Close => ErrorKind::ExtraCloseBrace,
            Stop::Bracket => ErrorKind::Misplaced("]".into()),
            Stop::Right(_) => ErrorKind::Misplaced("\\right".into()),
            Stop::Middle(_) => ErrorKind::Misplaced("\\middle".into()),
            Stop::End(name) => ErrorKind::Misplaced(format!("\\end{{{name}}}")),
            Stop::Cell => ErrorKind::Misplaced("&".into()),
            Stop::Row(_) => ErrorKind::Misplaced("\\\\".into()),
        })
    }

    pub fn next(&mut self) -> Result<Option<Lexeme>, ParseError> {
        loop {
            match self.reader.next_expanded()? {
                None => return Ok(None),
                Some((Lexeme::Space, _)) => continue,
                Some((lexeme, pos)) => {
                    self.pos = pos;
                    return Ok(Some(lexeme));
                }
            }
        }
    }

    pub fn peek(&mut self) -> Result<Option<Lexeme>, ParseError> {
        let (mark, pos) = (self.reader.mark(), self.pos);
        let next = self.next();
        self.reader.reset(mark);
        self.pos = pos;
        next
    }

    pub fn parse_all(&mut self) -> Result<Vec<Node>, ParseError> {
        let (nodes, stop) = self.parse_list(false)?;
        match stop {
            Stop::Eof => Ok(nodes),
            stop => Err(self.misplaced(&stop)),
        }
    }

    pub fn sub_parse(&mut self, src: &str) -> Result<Vec<Node>, ParseError> {
        self.nested(src).parse_all()
    }

    /// Parses until something stops the list: end of input, `}`, `&`, `\\`, `\right`, `\end`,
    /// or `]` when `bracket` is set.
    pub fn parse_list(&mut self, bracket: bool) -> Result<(Vec<Node>, Stop), ParseError> {
        let mut list = Vec::new();
        let mut infix: Option<(Infix, Vec<Node>)> = None;
        let stop = loop {
            let Some(lexeme) = self.next()? else { break Stop::Eof };
            if bracket && lexeme == Lexeme::Char(Code::Other, ']') {
                break Stop::Bracket;
            }
            match self.dispatch(&mut list, lexeme)? {
                Flow::Continue => {}
                Flow::Stop(stop) => break stop,
                Flow::Wrap(wrap) => {
                    let (body, stop) = self.parse_list(bracket)?;
                    list.push(Node::new(match wrap {
                        Wrap::Style(style) => NodeKind::Style { style, body },
                        Wrap::Size(scale) => NodeKind::Size { scale, body },
                    }));
                    break stop;
                }
                Flow::Infix(next) => {
                    if infix.is_some() {
                        return Err(self.error(ErrorKind::AmbiguousInfix));
                    }
                    infix = Some((next, std::mem::take(&mut list)));
                }
            }
        };
        if let Some((Infix { open, close, thickness }, numerator)) = infix {
            list = vec![Node::new(NodeKind::Frac {
                numerator: Box::new(group(numerator)),
                denominator: Box::new(group(list)),
                thickness,
                open,
                close,
                align: None,
            })];
        }
        Ok((list, stop))
    }

    fn dispatch(&mut self, list: &mut Vec<Node>, lexeme: Lexeme) -> Result<Flow, ParseError> {
        let pos = self.pos;
        let start = list.len();
        let flow = match lexeme {
            Lexeme::Space => Flow::Continue,
            Lexeme::Word(name) => self.command(list, &name)?,
            Lexeme::Control(c) => self.command(list, &c.to_string())?,
            Lexeme::Char(code, c) => match self.special(c) {
                Some(handler) => (handler.run)(self, list, &c.to_string(), handler.args)?,
                None => {
                    list.push(self.char_node(code, c, true)?);
                    Flow::Continue
                }
            },
        };
        for node in list.iter_mut().skip(start) {
            if node.raw_pos == 0 {
                node.raw_pos = pos;
            }
        }
        Ok(flow)
    }

    fn command(&mut self, list: &mut Vec<Node>, name: &str) -> Result<Flow, ParseError> {
        if let Some(symbol) = self.symbol(name) {
            let mut node = symbol.clone();
            node.raw_pos = self.pos;
            if let NodeKind::Identifier { font, .. } = &mut node.kind {
                *font = match *font {
                    FontStyle::Italic => self.env.italic_font.unwrap_or(FontStyle::Italic),
                    other => self.env.font.unwrap_or(other),
                };
            }
            list.push(node);
            return Ok(Flow::Continue);
        }
        if let Some(handler) = self.macro_handler(name) {
            return (handler.run)(self, list, name, handler.args);
        }
        if let Some(delimiter) = self.delimiter_entry(&format!("\\{name}")) {
            let mut node = operator(delimiter.content, false);
            node.atom = delimiter.atom;
            list.push(node);
            return Ok(Flow::Continue);
        }
        Err(self.error(ErrorKind::UnknownCommand(name.to_string())))
    }

    /// Builds the node for a plain char; with `merge`, letter runs (in multi-letter mode)
    /// and digit runs become one token.
    fn char_node(&mut self, code: Code, c: char, merge: bool) -> Result<Node, ParseError> {
        let next_char = |p: &mut Self| -> Result<Option<char>, ParseError> {
            Ok(match p.reader.peek_expanded()? {
                Some((Lexeme::Char(_, ch), _)) => Some(ch),
                _ => None,
            })
        };
        if code == Code::Letter || self.env.operator_letters && matches!(c, '-' | '*') {
            let mut content = c.to_string();
            while merge && self.env.multi_letter {
                match next_char(self)? {
                    Some(ch) if ch.is_ascii_alphabetic() || self.env.operator_letters && (ch.is_ascii_digit() || matches!(ch, '-' | '*')) => {
                        content.push(ch);
                        self.reader.next_expanded()?;
                    }
                    _ => break,
                }
            }
            let font = self.env.font.unwrap_or(FontStyle::Italic);
            return Ok(Node::new(NodeKind::Identifier { content: content.into(), font }));
        }
        let starts_number = c.is_ascii_digit() || c == '.' && merge && next_char(self)?.is_some_and(|ch| ch.is_ascii_digit());
        if starts_number {
            let mut content = c.to_string();
            let mut dot = c == '.';
            if merge {
                loop {
                    match next_char(self)? {
                        Some(ch) if ch.is_ascii_digit() || ch == '.' && !dot => {
                            dot |= ch == '.';
                            content.push(ch);
                            self.reader.next_expanded()?;
                        }
                        _ => break,
                    }
                }
            }
            let font = self.env.font.unwrap_or(FontStyle::Normal);
            return Ok(Node::new(NodeKind::Number { content: content.into(), font }));
        }
        if let Some(delimiter) = self.delimiter_entry(c.to_string().as_str()) {
            let mut node = operator(delimiter.content, false);
            node.atom = delimiter.atom;
            return Ok(node);
        }
        Ok(operator(
            match c {
                '-' => "\u{2212}".to_string(),
                '*' => "\u{2217}".to_string(),
                '`' => "\u{2018}".to_string(),
                c => c.to_string(),
            },
            false,
        ))
    }

    /// Parses one argument: a brace group, a single char or a whole command.
    pub fn parse_arg(&mut self) -> Result<Node, ParseError> {
        let lexeme = self.next()?.ok_or_else(|| self.error(ErrorKind::MissingArgument))?;
        if let Lexeme::Char(code, c) = lexeme
            && self.special(c).is_none()
        {
            let mut node = self.char_node(code, c, false)?;
            node.raw_pos = self.pos;
            return Ok(node);
        }
        let saved = std::mem::replace(&mut self.env.in_table, false);
        let mut list = Vec::new();
        let flow = self.dispatch(&mut list, lexeme);
        self.env.in_table = saved;
        match flow? {
            Flow::Continue | Flow::Wrap(_) => Ok(group(list)),
            Flow::Stop(stop) => Err(self.misplaced(&stop)),
            Flow::Infix(_) => Err(self.error(ErrorKind::AmbiguousInfix)),
        }
    }

    pub fn parse_optional(&mut self) -> Result<Option<Node>, ParseError> {
        if self.peek()? != Some(Lexeme::Char(Code::Other, '[')) {
            return Ok(None);
        }
        self.next()?;
        let saved = std::mem::replace(&mut self.env.in_table, false);
        let result = self.parse_list(true);
        self.env.in_table = saved;
        match result? {
            (nodes, Stop::Bracket) => Ok(Some(group(nodes))),
            (_, Stop::Eof) => Err(self.error(ErrorKind::MissingCloseBracket)),
            (_, stop) => Err(self.misplaced(&stop)),
        }
    }

    /// Parses an environment body up to `\end{name}`.
    pub fn parse_env(&mut self, name: &str) -> Result<Vec<Node>, ParseError> {
        let saved = self.env.clone();
        self.env.in_table = false;
        let result = self.parse_list(false);
        self.env = saved;
        match result? {
            (nodes, Stop::End(end)) if end == name => Ok(nodes),
            (_, Stop::End(end)) => Err(self.error(ErrorKind::EnvironmentMismatch(name.into(), end))),
            (_, Stop::Eof) => Err(self.error(ErrorKind::MissingEnd(name.into()))),
            (_, stop) => Err(self.misplaced(&stop)),
        }
    }

    pub fn text_arg(&mut self) -> Result<String, ParseError> {
        Ok(toks_to_string(&self.reader.read_group()?))
    }

    pub fn optional_text(&mut self) -> Result<Option<String>, ParseError> {
        Ok(self.reader.read_optional()?.map(|toks| toks_to_string(&toks)))
    }

    /// Reads the optional `[t]`, `[b]` or `[c]` vertical alignment of an array.
    pub fn optional_valign(&mut self) -> Result<Option<Align>, ParseError> {
        match self.optional_text()?.as_deref().map(str::trim) {
            Some("t") => Ok(Some(Align::Top)),
            Some("b") => Ok(Some(Align::Bottom)),
            Some("c" | "m") => Ok(Some(Align::Center)),
            None => Ok(None),
            Some(other) => Err(self.error(ErrorKind::BadAlignment(other.into()))),
        }
    }

    pub fn length(&self, s: &str) -> Result<Length, ParseError> {
        Length::parse(s).ok_or_else(|| self.error(ErrorKind::BadDimension(s.into())))
    }

    pub fn optional_length(&mut self) -> Result<Option<Length>, ParseError> {
        match self.optional_text()? {
            Some(s) if !s.trim().is_empty() => self.length(&s).map(Some),
            _ => Ok(None),
        }
    }

    pub fn dimen(&mut self) -> Result<Length, ParseError> {
        let s = self.reader.read_dimen()?;
        self.length(&s)
    }

    /// Reads a delimiter for `\left`, `\big` and similar; `.` gives `None`.
    pub fn delimiter(&mut self, braces: bool) -> Result<Option<Cow<'static, str>>, ParseError> {
        let missing = |p: &Self| p.error(ErrorKind::MissingDelimiter);
        let mut lexeme = self.next()?.ok_or_else(|| missing(self))?;
        let braced = braces && lexeme == Lexeme::Char(Code::GBegin, '{');
        if braced {
            lexeme = self.next()?.ok_or_else(|| missing(self))?;
        }
        let key = match lexeme {
            Lexeme::Char(_, c) => c.to_string(),
            Lexeme::Word(w) => format!("\\{w}"),
            Lexeme::Control(c) => format!("\\{c}"),
            Lexeme::Space => String::new(),
        };
        let delimiter = self.delimiter_entry(&key).ok_or_else(|| missing(self))?;
        if braced && self.next()? != Some(Lexeme::Char(Code::GEnd, '}')) {
            return Err(self.error(ErrorKind::MissingCloseBrace));
        }
        Ok((!delimiter.content.is_empty()).then_some(Cow::Borrowed(delimiter.content)))
    }

    /// Text-mode content of `\text`, `\hbox` and similar, with `$...$` and `\(...\)` parsed as math.
    pub fn internal_math(&mut self, text: &str, font: Option<FontStyle>) -> Result<Vec<Node>, ParseError> {
        let font = font.unwrap_or(FontStyle::Normal);
        let mut nodes = Vec::new();
        let mut buf = String::new();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        let flush = |buf: &mut String, nodes: &mut Vec<Node>| {
            if !buf.is_empty() {
                nodes.push(Node::new(NodeKind::Text { content: std::mem::take(buf).into(), font }));
            }
        };
        while i < chars.len() {
            let next = chars.get(i + 1).copied();
            let close = match (chars[i], next) {
                ('$', _) => Some("$"),
                ('\\', Some('(')) => Some("\\)"),
                _ => None,
            };
            if let Some(close) = close {
                flush(&mut buf, &mut nodes);
                let start = i + if close == "$" { 1 } else { 2 };
                let rest: String = chars[start..].iter().collect();
                let end = rest.find(close).ok_or_else(|| self.error(ErrorKind::MissingMathClose))?;
                let mut math = self.sub_parse(&rest[..end])?;
                math.iter_mut().for_each(|node| node.raw_pos = self.pos);
                nodes.extend(math);
                i = start + rest[..end].chars().count() + close.chars().count();
                continue;
            }
            match (chars[i], next) {
                ('\\', Some(c @ ('$' | '{' | '}' | '\\'))) => {
                    buf.push(c);
                    i += 1;
                }
                ('{' | '}', _) => {}
                (c, _) => buf.push(c),
            }
            i += 1;
        }
        flush(&mut buf, &mut nodes);
        Ok(nodes)
    }

    /// Parses `&`/`\\` separated rows up to `\end{env}`, or up to `}` when `env` is `None`.
    pub fn table(&mut self, mut table: Table, env: Option<&str>) -> Result<Node, ParseError> {
        let saved = self.env.clone();
        self.env.in_table = true;
        let mut row: Vec<Node> = Vec::new();
        let result = loop {
            let mut cell = Vec::new();
            if table.cases && row.len() == 1 {
                let mark = self.reader.mark();
                let text = toks_to_string(&self.reader.read_cell());
                if text.trim_start().starts_with("\\text") {
                    self.reader.reset(mark);
                } else {
                    match self.internal_math(text.trim(), None) {
                        Ok(nodes) => cell = nodes,
                        Err(e) => break Err(e),
                    }
                }
            }
            let (rest, stop) = match self.parse_list(false) {
                Ok(parsed) => parsed,
                Err(e) => break Err(e),
            };
            cell.extend(rest);
            if row.is_empty() {
                while let Some(NodeKind::HLine(line)) = cell.first().map(|node| &node.kind) {
                    match table.rows.len() {
                        0 => table.frame[0] = *line,
                        n => {
                            table.row_lines.resize(n, Line::None);
                            table.row_lines[n - 1] = *line;
                        }
                    }
                    cell.remove(0);
                }
            }
            match stop {
                Stop::Cell if table.cases && row.len() == 1 => break Err(self.error(ErrorKind::ExtraAlignTab)),
                Stop::Cell => row.push(Node::row(cell)),
                Stop::Row(gap) => {
                    row.push(Node::row(cell));
                    table.rows.push(std::mem::take(&mut row));
                    table.row_gaps.push(gap);
                }
                Stop::End(name) if env == Some(name.as_str()) => {
                    if !cell.is_empty() || !row.is_empty() {
                        row.push(Node::row(cell));
                        table.rows.push(row);
                    }
                    break Ok(());
                }
                Stop::Close if env.is_none() => {
                    if !cell.is_empty() || !row.is_empty() {
                        row.push(Node::row(cell));
                        table.rows.push(row);
                    }
                    break Ok(());
                }
                Stop::End(name) => {
                    break Err(self.error(ErrorKind::EnvironmentMismatch(env.unwrap_or("").into(), name)));
                }
                Stop::Eof => {
                    break Err(self.error(match env {
                        Some(env) => ErrorKind::MissingEnd(env.into()),
                        None => ErrorKind::MissingCloseBrace,
                    }));
                }
                stop => break Err(self.misplaced(&stop)),
            }
        };
        self.env = saved;
        result?;
        Ok(Node::new(NodeKind::Table(Box::new(table))))
    }
}
