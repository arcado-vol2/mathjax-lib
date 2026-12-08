use std::collections::HashMap;

const MAX_EXPANSIONS: usize = 1000;
const MAX_BUFFER: usize = 5 * 1024;

#[derive(Debug, PartialEq)]
pub struct TokenizationError {
    pub kind: TokenizationErrorKind,
    pub pos: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TokenizationErrorKind {
    NotUsedEscape,
    MissingArgument,
    MissingCloseBrace,
    MissingVerbDelimiter,
    ExtraCloseBrace,
    MacroLoop,
    BufferOverflow,
    BadMacroName,
    BadParam,
    DelimiterNotFound,
}

impl TokenizationError {
    fn new(kind: TokenizationErrorKind, pos: usize) -> Self {
        Self { kind, pos }
    }
    fn not_used_escape(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::NotUsedEscape, pos)
    }
    fn missing_argument(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::MissingArgument, pos)
    }
    fn missing_close_brace(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::MissingCloseBrace, pos)
    }
    #[cfg(test)]
    fn missing_verb_delimiter(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::MissingVerbDelimiter, pos)
    }
    fn extra_close_brace(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::ExtraCloseBrace, pos)
    }
    fn macro_loop(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::MacroLoop, pos)
    }
    fn buffer_overflow(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::BufferOverflow, pos)
    }
    fn bad_macro_name(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::BadMacroName, pos)
    }
    fn bad_param(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::BadParam, pos)
    }
    fn delimiter_not_found(pos: usize) -> Self {
        Self::new(TokenizationErrorKind::DelimiterNotFound, pos)
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Code {
    Escape,
    GBegin,
    GEnd,
    Math,
    Align,
    Enter,
    Param,
    Power,
    Sub,
    Space,
    Letter,
    Other,
    Comment,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Tok {
    code: Code,
    ch: char,
    raw_pos: usize,
}

#[derive(Debug, PartialEq, Clone)]
pub(crate) enum Lexeme {
    Word(String),
    Control(char),
    Char(Code, char),
    Space,
}

#[derive(Clone, Debug)]
enum Param {
    Group,
    Delimited(Vec<Tok>),
    Optional(Vec<Tok>),
}

#[derive(Clone, Debug)]
struct Macro {
    prefix: Vec<Tok>,
    params: Vec<Param>,
    body: Vec<Tok>,
}

#[derive(Clone, Debug)]
enum Binding {
    Macro(Macro),
    Let(Lexeme),
}

pub(crate) fn toks_to_string(toks: &[Tok]) -> String {
    toks.iter().map(|tok| tok.ch).collect()
}

fn tokenize(inp: &str) -> Vec<Tok> {
    inp.char_indices()
        .map(|(raw_pos, ch)| {
            let code = match ch {
                '\\' => Code::Escape,
                '{' => Code::GBegin,
                '}' => Code::GEnd,
                '$' => Code::Math,
                '&' => Code::Align,
                '#' => Code::Param,
                '^' => Code::Power,
                '_' => Code::Sub,
                '%' => Code::Comment,
                '\n' | '\r' => Code::Enter,
                ' ' | '\t' | '\u{a0}' => Code::Space,
                c if c.is_ascii_alphabetic() => Code::Letter,
                _ => Code::Other,
            };
            Tok { code, ch, raw_pos }
        })
        .collect()
}

fn macro_key(lexeme: &Lexeme) -> Option<String> {
    match lexeme {
        Lexeme::Word(name) => Some(name.clone()),
        Lexeme::Control(ch) => Some(ch.to_string()),
        _ => None,
    }
}

/// Position in the token buffer that can be restored with [`Reader::reset`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mark {
    pos: usize,
    skip_spaces: bool,
}

/// Turns TeX source into lexemes and expands user macros in place.
///
/// `skip_spaces` is true right after a control word or a space, so the following
/// spaces are not reported as a separate `Lexeme::Space`.
#[derive(Debug)]
pub(crate) struct Reader {
    tokens: Vec<Tok>,
    pos: usize,
    end_pos: usize,
    max_tokens: usize,
    skip_spaces: bool,
    macros: HashMap<String, Binding>,
    expansions: usize,
}

impl Reader {
    pub(crate) fn new(inp: &str) -> Self {
        let tokens = tokenize(inp);
        Self {
            max_tokens: tokens.len() + MAX_BUFFER,
            tokens,
            pos: 0,
            end_pos: inp.len(),
            skip_spaces: true,
            macros: HashMap::new(),
            expansions: 0,
        }
    }

    /// A reader over another string that keeps the macros defined so far.
    /// Every token reports `raw_pos`, the position of the command that owns the string.
    pub(crate) fn nested(&self, inp: &str, raw_pos: usize) -> Self {
        let mut reader = Self::new(inp);
        reader.tokens.iter_mut().for_each(|tok| tok.raw_pos = raw_pos);
        reader.end_pos = raw_pos;
        reader.macros = self.macros.clone();
        reader
    }

    pub(crate) fn mark(&self) -> Mark {
        Mark { pos: self.pos, skip_spaces: self.skip_spaces }
    }

    /// Restores a mark. Macros expanded after the mark stay expanded in the buffer,
    /// so reading again yields the same lexemes.
    pub(crate) fn reset(&mut self, mark: Mark) {
        self.pos = mark.pos;
        self.skip_spaces = mark.skip_spaces;
    }

    fn peek(&self) -> Option<Tok> {
        self.tokens.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<Tok> {
        let tok = self.peek()?;
        self.pos += 1;
        Some(tok)
    }

    fn raw_pos(&self) -> usize {
        self.peek().map_or(self.end_pos, |tok| tok.raw_pos)
    }

    pub(crate) fn at_char(&self, ch: char) -> bool {
        self.peek().is_some_and(|tok| tok.ch == ch)
    }

    fn skip_whitespace(&mut self) {
        while self.peek().is_some_and(|tok| matches!(tok.code, Code::Space | Code::Enter)) {
            self.pos += 1;
        }
        self.skip_spaces = false;
    }

    /// Reads a command name after `\`: a run of letters, or any single other char.
    fn read_control(&mut self, raw_pos: usize) -> Result<Lexeme, TokenizationError> {
        let tok = self.bump().ok_or(TokenizationError::not_used_escape(raw_pos))?;
        if tok.code != Code::Letter {
            self.skip_spaces = matches!(tok.code, Code::Space | Code::Enter);
            return Ok(Lexeme::Control(tok.ch));
        }
        let mut word = tok.ch.to_string();
        while let Some(Tok { code: Code::Letter, ch, .. }) = self.peek() {
            word.push(ch);
            self.pos += 1;
        }
        self.skip_spaces = true;
        Ok(Lexeme::Word(word))
    }

    fn next(&mut self) -> Result<Option<(Lexeme, usize)>, TokenizationError> {
        while let Some(tok) = self.bump() {
            match tok.code {
                Code::Comment => {
                    while self.bump().is_some_and(|tok| tok.code != Code::Enter) {}
                    self.skip_spaces = true;
                }
                Code::Space | Code::Enter => {
                    if !self.skip_spaces {
                        self.skip_spaces = true;
                        return Ok(Some((Lexeme::Space, tok.raw_pos)));
                    }
                }
                Code::Escape => {
                    return Ok(Some((self.read_control(tok.raw_pos)?, tok.raw_pos)));
                }
                code => {
                    self.skip_spaces = false;
                    return Ok(Some((Lexeme::Char(code, tok.ch), tok.raw_pos)));
                }
            }
        }
        Ok(None)
    }

    /// Reads the next lexeme, expanding macros and `\let` aliases and recording
    /// `\def`, `\gdef`, `\newcommand`, `\renewcommand` and `\let` definitions.
    /// The returned position is where the lexeme was called, not where a macro body was defined.
    pub fn next_expanded(&mut self) -> Result<Option<(Lexeme, usize)>, TokenizationError> {
        loop {
            let call_start = self.pos;
            let Some((lexeme, raw_pos)) = self.next()? else {
                return Ok(None);
            };
            let Some(key) = macro_key(&lexeme) else {
                return Ok(Some((lexeme, raw_pos)));
            };
            let lexeme = match self.macros.get(&key).cloned() {
                Some(Binding::Macro(mac)) => {
                    self.expand(call_start, &mac, raw_pos)?;
                    continue;
                }
                Some(Binding::Let(target)) => target,
                None => lexeme,
            };
            match &lexeme {
                Lexeme::Word(name) if name == "def" || name == "gdef" => self.define_def()?,
                Lexeme::Word(name) if name == "newcommand" || name == "renewcommand" => {
                    self.define_newcommand()?
                }
                Lexeme::Word(name) if name == "let" => self.define_let()?,
                _ => return Ok(Some((lexeme, raw_pos))),
            }
        }
    }

    pub(crate) fn peek_expanded(&mut self) -> Result<Option<(Lexeme, usize)>, TokenizationError> {
        let mark = self.mark();
        let next = self.next_expanded();
        self.reset(mark);
        next
    }

    /// Returns the tokens up to `close` (exclusive) at brace depth 0 and moves past it.
    fn read_balanced(&mut self, close: char, missing: TokenizationError) -> Result<Vec<Tok>, TokenizationError> {
        let start = self.pos;
        let mut depth = 0;
        while let Some(tok) = self.bump() {
            match tok.code {
                Code::Escape => {
                    self.bump();
                }
                _ if tok.ch == close && depth == 0 => {
                    return Ok(self.tokens[start..self.pos - 1].to_vec());
                }
                Code::GBegin => depth += 1,
                Code::GEnd if depth == 0 => return Err(TokenizationError::extra_close_brace(tok.raw_pos)),
                Code::GEnd => depth -= 1,
                _ => {}
            }
        }
        Err(missing)
    }

    /// Reads one raw argument: the contents of `{...}`, a whole control sequence, or one char.
    pub(crate) fn read_group(&mut self) -> Result<Vec<Tok>, TokenizationError> {
        self.skip_whitespace();
        let start = self.pos;
        let raw_pos = self.raw_pos();
        let tok = self.bump().ok_or(TokenizationError::missing_argument(raw_pos))?;
        match tok.code {
            Code::GEnd => Err(TokenizationError::extra_close_brace(raw_pos)),
            Code::GBegin => self.read_balanced('}', TokenizationError::missing_close_brace(raw_pos)),
            Code::Escape => {
                self.read_control(raw_pos)?;
                self.skip_spaces = false;
                Ok(self.tokens[start..self.pos].to_vec())
            }
            _ => Ok(vec![tok]),
        }
    }

    pub(crate) fn read_optional(&mut self) -> Result<Option<Vec<Tok>>, TokenizationError> {
        self.skip_whitespace();
        let raw_pos = self.raw_pos();
        if self.peek().is_none_or(|tok| tok.ch != '[') {
            return Ok(None);
        }
        self.pos += 1;
        self.read_balanced(']', TokenizationError::missing_close_brace(raw_pos)).map(Some)
    }

    pub(crate) fn read_star(&mut self) -> bool {
        self.skip_whitespace();
        let star = self.peek().is_some_and(|tok| tok.ch == '*');
        if star {
            self.pos += 1;
        }
        star
    }

    /// Reads `|...|` with any delimiter char, used by `\verb`.
    #[cfg(test)]
    pub(crate) fn read_delimited(&mut self) -> Result<Vec<Tok>, TokenizationError> {
        self.skip_whitespace();
        let raw_pos = self.raw_pos();
        let delimiter = self.bump().ok_or(TokenizationError::missing_argument(raw_pos))?;
        let start = self.pos;
        while let Some(tok) = self.bump() {
            if tok.ch == delimiter.ch {
                return Ok(self.tokens[start..self.pos - 1].to_vec());
            }
        }
        Err(TokenizationError::missing_verb_delimiter(raw_pos))
    }

    /// Reads a dimension such as `-2.5 em` or `{1pt}` as raw text.
    pub(crate) fn read_dimen(&mut self) -> Result<String, TokenizationError> {
        self.skip_whitespace();
        if self.peek().is_some_and(|tok| tok.code == Code::GBegin) {
            return self.read_group().map(|toks| toks_to_string(&toks));
        }
        let start = self.pos;
        while self.peek().is_some_and(|tok| "+-.0123456789 ".contains(tok.ch)) {
            self.pos += 1;
        }
        for _ in 0..2 {
            if self.peek().is_some_and(|tok| tok.code == Code::Letter) {
                self.pos += 1;
            }
        }
        self.skip_spaces = true;
        Ok(toks_to_string(&self.tokens[start..self.pos]))
    }

    /// Reads raw tokens up to (not including) `&`, `\\`, `\cr`, `\end` or an unbalanced `}`.
    pub(crate) fn read_cell(&mut self) -> Vec<Tok> {
        let start = self.pos;
        let mut depth = 0;
        while let Some(tok) = self.peek() {
            let next = self.tokens.get(self.pos + 1).map(|tok| tok.ch);
            let word_at = |word: &str| {
                let len = word.chars().count();
                self.tokens.get(self.pos + 1..self.pos + 1 + len).is_some_and(|toks| {
                    toks.iter().map(|tok| tok.ch).eq(word.chars())
                        && self.tokens.get(self.pos + 1 + len).is_none_or(|tok| tok.code != Code::Letter)
                })
            };
            match tok.code {
                Code::Align | Code::GEnd if depth == 0 => break,
                Code::Escape if depth == 0 && (next == Some('\\') || word_at("cr") || word_at("end")) => break,
                Code::Escape => self.pos += 1,
                Code::GBegin => depth += 1,
                Code::GEnd => depth -= 1,
                _ => {}
            }
            self.pos += 1;
        }
        self.skip_spaces = false;
        self.tokens[start..self.pos.min(self.tokens.len())].to_vec()
    }

    fn matches_at(&self, at: usize, expected: &[Tok]) -> bool {
        let is_space = |tok: &Tok| matches!(tok.code, Code::Space | Code::Enter);
        self.tokens.get(at..at + expected.len()).is_some_and(|found| {
            found.iter().zip(expected).all(|(a, b)| a.ch == b.ch || is_space(a) && is_space(b))
        })
    }

    /// Reads tokens up to `delimiter` at brace depth 0 and moves past it.
    fn read_until(&mut self, delimiter: &[Tok], raw_pos: usize) -> Result<Vec<Tok>, TokenizationError> {
        if self.skip_spaces {
            self.skip_whitespace();
        }
        let start = self.pos;
        let mut depth = 0;
        while self.pos < self.tokens.len() {
            if depth == 0 && self.matches_at(self.pos, delimiter) {
                let arg = self.tokens[start..self.pos].to_vec();
                self.pos += delimiter.len();
                self.skip_spaces = false;
                return Ok(arg);
            }
            match self.bump().map(|tok| tok.code) {
                Some(Code::Escape) => {
                    self.bump();
                }
                Some(Code::GBegin) => depth += 1,
                Some(Code::GEnd) if depth == 0 => break,
                Some(Code::GEnd) => depth -= 1,
                _ => {}
            }
        }
        Err(TokenizationError::delimiter_not_found(raw_pos))
    }

    /// Reads raw text up to the control word `\word`, used by `\root ... \of` and `\buildrel ... \over`.
    pub(crate) fn read_up_to(&mut self, word: &str) -> Result<String, TokenizationError> {
        let raw_pos = self.raw_pos();
        let delimiter = tokenize(&format!("\\{word}"));
        let toks = self.read_until(&delimiter, raw_pos)?;
        self.skip_spaces = true;
        Ok(toks_to_string(&toks))
    }

    pub(crate) fn read_macro_name(&mut self) -> Result<String, TokenizationError> {
        self.skip_whitespace();
        let raw_pos = self.raw_pos();
        let toks = self.read_group()?;
        match toks.split_first() {
            Some((first, name))
                if first.code == Code::Escape
                    && (name.len() == 1 || name.iter().all(|tok| tok.code == Code::Letter)) =>
            {
                Ok(name.iter().map(|tok| tok.ch).collect())
            }
            _ => Err(TokenizationError::bad_macro_name(raw_pos)),
        }
    }

    /// Handles `\def\name<pattern>{body}`. Tokens before `#1` form a required prefix,
    /// tokens after `#n` delimit that parameter.
    fn define_def(&mut self) -> Result<(), TokenizationError> {
        let name = self.read_macro_name()?;
        self.skip_whitespace();
        let mut prefix = Vec::new();
        let mut params = Vec::new();
        let open_pos = loop {
            let raw_pos = self.raw_pos();
            let tok = self.bump().ok_or(TokenizationError::missing_argument(raw_pos))?;
            match tok.code {
                Code::GBegin => break raw_pos,
                Code::Param => {
                    let number = self.bump().and_then(|tok| tok.ch.to_digit(10));
                    if number != Some(params.len() as u32 + 1) {
                        return Err(TokenizationError::bad_param(raw_pos));
                    }
                    params.push(Param::Group);
                }
                _ => match params.last_mut() {
                    None => prefix.push(tok),
                    Some(Param::Delimited(delimiter)) => delimiter.push(tok),
                    Some(last) => *last = Param::Delimited(vec![tok]),
                },
            }
        };
        let body = self.read_balanced('}', TokenizationError::missing_close_brace(open_pos))?;
        self.skip_spaces = false;
        self.macros.insert(name, Binding::Macro(Macro { prefix, params, body }));
        Ok(())
    }

    fn define_newcommand(&mut self) -> Result<(), TokenizationError> {
        let name = self.read_macro_name()?;
        self.skip_whitespace();
        let raw_pos = self.raw_pos();
        let count = match self.read_optional()? {
            Some(toks) => toks
                .iter()
                .map(|tok| tok.ch)
                .collect::<String>()
                .parse::<usize>()
                .ok()
                .filter(|&count| count <= 9)
                .ok_or(TokenizationError::bad_param(raw_pos))?,
            None => 0,
        };
        let default = self.read_optional()?;
        let body = self.read_group()?;
        let mut params = vec![Param::Group; count];
        if let (Some(default), Some(first)) = (default, params.first_mut()) {
            *first = Param::Optional(default);
        }
        self.macros.insert(name, Binding::Macro(Macro { prefix: Vec::new(), params, body }));
        Ok(())
    }

    /// Handles `\let\name=target`. The current binding of the target is copied,
    /// so redefining the target later does not change `\name`.
    fn define_let(&mut self) -> Result<(), TokenizationError> {
        let name = self.read_macro_name()?;
        self.skip_whitespace();
        if self.peek().is_some_and(|tok| tok.ch == '=') {
            self.pos += 1;
            self.skip_whitespace();
        }
        let raw_pos = self.raw_pos();
        let (target, _) = self.next()?.ok_or(TokenizationError::missing_argument(raw_pos))?;
        let binding = macro_key(&target).and_then(|key| self.macros.get(&key).cloned());
        self.macros.insert(name, binding.unwrap_or(Binding::Let(target)));
        Ok(())
    }

    /// Reads the arguments of a built-in template macro at the current position and
    /// replaces them with the substituted template.
    pub(crate) fn insert_macro(
        &mut self,
        template: &str,
        params: usize,
        default: Option<&str>,
        raw_pos: usize,
    ) -> Result<(), TokenizationError> {
        let with_pos = |s: &str| {
            let mut toks = tokenize(s);
            toks.iter_mut().for_each(|tok| tok.raw_pos = raw_pos);
            toks
        };
        let mut mac = Macro { prefix: Vec::new(), params: vec![Param::Group; params], body: with_pos(template) };
        if let (Some(default), Some(first)) = (default, mac.params.first_mut()) {
            *first = Param::Optional(with_pos(default));
        }
        self.expand(self.pos, &mac, raw_pos)
    }

    /// Defines `\name` as a macro without parameters.
    pub(crate) fn define_macro(&mut self, name: String, body: &str, raw_pos: usize) {
        let mut body = tokenize(body);
        body.iter_mut().for_each(|tok| tok.raw_pos = raw_pos);
        self.macros.insert(name, Binding::Macro(Macro { prefix: Vec::new(), params: Vec::new(), body }));
    }

    /// Reads the prefix and arguments of `mac` and splices the substituted body over the
    /// whole call starting at `call_start`. `##` becomes `#`, `#n` becomes argument `n`.
    /// Body tokens keep their definition positions, argument tokens keep the call positions.
    fn expand(&mut self, call_start: usize, mac: &Macro, raw_pos: usize) -> Result<(), TokenizationError> {
        self.expansions += 1;
        if self.expansions > MAX_EXPANSIONS {
            return Err(TokenizationError::macro_loop(raw_pos));
        }
        if self.skip_spaces {
            self.skip_whitespace();
        }
        if !self.matches_at(self.pos, &mac.prefix) {
            return Err(TokenizationError::delimiter_not_found(raw_pos));
        }
        self.pos += mac.prefix.len();

        let mut args = Vec::new();
        for param in &mac.params {
            args.push(match param {
                Param::Group => self.read_group()?,
                Param::Optional(default) => self.read_optional()?.unwrap_or_else(|| default.clone()),
                Param::Delimited(delimiter) => self.read_until(delimiter, raw_pos)?,
            });
        }

        let mut expansion = Vec::with_capacity(mac.body.len());
        let mut body = mac.body.iter();
        while let Some(&tok) = body.next() {
            match tok.code {
                Code::Escape => {
                    expansion.push(tok);
                    expansion.extend(body.next());
                }
                Code::Param => {
                    let next = body.next().ok_or(TokenizationError::bad_param(tok.raw_pos))?;
                    if next.code == Code::Param {
                        expansion.push(*next);
                        continue;
                    }
                    let arg = next
                        .ch
                        .to_digit(10)
                        .and_then(|number| args.get((number as usize).wrapping_sub(1)))
                        .ok_or(TokenizationError::bad_param(next.raw_pos))?;
                    expansion.extend(arg);
                }
                _ => expansion.push(tok),
            }
        }

        self.tokens.splice(call_start..self.pos, expansion);
        self.pos = call_start;
        self.skip_spaces = false;
        if self.tokens.len() > self.max_tokens {
            return Err(TokenizationError::buffer_overflow(raw_pos));
        }
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use crate::token::*;

    #[derive(Debug, PartialEq)]
    enum Token {
        Word(String),
        Control(char),
        Symbol(Code),
        Other(char),
        Space,
        Raw(String),
        RawOptional(String),
    }

    #[derive(Debug, Clone, Copy)]
    enum RawArg {
        /// `{...}`
        Group,
        /// `[...]`
        Optional,
        /// `*`
        Star,
        /// `|...|`
        Delimited,
    }

    /// Commands whose arguments are read raw, independent of the parser tables.
    fn raw_args(name: &str) -> &'static [RawArg] {
        match name {
            "verb" => &[RawArg::Delimited],
            "tag" | "qq" => &[RawArg::Star, RawArg::Group],
            "mmlToken" => &[RawArg::Group, RawArg::Optional, RawArg::Group],
            "texttip" => &[RawArg::Group, RawArg::Group],
            "href" | "style" | "class" | "cssId" | "label" | "ref" | "eqref" | "ce" | "pu" | "text"
            | "textrm" | "textbf" | "textit" | "texttt" | "textsf" | "textup" | "textnormal"
            | "mbox" | "hbox" | "fbox" => &[RawArg::Group],
            _ => &[],
        }
    }

    use toks_to_string as text;

    // Stands in for the parser: reads raw arguments of known commands.
    fn read_all(inp: &str) -> Result<Vec<Token>, TokenizationError> {
        let mut reader = Reader::new(inp);
        let mut out = Vec::new();
        while let Some((lexeme, _)) = reader.next_expanded()? {
            println!("{lexeme:?}");
            let args = match &lexeme {
                Lexeme::Word(name) => raw_args(name),
                _ => &[],
            };
            out.push(
                match lexeme {
                    Lexeme::Word(name) => Token::Word(name),
                    Lexeme::Control(ch) => Token::Control(ch),
                    Lexeme::Char(Code::Letter | Code::Other | Code::Param | Code::Math, ch) => {
                        Token::Other(ch)
                    }
                    Lexeme::Char(code, _) => Token::Symbol(code),
                    Lexeme::Space => Token::Space,
                }
            );
            
            for arg in args {
                match arg {
                    RawArg::Group => out.push(Token::Raw(text(&reader.read_group()?))),
                    RawArg::Optional => {
                        let toks = reader.read_optional()?;
                        out.extend(toks.map(|toks| Token::RawOptional(text(&toks))));
                    }
                    RawArg::Star => {
                        if reader.read_star() {
                            out.push(Token::Other('*'));
                        }
                    }
                    RawArg::Delimited => out.push(Token::Raw(text(&reader.read_delimited()?))),
                }
            }
        }
        Ok(out)
    }

    fn tokenize_check(inp: &str, exp: &[Token]) {
        let out = read_all(inp).unwrap();
        println!("{out:?}");
        assert_eq!(out, exp, "out: {out:?}, expected: {exp:?}");
    }

    fn w(name: &str) -> Token {
        Token::Word(name.to_string())
    }

    fn c(ch: char) -> Token {
        Token::Control(ch)
    }

    fn o(ch: char) -> Token {
        Token::Other(ch)
    }

    fn r(text: &str) -> Token {
        Token::Raw(text.to_string())
    }

    fn ro(text: &str) -> Token {
        Token::RawOptional(text.to_string())
    }


    #[test]
    fn tokenize_space_colapse() {
        tokenize_check("", &[]);
        tokenize_check("     ", &[]);
        tokenize_check("a b", &[o('a'), Token::Space, o('b')]);
        tokenize_check("a\t b", &[o('a'), Token::Space, o('b')]);
        tokenize_check("a\u{A0}b", &[o('a'), Token::Space, o('b')]);
        tokenize_check(" a", &[o('a')]);
        tokenize_check("a ", &[o('a'), Token::Space]);
    }

    #[test]
    fn tokenize_after_word() {
        tokenize_check("\\alpha     x", &[w("alpha"), o('x')]);
        tokenize_check("\\alpha\tx", &[w("alpha"), o('x')]);
        tokenize_check("\\alpha\n x", &[w("alpha"), o('x')]);
        tokenize_check("\\alpha \\beta", &[w("alpha"), w("beta")]);
        tokenize_check("\\alpha1", &[w("alpha"), o('1')]);
        tokenize_check("\\alpha  ", &[w("alpha")]);
    }

    #[test]
    fn tokenize_after_conrtol_symbol() {
        tokenize_check("\\, x", &[c(','), Token::Space, o('x')]);
        tokenize_check("\\,       x", &[c(','), Token::Space, o('x')]);
        tokenize_check("\\\\ x", &[c('\\'), Token::Space, o('x')]);
        tokenize_check("\\{ x", &[c('{'), Token::Space, o('x')]);
        tokenize_check("\\é x", &[c('é'), Token::Space, o('x')]);
    }

    #[test]
    fn tokenize_control_space() {
        tokenize_check("\\  x", &[c(' '), o('x')]);
        tokenize_check("\\                x", &[c(' '), o('x')]);
        tokenize_check("a\\ b", &[o('a'), c(' '), o('b')]);
        tokenize_check("a \\ b", &[o('a'), Token::Space, c(' '), o('b')]);
        tokenize_check("\\ ", &[c(' ')]);
        tokenize_check("\\\nx", &[c('\n'), o('x')]);
    }

    #[test]
    fn tokenize_new_line() {
        tokenize_check("a\nb", &[o('a'), Token::Space, o('b')]);
        tokenize_check("a\r\nb", &[o('a'), Token::Space, o('b')]);
        tokenize_check("a   \n   b", &[o('a'), Token::Space, o('b')]);
        tokenize_check("\n\n\n\na", &[o('a')]);
        tokenize_check("a\n\n\n", &[o('a'), Token::Space]);
        tokenize_check("a\n\n\nb", &[o('a'), Token::Space, o('b')]);
    }

    #[test]
    fn tokenize_comment() {
        tokenize_check("a%c\nb", &[o('a'), o('b')]);
        tokenize_check("a%c\r\nb", &[o('a'), o('b')]);
        tokenize_check("a%c\n      b", &[o('a'), o('b')]);
        tokenize_check("a   %c\n   b", &[o('a'), Token::Space, o('b')]);
        tokenize_check("%c", &[]);
        tokenize_check("a%c", &[o('a')]);
        tokenize_check("%a\n%b\nc", &[o('c')]);
        tokenize_check("a%\\alpha{\nb", &[o('a'), o('b')]);
        tokenize_check("\\alpha%c\n x", &[w("alpha"), o('x')]);
        tokenize_check("\\, %c\nx", &[c(','), Token::Space, o('x')]);
        tokenize_check("\\%x", &[c('%'), o('x')]);
        tokenize_check("\\\\%x\ny", &[c('\\'), o('y')]);
    }

    #[test]
    fn tokenize_neighbor_symbols() {
        tokenize_check("{ a }", &[Token::Symbol(Code::GBegin), Token::Space, o('a'), Token::Space, Token::Symbol(Code::GEnd)]);
        tokenize_check("{ \\alpha }", &[Token::Symbol(Code::GBegin), Token::Space, w("alpha"), Token::Symbol(Code::GEnd)]);
        tokenize_check(
            "x ^ 2",
            &[o('x'), Token::Space, Token::Symbol(Code::Power), Token::Space, o('2')],
        );
        tokenize_check("a~b", &[o('a'), o('~'), o('b')]);
        tokenize_check("\\frac 1 2", &[w("frac"), o('1'), Token::Space, o('2')]);
    }

    #[test]
    fn tokenize_verb() {
        tokenize_check("\\verb|a   b|", &[w("verb"), r("a   b")]);
        tokenize_check("\\verb|a\tb|", &[w("verb"), r("a\tb")]);
        tokenize_check("\\verb|a%b|", &[w("verb"), r("a%b")]);
        tokenize_check("\\verb|{|", &[w("verb"), r("{")]);
        tokenize_check("\\verb  +a|b+", &[w("verb"), r("a|b")]);
        tokenize_check("\\verbéa bé", &[w("verb"), r("a b")]);
        tokenize_check("\\verb|a| b", &[w("verb"), r("a"), Token::Space, o('b')]);
    }

    #[test]
    fn tokenize_exact_args() {
        tokenize_check(
            "\\href{a   b}{x}",
            &[w("href"), r("a   b"), Token::Symbol(Code::GBegin), o('x'), Token::Symbol(Code::GEnd)],
        );
        tokenize_check(
            "\\style{border:   1px}{x}",
            &[w("style"), r("border:   1px"), Token::Symbol(Code::GBegin), o('x'), Token::Symbol(Code::GEnd)],
        );
        tokenize_check(
            "\\class{a   b}{x}",
            &[w("class"), r("a   b"), Token::Symbol(Code::GBegin), o('x'), Token::Symbol(Code::GEnd)],
        );
        tokenize_check(
            "\\cssId{a   b}{x}",
            &[w("cssId"), r("a   b"), Token::Symbol(Code::GBegin), o('x'), Token::Symbol(Code::GEnd)],
        );
        tokenize_check(
            "\\mmlToken{mi}[mathvariant=\"bold   italic\"]{x}",
            &[w("mmlToken"), r("mi"), ro("mathvariant=\"bold   italic\""), r("x")],
        );
        tokenize_check("\\mmlToken{mi}{x}", &[w("mmlToken"), r("mi"), r("x")]);
        tokenize_check("\\tag{a   b} x", &[w("tag"), r("a   b"), Token::Space, o('x')]);
        tokenize_check("\\tag*{a   b}", &[w("tag"), o('*'), r("a   b")]);
    }

    #[test]
    fn tokenize_percent_in_raw() {
        tokenize_check("\\text{100%}", &[w("text"), r("100%")]);
        tokenize_check("\\text{a%b\nc}", &[w("text"), r("a%b\nc")]);
        tokenize_check(
            "\\href{http://a.b/c%20d}{x}",
            &[w("href"), r("http://a.b/c%20d"), Token::Symbol(Code::GBegin), o('x'), Token::Symbol(Code::GEnd)],
        );
    }

    #[test]
    fn tokenize_raw_group() {
        tokenize_check("\\text{a{b}c}", &[w("text"), r("a{b}c")]);
        tokenize_check("\\text{a\\}b}", &[w("text"), r("a\\}b")]);
        tokenize_check("\\text{\\é}", &[w("text"), r("\\é")]);
        tokenize_check("\\text  {a}", &[w("text"), r("a")]);
        tokenize_check("\\text a", &[w("text"), r("a")]);
        tokenize_check("\\text é", &[w("text"), r("é")]);
        tokenize_check("\\text\\alpha x", &[w("text"), r("\\alpha"), Token::Space, o('x')]);
        tokenize_check("\\text{a} b", &[w("text"), r("a"), Token::Space, o('b')]);
        tokenize_check("\\textcolor{a}", &[w("textcolor"), Token::Symbol(Code::GBegin), o('a'), Token::Symbol(Code::GEnd)]);
    }

    #[test]
    fn tokenize_text_spaces(){
        tokenize_check("\\ce{A + B}", &[w("ce"), r("A + B")]);
        tokenize_check("\\ce{Fe^2 +}", &[w("ce"), r("Fe^2 +")]);
        tokenize_check("\\ce{A v B}", &[w("ce"), r("A v B")]);
        tokenize_check("\\ce{a b}", &[w("ce"), r("a b")]);
        tokenize_check("\\ce{A ->[a b] B}", &[w("ce"), r("A ->[a b] B")]);
        tokenize_check("\\pu{1 2 3 kJ}", &[w("pu"), r("1 2 3 kJ")]);
        tokenize_check("\\text{a b}", &[w("text"), r("a b")]);
        tokenize_check("\\text{ a }", &[w("text"), r(" a ")]);
        tokenize_check("\\text{a $b c$ d}", &[w("text"), r("a $b c$ d")]);
        for name in ["mbox", "hbox", "fbox", "textbf", "textit", "texttt"] {
            tokenize_check(&format!("\\{name}{{a b}}"), &[w(name), r("a b")]);
        }
        tokenize_check(
            "\\texttip{a}{tip text}",
            &[w("texttip"), r("a"), r("tip text")],
        );
        tokenize_check("\\qq{if and only if}", &[w("qq"), r("if and only if")]);
        tokenize_check("\\newcommand{\\z}{\\text{a b}} \\z", &[Token::Space, w("text"), r("a b")]);
    }

    #[test]
    fn tokenize_significant_spaces() {
        tokenize_check(
            "\\mathbf{a b}",
            &[w("mathbf"), Token::Symbol(Code::GBegin), o('a'), Token::Space, o('b'), Token::Symbol(Code::GEnd)],
        );
        tokenize_check(
            "\\operatorname{a b}",
            &[w("operatorname"), Token::Symbol(Code::GBegin), o('a'), Token::Space, o('b'), Token::Symbol(Code::GEnd)],
        );
        tokenize_check(
            "\\units[1]{m s}",
            &[
                w("units"),
                o('['),
                o('1'),
                o(']'),
                Token::Symbol(Code::GBegin),
                o('m'),
                Token::Space,
                o('s'),
                Token::Symbol(Code::GEnd),
            ],
        );
        tokenize_check("\\\\ [b]", &[c('\\'), Token::Space, o('['), o('b'), o(']')]);
        tokenize_check("\\\\[b]", &[c('\\'), o('['), o('b'), o(']')]);
        tokenize_check(
            "\\def\\x#1 #2{[#1,#2]} \\x abc d",
            &[Token::Space, o('['), o('a'), o('b'), o('c'), o(','), o('d'), o(']')],
        );
    }

    #[test]
    fn tokenize_errors() {
        let out = read_all("\\");
        assert_eq!(out, Err(TokenizationError::not_used_escape(0)));

        let out = read_all("a \\");
        assert_eq!(out, Err(TokenizationError::not_used_escape(2)));

        assert_eq!(read_all("\\text"), Err(TokenizationError::missing_argument(5)));
        assert_eq!(read_all("\\verb "), Err(TokenizationError::missing_argument(6)));
        assert_eq!(read_all("\\text}"), Err(TokenizationError::extra_close_brace(5)));
        assert_eq!(read_all("\\text{a"), Err(TokenizationError::missing_close_brace(5)));
        assert_eq!(read_all("\\text{a\\"), Err(TokenizationError::missing_close_brace(5)));
        assert_eq!(read_all("\\text\\"), Err(TokenizationError::not_used_escape(5)));
        assert_eq!(read_all("\\verb|a"),Err(TokenizationError::missing_verb_delimiter(5)));
        assert_eq!(read_all("\\mmlToken{mi}[a"), Err(TokenizationError::missing_close_brace(13)));
        assert_eq!(read_all("\\mmlToken{mi}[a}"),Err(TokenizationError::extra_close_brace(15)));
    }

    #[test]
    fn macro_aliases() {
        let exp = [w("text"), r("a b")];
        tokenize_check("\\let\\t\\text \\t{a b}", &exp);
        tokenize_check("\\let\\t=\\text \\t{a b}", &exp);
        tokenize_check("\\newcommand{\\t}{\\text}\\t{a b}", &exp);
        tokenize_check("\\let\\old\\text\\def\\text{x}\\old{a b}", &exp);
        tokenize_check("\\let\\a\\text\\let\\b\\a\\b{a b}", &exp);
        tokenize_check("\\let\\t\\def\\t\\z{x}\\z", &[o('x')]);
        tokenize_check("\\let\\x=a\\x", &[o('a')]);
        tokenize_check("\\let\\s\\,\\s", &[c(',')]);
    }

    #[test]
    fn macro_args() {
        tokenize_check(
            "\\newcommand{\\l}[1]{\\href{#1}{x}}\\l{a%b}",
            &[w("href"), r("a%b"), Token::Symbol(Code::GBegin), o('x'), Token::Symbol(Code::GEnd)],
        );
        tokenize_check("\\newcommand{\\o}[1][d]{#1}\\o", &[o('d')]);
        tokenize_check("\\newcommand{\\o}[1][d]{#1}\\o[a]", &[o('a')]);
        tokenize_check("\\newcommand\\z[2]{#2#1}\\z ab", &[o('b'), o('a')]);
        tokenize_check("\\def\\z[#1]{#1}\\z[a]", &[o('a')]);
        tokenize_check(
            "\\def\\z#1.{#1}\\z{a.}b.",
            &[Token::Symbol(Code::GBegin), o('a'), o('.'), Token::Symbol(Code::GEnd), o('b')],
        );
        tokenize_check("\\def\\z{\\#}\\z", &[c('#')]);
        tokenize_check("\\def\\z{##}\\z", &[o('#')]);
        tokenize_check("\\def\\z{a}\\z   b", &[o('a'), o('b')]);
        tokenize_check("\\def\\z#1{#1}\\z{a} b", &[o('a'), Token::Space, o('b')]);
        tokenize_check("\\def\\,{a}\\,", &[o('a')]);
    }

    #[test]
    fn macro_positions() {
        let raw_pos = |inp: &str| Reader::new(inp).next_expanded().unwrap().unwrap().1;
        assert_eq!(raw_pos("\\def\\z{x}\\z"), 7);
        assert_eq!(raw_pos("\\def\\z#1{#1}\\z y"), 15);
        assert_eq!(read_all("\\def\\z{\\verb}\\z"), Err(TokenizationError::missing_argument(15)));
    }

    #[test]
    fn macro_errors() {
        assert_eq!(read_all("\\def\\x{\\x}\\x"), Err(TokenizationError::macro_loop(7)));
        assert_eq!(read_all("\\def\\x{\\x\\x}\\x"), Err(TokenizationError::macro_loop(7)));
        let inp = format!("\\def\\x{{\\x {}}}\\x", "a".repeat(100));
        assert_eq!(read_all(&inp), Err(TokenizationError::buffer_overflow(7)));
        assert_eq!(read_all("\\def x{a}"), Err(TokenizationError::bad_macro_name(5)));
        assert_eq!(read_all("\\def\\x#2{a}"), Err(TokenizationError::bad_param(6)));
        assert_eq!(read_all("\\newcommand{\\x}[a]{a}"), Err(TokenizationError::bad_param(15)));
        assert_eq!(read_all("\\def\\x{#1}\\x"), Err(TokenizationError::bad_param(8)));
        assert_eq!(read_all("\\def\\x[#1]{a}\\x a"), Err(TokenizationError::delimiter_not_found(13)));
        assert_eq!(read_all("\\def\\x#1.{a}\\x a"), Err(TokenizationError::delimiter_not_found(12)));
    }

}
