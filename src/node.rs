use std::borrow::Cow;

pub(crate) const P_HEIGHT: f32 = 1.2 / 0.85;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtomKind {
    Ord,
    Operator,
    Binary,
    Relation,
    Open,
    Close,
    Punct,
    Inner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontStyle {
    Normal,
    Bold,
    Italic,
    BoldItalic,
    DoubleStruck,
    Fraktur,
    BoldFraktur,
    Script,
    BoldScript,
    SansSerif,
    BoldSansSerif,
    SansSerifItalic,
    SansSerifBoldItalic,
    Monospace,
    Calligraphic,
    BoldCalligraphic,
    OldStyle,
    MathItalic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Em,
    Ex,
    Pt,
    Pc,
    Mu,
    Px,
    In,
    Cm,
    Mm,
}

impl Unit {
    pub fn to_str(&self) -> &str {
        match self {
            Self::Em => "em",
            Self::Ex => "ex",
            Self::Pt => "pt",
            Self::Pc => "pc",
            Self::Mu => "mu",
            Self::Px => "px",
            Self::In => "in",
            Self::Cm => "cm",
            Self::Mm => "mm"
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    pub value: f32,
    pub unit: Unit,
}

impl Length {
    pub const fn em(value: f32) -> Self {
        Self { value, unit: Unit::Em }
    }

    /// Parses a TeX dimension like `-1.5em`, `.2 pt` or `3mu`; a bare zero is accepted.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let split = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
        let number: String = s[..split].chars().filter(|c| !c.is_whitespace()).collect();
        let unit = match &s[split..] {
            "em" => Unit::Em,
            "ex" => Unit::Ex,
            "pt" => Unit::Pt,
            "pc" => Unit::Pc,
            "mu" => Unit::Mu,
            "px" => Unit::Px,
            "in" => Unit::In,
            "cm" => Unit::Cm,
            "mm" => Unit::Mm,
            "" if s.trim_start_matches(['+', '-']).chars().all(|c| c == '0' || c == '.') && !s.is_empty() => Unit::Em,
            _ => return None,
        };
        let value = match number.as_str() {
            "" | "+" => 1.0,
            "-" => -1.0,
            n => n.parse().ok()?,
        };
        Some(Self { value, unit })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathStyle {
    Display,
    Text,
    Script,
    ScriptScript,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineBreak {
    Good,
    Bad,
    No,
    Allow,
    Newline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    None,
    Solid,
    Dashed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub align: Align,
    pub width: Option<Length>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub rows: Vec<Vec<Node>>,
    pub columns: Vec<Column>,
    /// Lines between columns, `column_lines[i]` is right of column `i`.
    pub column_lines: Vec<Line>,
    /// Lines between rows, `row_lines[i]` is below row `i`.
    pub row_lines: Vec<Line>,
    pub frame: [Line; 4],
    pub row_spacing: Length,
    pub row_gaps: Vec<Option<Length>>,
    pub column_spacing: Vec<Length>,
    pub open: Option<Cow<'static, str>>,
    pub close: Option<Cow<'static, str>>,
    pub display: bool,
    pub cases: bool,
    pub numbered: bool,
    pub tag_left: bool,
    pub valign: Option<Align>,
    /// `multline`: the first row is left aligned and the last one right aligned.
    pub multline: bool,
    pub full_width: bool,
    /// Per-row alignment from `\shoveleft` and `\shoveright`.
    pub row_align: Vec<Option<Align>>,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            columns: Vec::new(),
            column_lines: Vec::new(),
            row_lines: Vec::new(),
            frame: [Line::None; 4],
            row_spacing: Length { value: 4.0, unit: Unit::Pt },
            row_gaps: Vec::new(),
            column_spacing: vec![Length::em(1.0)],
            open: None,
            close: None,
            display: false,
            cases: false,
            numbered: false,
            tag_left: false,
            valign: None,
            multline: false,
            full_width: false,
            row_align: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub atom: Option<AtomKind>,
    pub kind: NodeKind,
    pub raw_pos: usize,
}

impl Node {
    pub fn new(kind: NodeKind) -> Self {
        Self { atom: None, kind, raw_pos: 0 }
    }

    pub fn row(nodes: Vec<Node>) -> Self {
        Self::new(NodeKind::Row(nodes))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    Row(Vec<Node>),
    Identifier {
        content: Cow<'static, str>,
        font: FontStyle,
    },
    Number {
        content: Cow<'static, str>,
        font: FontStyle,
    },
    Text {
        content: Cow<'static, str>,
        font: FontStyle,
    },
    Operator {
        content: Cow<'static, str>,
        font: FontStyle,
        stretchy: bool,
        large: bool,
        /// Scripts are placed under and over instead of at the side.
        limits: bool,
        /// Limits move to the side in inline style.
        movable_limits: bool,
    },
    /// A `\mathop{...}` group or another non-token operator.
    Op {
        body: Vec<Node>,
        limits: bool,
        movable_limits: bool,
    },
    Space {
        width: Length,
        no_break: bool,
    },
    Frac {
        numerator: Box<Node>,
        denominator: Box<Node>,
        thickness: Option<Length>,
        open: Option<Cow<'static, str>>,
        close: Option<Cow<'static, str>>,
        /// Alignment of numerator and denominator, from `\cfrac[l]` and `\cfrac[r]`.
        align: Option<Align>,
    },
    Root {
        radicand: Box<Node>,
        index: Option<Box<Node>>,
        up: Option<Length>,
        left: Option<Length>,
    },
    Script {
        base: Box<Node>,
        sub: Option<Box<Node>>,
        sup: Option<Box<Node>>,
    },
    /// Scripts on both sides of the base, from `\sideset`.
    Multiscripts {
        base: Box<Node>,
        pre_sub: Option<Box<Node>>,
        pre_sup: Option<Box<Node>>,
        post_sub: Option<Box<Node>>,
        post_sup: Option<Box<Node>>,
    },
    UnderOver {
        base: Box<Node>,
        under: Option<Box<Node>>,
        over: Option<Box<Node>>,
        /// Created by `_` and `^` on a limits operator, so empty slots may still be filled.
        scripts: bool,
    },
    Accent {
        base: Box<Node>,
        accent: Cow<'static, str>,
        stretchy: bool,
    },
    Fenced {
        open: Option<Cow<'static, str>>,
        close: Option<Cow<'static, str>>,
        body: Vec<Node>,
    },
    BigDelimiter {
        content: Option<Cow<'static, str>>,
        size: f32,
    },
    Not(Box<Node>),
    Style {
        style: MathStyle,
        body: Vec<Node>,
    },
    Size {
        scale: f32,
        body: Vec<Node>,
    },
    Choice(Box<[Node; 4]>),
    Phantom {
        body: Box<Node>,
        keep_width: bool,
        keep_height: bool,
    },
    Smash {
        body: Box<Node>,
        height: bool,
        depth: bool,
    },
    Lap {
        body: Box<Node>,
        left: bool,
    },
    Shift {
        body: Box<Node>,
        dx: Option<Length>,
        dy: Option<Length>,
    },
    Rule {
        width: Length,
        height: Length,
        depth: Length,
        raise: Option<Length>,
        blank: bool,
    },
    Boxed {
        body: Vec<Node>,
        width: Option<Length>,
        align: Option<Align>,
        frame: bool,
    },
    Table(Box<Table>),
    Equation {
        body: Vec<Node>,
        numbered: bool,
        display: bool,
    },
    IndentAlign {
        body: Vec<Node>,
        first: Option<Length>,
        shift: Option<Length>,
        last: Option<Length>,
        align: Vec<Align>,
    },
    /// Row marker inside a table, consumed when the table is built.
    HLine(Line),
    /// Cell marker inside a table.
    HFill,
    BreakAlign {
        kind: char,
        align: Vec<Align>,
    },
    Break(LineBreak),
    Nonscript,
    Label(String),
    Ref {
        label: String,
        eq: bool,
    },
    NoTag,
    /// `\tag{text}`; with `star` the text is shown without parentheses.
    Tag {
        text: String,
        star: bool,
    },
    /// Row marker inside `multline`, from `\shoveleft` and `\shoveright`.
    Shove(Align),
    /// Raw MathML token from `\mmlToken`.
    Token {
        tag: String,
        attrs: Vec<(String, String)>,
        text: String,
    },
}
