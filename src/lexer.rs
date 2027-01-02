//! Part 1 of Zuno: the lexer.
//!
//! The lexer reads the code one character at a time and cuts it into
//! tokens: `let price = 2.5` becomes `let` `price` `=` `2.5`.
//! Spaces are skipped, `//` comments are skipped to the end of the line,
//! and every token remembers its line and column, so errors can point to it.

use std::fmt;

use crate::error::{Pos, ZunoError};
use crate::hints;
use crate::number::{self, Number};

/// The kinds of token Zuno understands.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// A number like `7`, `42` or `2.5`, stored exactly.
    Number(Number),
    /// A name like `price` or `total_2`.
    Name(String),
    /// Text in double quotes, like `"Hello"`. Holds the text without
    /// the quotes, with `\n`, `\t`, `\"` and `\\` already turned into the
    /// characters they stand for.
    Text(String),
    /// The word `let`: creates a variable that never changes.
    Let,
    /// The word `var`: creates a variable that can change.
    Var,
    /// The word `print`: shows a value.
    Print,
    /// `if`
    If,
    /// `else`
    Else,
    /// `while`
    While,
    /// `for`
    For,
    /// `in`
    In,
    /// `fn`: creates a function.
    Fn,
    /// `use`: uses another file's functions and values.
    Use,
    /// `return`: gives a value back from a function.
    Return,
    /// `true`
    True,
    /// `false`
    False,
    /// `and`
    And,
    /// `or`
    Or,
    /// `not`
    Not,
    /// `=`
    Equals,
    /// `==`
    EqualEqual,
    /// `->`: what a function gives back, like `fn tax(p) -> number {`.
    Arrow,
    /// `!=`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterEqual,
    /// `{`
    LeftBrace,
    /// `}`
    RightBrace,
    /// `[` (starts a list, or picks an item: `prices[1]`)
    LeftBracket,
    /// `]`
    RightBracket,
    /// `,`
    Comma,
    /// `:` (between a name and its value in a map: `{"apple": 120}`)
    Colon,
    /// `..` (a range, like `1..5`)
    DotDot,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `(`
    LeftParen,
    /// `)`
    RightParen,
    /// The end of a line: one instruction ends here.
    Newline,
}

/// One token: what it is, and where it starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub pos: Pos,
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenKind::Number(n) => write!(f, "{}", number::format(n)),
            TokenKind::Name(name) => write!(f, "{name}"),
            TokenKind::Text(text) => write!(f, "{}", quoted(text)),
            TokenKind::Let => write!(f, "let"),
            TokenKind::Var => write!(f, "var"),
            TokenKind::Print => write!(f, "print"),
            TokenKind::If => write!(f, "if"),
            TokenKind::Else => write!(f, "else"),
            TokenKind::While => write!(f, "while"),
            TokenKind::For => write!(f, "for"),
            TokenKind::In => write!(f, "in"),
            TokenKind::Fn => write!(f, "fn"),
            TokenKind::Use => write!(f, "use"),
            TokenKind::Return => write!(f, "return"),
            TokenKind::True => write!(f, "true"),
            TokenKind::False => write!(f, "false"),
            TokenKind::And => write!(f, "and"),
            TokenKind::Or => write!(f, "or"),
            TokenKind::Not => write!(f, "not"),
            TokenKind::Equals => write!(f, "="),
            TokenKind::EqualEqual => write!(f, "=="),
            TokenKind::Arrow => write!(f, "->"),
            TokenKind::NotEqual => write!(f, "!="),
            TokenKind::Less => write!(f, "<"),
            TokenKind::LessEqual => write!(f, "<="),
            TokenKind::Greater => write!(f, ">"),
            TokenKind::GreaterEqual => write!(f, ">="),
            TokenKind::LeftBrace => write!(f, "{{"),
            TokenKind::RightBrace => write!(f, "}}"),
            TokenKind::LeftBracket => write!(f, "["),
            TokenKind::RightBracket => write!(f, "]"),
            TokenKind::Comma => write!(f, ","),
            TokenKind::Colon => write!(f, ":"),
            TokenKind::DotDot => write!(f, ".."),
            TokenKind::Plus => write!(f, "+"),
            TokenKind::Minus => write!(f, "-"),
            TokenKind::Star => write!(f, "*"),
            TokenKind::Slash => write!(f, "/"),
            TokenKind::LeftParen => write!(f, "("),
            TokenKind::RightParen => write!(f, ")"),
            TokenKind::Newline => write!(f, "end of line"),
        }
    }
}

