#[path = "BaseMapSyntax.rs"]
mod base_map;
mod handlers;
#[cfg_attr(not(feature = "custom"), allow(dead_code))]
mod node;
mod parser;
mod render;
mod token;

use core::fmt;

pub use render::{Render, RenderError, Rendered};
pub use token::TokenizationErrorKind;

#[cfg(feature = "custom")]
pub use node::{Align, AtomKind, Column, FontStyle, Length, Line, LineBreak, MathStyle, Node, NodeKind, Table, Unit};
#[cfg(feature = "custom")]
pub use render::font::{Construction, Glyph, MathConstant, MathFont};
#[cfg(any(feature = "mathml", feature = "custom"))]
pub use render::font::{STIX_TWO_MATH, font_face_css};
#[cfg(all(feature = "otf", any(feature = "mathml", feature = "custom")))]
pub use render::font::OtfFont;
#[cfg(feature = "mathml")]
pub use render::mathml::MathML;

#[derive(Debug, Clone, PartialEq)]
pub enum ErrorKind {
    Token(TokenizationErrorKind),
    UnknownCommand(String),
    UnknownEnvironment(String),
    InvalidEnvironment(String),
    EnvironmentMismatch(String, String),
    MissingEnd(String),
    Misplaced(String),
    MissingArgument,
    MissingCloseBrace,
    MissingCloseBracket,
    ExtraCloseBrace,
    MissingDelimiter,
    MissingRight,
    MissingMathClose,
    DoubleExponent,
    DoubleSubscripts,
    DoubleExponentPrime,
    AmbiguousInfix,
    MisplacedLimits,
    MultipleMoveRoot,
    IntegerArg,
    CantUseHash,
    ExtraAlignTab,
    BadDimension(String),
    BadAlignment(String),
    BadColumn(String),
    NotMathMLToken(String),
    InvalidMathMLAttr(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub kind: ErrorKind,
    pub pos: usize,
}

impl From<token::TokenizationError> for ParseError {
    fn from(value: token::TokenizationError) -> Self {
        Self { kind: ErrorKind::Token(value.kind), pos: value.pos }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} at byte {}", self.kind, self.pos)
    }
}

impl std::error::Error for ParseError {}

/// A parsed formula, ready to be passed to a [`Render`] implementation.
#[derive(Debug, Clone)]
#[cfg_attr(not(any(feature = "custom", feature = "mathml")), allow(dead_code))]
pub struct Formula(pub(crate) Vec<node::Node>);

#[cfg(feature = "custom")]
impl Formula {
    pub fn new(nodes: Vec<node::Node>) -> Self {
        Self(nodes)
    }

    pub fn nodes(&self) -> &[Node] {
        &self.0
    }

    pub fn nodes_mut(&mut self) -> &mut Vec<node::Node> {
        &mut self.0
    }

    pub fn into_nodes(self) -> Vec<node::Node> {
        self.0
    }
}

#[cfg(feature = "custom")]
impl From<Vec<node::Node>> for Formula {
    fn from(nodes: Vec<node::Node>) -> Self {
        Self(nodes)
    }
}

#[cfg(feature = "custom")]
impl From<Formula> for Vec<node::Node> {
    fn from(formula: Formula) -> Self {
        formula.0
    }
}

