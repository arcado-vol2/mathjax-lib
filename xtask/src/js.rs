#[derive(Debug, Clone)]
pub enum Js {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Const(String),
    Expr(String),
    Array(Vec<Js>),
    Object(Vec<(String, Js)>),
}

pub struct Block {
    pub name: String,
    pub entries: Vec<(String, Js)>,
}

const MAP_TYPES: [&str; 5] = ["DelimiterMap", "CharacterMap", "MacroMap", "CommandMap", "EnvironmentMap"];

/// Finds every `new sm.<MapType>('name', [method,] { ... })` in a TS source.
pub fn blocks(src: &str) -> Result<Vec<Block>, String> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = src[from..].find("new sm.") {
        let start = from + found + "new sm.".len();
        from = start;
        let Some(map_type) = MAP_TYPES.iter().find(|t| {
            src[start..].starts_with(*t)
                && !src[start + t.len()..].starts_with(|c: char| c.is_alphanumeric())
        }) else {
            continue;
        };
        let header_start = start + map_type.len();
        let brace = header_start + src[header_start..].find('{').ok_or("map without body")?;
        let header = src[header_start..brace].trim().trim_start_matches('(');
        let name = unquote(header.split(',').next().unwrap_or("").trim())
            .ok_or_else(|| format!("bad map header `{header}`"))?;

        let tokens = tokenize(&src[brace..])?;
        let mut pos = 0;
        let Js::Object(entries) = value(&tokens, &mut pos)? else {
            return Err(format!("{name}: body is not an object"));
        };
        from = brace;
        out.push(Block { name, entries });
    }
    Ok(out)
}

fn unquote(s: &str) -> Option<String> {
    let q = s.chars().next()?;
    (matches!(q, '\'' | '"') && s.len() >= 2 && s.ends_with(q)).then(|| unescape(&s[1..s.len() - 1]))
}

pub fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(e) = chars.next() else { break };
        let hex = |chars: &mut std::iter::Peekable<std::str::Chars>, n: usize| {
            let digits: String = (0..n).filter_map(|_| chars.next()).collect();
            u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32)
        };
        match e {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'v' => out.push('\u{b}'),
            '0' => out.push('\0'),
            'x' => out.extend(hex(&mut chars, 2)),
            'u' if chars.peek() == Some(&'{') => {
                chars.next();
                let digits: String = chars.by_ref().take_while(|&c| c != '}').collect();
                out.extend(u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32));
            }
            'u' => out.extend(hex(&mut chars, 4)),
            other => out.push(other),
        }
    }
    out
}

#[derive(Debug)]
enum Tok {
    Punct(char),
    Str(String),
    Template(String),
    Word(String),
    Call(String),
}

/// Tokenizes a JS object literal, stopping after its closing brace.
fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut depth = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if matches!(c, '\'' | '"' | '`') {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != c {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            let body: String = chars[start + 1..i.min(chars.len())].iter().collect();
            i += 1;
            out.push(if c == '`' { Tok::Template(body) } else { Tok::Str(unescape(&body)) });
        } else if "[]{},:".contains(c) {
            match c {
                '[' | '{' => depth += 1,
                ']' | '}' => depth -= 1,
                _ => {}
            }
            out.push(Tok::Punct(c));
            i += 1;
            if depth == 0 {
                return Ok(out);
            }
        } else if c.is_alphanumeric() || "_$.-".contains(c) {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || "_$.".contains(chars[i]) || i == start) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if chars.get(i) == Some(&'(') {
                let open = i;
                while i < chars.len() && chars[i] != ')' {
                    i += 1;
                }
                i += 1;
                let args: String = chars[open..i].iter().collect();
                out.push(Tok::Call(word + &args));
            } else {
                out.push(Tok::Word(word));
            }
        } else {
            return Err(format!("unexpected char `{c}` in JS literal"));
        }
    }
    Err("unterminated JS literal".into())
}

fn value(tokens: &[Tok], pos: &mut usize) -> Result<Js, String> {
    let tok = tokens.get(*pos).ok_or("unexpected end of JS literal")?;
    *pos += 1;
    Ok(match tok {
        Tok::Punct(open @ ('[' | '{')) => {
            let close = if *open == '[' { ']' } else { '}' };
            let mut items = Vec::new();
            let mut fields = Vec::new();
            loop {
                match tokens.get(*pos) {
                    Some(Tok::Punct(c)) if *c == close => break,
                    None => return Err("unterminated JS literal".into()),
                    _ => {}
                }
                if close == '}' {
                    let key = match &tokens[*pos] {
                        Tok::Str(s) | Tok::Word(s) => s.clone(),
                        other => return Err(format!("bad object key {other:?}")),
                    };
                    *pos += 2;
                    fields.push((key, value(tokens, pos)?));
                } else {
                    items.push(value(tokens, pos)?);
                }
                if matches!(tokens.get(*pos), Some(Tok::Punct(','))) {
                    *pos += 1;
                }
            }
            *pos += 1;
            if close == ']' { Js::Array(items) } else { Js::Object(fields) }
        }
        Tok::Str(s) => Js::Str(s.clone()),
        Tok::Template(s) => Js::Expr(format!("`{s}`")),
        Tok::Call(s) => Js::Expr(s.clone()),
        Tok::Word(w) => match w.as_str() {
            "true" => Js::Bool(true),
            "false" => Js::Bool(false),
            "null" | "undefined" => Js::Null,
            _ => match w.strip_prefix("0x").map_or_else(|| w.parse::<f64>().ok(), |h| u32::from_str_radix(h, 16).ok().map(f64::from)) {
                Some(n) => Js::Num(n),
                None => Js::Const(w.clone()),
            },
        },
        Tok::Punct(c) => return Err(format!("unexpected `{c}` in JS literal")),
    })
}

/// Parses the object or array literal assigned by the first `marker ... =` in a TS source.
pub fn literal_after(src: &str, marker: &str) -> Result<Js, String> {
    let at = src.find(marker).ok_or_else(|| format!("`{marker}` not found"))? + marker.len();
    let eq = at + src[at..].find('=').ok_or_else(|| format!("`{marker}` has no value"))?;
    let start = eq + src[eq..].find(['{', '[']).ok_or_else(|| format!("`{marker}` is not a literal"))?;
    let tokens = tokenize(&src[start..])?;
    value(&tokens, &mut 0)
}