/// Words with a special meaning, which cannot be used as names.
pub const KEYWORDS: [&str; 16] = [
    "let", "var", "print", "if", "else", "while", "for", "in", "fn", "return", "true", "false",
    "and", "or", "not", "use",
];

/// Cuts code into tokens, or explains the first mistake.
pub fn tokenize(text: &str) -> Result<Vec<Token>, ZunoError> {
    join_bracket_lines(tokenize_lines(text)?)
}

/// Inside `( )` and `[ ]`, a new line doesn't end the instruction, so long
/// lists and calls can be written over several lines:
///
/// ```text
/// let menu = [
///     "Burger",
///     "Pizza",
/// ]
/// ```
///
/// If a new line inside a bracket starts with something that begins a new
/// instruction (`let`, `print`, `}`, ...), the bracket was surely never
/// closed: that is said at the bracket, not somewhere later.
fn join_bracket_lines(tokens: Vec<Token>) -> Result<Vec<Token>, ZunoError> {
    let mut open: Vec<&Token> = Vec::new(); // brackets not closed yet
    let mut joined: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut skipped_line = false;
    for token in &tokens {
        match token.kind {
            TokenKind::Newline if !open.is_empty() => {
                skipped_line = true;
                continue;
            }
            // The `}` that closes a map, not a block.
            TokenKind::RightBrace
                if open.last().is_some_and(|t| t.kind == TokenKind::LeftBrace) =>
            {
                open.pop();
            }
            TokenKind::Let
            | TokenKind::Var
            | TokenKind::Print
            | TokenKind::If
            | TokenKind::Else
            | TokenKind::While
            | TokenKind::For
            | TokenKind::Fn
            | TokenKind::Use
            | TokenKind::Return
            | TokenKind::RightBrace
                if skipped_line =>
            {
                let bracket = open.last().expect("only skipped inside a bracket");
                return Err(ZunoError::new(
                    bracket.pos,
                    format!("this '{}' is never closed", bracket.kind),
                ));
            }
            TokenKind::LeftParen | TokenKind::LeftBracket => open.push(token),
            // A `{` where a value is expected starts a map, which may go
            // over several lines like a list. Any other `{` starts a block.
            TokenKind::LeftBrace if !open.is_empty() || starts_value(joined.last()) => {
                open.push(token)
            }
            TokenKind::RightParen | TokenKind::RightBracket => {
                open.pop();
            }
            _ => {}
        }
        skipped_line = false;
        joined.push(token.clone());
    }
    Ok(joined)
}

/// Is a value expected after this token? Then a `{` there starts a map:
/// `let prices = {`, `print({`, `[{`, `, {`, `"a": {`, `return {`, `== {`.
fn starts_value(previous: Option<&Token>) -> bool {
    matches!(
        previous.map(|t| &t.kind),
        Some(
            TokenKind::Equals
                | TokenKind::LeftParen
                | TokenKind::LeftBracket
                | TokenKind::Comma
                | TokenKind::Colon
                | TokenKind::Return
                | TokenKind::EqualEqual
                | TokenKind::NotEqual
        )
    )
}