/// Parses MathJax base TeX into a [`Formula`].
pub fn parse(source: &str) -> Result<Formula, ParseError> {
    parser::Parser::new(source).parse_all().map(Formula)
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::node::*;

    fn parse_ok(inp: &str) -> Vec<Node> {
        parse(inp).unwrap_or_else(|e| panic!("{inp}: {e}")).0
    }

    fn one(inp: &str) -> NodeKind {
        let nodes = parse_ok(inp);
        assert_eq!(nodes.len(), 1, "{inp}: {nodes:?}");
        nodes.into_iter().next().unwrap().kind
    }

    fn err(inp: &str) -> ErrorKind {
        parse(inp).expect_err(inp).kind
    }

    fn text_of(node: &Node) -> String {
        match &node.kind {
            NodeKind::Identifier { content, .. }
            | NodeKind::Number { content, .. }
            | NodeKind::Text { content, .. }
            | NodeKind::Operator { content, .. } => content.to_string(),
            NodeKind::Row(nodes) => nodes.iter().map(text_of).collect(),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn text_commands() {
        let nodes = parse_ok(r"\text{a b}");
        assert!(matches!(&nodes[0].kind, NodeKind::Text { content, font: FontStyle::Normal } if content == "a b"));
        assert!(matches!(one(r"\textbf{x}"), NodeKind::Text { font: FontStyle::Bold, .. }));
        assert!(matches!(one(r"\textrm{x}"), NodeKind::Text { font: FontStyle::Normal, .. }));
        assert!(matches!(one(r"\texttt{x}"), NodeKind::Text { font: FontStyle::Monospace, .. }));
        let nodes = parse_ok(r"\text{if $x^2$ then}");
        assert_eq!(nodes.len(), 3);
        assert!(matches!(nodes[1].kind, NodeKind::Script { .. }));
    }

    #[test]
    fn boxes() {
        let NodeKind::Boxed { body, frame: true, .. } = one(r"\fbox{a}") else { panic!() };
        assert_eq!(text_of(&body[0]), "a");
        let NodeKind::Boxed { width, align, .. } = one(r"\makebox[2em][r]{a}") else { panic!() };
        assert_eq!(width, Some(Length::em(2.0)));
        assert_eq!(align, Some(Align::Right));
        assert!(matches!(one(r"\boxed{x}"), NodeKind::Boxed { frame: true, .. }));
        assert!(matches!(one(r"\vbox{\hsize=3em a}"), NodeKind::Boxed { width: Some(_), .. }));
    }

    #[test]
    fn positions() {
        let nodes = parse_ok(r"x\text{a}");
        assert_eq!(nodes[1].raw_pos, 1);
        let nodes = parse_ok(r"\alpha\Gamma\le\sum");
        assert_eq!(nodes[3].raw_pos, 15);
    }

    #[test]
    fn unknown_command() {
        assert_eq!(
            parse(r"\unknowncmd").unwrap_err(),
            ParseError { kind: ErrorKind::UnknownCommand("unknowncmd".into()), pos: 0 }
        );
        assert_eq!(err(r"\begin{nope}"), ErrorKind::UnknownEnvironment("nope".into()));
    }

    #[test]
    fn symbols_and_tokens() {
        let nodes = parse_ok(r"\alpha\Gamma\le x 12.5 + \langle");
        assert!(matches!(&nodes[0].kind, NodeKind::Identifier { content, font: FontStyle::Italic } if content == "α"));
        assert!(matches!(&nodes[1].kind, NodeKind::Identifier { content, font: FontStyle::Normal } if content == "Γ"));
        assert!(matches!(&nodes[2].kind, NodeKind::Operator { content, .. } if content == "≤"));
        assert!(matches!(&nodes[4].kind, NodeKind::Number { content, .. } if content == "12.5"));
        assert_eq!(text_of(&nodes[6]), "⟨");
        assert!(matches!(one("-"), NodeKind::Operator { content, .. } if content == "\u{2212}"));
    }

    #[test]
    fn scripts_and_primes() {
        let NodeKind::Script { base, sub, sup } = one("x^2_1") else { panic!() };
        assert_eq!(
            (text_of(&base), text_of(&sub.unwrap()), text_of(&sup.unwrap())),
            ("x".into(), "1".into(), "2".into())
        );
        let NodeKind::Script { sup, .. } = one("x'^2") else { panic!() };
        assert_eq!(text_of(&sup.unwrap()), "\u{2032}2");
        let NodeKind::Script { sup, .. } = one("f''") else { panic!() };
        assert_eq!(text_of(&sup.unwrap()), "\u{2033}");
        assert_eq!(parse_ok("x^23").len(), 2);
        assert_eq!(err("x^1^2"), ErrorKind::DoubleExponent);
        assert_eq!(err("x_1_2"), ErrorKind::DoubleSubscripts);
        assert!(matches!(one(r"\sum_a^b"), NodeKind::UnderOver { under: Some(_), over: Some(_), .. }));
        assert!(matches!(one(r"\sum\nolimits_a^b"), NodeKind::Script { .. }));
        assert!(matches!(one(r"\int\limits_a^b"), NodeKind::UnderOver { .. }));
        assert!(matches!(one(r"\int_a^b"), NodeKind::Script { .. }));
        assert!(matches!(one(r"\lim_{x\to0}"), NodeKind::UnderOver { .. }));
        assert_eq!(err(r"x\limits"), ErrorKind::MisplacedLimits);
        assert!(matches!(one(r"\overbrace{x}^n"), NodeKind::UnderOver { over: Some(_), .. }));
    }

    #[test]
    fn fractions() {
        let NodeKind::Frac { numerator, denominator, .. } = one(r"\frac12") else { panic!() };
        assert_eq!((text_of(&numerator), text_of(&denominator)), ("1".into(), "2".into()));
        assert!(matches!(one(r"a+b \over c"), NodeKind::Frac { thickness: None, .. }));
        let NodeKind::Frac { open, close, thickness, .. } = one(r"n \choose k") else { panic!() };
        assert_eq!((open.as_deref(), close.as_deref(), thickness), (Some("("), Some(")"), Some(Length::em(0.0))));
        assert!(matches!(
            one(r"a \above 2pt b"),
            NodeKind::Frac { thickness: Some(Length { value: 2.0, unit: Unit::Pt }), .. }
        ));
        assert!(matches!(one(r"a \overwithdelims [ ] b"), NodeKind::Frac { open: Some(_), .. }));
        assert_eq!(err(r"a \over b \over c"), ErrorKind::AmbiguousInfix);
        let NodeKind::Row(group) = one(r"{a \over b}") else { panic!() };
        assert!(matches!(group[0].kind, NodeKind::Frac { .. }));
    }

    #[test]
    fn roots() {
        assert!(matches!(one(r"\sqrt x"), NodeKind::Root { index: None, .. }));
        let NodeKind::Root { index, .. } = one(r"\sqrt[3]{x}") else { panic!() };
        assert_eq!(text_of(&index.unwrap()), "3");
        let NodeKind::Root { up, left, .. } = one(r"\sqrt[\uproot{3}\leftroot{-15}n]{x}") else { panic!() };
        assert_eq!((up, left), (Some(Length::em(0.2)), Some(Length::em(-1.0))));
        assert!(matches!(one(r"\root 3 \of x"), NodeKind::Root { index: Some(_), .. }));
        assert!(matches!(err(r"\uproot{2}"), ErrorKind::Misplaced(_)));
    }

    #[test]
    fn delimiters() {
        let NodeKind::Fenced { open, close, body } = one(r"\left( a \middle| b \right.") else { panic!() };
        assert_eq!((open.as_deref(), close), (Some("("), None));
        assert_eq!(body.len(), 3);
        assert_eq!(err(r"\left( a"), ErrorKind::MissingRight);
        assert!(matches!(err(r"a \right)"), ErrorKind::Misplaced(_)));
        assert!(matches!(one(r"\bigl\langle"), NodeKind::BigDelimiter { content: Some(_), .. }));
        assert!(matches!(one(r"\Big{(}"), NodeKind::BigDelimiter { .. }));
    }

    #[test]
    fn fonts_and_styles() {
        let nodes = parse_ok(r"{\rm ab} c");
        let NodeKind::Row(inner) = &nodes[0].kind else { panic!() };
        assert!(matches!(inner[0].kind, NodeKind::Identifier { font: FontStyle::Normal, .. }));
        assert!(matches!(nodes[1].kind, NodeKind::Identifier { font: FontStyle::Italic, .. }));
        let NodeKind::Row(inner) = one(r"\mathrm{sin}") else { panic!() };
        assert!(matches!(&inner[0].kind, NodeKind::Identifier { content, font: FontStyle::Normal } if content == "sin"));
        let NodeKind::Row(inner) = one(r"\mathbf{\alpha x}") else { panic!() };
        assert!(matches!(inner[0].kind, NodeKind::Identifier { font: FontStyle::Italic, .. }));
        assert!(matches!(inner[1].kind, NodeKind::Identifier { font: FontStyle::Bold, .. }));
        let nodes = parse_ok(r"a \displaystyle b c");
        assert!(matches!(&nodes[1].kind, NodeKind::Style { style: MathStyle::Display, body } if body.len() == 2));
        assert!(matches!(one(r"\Large x"), NodeKind::Size { scale, .. } if scale == 1.2));
        assert!(matches!(one(r"\mathbin{x}"), NodeKind::Row(_)));
        assert_eq!(parse_ok(r"\mathbin{x}")[0].atom, Some(AtomKind::Binary));
        assert!(matches!(one(r"\mathop{x}"), NodeKind::Op { limits: true, .. }));
        assert_eq!(parse_ok(r"\sin")[0].atom, Some(AtomKind::Operator));
    }

    #[test]
    fn spacing_and_rules() {
        assert!(matches!(
            one(r"\hskip 2em"),
            NodeKind::Space { width: Length { value: 2.0, unit: Unit::Em }, no_break: false }
        ));
        assert!(matches!(
            one(r"\kern-1pt"),
            NodeKind::Space { width: Length { value: -1.0, unit: Unit::Pt }, no_break: true }
        ));
        assert!(matches!(one(r"\,"), NodeKind::Space { .. }));
        assert!(matches!(one(r"\quad"), NodeKind::Space { width: Length { value: 1.0, unit: Unit::Em }, .. }));
        assert!(matches!(
            one(r"\rule{1em}{2pt}"),
            NodeKind::Rule {
                width: Length { value: 1.0, unit: Unit::Em },
                height: Length { value: 2.0, unit: Unit::Pt },
                blank: false,
                ..
            }
        ));
        assert!(matches!(one(r"\Space{1em}{2em}{3em}"), NodeKind::Rule { blank: true, .. }));
        assert!(matches!(one(r"\raise 2pt x"), NodeKind::Shift { dy: Some(_), .. }));
        assert!(matches!(one(r"\moveleft 2pt x"), NodeKind::Shift { dx: Some(Length { value: -2.0, .. }), .. }));
        assert!(matches!(one(r"\hphantom{x}"), NodeKind::Phantom { keep_width: true, keep_height: false, .. }));
        assert!(matches!(one(r"\smash[b]{x}"), NodeKind::Smash { height: false, depth: true, .. }));
        assert!(matches!(one(r"\llap{x}"), NodeKind::Lap { left: true, .. }));
        assert!(matches!(err(r"\hskip x"), ErrorKind::BadDimension(_)));
        assert_eq!(parse_ok(r"a\\b").len(), 3);
        assert!(matches!(one(r"\goodbreak"), NodeKind::Break(LineBreak::Good)));
    }

    #[test]
    fn tables() {
        let NodeKind::Table(table) = one(r"\matrix{a&b\cr c&d}") else { panic!() };
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[1].len(), 2);
        assert_eq!(text_of(&table.rows[1][0]), "c");

        let NodeKind::Table(table) = one(r"\pmatrix{1&2\\3&4\\}") else { panic!() };
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.open.as_deref(), Some("("));

        let NodeKind::Table(table) = one(r"\begin{array}{c|l}\hline a&b\\\hline c&d\end{array}") else { panic!() };
        assert_eq!(table.columns.len(), 2);
        assert_eq!(table.columns[1].align, Align::Left);
        assert_eq!(table.column_lines, vec![Line::Solid]);
        assert_eq!(table.frame[0], Line::Solid);
        assert_eq!(table.row_lines, vec![Line::Solid]);
        assert_eq!(table.rows.len(), 2);

        let NodeKind::Table(table) = one(r"\begin{array}{*{3}{c}|}a&b&c\end{array}") else { panic!() };
        assert_eq!(table.columns.len(), 3);
        assert_eq!(table.frame[1], Line::Solid);

        let NodeKind::Table(table) = one(r"\newcolumntype{C}{>{}c}\begin{array}{CC}a&b\end{array}") else { panic!() };
        assert_eq!(table.columns.len(), 2);

        let NodeKind::Table(table) = one(r"\begin{eqnarray}a&=&b\\c&=&d\end{eqnarray}") else { panic!() };
        assert!(table.numbered && table.display);
        assert_eq!((table.rows.len(), table.rows[0].len()), (2, 3));

        let NodeKind::Table(table) = one(r"\cases{a & if $x$\cr b & else}") else { panic!() };
        assert!(matches!(&table.rows[0][1].kind, NodeKind::Row(cell) if matches!(cell[0].kind, NodeKind::Text { .. })));

        let NodeKind::Table(table) = one(r"\begin{darray}[t]{cc}a&b\\[2pt]c&d\end{darray}") else { panic!() };
        assert_eq!(table.row_gaps[0], Some(Length { value: 2.0, unit: Unit::Pt }));
        assert_eq!(table.valign, Some(Align::Top));

        assert!(matches!(err("a&b"), ErrorKind::Misplaced(_)));
        assert!(matches!(err(r"\begin{array}{c}a\end{matrix}"), ErrorKind::EnvironmentMismatch(..)));
        assert!(matches!(err(r"\begin{array}{c}a"), ErrorKind::MissingEnd(_)));
        assert_eq!(err(r"\cases{a & b & c}"), ErrorKind::ExtraAlignTab);
        assert!(matches!(err(r"\hline"), ErrorKind::Misplaced(_)));
    }

    #[test]
    fn requested_examples() {
        let nodes = parse_ok(r"\rule{1em}{2pt}\matrix{a&b\cr c&d}\begin{array}{cc}x&y\\z&w\end{array}");
        assert!(matches!(nodes[0].kind, NodeKind::Rule { .. }));
        assert!(matches!(&nodes[1].kind, NodeKind::Table(t) if t.rows.len() == 2));
        assert!(matches!(&nodes[2].kind, NodeKind::Table(t) if t.rows.len() == 2 && t.columns.len() == 2));
    }

    #[test]
    fn environments() {
        assert!(matches!(
            one(r"\begin{equation}x\end{equation}"),
            NodeKind::Equation { numbered: true, display: true, .. }
        ));
        assert!(matches!(
            one(r"\begin{math}x\end{math}"),
            NodeKind::Equation { numbered: false, display: false, .. }
        ));
        let NodeKind::IndentAlign { first, align, .. } = one(r"\begin{indentalign}[1em]{l}x\end{indentalign}") else {
            panic!()
        };
        assert_eq!((first, align), (Some(Length::em(1.0)), vec![Align::Left, Align::Left]));
    }

    #[test]
    fn misc_commands() {
        let nodes = parse_ok(r"\label{x}\ref{x}\nonumber");
        assert!(matches!(&nodes[0].kind, NodeKind::Label(l) if l == "x"));
        assert!(matches!(&nodes[1].kind, NodeKind::Ref { label, eq: false } if label == "x"));
        assert!(matches!(nodes[2].kind, NodeKind::NoTag));
        assert!(matches!(one(r"\mathchoice{a}{b}{c}{d}"), NodeKind::Choice(_)));
        let NodeKind::Token { tag, attrs, text } = one(r#"\mmlToken{mi}[mathvariant="bold", lspace=1em]{x}"#) else {
            panic!()
        };
        assert_eq!((tag.as_str(), text.as_str()), ("mi", "x"));
        assert_eq!(attrs, vec![("mathvariant".into(), "bold".into()), ("lspace".into(), "1em".into())]);
        assert!(matches!(err(r"\mmlToken{mrow}{x}"), ErrorKind::NotMathMLToken(_)));
        assert!(matches!(one(r"\not="), NodeKind::Operator { content, .. } if content == "≠"));
        assert!(matches!(one(r"\not\subset"), NodeKind::Operator { content, .. } if content == "⊄"));
        assert!(matches!(one(r"\not\propto"), NodeKind::Operator { content, .. } if content.ends_with('\u{338}')));
        assert!(matches!(one(r"\not{ab}"), NodeKind::Not(_)));
        let nodes = parse_ok(r"a\bmod b");
        assert!(matches!(&nodes[1].kind, NodeKind::Token { tag, attrs, .. } if tag == "mo" && attrs[0].1 == "0.278em"));
        let nodes = parse_ok(r"\stackrel{a}{=}");
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].atom, Some(AtomKind::Relation));
        assert!(matches!(one(r"\buildrel a \over ="), NodeKind::UnderOver { .. }));
        assert!(matches!(one(r"\vec x"), NodeKind::Accent { stretchy: false, .. }));
        assert!(matches!(one(r"\widehat{xy}"), NodeKind::Accent { stretchy: true, .. }));
        assert!(matches!(one(r"\overline{x}"), NodeKind::UnderOver { over: Some(_), .. }));
        assert!(matches!(one(r"\overset{a}{b}"), NodeKind::UnderOver { over: Some(_), under: None, .. }));
        let nodes = parse_ok(r"\dots + \dots,");
        assert_eq!(text_of(&nodes[0]), "\u{22ef}");
        assert_eq!(text_of(&nodes[2]), "\u{2026}");
        for ok in [r"\TeX", r"\LaTeX", r"x \pmod{n}", r"\iff", r"\skew{2}{\hat}{A}", r"\pmb{x}", r"\mathstrut", r"a~b\ c"] {
            parse_ok(ok);
        }
        assert_eq!(err("#"), ErrorKind::CantUseHash);
        assert_eq!(err("}"), ErrorKind::ExtraCloseBrace);
        assert_eq!(err("{a"), ErrorKind::MissingCloseBrace);
        assert_eq!(parse_ok(r"\def\x{ab}\x").len(), 2);
    }

    #[test]
    fn every_handler_survives_generic_input() {
        let inputs = |name: &str| {
            [
                format!("\\{name}"),
                format!("\\{name}{{a}}{{b}}{{c}}{{d}}"),
                format!("\\{name}[x]{{1em}}{{2em}}{{3em}}{{a}}"),
                format!("x\\{name} y"),
                format!("\\matrix{{\\{name}{{a}} & b \\cr c}}"),
                format!("\\{name}("),
            ]
        };
        for name in base_map::MACROS.keys().chain(base_map::SYMBOLS.keys()) {
            for inp in inputs(name) {
                let _ = parse(&inp);
            }
        }
        for c in base_map::SPECIAL.keys() {
            for inp in [c.to_string(), format!("x{c}y"), format!("{{{c}}}")] {
                let _ = parse(&inp);
            }
        }
        for env in base_map::ENVIRONMENTS.keys() {
            for inp in [
                format!("\\begin{{{env}}}{{c}}a\\end{{{env}}}"),
                format!("\\begin{{{env}}}[t]{{cc}}a&b\\\\c\\end{{{env}}}"),
                format!("\\begin{{{env}}}{{l}}a"),
            ] {
                let _ = parse(&inp);
            }
        }
    }

    #[cfg(feature = "mathml")]
    #[test]
    fn main() {
        use crate::render::{Render, mathml::MathML};

        //let a = parse("\\int_{0}^{\\infty} e^{-x^2} \\, dx = \\frac{\\sqrt{\\pi}}{2}").unwrap();
        //let a = parse("\\sum_{i=1}^{n} \\frac{n(n+1)}{2}").unwrap();
        let a = parse(r"\fbox{abc}").unwrap();
        let b = MathML::new();
        let c = b.render(&a);
        if let Ok(s) = c {
            println!("{s:?}")
        }
    }
}
