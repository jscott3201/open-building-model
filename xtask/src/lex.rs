//! A small Rust lexer for the gate checks.
//!
//! It turns source text into identifiers, punctuation and literals and drops
//! comments, so a check never trips on a word in a comment or a string. It
//! does not parse: the checks look at short runs of tokens.

/// What a token is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// An identifier or keyword. A raw identifier (`r#name`) is its name.
    Ident(String),
    /// One punctuation character.
    Punct(char),
    /// A string, character or number literal. Its text is not kept.
    Literal,
}

/// A token and the line it starts on (from 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// What it is.
    pub kind: Kind,
    /// The line it starts on.
    pub line: usize,
}

impl Token {
    /// Whether this is the identifier `name`.
    pub fn is_ident(&self, name: &str) -> bool {
        matches!(&self.kind, Kind::Ident(text) if text == name)
    }

    /// Whether this is the punctuation character `c`.
    pub fn is_punct(&self, c: char) -> bool {
        self.kind == Kind::Punct(c)
    }

    /// The identifier's text, if this is one.
    pub fn ident(&self) -> Option<&str> {
        match &self.kind {
            Kind::Ident(text) => Some(text),
            _ => None,
        }
    }
}

/// The tokens of `source`, without comments.
pub fn tokens(source: &str) -> Vec<Token> {
    Lexer {
        chars: source.chars().collect(),
        at: 0,
        line: 1,
        out: Vec::new(),
    }
    .run()
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    line: usize,
    out: Vec<Token>,
}