/// Cuts text into tokens, keeping every new line.
fn tokenize_lines(text: &str) -> Result<Vec<Token>, ZunoError> {
    // Work with characters (not bytes), so columns are right for any letter.
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0; // index in `chars`, counting from 0 (for the computer)
    let mut line = 1; // counting from 1 (for humans)
    let mut line_start = 0; // index where the current line starts

    while i < chars.len() {
        let c = chars[i];
        let pos = Pos::new(line, i - line_start + 1);

        // A new line ends an instruction. `\r\n` (Windows) counts as one.
        if c == '\n' || c == '\r' {
            tokens.push(Token {
                kind: TokenKind::Newline,
                pos,
            });
            if c == '\r' && chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            i += 1;
            line += 1;
            line_start = i;
            continue;
        }

        // Other spaces mean nothing here: skip them.
        if c.is_whitespace() {
            i += 1;
            continue;
        }

        // A comment: `//` to the end of the line is for humans only.
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' && chars[i] != '\r' {
                i += 1;
            }
            continue;
        }

        // Text: `"Hello"`. It must end on the same line.
        if c == '"' {
            let mut text = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None | Some('\n') | Some('\r') => {
                        return Err(ZunoError::new(
                            pos,
                            "this text is never closed: add a \" at its end",
                        ));
                    }
                    Some('"') => {
                        i += 1;
                        break;
                    }
                    Some('\\') => {
                        let escaped = match chars.get(i + 1) {
                            Some('n') => '\n',
                            Some('t') => '\t',
                            Some('"') => '"',
                            Some('\\') => '\\',
                            other => {
                                let what = other.map_or(String::new(), |c| c.to_string());
                                return Err(ZunoError::new(
                                    Pos::new(line, i - line_start + 1),
                                    format!(
                                        "unknown escape '\\{what}': use \\n (new line), \\t (tab), \\\" or \\\\"
                                    ),
                                ));
                            }
                        };
                        text.push(escaped);
                        i += 2;
                    }
                    Some(&other) => {
                        text.push(other);
                        i += 1;
                    }
                }
            }
            tokens.push(Token {
                kind: TokenKind::Text(text),
                pos,
            });
            continue;
        }

        // Two-character tokens: `==` `!=` `<=` `>=` `..`
        let next = chars.get(i + 1).copied();
        let double = match (c, next) {
            ('=', Some('=')) => Some(TokenKind::EqualEqual),
            ('-', Some('>')) => Some(TokenKind::Arrow),
            ('!', Some('=')) => Some(TokenKind::NotEqual),
            ('<', Some('=')) => Some(TokenKind::LessEqual),
            ('>', Some('=')) => Some(TokenKind::GreaterEqual),
            ('.', Some('.')) => Some(TokenKind::DotDot),
            _ => None,
        };
        if let Some(kind) = double {
            tokens.push(Token { kind, pos });
            i += 2;
            continue;
        }

        // Friendly help for symbols from other languages.
        let hint = match (c, next) {
            ('&', Some('&')) => Some("use 'and' instead of '&&'"),
            ('|', Some('|')) => Some("use 'or' instead of '||'"),
            ('!', _) => Some("use 'not' instead of '!'"),
            _ => None,
        };
        if let Some(hint) = hint {
            return Err(ZunoError::new(pos, hint));
        }
        let other = match c {
            ';' => Some(("Zuno doesn't use ';'", "just start a new line")),
            '#' => Some((
                "Zuno doesn't use '#'",
                "notes start with //, like: // the total",
            )),
            '\'' => Some(("text needs double quotes in Zuno", "write \"hi\", not 'hi'")),
            _ => None,
        };
        if let Some((message, hint)) = other {
            return Err(ZunoError::new(pos, message).hint(hint));
        }

        // One-character tokens.
        let single = match c {
            '=' => Some(TokenKind::Equals),
            '+' => Some(TokenKind::Plus),
            '-' => Some(TokenKind::Minus),
            '*' => Some(TokenKind::Star),
            '/' => Some(TokenKind::Slash),
            '(' => Some(TokenKind::LeftParen),
            ')' => Some(TokenKind::RightParen),
            '{' => Some(TokenKind::LeftBrace),
            '}' => Some(TokenKind::RightBrace),
            '[' => Some(TokenKind::LeftBracket),
            ']' => Some(TokenKind::RightBracket),
            ',' => Some(TokenKind::Comma),
            ':' => Some(TokenKind::Colon),
            '<' => Some(TokenKind::Less),
            '>' => Some(TokenKind::Greater),
            _ => None,
        };
        if let Some(kind) = single {
            tokens.push(Token { kind, pos });
            i += 1;
            continue;
        }

        // Numbers: digits, then optionally a dot and more digits.
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            // A dot followed by a digit is a decimal; `1..5` is a range.
            if i < chars.len() && chars[i] == '.' && chars.get(i + 1) != Some(&'.') {
                i += 1; // the dot
                if i >= chars.len() || !chars[i].is_ascii_digit() {
                    return Err(ZunoError::new(
                        Pos::new(line, i - line_start), // the dot's column
                        "expected a digit after '.'",
                    ));
                }
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            // A letter right after a number, like `2price`, is a mistake.
            if i < chars.len() && is_name_char(chars[i]) {
                return Err(ZunoError::new(
                    pos,
                    "a name cannot start with a digit (try price2, not 2price)",
                ));
            }
            let text: String = chars[start..i].iter().collect();
            tokens.push(Token {
                kind: TokenKind::Number(number::parse(&text)),
                pos,
            });
            continue;
        }

        // Names and keywords: a letter or `_`, then letters, digits or `_`.
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && is_name_char(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let kind = match word.as_str() {
                "let" => TokenKind::Let,
                "var" => TokenKind::Var,
                "print" => TokenKind::Print,
                "if" => TokenKind::If,
                "else" => TokenKind::Else,
                "while" => TokenKind::While,
                "for" => TokenKind::For,
                "in" => TokenKind::In,
                "fn" => TokenKind::Fn,
                "use" => TokenKind::Use,
                "return" => TokenKind::Return,
                "true" => TokenKind::True,
                "false" => TokenKind::False,
                "and" => TokenKind::And,
                "or" => TokenKind::Or,
                "not" => TokenKind::Not,
                _ => TokenKind::Name(word),
            };
            tokens.push(Token { kind, pos });
            continue;
        }

        // A dot right after a number like `1.2` means a second dot: `1.2.3`.
        if c == '.' && i > 0 && chars[i - 1].is_ascii_digit() {
            return Err(ZunoError::new(pos, "a number can have only one '.'"));
        }

        // `prices.apple`, `cart.push(5)`, `name.length`: dots from other
        // languages, right after a name.
        if c == '.'
            && let Some(Token {
                kind: TokenKind::Name(name),
                ..
            }) = tokens.last()
            && chars.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic())
        {
            let word: String = chars[i + 1..]
                .iter()
                .take_while(|c| is_name_char(**c))
                .collect();
            // `use tools.zn`: the file name is enough.
            let after_use = tokens.len() >= 2 && tokens[tokens.len() - 2].kind == TokenKind::Use;
            if after_use && word == "zn" {
                return Err(
                    ZunoError::new(pos, "'use' takes the file name without '.zn'")
                        .hint(format!("write: use {name}")),
                );
            }
            let (message, hint) = hints::dot(name, &word);
            return Err(ZunoError::new(pos, message).hint(hint));
        }

        // A number must start with a digit: `.5` is not allowed.
        if c == '.' {
            return Err(ZunoError::new(
                pos,
                "a number must start with a digit (write 0.5, not .5)",
            ));
        }

        return Err(ZunoError::new(pos, format!("unexpected character '{c}'")));
    }

    Ok(tokens)
}

