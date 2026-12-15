//! Part 2 of Zuno: the parser.
//!
//! The parser takes the tokens from the lexer and builds a list of
//! instructions ("statements"), one per line:
//!
//! ```text
//! let price = 120        → Let     { name: price, fixed }
//! var total = 0          → Let     { name: total, can change }
//! total = total + price  → Assign  { name: total, value: (total + price) }
//! print(total)           → Print   { value: total }
//! ```
//!
//! Each value is a tree, so the calculation happens in the right order:
//! `1 + 2 * 3` is `(1 + (2 * 3))`. The deeper a part is in the tree, the
//! earlier it happens.
//!
//! Rules for values, from weakest to strongest:
//! 1. `+` and `-` between two values
//! 2. `*` and `/` (stronger, so they happen first)
//! 3. a minus in front of a value: `-5`
//! 4. a number, a name, or brackets `( ... )` (strongest)
//!
//! Operators of the same strength go left to right: `10 - 3 - 2` is
//! `(10 - 3) - 2`.

use std::fmt;

use crate::error::{Pos, ZunoError};
use crate::lexer::{KEYWORDS, Token, TokenKind};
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

/// One part of a value's tree (an "expression": something that has a value).
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// A plain number: `7`
    Number(Number),
    /// The value stored in a variable: `price`
    Variable { name: String, pos: Pos },
    /// A minus in front of something: `-5`, `-(1 + 2)`
    Negate(Box<Expr>),
    /// Two parts joined by an operator: `1 + 2`.
    /// `pos` is where the operator is, so later errors (like dividing
    /// by zero) can point to it.
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
        pos: Pos,
    },
}

/// Shows the tree with brackets, so the order is easy to see:
/// `1 + 2 * 3` is shown as `(1 + (2 * 3))`.
impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Number(n) => write!(f, "{}", number::format(n)),
            Expr::Variable { name, .. } => write!(f, "{name}"),
            Expr::Negate(inner) => write!(f, "(-{inner})"),
            Expr::Binary {
                op, left, right, ..
            } => write!(f, "({left} {op} {right})"),
        }
    }
}

/// One instruction (a "statement"). Zuno runs them from top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// `let name = value` (fixed) or `var name = value` (can change).
    /// `pos` is where the name is.
    Let {
        name: String,
        can_change: bool,
        value: Expr,
        pos: Pos,
    },
    /// `name = value`: changes a variable made with `var`.
    Assign { name: String, value: Expr, pos: Pos },
    /// `print(value)`: shows a value.
    Print { value: Expr },
    /// Just a value, like `price * 3`. The `zuno>` prompt shows it.
    Value { value: Expr },
}

/// Shows an instruction the way it would be written.
impl fmt::Display for Stmt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stmt::Let {
                name,
                can_change,
                value,
                ..
            } => {
                let word = if *can_change { "var" } else { "let" };
                write!(f, "{word} {name} = {value}")
            }
            Stmt::Assign { name, value, .. } => write!(f, "{name} = {value}"),
            Stmt::Print { value } => write!(f, "print({value})"),
            Stmt::Value { value } => write!(f, "{value}"),
        }
    }
}

/// How deep brackets and minus signs may go, so a line like
/// `((((((...` cannot crash Zuno by using up all its memory.
const MAX_DEPTH: usize = 200;

/// How many tokens one line may have. Every operator makes the tree one
/// level deeper, and a tree that is too deep would crash Zuno while
/// calculating, so very long lines get a clear error instead.
pub const MAX_TOKENS: usize = 10_000;

/// Builds the list of instructions for some code, or explains the first
/// mistake.
pub fn parse(tokens: &[Token]) -> Result<Vec<Stmt>, ZunoError> {
    check_line_lengths(tokens)?;
    let mut parser = Parser {
        tokens,
        next: 0,
        depth: 0,
    };
    let mut program = Vec::new();

    loop {
        // Empty lines are fine: skip them.
        while parser.at(&TokenKind::Newline) {
            parser.next += 1;
        }
        if parser.next >= tokens.len() {
            break;
        }
        program.push(parser.statement()?);
        parser.end_of_statement()?;
    }
    Ok(program)
}