fn starts_ident(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn continues_ident(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

impl Lexer {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    /// Steps over one character, counting lines.
    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.at += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn push(&mut self, kind: Kind, line: usize) {
        self.out.push(Token { kind, line });
    }

    fn run(mut self) -> Vec<Token> {
        while let Some(c) = self.peek(0) {
            let line = self.line;
            match c {
                '/' if self.peek(1) == Some('/') => self.line_comment(),
                '/' if self.peek(1) == Some('*') => self.block_comment(),
                '"' => {
                    self.string();
                    self.push(Kind::Literal, line);
                }
                '\'' => self.quote(line),
                c if c.is_whitespace() => {
                    self.bump();
                }
                c if c.is_ascii_digit() => {
                    while self.peek(0).is_some_and(continues_ident) {
                        self.bump();
                    }
                    self.push(Kind::Literal, line);
                }
                c if starts_ident(c) => self.word(line),
                c => {
                    self.bump();
                    self.push(Kind::Punct(c), line);
                }
            }
        }
        self.out
    }

    fn line_comment(&mut self) {
        while self.peek(0).is_some_and(|c| c != '\n') {
            self.bump();
        }
    }

    /// A block comment; they nest.
    fn block_comment(&mut self) {
        let mut depth = 0usize;
        loop {
            match (self.peek(0), self.peek(1)) {
                (Some('/'), Some('*')) => {
                    depth += 1;
                    self.at += 2;
                }
                (Some('*'), Some('/')) => {
                    depth -= 1;
                    self.at += 2;
                    if depth == 0 {
                        return;
                    }
                }
                (Some(_), _) => {
                    self.bump();
                }
                (None, _) => return,
            }
        }
    }

    /// A `"..."` string with escapes, from its opening quote.
    fn string(&mut self) {
        self.bump();
        while let Some(c) = self.bump() {
            match c {
                '\\' => {
                    self.bump();
                }
                '"' => break,
                _ => {}
            }
        }
    }

    /// A raw string from its first `#` or `"`: `#`s, a quote, then text up
    /// to a quote followed by as many `#`s.
    fn raw_string(&mut self) {
        let mut hashes = 0usize;
        while self.peek(0) == Some('#') {
            hashes += 1;
            self.bump();
        }
        self.bump();
        while let Some(c) = self.bump() {
            if c == '"' && (0..hashes).all(|i| self.peek(i) == Some('#')) {
                self.at += hashes;
                break;
            }
        }
    }

    /// A `'`: a character literal, or the start of a lifetime or label.
    fn quote(&mut self, line: usize) {
        self.bump();
        let escaped = self.peek(0) == Some('\\');
        if escaped || self.peek(1) == Some('\'') {
            if escaped {
                self.bump();
            }
            self.bump();
            while let Some(c) = self.bump() {
                if c == '\'' {
                    break;
                }
            }
            self.push(Kind::Literal, line);
        } else {
            // A lifetime or label: its name is not a token.
            while self.peek(0).is_some_and(continues_ident) {
                self.bump();
            }
        }
    }

    /// An identifier, or a literal with a prefix (`b"`, `r#"`, `c"`, `b'`),
    /// or a raw identifier (`r#name`).
    fn word(&mut self, line: usize) {
        let start = self.at;
        while self.peek(0).is_some_and(continues_ident) {
            self.bump();
        }
        let text: String = self.chars[start..self.at].iter().collect();
        let raw_prefix = matches!(text.as_str(), "r" | "br" | "cr");
        let plain_prefix = matches!(text.as_str(), "b" | "c");
        match self.peek(0) {
            Some('"') if raw_prefix => {
                self.raw_string();
                self.push(Kind::Literal, line);
            }
            Some('"') if plain_prefix => {
                self.string();
                self.push(Kind::Literal, line);
            }
            Some('\'') if text == "b" => self.quote(line),
            Some('#') if raw_prefix => {
                let mut ahead = 0;
                while self.peek(ahead) == Some('#') {
                    ahead += 1;
                }
                if self.peek(ahead) == Some('"') {
                    self.raw_string();
                    self.push(Kind::Literal, line);
                } else if text == "r" && ahead == 1 && self.peek(1).is_some_and(starts_ident) {
                    self.bump();
                    self.word(line);
                } else {
                    self.push(Kind::Ident(text), line);
                }
            }
            _ => self.push(Kind::Ident(text), line),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tokens as text: identifiers as written, `"` for any literal.
    fn shape(source: &str) -> String {
        tokens(source)
            .iter()
            .map(|token| match &token.kind {
                Kind::Ident(text) => text.clone(),
                Kind::Punct(c) => c.to_string(),
                Kind::Literal => "\"".to_owned(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn identifiers_and_punctuation() {
        assert_eq!(shape("dev.send(a, 1)"), "dev . send ( a , \" )");
        assert_eq!(shape("use a::b;"), "use a : : b ;");
        assert_eq!(
            shape("#![allow(missing_docs)]"),
            "# ! [ allow ( missing_docs ) ]"
        );
    }

    #[test]
    fn comments_are_dropped() {
        assert_eq!(shape("a // allow(\nb"), "a b");
        assert_eq!(shape("a /* x /* nested */ allow( */ b"), "a b");
        assert_eq!(shape("/// docs allow()\nfn f() {}"), "fn f ( ) { }");
    }

    #[test]
    fn strings_are_one_literal() {
        assert_eq!(shape(r#"f("allow(\" x")"#), "f ( \" )");
        assert_eq!(shape("f(r#\"a \" allow( \"#, b)"), "f ( \" , b )");
        assert_eq!(
            shape("f(b\"x\", c\"y\", br##\"z\"##)"),
            "f ( \" , \" , \" )"
        );
    }

    #[test]
    fn characters_and_lifetimes() {
        assert_eq!(
            shape("('a', '\\'', b'x', '\\u{1F600}')"),
            "( \" , \" , \" , \" )"
        );
        assert_eq!(shape("fn f<'a>(x: &'a str)"), "fn f < > ( x : & str )");
        assert_eq!(
            shape("'outer: loop { break 'outer; }"),
            ": loop { break ; }"
        );
    }

    #[test]
    fn raw_identifiers_are_their_names() {
        assert_eq!(shape("x.r#allow(1)"), "x . allow ( \" )");
    }

    #[test]
    fn lines_are_counted_through_comments_and_strings() {
        let found = tokens("a\n/* x\ny */ b\n\"s\nt\" c");
        let lines: Vec<usize> = found.iter().map(|token| token.line).collect();
        assert_eq!(lines, [1, 3, 4, 5]);
    }

    #[test]
    fn numbers_are_literals() {
        assert_eq!(shape("x = 0x1F_u8 + 2;"), "x = \" + \" ;");
    }

    #[test]
    fn unfinished_input_ends_quietly() {
        assert_eq!(shape("a /* never closed"), "a");
        assert_eq!(shape("a \"never closed"), "a \"");
    }
}