/// Shows text the way it is written in code: in quotes, with `\n`, `\t`,
/// `\"` and `\\` written back as escapes.
pub fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Letters, digits and `_` can appear inside a name.
fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;
    use TokenKind::*;

    /// A number token, written as text: `n("2.5")`.
    fn n(text: &str) -> TokenKind {
        Number(number::parse(text))
    }

    /// A name token: `name("price")`.
    fn name(text: &str) -> TokenKind {
        Name(text.to_string())
    }

    /// Just the kinds, to keep tests short.
    fn kinds(text: &str) -> Vec<TokenKind> {
        tokenize(text)
            .unwrap()
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    fn error(text: &str) -> ZunoError {
        tokenize(text).unwrap_err()
    }

    // ---- V1: numbers and symbols ----

    #[test]
    fn empty_text_has_no_tokens() {
        assert_eq!(kinds(""), vec![]);
        assert_eq!(kinds("   "), vec![]);
    }

    #[test]
    fn all_symbols() {
        assert_eq!(
            kinds("= + - * / ( )"),
            vec![Equals, Plus, Minus, Star, Slash, LeftParen, RightParen]
        );
    }

    #[test]
    fn numbers_whole_and_decimal() {
        assert_eq!(kinds("7"), vec![n("7")]);
        assert_eq!(kinds("42"), vec![n("42")]);
        assert_eq!(kinds("2.5"), vec![n("2.5")]);
        assert_eq!(kinds("0.5"), vec![n("0.5")]);
        assert_eq!(kinds("0"), vec![n("0")]);
    }

    #[test]
    fn spaces_do_not_matter() {
        assert_eq!(kinds("1+2"), kinds("  1   +   2  "));
    }

    #[test]
    fn columns_count_from_one() {
        let tokens = tokenize("12 + 3").unwrap();
        let cols: Vec<usize> = tokens.iter().map(|t| t.pos.col).collect();
        assert_eq!(cols, vec![1, 4, 6]);
    }

    #[test]
    fn unknown_character_is_an_error_with_its_position() {
        let e = error("2 & 3");
        assert_eq!(e.pos, Pos::new(1, 3));
        assert_eq!(e.short(), "error at 3: unexpected character '&'");
    }

    #[test]
    fn number_mistakes() {
        assert!(error(".5").message.contains("write 0.5"));
        assert_eq!(error("2.").message, "expected a digit after '.'");
        assert_eq!(error("2.").pos.col, 2);
        assert_eq!(error("1.2.3").message, "a number can have only one '.'");
        assert_eq!(error("1.2.3").pos.col, 4);
    }

    #[test]
    fn columns_count_letters_not_bytes() {
        assert_eq!(error("é + 1").pos.col, 1);
        assert_eq!(error("1 + é").pos.col, 5);
    }

    #[test]
    fn numbers_show_the_friendly_way() {
        let shown: Vec<String> = tokenize("7.0 2.50 0.1")
            .unwrap()
            .iter()
            .map(|t| t.kind.to_string())
            .collect();
        assert_eq!(shown, vec!["7", "2.5", "0.1"]);
    }

    // ---- V2: names, keywords, lines, comments ----

    #[test]
    fn names_and_keywords() {
        assert_eq!(
            kinds("let price = 120"),
            vec![Let, name("price"), Equals, n("120")]
        );
        assert_eq!(kinds("var total"), vec![Var, name("total")]);
        assert_eq!(
            kinds("print(total)"),
            vec![Print, LeftParen, name("total"), RightParen]
        );
    }

    #[test]
    fn name_rules() {
        assert_eq!(kinds("total_2"), vec![name("total_2")]);
        assert_eq!(kinds("_hidden"), vec![name("_hidden")]);
        assert_eq!(kinds("myTax"), vec![name("myTax")]);
        // Upper and lower case are different names.
        assert_eq!(kinds("Price price"), vec![name("Price"), name("price")]);
        // A keyword inside a longer name is just a name.
        assert_eq!(
            kinds("letter printer"),
            vec![name("letter"), name("printer")]
        );
    }

    #[test]
    fn a_name_cannot_start_with_a_digit() {
        let e = error("let 2price = 1");
        assert_eq!(e.pos.col, 5);
        assert!(e.message.contains("cannot start with a digit"));
    }

    #[test]
    fn new_lines_end_instructions_and_count_lines() {
        let tokens = tokenize("let a = 1\nprint(a)").unwrap();
        assert_eq!(tokens[4].kind, Newline);
        let print = &tokens[5];
        assert_eq!(print.kind, Print);
        assert_eq!(print.pos, Pos::new(2, 1));
    }

    #[test]
    fn windows_line_endings_count_once() {
        let tokens = tokenize("1\r\n2").unwrap();
        let kinds: Vec<TokenKind> = tokens.iter().map(|t| t.kind.clone()).collect();
        assert_eq!(kinds, vec![n("1"), Newline, n("2")]);
        assert_eq!(tokens[2].pos, Pos::new(2, 1));
    }

    #[test]
    fn comments_are_skipped() {
        assert_eq!(
            kinds("let tax = 0.15 // VAT"),
            vec![Let, name("tax"), Equals, n("0.15")]
        );
        assert_eq!(kinds("// only a comment"), vec![]);
        // The new line after a comment is still there.
        assert_eq!(kinds("1 // one\n2"), vec![n("1"), Newline, n("2")]);
        // One slash is still division.
        assert_eq!(kinds("6 / 2"), vec![n("6"), Slash, n("2")]);
    }

    #[test]
    fn errors_on_later_lines_have_the_right_line() {
        let e = error("let a = 1\nlet b = 2 & 3");
        assert_eq!(e.pos, Pos::new(2, 11));
    }

    // ---- V3: blocks, comparisons, logic, functions ----

    #[test]
    fn v3_keywords() {
        assert_eq!(
            kinds("if else while for in fn return true false and or not"),
            vec![
                If, Else, While, For, In, Fn, Return, True, False, And, Or, Not
            ]
        );
    }

    #[test]
    fn comparisons() {
        assert_eq!(
            kinds("== != < <= > >= ="),
            vec![
                EqualEqual,
                NotEqual,
                Less,
                LessEqual,
                Greater,
                GreaterEqual,
                Equals
            ]
        );
        assert_eq!(kinds("a<=b"), vec![name("a"), LessEqual, name("b")]);
    }

    #[test]
    fn braces_commas_and_ranges() {
        assert_eq!(
            kinds("fn f(a, b) { }"),
            vec![
                Fn,
                name("f"),
                LeftParen,
                name("a"),
                Comma,
                name("b"),
                RightParen,
                LeftBrace,
                RightBrace
            ]
        );
        assert_eq!(kinds("1..5"), vec![n("1"), DotDot, n("5")]);
        assert_eq!(kinds("1.5..2"), vec![n("1.5"), DotDot, n("2")]);
    }

    #[test]
    fn friendly_help_for_other_languages_symbols() {
        assert_eq!(error("a && b").message, "use 'and' instead of '&&'");
        assert_eq!(error("a || b").message, "use 'or' instead of '||'");
        assert_eq!(error("!done").message, "use 'not' instead of '!'");
        // A single `&` is still just an unknown character.
        assert_eq!(error("2 & 3").message, "unexpected character '&'");
        assert_eq!(error("let x = 1;").hint.unwrap(), "just start a new line");
        assert!(error("x # note").hint.unwrap().contains("//"));
        assert_eq!(error("'hi'").message, "text needs double quotes in Zuno");
        // Dots after a name, from other languages.
        let dot = error("cart.push(5)");
        assert_eq!(dot.message, "Zuno doesn't use '.' after a name");
        assert_eq!(dot.hint.unwrap(), "use add(cart, ...)");
        assert_eq!(
            error("print(prices.apple)").hint.unwrap(),
            "to look up a name in a map, write prices[\"apple\"]"
        );
        let zn = error("use tools.zn");
        assert_eq!(zn.message, "'use' takes the file name without '.zn'");
        assert_eq!(zn.hint.unwrap(), "write: use tools");
        // Numbers and ranges still work as before.
        assert_eq!(
            error(".5").message,
            "a number must start with a digit (write 0.5, not .5)"
        );
    }

    // ---- text ----

    fn text(t: &str) -> TokenKind {
        Text(t.to_string())
    }

    #[test]
    fn text_in_quotes() {
        assert_eq!(kinds(r#""Hello""#), vec![text("Hello")]);
        assert_eq!(kinds(r#""""#), vec![text("")]);
        assert_eq!(
            kinds(r#"print("Hi, " + name)"#),
            vec![
                Print,
                LeftParen,
                text("Hi, "),
                Plus,
                name("name"),
                RightParen
            ]
        );
        // Spaces, symbols and keywords inside text are just text.
        assert_eq!(kinds(r#""let x = 1 // no""#), vec![text("let x = 1 // no")]);
        assert_eq!(kinds(r#""Tisa ☁️""#), vec![text("Tisa ☁️")]);
    }

    #[test]
    fn escapes() {
        assert_eq!(kinds(r#""a\nb""#), vec![text("a\nb")]);
        assert_eq!(kinds(r#""a\tb""#), vec![text("a\tb")]);
        assert_eq!(kinds(r#""say \"hi\"""#), vec![text("say \"hi\"")]);
        assert_eq!(kinds(r#""back\\slash""#), vec![text("back\\slash")]);
        let e = error(r#""a\qb""#);
        assert_eq!(e.pos.col, 3);
        assert!(e.message.starts_with("unknown escape '\\q'"));
    }

    #[test]
    fn text_must_be_closed_on_the_same_line() {
        let e = error("let a = \"Hello");
        assert_eq!(e.pos.col, 9);
        assert_eq!(e.message, "this text is never closed: add a \" at its end");
        assert!(error("\"Hello\nworld\"").message.contains("never closed"));
    }

    #[test]
    fn text_is_shown_back_in_quotes() {
        let shown = tokenize(r#""say \"hi\"\n""#).unwrap()[0].kind.to_string();
        assert_eq!(shown, r#""say \"hi\"\n""#);
    }

    #[test]
    fn columns_after_text_count_letters() {
        let tokens = tokenize("\"é\" + 1").unwrap();
        assert_eq!(tokens[1].pos.col, 5);
    }

    // ---- v0.2: lists ----

    #[test]
    fn brackets() {
        assert_eq!(
            kinds("let p = [1, 2]"),
            vec![
                Let,
                name("p"),
                Equals,
                LeftBracket,
                n("1"),
                Comma,
                n("2"),
                RightBracket
            ]
        );
        assert_eq!(
            kinds("p[1]"),
            vec![name("p"), LeftBracket, n("1"), RightBracket]
        );
        assert_eq!(LeftBracket.to_string(), "[");
        assert_eq!(RightBracket.to_string(), "]");
    }
}
