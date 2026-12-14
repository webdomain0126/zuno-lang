//! Part 2 of Zuno: the parser.
//!
//! The parser takes the flat list of tokens from the lexer and builds a
//! tree, so the calculation happens in the right order:
//!
//! ```text
//! 1 + 2 * 3   →      +
//!                   / \
//!                  1   *
//!                     / \
//!                    2   3
//! ```
//!
//! The deeper a part is in the tree, the earlier it happens.
//!
//! Rules (from weakest to strongest):
//! 1. `+` and `-` between two values
//! 2. `*` and `/` (stronger, so they happen first)
//! 3. a minus in front of a value: `-5`
//! 4. a number, or brackets `( ... )` (strongest)
//!
//! Operators of the same strength go left to right: `10 - 3 - 2` is
//! `(10 - 3) - 2`.

use std::fmt;

use crate::lexer::{Token, TokenKind};
use crate::number::{self, Number};

/// The four calculations between two values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
}

impl fmt::Display for BinaryOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let symbol = match self {
            BinaryOp::Add => "+",
            BinaryOp::Subtract => "-",
            BinaryOp::Multiply => "*",
            BinaryOp::Divide => "/",
        };
        write!(f, "{symbol}")
    }
}

/// One part of the tree (an "expression": something that has a value).
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// A plain number: `7`
    Number(Number),
    /// A minus in front of something: `-5`, `-(1 + 2)`
    Negate(Box<Expr>),
    /// Two parts joined by an operator: `1 + 2`.
    /// `pos` is where the operator is, so later errors (like dividing
    /// by zero) can point to it.
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
        pos: usize,
    },
}

/// Shows the tree with brackets, so the order is easy to see:
/// `1 + 2 * 3` is shown as `(1 + (2 * 3))`.
impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Number(n) => write!(f, "{}", number::format(n)),
            Expr::Negate(inner) => write!(f, "(-{inner})"),
            Expr::Binary {
                op, left, right, ..
            } => write!(f, "({left} {op} {right})"),
        }
    }
}

/// A mistake in the order of the tokens, with the position where it was found.
#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    /// Position counting from 1.
    pub pos: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error at {}: {}", self.pos, self.message)
    }
}

/// How deep brackets and minus signs may go, so a line like
/// `((((((...` cannot crash Zuno by using up all its memory.
const MAX_DEPTH: usize = 200;

/// How many tokens one line may have. Every operator makes the tree one
/// level deeper, and a tree that is too deep would crash Zuno while
/// calculating, so very long lines get a clear error instead.
pub const MAX_TOKENS: usize = 10_000;

/// Builds the tree for one line of tokens, or explains the first mistake.
pub fn parse(tokens: &[Token]) -> Result<Expr, ParseError> {
    if let Some(token) = tokens.get(MAX_TOKENS) {
        return Err(ParseError {
            pos: token.pos,
            message: format!("this line is too long: more than {MAX_TOKENS} numbers and symbols"),
        });
    }
    let mut parser = Parser {
        tokens,
        next: 0,
        depth: 0,
    };
    let expr = parser.expression()?;

    // Everything must be used. Anything left over is a mistake.
    if let Some(token) = parser.peek() {
        let message = match token.kind {
            TokenKind::RightParen => "unexpected ')'".to_string(),
            _ => format!("expected an operator (+ - * /), found '{}'", token.kind),
        };
        return Err(ParseError {
            pos: token.pos,
            message,
        });
    }
    Ok(expr)
}

/// Walks through the tokens from left to right.
struct Parser<'a> {
    tokens: &'a [Token],
    /// Index of the next token to look at.
    next: usize,
    /// How deep we are inside brackets and minus signs right now.
    depth: usize,
}