/// Stops lines with more than `MAX_TOKENS` tokens before parsing them.
fn check_line_lengths(tokens: &[Token]) -> Result<(), ZunoError> {
    let mut on_this_line = 0;
    for token in tokens {
        if token.kind == TokenKind::Newline {
            on_this_line = 0;
            continue;
        }
        on_this_line += 1;
        if on_this_line > MAX_TOKENS {
            return Err(ZunoError::new(
                token.pos,
                format!("this line is too long: more than {MAX_TOKENS} numbers, names and symbols"),
            ));
        }
    }
    Ok(())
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
    /// The next token on this line, without moving past it.
    /// The end of the line counts as "nothing left".
    fn peek(&self) -> Option<&Token> {
        self.tokens
            .get(self.next)
            .filter(|t| t.kind != TokenKind::Newline)
    }

    /// Is the next token (even a new line) of this kind?
    fn at(&self, kind: &TokenKind) -> bool {
        self.tokens.get(self.next).is_some_and(|t| &t.kind == kind)
    }

    /// The token we just moved past.
    fn previous(&self) -> Option<&Token> {
        self.next.checked_sub(1).and_then(|i| self.tokens.get(i))
    }

    /// Moves past the next token.
    fn advance(&mut self) {
        if self.next < self.tokens.len() {
            self.next += 1;
        }
    }

    /// Where the error goes when the line ended too early: just after the
    /// last token we read.
    fn end_pos(&self) -> Pos {
        self.previous()
            .map(|t| t.pos)
            .unwrap_or_else(|| Pos::new(1, 1))
    }

    // ---- instructions ----

    /// One instruction: `let`, `var`, `print`, `name = value`, or a value.
    fn statement(&mut self) -> Result<Stmt, ZunoError> {
        let token = self.peek().cloned().expect("parse() skips empty lines");
        match &token.kind {
            TokenKind::Let | TokenKind::Var => {
                self.advance();
                let can_change = token.kind == TokenKind::Var;
                let (name, pos) = self.name_after(&token.kind)?;
                self.expect_equals(&name)?;
                let value = self.value_after("=")?;
                Ok(Stmt::Let {
                    name,
                    can_change,
                    value,
                    pos,
                })
            }
            TokenKind::Print => {
                self.advance();
                match self.peek() {
                    Some(t) if t.kind == TokenKind::LeftParen => {}
                    Some(t) => {
                        return Err(ZunoError::new(
                            t.pos,
                            format!("expected '(' after print, like: print({})", t.kind),
                        ));
                    }
                    None => {
                        return Err(ZunoError::new(
                            token.pos,
                            "expected '(' after print, like: print(total)",
                        ));
                    }
                }
                let value = self.bracketed()?;
                Ok(Stmt::Print { value })
            }
            TokenKind::Name(name)
                if self
                    .tokens
                    .get(self.next + 1)
                    .is_some_and(|t| t.kind == TokenKind::Equals) =>
            {
                let name = name.clone();
                self.advance(); // the name
                self.advance(); // the `=`
                let value = self.value_after("=")?;
                Ok(Stmt::Assign {
                    name,
                    value,
                    pos: token.pos,
                })
            }
            _ => Ok(Stmt::Value {
                value: self.expression()?,
            }),
        }
    }

    /// The name after `let` or `var`.
    fn name_after(&mut self, word: &TokenKind) -> Result<(String, Pos), ZunoError> {
        match self.peek().cloned() {
            Some(Token {
                kind: TokenKind::Name(name),
                pos,
            }) => {
                self.advance();
                Ok((name, pos))
            }
            Some(t) if KEYWORDS.contains(&t.kind.to_string().as_str()) => Err(ZunoError::new(
                t.pos,
                format!(
                    "'{}' is a special word in Zuno and cannot be a name",
                    t.kind
                ),
            )),
            Some(t) => Err(ZunoError::new(
                t.pos,
                format!("expected a name after '{word}', found '{}'", t.kind),
            )),
            None => Err(ZunoError::new(
                self.end_pos(),
                format!("expected a name after '{word}', like: {word} price = 120"),
            )),
        }
    }

    /// The `=` after a new variable's name.
    fn expect_equals(&mut self, name: &str) -> Result<(), ZunoError> {
        match self.peek() {
            Some(t) if t.kind == TokenKind::Equals => {
                self.advance();
                Ok(())
            }
            Some(t) => Err(ZunoError::new(
                t.pos,
                format!("expected '=' after '{name}', found '{}'", t.kind),
            )),
            None => Err(ZunoError::new(
                self.end_pos(),
                format!("expected '=' after '{name}', like: {name} = 120"),
            )),
        }
    }

    /// The value after `=`; the line must not end before it.
    fn value_after(&mut self, symbol: &str) -> Result<Expr, ZunoError> {
        if self.peek().is_none() {
            return Err(ZunoError::new(
                self.end_pos(),
                format!("expected a value after '{symbol}'"),
            ));
        }
        self.expression()
    }

    /// After an instruction, the line must end.
    fn end_of_statement(&mut self) -> Result<(), ZunoError> {
        let Some(token) = self.peek() else {
            return Ok(()); // a new line, or the end of the code
        };
        let message = match &token.kind {
            TokenKind::RightParen => "unexpected ')'".to_string(),
            TokenKind::Equals => "'=' can only come after a name, like: total = 5".to_string(),
            _ => format!(
                "expected an operator (+ - * /) or a new line, found '{}'",
                token.kind
            ),
        };
        Err(ZunoError::new(token.pos, message))
    }

    // ---- values ----

    /// Rule 1 (weakest): `+` and `-`, left to right.
    fn expression(&mut self) -> Result<Expr, ZunoError> {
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
    fn term(&mut self) -> Result<Expr, ZunoError> {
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
    fn unary(&mut self) -> Result<Expr, ZunoError> {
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

    /// Rule 4 (strongest): a number, a name, or `( expression )`.
    fn primary(&mut self) -> Result<Expr, ZunoError> {
        let Some(token) = self.peek().cloned() else {
            // The line ended where a value was needed.
            return Err(match self.previous() {
                Some(prev) if prev.kind != TokenKind::Newline => ZunoError::new(
                    prev.pos,
                    format!("expected a number or a name after '{}'", prev.kind),
                ),
                _ => ZunoError::new(self.end_pos(), "expected a number or a name"),
            });
        };

        match token.kind {
            TokenKind::Number(value) => {
                self.advance();
                Ok(Expr::Number(value))
            }
            TokenKind::Name(name) => {
                self.advance();
                Ok(Expr::Variable {
                    name,
                    pos: token.pos,
                })
            }
            TokenKind::LeftParen => self.bracketed(),
            TokenKind::RightParen
                if self.previous().is_none_or(|t| t.kind == TokenKind::Newline) =>
            {
                Err(ZunoError::new(token.pos, "unexpected ')'"))
            }
            TokenKind::Let | TokenKind::Var | TokenKind::Print => Err(ZunoError::new(
                token.pos,
                format!(
                    "'{}' must start its own line, and cannot be used inside a value",
                    token.kind
                ),
            )),
            _ => Err(ZunoError::new(
                token.pos,
                format!("expected a number or a name, found '{}'", token.kind),
            )),
        }
    }

    /// `( expression )`: the next token must be `(`.
    fn bracketed(&mut self) -> Result<Expr, ZunoError> {
        let open = self.peek().cloned().expect("callers check for '('");
        self.advance();
        self.enter(open.pos)?;
        let inner = self.expression();
        self.depth -= 1;
        let inner = inner?;
        match self.peek() {
            Some(t) if t.kind == TokenKind::RightParen => {
                self.advance();
                Ok(inner)
            }
            Some(t) => Err(ZunoError::new(
                t.pos,
                format!("expected an operator or ')', found '{}'", t.kind),
            )),
            None => Err(ZunoError::new(open.pos, "this '(' is never closed")),
        }
    }

    /// Goes one level deeper (into brackets or a minus), or stops with a
    /// clear error if the line is too deep.
    fn enter(&mut self, pos: Pos) -> Result<(), ZunoError> {
        if self.depth >= MAX_DEPTH {
            return Err(ZunoError::new(
                pos,
                format!(
                    "too deep: more than {MAX_DEPTH} brackets or minus signs inside each other"
                ),
            ));
        }
        self.depth += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;

    /// Parses code and shows each instruction, one per line.
    fn show(text: &str) -> String {
        parse(&tokenize(text).unwrap())
            .unwrap()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn error(text: &str) -> ZunoError {
        parse(&tokenize(text).unwrap()).unwrap_err()
    }

    // ---- V1: the order rules ----

    #[test]
    fn a_single_number() {
        assert_eq!(show("7"), "7");
        assert_eq!(show("2.5"), "2.5");
    }

    #[test]
    fn rule_1_star_and_slash_are_stronger() {
        assert_eq!(show("1 + 2 * 3"), "(1 + (2 * 3))");
        assert_eq!(show("2 * 3 + 1"), "((2 * 3) + 1)");
        assert_eq!(show("8 - 2 * 3"), "(8 - (2 * 3))");
    }

    #[test]
    fn rule_2_same_strength_goes_left_to_right() {
        assert_eq!(show("10 - 3 - 2"), "((10 - 3) - 2)");
        assert_eq!(show("6 / 2 / 3"), "((6 / 2) / 3)");
    }

    #[test]
    fn rule_3_brackets_change_the_order() {
        assert_eq!(show("(1 + 2) * 3"), "((1 + 2) * 3)");
        assert_eq!(show("((7))"), "7");
    }

    #[test]
    fn minus_in_front_makes_a_negative() {
        assert_eq!(show("-5 + 2"), "((-5) + 2)");
        assert_eq!(show("--5"), "(-(-5))");
        assert_eq!(show("3 * -2"), "(3 * (-2))");
    }

    #[test]
    fn value_mistakes() {
        assert_eq!(
            error("2 +").short(),
            "error at 3: expected a number or a name after '+'"
        );
        assert_eq!(
            error("1 + * 2").message,
            "expected a number or a name, found '*'"
        );
        assert_eq!(
            error("(1 + 2").short(),
            "error at 1: this '(' is never closed"
        );
        assert_eq!(error("1 + 2)").short(), "error at 6: unexpected ')'");
        assert_eq!(error(")").short(), "error at 1: unexpected ')'");
        assert_eq!(
            error("1 2").message,
            "expected an operator (+ - * /) or a new line, found '2'"
        );
    }

    // ---- V2: instructions ----

    #[test]
    fn let_and_var() {
        assert_eq!(show("let tax = 0.15"), "let tax = 0.15");
        assert_eq!(show("var total = 1 + 2"), "var total = (1 + 2)");
        let program = parse(&tokenize("let tax = 1").unwrap()).unwrap();
        let Stmt::Let {
            can_change, pos, ..
        } = &program[0]
        else {
            panic!("expected a let");
        };
        assert!(!can_change);
        assert_eq!(*pos, Pos::new(1, 5));
    }

    #[test]
    fn changing_a_variable() {
        assert_eq!(show("total = total + 100"), "total = (total + 100)");
    }

    #[test]
    fn print_and_names_in_values() {
        assert_eq!(
            show("print(total * (1 + tax))"),
            "print((total * (1 + tax)))"
        );
        assert_eq!(show("price * 3"), "(price * 3)");
    }

    #[test]
    fn one_instruction_per_line() {
        let code = "let price = 120\n\n// a comment line\nvar total = 0\ntotal = total + price\nprint(total)\n";
        assert_eq!(
            show(code),
            "let price = 120\nvar total = 0\ntotal = (total + price)\nprint(total)"
        );
    }

    #[test]
    fn two_instructions_on_one_line_is_a_mistake() {
        let e = error("let a = 1 print(a)");
        assert_eq!(e.pos.col, 11);
        assert!(e.message.contains("or a new line, found 'print'"));
    }

    #[test]
    fn let_mistakes() {
        assert_eq!(
            error("let = 5").message,
            "expected a name after 'let', found '='"
        );
        assert_eq!(
            error("let").message,
            "expected a name after 'let', like: let price = 120"
        );
        assert_eq!(
            error("var print = 5").message,
            "'print' is a special word in Zuno and cannot be a name"
        );
        assert_eq!(
            error("let price 120").message,
            "expected '=' after 'price', found '120'"
        );
        assert_eq!(error("let price =").message, "expected a value after '='");
        assert_eq!(error("total =").message, "expected a value after '='");
    }

    #[test]
    fn print_mistakes() {
        assert_eq!(
            error("print total").message,
            "expected '(' after print, like: print(total)"
        );
        assert_eq!(
            error("print").message,
            "expected '(' after print, like: print(total)"
        );
        assert_eq!(error("print(1").message, "this '(' is never closed");
        assert_eq!(
            error("print(let)").message,
            "'let' must start its own line, and cannot be used inside a value"
        );
    }

    #[test]
    fn print_owns_only_its_brackets() {
        assert_eq!(show("print((1 + 2) * 3)"), "print(((1 + 2) * 3))");
        let e = error("print(1) + 2");
        assert_eq!(e.pos.col, 10);
        assert!(e.message.contains("or a new line, found '+'"));
    }

    #[test]
    fn equals_in_the_wrong_place() {
        assert_eq!(
            error("1 = 2").message,
            "'=' can only come after a name, like: total = 5"
        );
    }

    #[test]
    fn a_line_ending_inside_brackets() {
        let e = error("print(1 +\n2)");
        assert_eq!(e.pos, Pos::new(1, 9));
        assert_eq!(e.message, "expected a number or a name after '+'");
    }

    #[test]
    fn errors_have_the_right_line() {
        let e = error("let a = 1\nlet b = (2\nprint(b)");
        assert_eq!(e.pos, Pos::new(2, 9));
        assert_eq!(e.message, "this '(' is never closed");
    }

    #[test]
    fn very_deep_lines_give_an_error_not_a_crash() {
        let deep = format!("{}1{}", "(".repeat(300), ")".repeat(300));
        assert!(error(&deep).message.starts_with("too deep"));
        let ok = format!("{}1{}", "(".repeat(50), ")".repeat(50));
        assert_eq!(show(&ok), "1");
    }

    #[test]
    fn very_long_lines_give_an_error_not_a_crash() {
        let too_long = vec!["1"; 5001].join("+"); // 10,001 tokens
        assert!(
            error(&too_long)
                .message
                .starts_with("this line is too long")
        );
        let ok = vec!["1"; 5000].join("+"); // 9,999 tokens
        assert!(parse(&tokenize(&ok).unwrap()).is_ok());
        // The limit is per line: many short lines are fine.
        let many_lines = vec!["1 + 1"; 5000].join("\n");
        assert!(parse(&tokenize(&many_lines).unwrap()).is_ok());
    }
}
