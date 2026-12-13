//! Part 1 of Zuno: the lexer.
//!
//! The lexer reads the text one character at a time and cuts it into
//! tokens: `(1 + 2.5) * 3` becomes `( 1 + 2.5 ) * 3`. Spaces are skipped.
//! Every token remembers its position, so errors can point to it.

use std::fmt;

/// The kinds of token Zuno V1 understands.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// A number like `7`, `42` or `2.5`.
    Number(f64),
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
}

/// One token: what it is, and where it starts in the line.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    /// Position of the first character, counting from 1 (for humans).
    pub pos: usize,
}

/// A mistake in the text, with the position where it was found.
#[derive(Debug, Clone, PartialEq)]
pub struct LexError {
    /// Position counting from 1.
    pub pos: usize,
    pub message: String,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error at {}: {}", self.pos, self.message)
    }
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenKind::Number(n) => write!(f, "{}", format_number(*n)),
            TokenKind::Plus => write!(f, "+"),
            TokenKind::Minus => write!(f, "-"),
            TokenKind::Star => write!(f, "*"),
            TokenKind::Slash => write!(f, "/"),
            TokenKind::LeftParen => write!(f, "("),
            TokenKind::RightParen => write!(f, ")"),
        }
    }
}

/// Shows a number the friendly way: `7` instead of `7.0`, `2.5` stays `2.5`.
pub fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Cuts one line of text into tokens, or explains the first mistake.
pub fn tokenize(text: &str) -> Result<Vec<Token>, LexError> {
    // Work with characters (not bytes), so positions are right for any letter.
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0; // index in `chars`, counting from 0 (for the computer)

    while i < chars.len() {
        let c = chars[i];
        let pos = i + 1; // the same place, counting from 1 (for humans)

        // Spaces mean nothing here: skip them.
        if c.is_whitespace() {
            i += 1;
            continue;
        }

        // One-character tokens.
        let single = match c {
            '+' => Some(TokenKind::Plus),
            '-' => Some(TokenKind::Minus),
            '*' => Some(TokenKind::Star),
            '/' => Some(TokenKind::Slash),
            '(' => Some(TokenKind::LeftParen),
            ')' => Some(TokenKind::RightParen),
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
            if i < chars.len() && chars[i] == '.' {
                i += 1; // the dot
                if i >= chars.len() || !chars[i].is_ascii_digit() {
                    return Err(LexError {
                        pos: i, // the dot's position, counting from 1
                        message: "expected a digit after '.'".to_string(),
                    });
                }
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let text: String = chars[start..i].iter().collect();
            let value: f64 = text
                .parse()
                .expect("digits with at most one dot always parse");
            tokens.push(Token {
                kind: TokenKind::Number(value),
                pos,
            });
            continue;
        }

        // A dot right after a number like `1.2` means a second dot: `1.2.3`.
        if c == '.' && i > 0 && chars[i - 1].is_ascii_digit() {
            return Err(LexError {
                pos,
                message: "a number can have only one '.'".to_string(),
            });
        }

        // A number must start with a digit: `.5` is not allowed.
        if c == '.' {
            return Err(LexError {
                pos,
                message: "a number must start with a digit (write 0.5, not .5)".to_string(),
            });
        }

        return Err(LexError {
            pos,
            message: format!("unexpected character '{c}'"),
        });
    }

    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use TokenKind::*;

    /// Just the kinds, to keep tests short.
    fn kinds(text: &str) -> Vec<TokenKind> {
        tokenize(text)
            .unwrap()
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    fn error(text: &str) -> LexError {
        tokenize(text).unwrap_err()
    }

    #[test]
    fn empty_text_has_no_tokens() {
        assert_eq!(kinds(""), vec![]);
        assert_eq!(kinds("   "), vec![]);
    }

    #[test]
    fn all_symbols() {
        assert_eq!(
            kinds("+ - * / ( )"),
            vec![Plus, Minus, Star, Slash, LeftParen, RightParen]
        );
    }

    #[test]
    fn numbers_whole_and_decimal() {
        assert_eq!(kinds("7"), vec![Number(7.0)]);
        assert_eq!(kinds("42"), vec![Number(42.0)]);
        assert_eq!(kinds("2.5"), vec![Number(2.5)]);
        assert_eq!(kinds("0.5"), vec![Number(0.5)]);
        assert_eq!(kinds("0"), vec![Number(0.0)]);
    }

    #[test]
    fn spaces_do_not_matter() {
        assert_eq!(kinds("1+2"), kinds("  1   +   2  "));
    }

    #[test]
    fn a_full_line() {
        assert_eq!(
            kinds("(1 + 2.5) * 3"),
            vec![
                LeftParen,
                Number(1.0),
                Plus,
                Number(2.5),
                RightParen,
                Star,
                Number(3.0)
            ]
        );
    }

    #[test]
    fn positions_count_from_one() {
        let tokens = tokenize("12 + 3").unwrap();
        let positions: Vec<usize> = tokens.iter().map(|t| t.pos).collect();
        assert_eq!(positions, vec![1, 4, 6]);
    }

    #[test]
    fn unknown_character_is_an_error_with_its_position() {
        let e = error("2 & 3");
        assert_eq!(e.pos, 3);
        assert_eq!(e.to_string(), "error at 3: unexpected character '&'");
    }

    #[test]
    fn a_number_must_start_with_a_digit() {
        let e = error(".5");
        assert_eq!(e.pos, 1);
        assert!(e.message.contains("write 0.5"));
    }

    #[test]
    fn a_dot_needs_a_digit_after_it() {
        let e = error("2.");
        assert_eq!(e.pos, 2);
        assert_eq!(e.message, "expected a digit after '.'");
        assert_eq!(error("3.+1").pos, 2);
    }

    #[test]
    fn two_dots_are_an_error() {
        // `1.2` is read, then the second dot is a mistake.
        let e = error("1.2.3");
        assert_eq!(e.pos, 4);
        assert_eq!(e.message, "a number can have only one '.'");
    }

    #[test]
    fn positions_count_letters_not_bytes() {
        // 'é' takes 2 bytes, but it is one character for a human.
        assert_eq!(error("é + 1").pos, 1);
        assert_eq!(error("1 + é").pos, 5);
    }

    #[test]
    fn numbers_print_friendly() {
        assert_eq!(format_number(7.0), "7");
        assert_eq!(format_number(-3.0), "-3");
        assert_eq!(format_number(2.5), "2.5");
        assert_eq!(format_number(0.1 + 0.2), "0.30000000000000004");
    }
}