impl Parser<'_> {
    /// The next token, without moving past it.
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.next)
    }

    /// The token we just moved past.
    fn previous(&self) -> Option<&Token> {
        self.next.checked_sub(1).and_then(|i| self.tokens.get(i))
    }

    /// Moves past the next token and returns it.
    fn advance(&mut self) -> Option<&Token> {
        let token = self.tokens.get(self.next);
        if token.is_some() {
            self.next += 1;
        }
        token
    }

    /// Rule 1 (weakest): `+` and `-`, left to right.
    fn expression(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.term()?;
        while let Some(token) = self.peek() {
            let op = match token.kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Subtract,
                _ => break,
            };
            let pos = token.pos;
            self.advance();
            let right = self.term()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        Ok(left)
    }

    /// Rule 2: `*` and `/`, left to right. Stronger than `+` and `-`,
    /// because `expression` asks `term` first.
    fn term(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.unary()?;
        while let Some(token) = self.peek() {
            let op = match token.kind {
                TokenKind::Star => BinaryOp::Multiply,
                TokenKind::Slash => BinaryOp::Divide,
                _ => break,
            };
            let pos = token.pos;
            self.advance();
            let right = self.unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        Ok(left)
    }

    /// Rule 3: a minus in front of a value: `-5`, `--5`, `-(1 + 2)`.
    fn unary(&mut self) -> Result<Expr, ParseError> {
        if let Some(token) = self.peek()
            && token.kind == TokenKind::Minus
        {
            let pos = token.pos;
            self.advance();
            self.enter(pos)?;
            let inner = self.unary();
            self.depth -= 1;
            return Ok(Expr::Negate(Box::new(inner?)));
        }
        self.primary()
    }

    /// Rule 4 (strongest): a number, or `( expression )`.
    fn primary(&mut self) -> Result<Expr, ParseError> {
        let Some(token) = self.peek().cloned() else {
            // The line ended where a number was needed.
            return Err(match self.previous() {
                Some(prev) => ParseError {
                    pos: prev.pos,
                    message: format!("expected a number after '{}'", prev.kind),
                },
                None => ParseError {
                    pos: 1,
                    message: "expected a number".to_string(),
                },
            });
        };

        match token.kind {
            TokenKind::Number(value) => {
                self.advance();
                Ok(Expr::Number(value))
            }
            TokenKind::LeftParen => {
                self.advance();
                self.enter(token.pos)?;
                let inner = self.expression();
                self.depth -= 1;
                let inner = inner?;
                match self.peek() {
                    Some(t) if t.kind == TokenKind::RightParen => {
                        self.advance();
                        Ok(inner)
                    }
                    Some(t) => Err(ParseError {
                        pos: t.pos,
                        message: format!("expected an operator or ')', found '{}'", t.kind),
                    }),
                    None => Err(ParseError {
                        pos: token.pos,
                        message: "this '(' is never closed".to_string(),
                    }),
                }
            }
            TokenKind::RightParen if self.previous().is_none() => Err(ParseError {
                pos: token.pos,
                message: "unexpected ')'".to_string(),
            }),
            _ => Err(ParseError {
                pos: token.pos,
                message: format!("expected a number, found '{}'", token.kind),
            }),
        }
    }

    /// Goes one level deeper (into brackets or a minus), or stops with a
    /// clear error if the line is too deep.
    fn enter(&mut self, pos: usize) -> Result<(), ParseError> {
        if self.depth >= MAX_DEPTH {
            return Err(ParseError {
                pos,
                message: format!(
                    "too deep: more than {MAX_DEPTH} brackets or minus signs inside each other"
                ),
            });
        }
        self.depth += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;

    /// Parses a line and shows the tree with brackets.
    fn tree(text: &str) -> String {
        parse(&tokenize(text).unwrap()).unwrap().to_string()
    }

    fn error(text: &str) -> ParseError {
        parse(&tokenize(text).unwrap()).unwrap_err()
    }

    #[test]
    fn a_single_number() {
        assert_eq!(tree("7"), "7");
        assert_eq!(tree("2.5"), "2.5");
    }

    #[test]
    fn rule_1_star_and_slash_are_stronger() {
        assert_eq!(tree("1 + 2 * 3"), "(1 + (2 * 3))");
        assert_eq!(tree("2 * 3 + 1"), "((2 * 3) + 1)");
        assert_eq!(tree("8 - 2 * 3"), "(8 - (2 * 3))");
        assert_eq!(tree("1 + 6 / 2"), "(1 + (6 / 2))");
    }

    #[test]
    fn rule_2_same_strength_goes_left_to_right() {
        assert_eq!(tree("10 - 3 - 2"), "((10 - 3) - 2)");
        assert_eq!(tree("6 / 2 / 3"), "((6 / 2) / 3)");
        assert_eq!(tree("1 + 2 - 3 + 4"), "(((1 + 2) - 3) + 4)");
    }

    #[test]
    fn rule_3_brackets_change_the_order() {
        assert_eq!(tree("(1 + 2) * 3"), "((1 + 2) * 3)");
        assert_eq!(tree("2 * (3 + 4) * 5"), "((2 * (3 + 4)) * 5)");
        assert_eq!(tree("((7))"), "7");
    }

    #[test]
    fn minus_in_front_makes_a_negative() {
        assert_eq!(tree("-5"), "(-5)");
        assert_eq!(tree("-5 + 2"), "((-5) + 2)");
        assert_eq!(tree("--5"), "(-(-5))");
        assert_eq!(tree("-(1 + 2)"), "(-(1 + 2))");
        assert_eq!(tree("3 * -2"), "(3 * (-2))");
        assert_eq!(tree("1 - -1"), "(1 - (-1))");
    }

    #[test]
    fn the_operator_position_is_kept() {
        let expr = parse(&tokenize("8 / 0").unwrap()).unwrap();
        let Expr::Binary { op, pos, .. } = expr else {
            panic!("expected a binary expression");
        };
        assert_eq!(op, BinaryOp::Divide);
        assert_eq!(pos, 3);
    }

    #[test]
    fn missing_number_at_the_end() {
        let e = error("2 +");
        assert_eq!(e.to_string(), "error at 3: expected a number after '+'");
        assert_eq!(error("5 *").message, "expected a number after '*'");
        assert_eq!(error("-").message, "expected a number after '-'");
        assert_eq!(error("(").message, "expected a number after '('");
    }

    #[test]
    fn an_operator_where_a_number_should_be() {
        let e = error("1 + * 2");
        assert_eq!(e.pos, 5);
        assert_eq!(e.message, "expected a number, found '*'");
        assert_eq!(error("* 2").message, "expected a number, found '*'");
    }

    #[test]
    fn a_bracket_that_is_never_closed() {
        let e = error("(1 + 2");
        assert_eq!(e.to_string(), "error at 1: this '(' is never closed");
        assert_eq!(error("2 * (3 + (4)").pos, 5);
    }

    #[test]
    fn a_closing_bracket_without_an_opening_one() {
        assert_eq!(error("1 + 2)").to_string(), "error at 6: unexpected ')'");
        assert_eq!(error(")").to_string(), "error at 1: unexpected ')'");
    }

    #[test]
    fn empty_brackets() {
        let e = error("()");
        assert_eq!(e.pos, 2);
        assert_eq!(e.message, "expected a number, found ')'");
    }

    #[test]
    fn two_numbers_in_a_row() {
        let e = error("1 2");
        assert_eq!(e.pos, 3);
        assert_eq!(e.message, "expected an operator (+ - * /), found '2'");
        assert_eq!(
            error("(1 2)").message,
            "expected an operator or ')', found '2'"
        );
    }

    #[test]
    fn very_deep_lines_give_an_error_not_a_crash() {
        let deep = format!("{}1{}", "(".repeat(300), ")".repeat(300));
        assert!(error(&deep).message.starts_with("too deep"));
        let minuses = format!("{}1", "-".repeat(300));
        assert!(error(&minuses).message.starts_with("too deep"));
        // A normal amount is fine.
        let ok = format!("{}1{}", "(".repeat(50), ")".repeat(50));
        assert_eq!(tree(&ok), "1");
    }

    #[test]
    fn very_long_lines_give_an_error_not_a_crash() {
        // 5,001 numbers and 5,000 pluses = 10,001 tokens: one too many.
        let too_long = vec!["1"; 5001].join("+");
        let e = error(&too_long);
        assert!(e.message.starts_with("this line is too long"));

        // Exactly the limit is fine.
        let ok = format!("{}+1", vec!["1"; 4999].join("+")); // 9,999 tokens
        assert!(parse(&tokenize(&ok).unwrap()).is_ok());
    }
}
