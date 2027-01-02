//! Part 2 of Zuno: the parser.
//!
//! The parser takes the tokens from the lexer and builds a list of
//! instructions ("statements"):
//!
//! ```text
//! let price = 120              → Let     { name: price, fixed }
//! var total = 0                → Let     { name: total, can change }
//! total = total + price        → Assign  { name: total, value: (total + price) }
//! print(total)                 → Print   { value: total }
//! if total > 100 { ... }       → If      { condition, then, else }
//! while total < 500 { ... }    → While   { condition, body }
//! for i in 1..5 { ... }        → For     { name: i, from 1 to 5, body }
//! for p in prices { ... }      → ForEach { name: p, list: prices, body }
//! cart[1] = 100                → SetItem { name: cart, item: 1, value: 100 }
//! fn tax(price) { ... }        → Fn      { name: tax, parameters, body }
//! return price * 0.15          → Return  { value }
//! ```
//!
//! Each value is a tree, so it is calculated in the right order. Rules for
//! values, from weakest to strongest:
//!
//! 1. `or`
//! 2. `and`
//! 3. `not` in front of a value
//! 4. comparisons: `==` `!=` `<` `<=` `>` `>=`
//! 5. `+` and `-`
//! 6. `*` and `/`
//! 7. a minus in front of a value: `-5`
//! 8. a number, `true` / `false`, text, a name, a call `f(1, 2)`, a list
//!    `[1, 2]`, or `( ... )`; any of them can be followed by `[item]`
//!
//! Operators of the same strength go left to right: `10 - 3 - 2` is
//! `(10 - 3) - 2`.

use std::fmt;
use std::rc::Rc;

use crate::error::{Pos, ZunoError};
use crate::hints;
use crate::lexer::{KEYWORDS, Token, TokenKind, quoted};
use crate::number::{self, Number};

/// Calculations and comparisons between two values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl fmt::Display for BinaryOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let symbol = match self {
            BinaryOp::Add => "+",
            BinaryOp::Subtract => "-",
            BinaryOp::Multiply => "*",
            BinaryOp::Divide => "/",
            BinaryOp::Equal => "==",
            BinaryOp::NotEqual => "!=",
            BinaryOp::Less => "<",
            BinaryOp::LessEqual => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterEqual => ">=",
        };
        write!(f, "{symbol}")
    }
}

/// `and` / `or`: they only look at the right side when they need to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LogicOp {
    And,
    Or,
}

impl fmt::Display for LogicOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LogicOp::And => write!(f, "and"),
            LogicOp::Or => write!(f, "or"),
        }
    }
}

/// One part of a value's tree (an "expression": something that has a value).
/// Every part remembers where it is, so errors can point to it.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// A plain number: `7`
    Number { value: Number, pos: Pos },
    /// `true` or `false`
    Bool { value: bool, pos: Pos },
    /// Text: `"Hello"`
    Text { value: String, pos: Pos },
    /// The value stored in a variable: `price`
    Variable { name: String, pos: Pos },
    /// A minus in front of something: `-5`, `-(1 + 2)`
    Negate { inner: Box<Expr>, pos: Pos },
    /// `not` in front of something: `not done`
    Not { inner: Box<Expr>, pos: Pos },
    /// Two parts joined by an operator: `1 + 2`, `total > 100`.
    /// `pos` is where the operator is.
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
        pos: Pos,
    },
    /// `a and b`, `a or b`. `pos` is where the word is.
    Logic {
        op: LogicOp,
        left: Box<Expr>,
        right: Box<Expr>,
        pos: Pos,
    },
    /// Calling a function: `tax(200)`. `pos` is where the name is.
    Call {
        name: String,
        args: Vec<Expr>,
        pos: Pos,
    },
    /// A list: `[120, 250, 80]`. `pos` is where the `[` is.
    List { items: Vec<Expr>, pos: Pos },
    /// A map: `{"apple": 120, "pear": 80}`. `pos` is where the `{` is.
    Map {
        entries: Vec<(Expr, Expr)>,
        pos: Pos,
    },
    /// One item of a list or map: `prices[1]`, `prices["apple"]`. `pos`
    /// is where the `[` is.
    Item {
        list: Box<Expr>,
        index: Box<Expr>,
        pos: Pos,
    },
}

impl Expr {
    /// Where this value starts in the code (its first token).
    pub fn start(&self) -> Pos {
        match self {
            Expr::Number { pos, .. }
            | Expr::Bool { pos, .. }
            | Expr::Text { pos, .. }
            | Expr::Variable { pos, .. }
            | Expr::Negate { pos, .. }
            | Expr::Not { pos, .. }
            | Expr::Call { pos, .. }
            | Expr::List { pos, .. }
            | Expr::Map { pos, .. } => *pos,
            Expr::Binary { left, .. } | Expr::Logic { left, .. } => left.start(),
            Expr::Item { list, .. } => list.start(),
        }
    }
}

/// Shows the tree with brackets, so the order is easy to see:
/// `1 + 2 * 3` is shown as `(1 + (2 * 3))`.
impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Number { value, .. } => write!(f, "{}", number::format(value)),
            Expr::Bool { value, .. } => write!(f, "{value}"),
            Expr::Text { value, .. } => write!(f, "{}", quoted(value)),
            Expr::Variable { name, .. } => write!(f, "{name}"),
            Expr::Negate { inner, .. } => write!(f, "(-{inner})"),
            Expr::Not { inner, .. } => write!(f, "(not {inner})"),
            Expr::Binary {
                op, left, right, ..
            } => write!(f, "({left} {op} {right})"),
            Expr::Logic {
                op, left, right, ..
            } => write!(f, "({left} {op} {right})"),
            Expr::Call { name, args, .. } => {
                let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
                write!(f, "{name}({})", args.join(", "))
            }
            Expr::List { items, .. } => {
                let items: Vec<String> = items.iter().map(|i| i.to_string()).collect();
                write!(f, "[{}]", items.join(", "))
            }
            Expr::Map { entries, .. } => {
                let entries: Vec<String> =
                    entries.iter().map(|(k, v)| format!("{k}: {v}")).collect();
                write!(f, "{{{}}}", entries.join(", "))
            }
            Expr::Item { list, index, .. } => write!(f, "{list}[{index}]"),
        }
    }
}

/// A function made with `fn`.
#[derive(Debug, PartialEq)]
pub struct Function {
    pub name: String,
    /// The names of the values it needs, in order.
    pub params: Vec<String>,
    /// The type of each parameter, if one is written: `price: number`.
    pub param_types: Vec<Option<Type>>,
    /// What it gives back, if written: `-> number`.
    pub returns: Option<Type>,
    pub body: Vec<Stmt>,
    /// Where the function's name is.
    pub pos: Pos,
}

/// A type: the kind of value a name holds. Types are optional: they are
/// written only where a programmer wants Zuno to check.
/// `let price: number = 120`, `fn tax(price: number) -> number {`
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Number,
    Text,
    Bool,
    /// `list of number`
    List(Box<Type>),
    /// `map of number`: the values; the names are always text.
    Map(Box<Type>),
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Number => write!(f, "number"),
            Type::Text => write!(f, "text"),
            Type::Bool => write!(f, "bool"),
            Type::List(inner) => write!(f, "list of {inner}"),
            Type::Map(inner) => write!(f, "map of {inner}"),
        }
    }
}

/// `: number` after a name, when there is one.
fn typed(kind: &Option<Type>) -> String {
    kind.as_ref().map_or(String::new(), |t| format!(": {t}"))
}

/// One instruction (a "statement"). Zuno runs them from top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// `let name = value` (fixed) or `var name = value` (can change).
    /// `pos` is where the name is.
    Let {
        name: String,
        can_change: bool,
        /// The type, if written: `let price: number = 120`.
        kind: Option<Type>,
        value: Expr,
        pos: Pos,
    },
    /// `name = value`: changes a variable made with `var`.
    Assign { name: String, value: Expr, pos: Pos },
    /// `name[1] = value` (or `name[1][2] = value`): changes one item of a
    /// list made with `var`. `pos` is where the name is.
    SetItem {
        name: String,
        indexes: Vec<Expr>,
        value: Expr,
        pos: Pos,
    },
    /// `print(value)`: shows a value.
    Print { value: Expr },
    /// Just a value, like `price * 3`. The `zuno>` prompt shows it.
    Value { value: Expr },
    /// `if condition { ... } else { ... }`. An `else if` is an `If`
    /// alone inside the else part.
    If {
        condition: Expr,
        then: Vec<Stmt>,
        otherwise: Option<Vec<Stmt>>,
    },
    /// `while condition { ... }`: repeats while the condition is true.
    While { condition: Expr, body: Vec<Stmt> },
    /// `for name in start..end { ... }`: counts from start to end,
    /// both included. `pos` is where the name is.
    For {
        name: String,
        start: Expr,
        end: Expr,
        body: Vec<Stmt>,
        pos: Pos,
    },
    /// `for name in list { ... }`: runs once for each item of a list.
    /// `pos` is where the name is.
    ForEach {
        name: String,
        list: Expr,
        body: Vec<Stmt>,
        pos: Pos,
    },
    /// `fn name(a, b) { ... }`: creates a function.
    Fn(Rc<Function>),
    /// `return value`, or just `return`, inside a function.
    Return { value: Option<Expr>, pos: Pos },
    /// `use tools` or `use shop/tools`: the functions and `let` values of
    /// `tools.zn`. `path` holds the folder and file names, without `.zn`.
    Use { path: Vec<String>, pos: Pos },
}

/// Shows an instruction on one line, the way it would be written
/// (blocks are shown with `;` between their instructions).
impl fmt::Display for Stmt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn block(stmts: &[Stmt]) -> String {
            let inner: Vec<String> = stmts.iter().map(|s| s.to_string()).collect();
            if inner.is_empty() {
                "{ }".to_string()
            } else {
                format!("{{ {} }}", inner.join("; "))
            }
        }
        match self {
            Stmt::Let {
                name,
                can_change,
                kind,
                value,
                ..
            } => {
                let word = if *can_change { "var" } else { "let" };
                write!(f, "{word} {name}{} = {value}", typed(kind))
            }
            Stmt::Assign { name, value, .. } => write!(f, "{name} = {value}"),
            Stmt::SetItem {
                name,
                indexes,
                value,
                ..
            } => {
                write!(f, "{name}")?;
                for index in indexes {
                    write!(f, "[{index}]")?;
                }
                write!(f, " = {value}")
            }
            Stmt::Print { value } => write!(f, "print({value})"),
            Stmt::Value { value } => write!(f, "{value}"),
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                write!(f, "if {condition} {}", block(then))?;
                match otherwise.as_deref() {
                    None => Ok(()),
                    Some([inner @ Stmt::If { .. }]) => write!(f, " else {inner}"),
                    Some(stmts) => write!(f, " else {}", block(stmts)),
                }
            }
            Stmt::While { condition, body } => write!(f, "while {condition} {}", block(body)),
            Stmt::Use { path, .. } => write!(f, "use {}", path.join("/")),
            Stmt::For {
                name,
                start,
                end,
                body,
                ..
            } => write!(f, "for {name} in {start}..{end} {}", block(body)),
            Stmt::ForEach {
                name, list, body, ..
            } => write!(f, "for {name} in {list} {}", block(body)),
            Stmt::Fn(function) => {
                let params: Vec<String> = function
                    .params
                    .iter()
                    .zip(&function.param_types)
                    .map(|(name, kind)| format!("{name}{}", typed(kind)))
                    .collect();
                let returns = function
                    .returns
                    .as_ref()
                    .map_or(String::new(), |t| format!(" -> {t}"));
                write!(
                    f,
                    "fn {}({}){returns} {}",
                    function.name,
                    params.join(", "),
                    block(&function.body)
                )
            }
            Stmt::Return { value: None, .. } => write!(f, "return"),
            Stmt::Return {
                value: Some(value), ..
            } => write!(f, "return {value}"),
        }
    }
}

/// How deep brackets, minus signs and blocks may go inside each other, so
/// strange code like `((((((...` cannot crash Zuno.
const MAX_DEPTH: usize = 200;

/// How many tokens one instruction may have (an instruction can go over
/// several lines inside `( )` or `[ ]`). Every operator makes the tree one
/// level deeper, and a tree that is too deep would crash Zuno while
/// calculating, so very long instructions get a clear error instead.
pub const MAX_TOKENS: usize = 10_000;

/// Builds the list of instructions for some code, or explains the first
/// mistake.
pub fn parse(tokens: &[Token]) -> Result<Vec<Stmt>, ZunoError> {
    Ok(parse_lines(tokens)?
        .into_iter()
        .map(|(_, stmt)| stmt)
        .collect())
}

/// Like `parse`, with where each top-level instruction starts: a file used
/// with `use` may only have `fn`, `let` and `use`, and a mistake there
/// points at the instruction.
pub fn parse_lines(tokens: &[Token]) -> Result<Vec<(Pos, Stmt)>, ZunoError> {
    check_line_lengths(tokens)?;
    let mut parser = Parser {
        tokens,
        next: 0,
        depth: 0,
        blocks: 0,
        in_function: false,
    };
    let mut program = Vec::new();
    let mut other_code = false; // anything but `use` so far?

    loop {
        parser.skip_newlines();
        let Some(start) = tokens.get(parser.next) else {
            break;
        };
        let pos = start.pos;
        let stmt = parser.statement()?;
        parser.end_of_statement()?;
        match stmt {
            // `use` lines come first, so a reader sees at once what a
            // file needs.
            Stmt::Use { pos, .. } if other_code => {
                return Err(ZunoError::new(
                    pos,
                    "'use' must be at the top of the file, before other code",
                )
                .hint("move this line up, above the rest of the code"));
            }
            Stmt::Use { .. } => {}
            _ => other_code = true,
        }
        program.push((pos, stmt));
    }
    Ok(program)
}

/// Stops instructions with more than `MAX_TOKENS` tokens before parsing them.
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
                format!(
                    "too long: more than {MAX_TOKENS} numbers, names and symbols in one instruction"
                ),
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
    /// How deep we are inside brackets, minus signs and blocks right now.
    depth: usize,
    /// How many `{ }` blocks we are inside right now.
    blocks: usize,
    /// Are we inside a function (so `return` is allowed)?
    in_function: bool,
}

impl Parser<'_> {
    /// The next token on this line, without moving past it.
    /// The end of the line counts as "nothing left".
    fn peek(&self) -> Option<&Token> {
        self.tokens
            .get(self.next)
            .filter(|t| t.kind != TokenKind::Newline)
    }

    /// Is the next token on this line of this kind?
    fn peek_is(&self, kind: &TokenKind) -> bool {
        self.peek().is_some_and(|t| &t.kind == kind)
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

    fn skip_newlines(&mut self) {
        while self.at(&TokenKind::Newline) {
            self.next += 1;
        }
    }

    /// Where the error goes when the line ended too early: on the last
    /// token we read.
    fn end_pos(&self) -> Pos {
        self.previous()
            .map(|t| t.pos)
            .unwrap_or_else(|| Pos::new(1, 1))
    }

    // ---- instructions ----

    /// One instruction.
    fn statement(&mut self) -> Result<Stmt, ZunoError> {
        let token = self.peek().cloned().expect("callers skip empty lines");
        match &token.kind {
            TokenKind::Let | TokenKind::Var => {
                self.advance();
                let can_change = token.kind == TokenKind::Var;
                let (name, pos) = self.name_after(&token.kind)?;
                let kind = self.maybe_type()?;
                self.expect_equals(&name)?;
                let value = self.value_after("=")?;
                Ok(Stmt::Let {
                    name,
                    can_change,
                    kind,
                    value,
                    pos,
                })
            }
            TokenKind::Print => {
                self.advance();
                if !self.peek_is(&TokenKind::LeftParen) {
                    let pos = self.peek().map_or(token.pos, |t| t.pos);
                    // `print price` gives the example with its own name.
                    let example = match self.peek().map(|t| &t.kind) {
                        Some(TokenKind::Name(name)) => format!("print({name})"),
                        _ => "print(total)".to_string(),
                    };
                    return Err(ZunoError::new(
                        pos,
                        format!("expected '(' after print, like: {example}"),
                    ));
                }
                let value = self.bracketed()?;
                Ok(Stmt::Print { value })
            }
            TokenKind::If => self.if_statement(),
            TokenKind::While => {
                self.advance();
                let condition = self.value_after("while")?;
                let body = self.block()?;
                Ok(Stmt::While { condition, body })
            }
            TokenKind::For => self.for_statement(),
            TokenKind::Fn => self.function(),
            TokenKind::Use => self.use_statement(&token),
            TokenKind::Return => {
                if !self.in_function {
                    return Err(ZunoError::new(
                        token.pos,
                        "'return' can only be used inside a function",
                    ));
                }
                self.advance();
                let value = match self.peek() {
                    None => None,
                    Some(t) if t.kind == TokenKind::RightBrace => None,
                    Some(_) => Some(self.expression()?),
                };
                Ok(Stmt::Return {
                    value,
                    pos: token.pos,
                })
            }
            TokenKind::Else => Err(ZunoError::new(
                token.pos,
                "'else' must come right after the '}' of an if, like: } else {",
            )),
            TokenKind::RightBrace => Err(ZunoError::new(token.pos, "unexpected '}'")),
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
            _ => {
                if let Some(error) = self.other_language(&token) {
                    return Err(error);
                }
                let value = self.expression()?;
                if self.peek_is(&TokenKind::Equals)
                    && let Some((name, indexes, pos)) = item_target(&value)
                {
                    self.advance(); // the `=`
                    let new_value = self.value_after("=")?;
                    return Ok(Stmt::SetItem {
                        name,
                        indexes,
                        value: new_value,
                        pos,
                    });
                }
                Ok(Stmt::Value { value })
            }
        }
    }

    /// `if condition { ... }`, then maybe `else { ... }` or `else if ...`.
    fn if_statement(&mut self) -> Result<Stmt, ZunoError> {
        self.advance(); // `if`
        let condition = self.value_after("if")?;
        let then = self.block()?;

        // `} elif x > 2 {` from Python, `} elsif` from Ruby and Perl.
        if let Some(t) = self.peek()
            && let TokenKind::Name(word) = &t.kind
            && matches!(word.as_str(), "elif" | "elsif" | "elseif")
            && let Some((message, hint)) = hints::statement_word(word, None)
        {
            return Err(ZunoError::new(t.pos, message).hint(hint));
        }

        // `else` must be on the same line as the `}`.
        if !self.peek_is(&TokenKind::Else) {
            let mut look = self.next;
            while self
                .tokens
                .get(look)
                .is_some_and(|t| t.kind == TokenKind::Newline)
            {
                look += 1;
            }
            if let Some(t) = self.tokens.get(look)
                && t.kind == TokenKind::Else
                && look != self.next
            {
                return Err(ZunoError::new(
                    t.pos,
                    "'else' must be on the same line as the '}' before it, like: } else {",
                ));
            }
            return Ok(Stmt::If {
                condition,
                then,
                otherwise: None,
            });
        }

        let else_token = self.peek().cloned().expect("checked above");
        self.advance(); // `else`
        let otherwise = match self.peek() {
            Some(t) if t.kind == TokenKind::If => {
                let pos = t.pos;
                self.enter(pos)?;
                let inner = self.if_statement();
                self.depth -= 1;
                vec![inner?]
            }
            Some(t) if t.kind == TokenKind::LeftBrace => self.block()?,
            Some(t) => {
                return Err(ZunoError::new(
                    t.pos,
                    format!("expected '{{' or 'if' after 'else', found '{}'", t.kind),
                ));
            }
            None => {
                return Err(ZunoError::new(
                    else_token.pos,
                    "expected '{' or 'if' after 'else'",
                ));
            }
        };
        Ok(Stmt::If {
            condition,
            then,
            otherwise: Some(otherwise),
        })
    }

    /// `for i in 1..5 { ... }`
    fn for_statement(&mut self) -> Result<Stmt, ZunoError> {
        self.advance(); // `for`
        let (name, pos) = self.name_after(&TokenKind::For)?;
        match self.peek() {
            Some(t) if t.kind == TokenKind::In => self.advance(),
            Some(t) => {
                return Err(ZunoError::new(
                    t.pos,
                    format!("expected 'in' after '{name}', like: for {name} in 1..5"),
                ));
            }
            None => {
                return Err(ZunoError::new(
                    self.end_pos(),
                    format!("expected 'in' after '{name}', like: for {name} in 1..5"),
                ));
            }
        }
        let start = self.value_after("in")?;
        match self.peek() {
            Some(t) if t.kind == TokenKind::DotDot => self.advance(),
            // `for price in prices { ... }`: one round for each item.
            Some(t) if t.kind == TokenKind::LeftBrace => {
                let body = self.block()?;
                return Ok(Stmt::ForEach {
                    name,
                    list: start,
                    body,
                    pos,
                });
            }
            other => {
                let pos = other.map_or(self.end_pos(), |t| t.pos);
                return Err(ZunoError::new(
                    pos,
                    "expected '..' between the start and the end (like: 1..5), or a list (like: for p in prices)",
                ));
            }
        }
        let end = self.value_after("..")?;
        let body = self.block()?;
        Ok(Stmt::For {
            name,
            start,
            end,
            body,
            pos,
        })
    }

    /// `fn name(a, b) { ... }`
    fn function(&mut self) -> Result<Stmt, ZunoError> {
        let fn_token = self.peek().cloned().expect("callers check for fn");
        if self.blocks > 0 || self.in_function {
            return Err(ZunoError::new(
                fn_token.pos,
                "functions must be created at the top level, not inside a block",
            ));
        }
        self.advance(); // `fn`
        let (name, pos) = self.name_after(&TokenKind::Fn)?;

        // The parameters: `(a, b)`.
        let open = match self.peek() {
            Some(t) if t.kind == TokenKind::LeftParen => t.clone(),
            other => {
                let at = other.map_or(self.end_pos(), |t| t.pos);
                return Err(ZunoError::new(
                    at,
                    format!("expected '(' after '{name}', like: fn {name}(price) {{"),
                ));
            }
        };
        self.advance();
        let mut params: Vec<String> = Vec::new();
        let mut param_types = Vec::new();
        if self.peek_is(&TokenKind::RightParen) {
            self.advance();
        } else {
            loop {
                let (param, param_pos) = self.name_after(&TokenKind::LeftParen)?;
                if params.contains(&param) {
                    return Err(ZunoError::new(
                        param_pos,
                        format!("'{param}' is used twice"),
                    ));
                }
                params.push(param);
                param_types.push(self.maybe_type()?);
                match self.peek() {
                    Some(t) if t.kind == TokenKind::Comma => self.advance(),
                    Some(t) if t.kind == TokenKind::RightParen => {
                        self.advance();
                        break;
                    }
                    Some(t) => {
                        return Err(ZunoError::new(
                            t.pos,
                            format!("expected ',' or ')', found '{}'", t.kind),
                        ));
                    }
                    None => return Err(ZunoError::new(open.pos, "this '(' is never closed")),
                }
            }
        }

        // What it gives back: `-> number`.
        let returns = if self.peek_is(&TokenKind::Arrow) {
            self.advance();
            Some(self.type_after("->")?)
        } else {
            // `fn tax(p): number {` from TypeScript.
            if let Some(t) = self.peek().cloned()
                && t.kind == TokenKind::Colon
            {
                return Err(ZunoError::new(t.pos, "a function's type comes after '->'")
                    .hint(format!("write: fn {name}(...) -> number {{")));
            }
            None
        };

        self.in_function = true;
        let body = self.block();
        self.in_function = false;
        Ok(Stmt::Fn(Rc::new(Function {
            name,
            params,
            param_types,
            returns,
            body: body?,
            pos,
        })))
    }

    /// `: number` after a name, if there is one.
    fn maybe_type(&mut self) -> Result<Option<Type>, ZunoError> {
        if !self.peek_is(&TokenKind::Colon) {
            return Ok(None);
        }
        self.advance();
        Ok(Some(self.type_after(":")?))
    }

    /// A type: `number`, `text`, `bool`, `list of ...` or `map of ...`.
    /// The words are ordinary names everywhere else (`text(5)` still
    /// works), so they are only read as types here.
    fn type_after(&mut self, after: &str) -> Result<Type, ZunoError> {
        let Some(token) = self.peek().cloned() else {
            return Err(ZunoError::new(
                self.end_pos(),
                format!("expected a type after '{after}', like: number"),
            ));
        };
        let TokenKind::Name(word) = &token.kind else {
            return Err(ZunoError::new(
                token.pos,
                format!(
                    "expected a type after '{after}', like: number, found '{}'",
                    token.kind
                ),
            ));
        };
        self.advance();
        match word.as_str() {
            "number" => Ok(Type::Number),
            "text" => Ok(Type::Text),
            "bool" => Ok(Type::Bool),
            "list" | "map" => {
                match self.peek().cloned() {
                    Some(Token {
                        kind: TokenKind::Name(of),
                        ..
                    }) if of == "of" => self.advance(),
                    // `list<number>`, `list[number]`: other languages' way.
                    other => {
                        let at = other.map_or(self.end_pos(), |t| t.pos);
                        return Err(ZunoError::new(at, format!("expected 'of' after '{word}'"))
                            .hint(format!("write: {word} of number")));
                    }
                }
                let inner = Box::new(self.type_after("of")?);
                Ok(if word == "list" {
                    Type::List(inner)
                } else {
                    Type::Map(inner)
                })
            }
            other => {
                let (message, hint) = hints::type_word(other);
                Err(ZunoError::new(token.pos, message).hint(hint))
            }
        }
    }

    /// `use tools` or `use shop/tools`.
    fn use_statement(&mut self, token: &Token) -> Result<Stmt, ZunoError> {
        if self.blocks > 0 {
            return Err(
                ZunoError::new(token.pos, "'use' can only be at the top of the file")
                    .hint("move it to the first lines of the file"),
            );
        }
        self.advance(); // the word `use`
        let mut path = Vec::new();
        loop {
            match self.peek().cloned() {
                Some(Token {
                    kind: TokenKind::Name(name),
                    ..
                }) => {
                    self.advance();
                    path.push(name);
                }
                // `use "tools.zn"`: quotes and .zn are not needed.
                Some(Token {
                    kind: TokenKind::Text(text),
                    pos,
                }) => {
                    let bare = text.trim_end_matches(".zn");
                    return Err(
                        ZunoError::new(pos, "'use' takes the file name without quotes")
                            .hint(format!("write: use {bare}")),
                    );
                }
                Some(t) => {
                    return Err(ZunoError::new(
                        t.pos,
                        format!(
                            "expected a file name after 'use', like: use tools, found '{}'",
                            t.kind
                        ),
                    ));
                }
                None => {
                    return Err(ZunoError::new(
                        token.pos,
                        "expected a file name after 'use', like: use tools",
                    ));
                }
            }
            // `use shop/tools`: a file in a folder inside the program's folder.
            if self.peek_is(&TokenKind::Slash) {
                self.advance();
                continue;
            }
            // `use tools.zn` (the dot is caught by the lexer) and `use tools, shop`.
            if self.peek_is(&TokenKind::Comma) {
                let t = self.peek().cloned().expect("checked");
                return Err(ZunoError::new(t.pos, "'use' takes one file")
                    .hint("write one 'use' line for each file"));
            }
            return Ok(Stmt::Use {
                path,
                pos: token.pos,
            });
        }
    }

    /// An instruction written the way another language would write it,
    /// like `def tax(p) {`, `x++` or `x += 2`. Only code that is already a
    /// mistake gets here, so a name like `case` or `say` still works.
    fn other_language(&self, token: &Token) -> Option<ZunoError> {
        let TokenKind::Name(word) = &token.kind else {
            return None;
        };
        let next = self.tokens.get(self.next + 1)?;
        let after = self.tokens.get(self.next + 2).map(|t| &t.kind);
        let line_ends = |kind: Option<&TokenKind>| matches!(kind, None | Some(TokenKind::Newline));

        // `x++` `x--` `x += 2` `x -= 2` `x *= 2` `x /= 2`
        let sign = match next.kind {
            TokenKind::Plus => Some("+"),
            TokenKind::Minus => Some("-"),
            TokenKind::Star => Some("*"),
            TokenKind::Slash => Some("/"),
            _ => None,
        };
        if let Some(sign) = sign {
            let op = match after {
                Some(TokenKind::Equals) => format!("{sign}="),
                Some(kind) if *kind == next.kind && matches!(sign, "+" | "-") => {
                    // `x - -3` is fine: only `x--` at the end of a line.
                    if !line_ends(self.tokens.get(self.next + 3).map(|t| &t.kind)) {
                        return None;
                    }
                    format!("{sign}{sign}")
                }
                _ => return None,
            };
            let (message, hint) = hints::short_change(word, &op);
            return Some(ZunoError::new(next.pos, message).hint(hint));
        }

        // `def tax(p) {`, `elif x > 2 {`, `switch x {`, `import math`...
        let name = match &next.kind {
            TokenKind::Name(name) => Some(name.as_str()),
            TokenKind::Text(_) | TokenKind::Number(_) | TokenKind::LeftBrace => None,
            _ => return None,
        };
        let (message, hint) = hints::statement_word(word, name)?;
        Some(ZunoError::new(token.pos, message).hint(hint))
    }

    /// `{` new line, instructions, `}`
    fn block(&mut self) -> Result<Vec<Stmt>, ZunoError> {
        let open = match self.peek() {
            Some(t) if t.kind == TokenKind::LeftBrace => t.clone(),
            // `if x = 5 {`: one `=` gives a value, two compare.
            Some(t) if t.kind == TokenKind::Equals => {
                return Err(ZunoError::new(t.pos, "'=' gives a value to a name")
                    .hint("use == to compare, like: if x == 5"));
            }
            Some(t) => {
                return Err(ZunoError::new(
                    t.pos,
                    format!("expected '{{' here, found '{}'", t.kind),
                ));
            }
            None => {
                return Err(ZunoError::new(
                    self.end_pos(),
                    "expected '{' at the end of this line",
                ));
            }
        };
        self.advance();
        self.enter(open.pos)?;
        self.blocks += 1;
        let result = self.block_body(&open);
        self.blocks -= 1;
        self.depth -= 1;
        result
    }

    fn block_body(&mut self, open: &Token) -> Result<Vec<Stmt>, ZunoError> {
        let mut stmts = Vec::new();
        loop {
            self.skip_newlines();
            match self.tokens.get(self.next) {
                None => return Err(ZunoError::new(open.pos, "this '{' is never closed")),
                Some(t) if t.kind == TokenKind::RightBrace => {
                    self.advance();
                    return Ok(stmts);
                }
                Some(_) => {
                    stmts.push(self.statement()?);
                    self.end_of_statement()?;
                }
            }
        }
    }

    /// The name after `let`, `var`, `for`, `fn`, or in a parameter list.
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
                match word {
                    TokenKind::Let | TokenKind::Var => {
                        format!("expected a name after '{word}', like: {word} price = 120")
                    }
                    _ => format!("expected a name after '{word}'"),
                },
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

    /// The value after a word or symbol; the line must not end before it.
    fn value_after(&mut self, word: &str) -> Result<Expr, ZunoError> {
        // After `=`, a `{` starts a map. After `if`, `while` and `in`, it
        // would start the block, so the value is missing.
        let block_next = word != "=" && self.peek_is(&TokenKind::LeftBrace);
        if self.peek().is_none() || block_next {
            return Err(ZunoError::new(
                self.end_pos(),
                format!("expected a value after '{word}'"),
            ));
        }
        self.expression()
    }

    /// After an instruction, the line must end (or the block must close).
    fn end_of_statement(&mut self) -> Result<(), ZunoError> {
        let Some(token) = self.peek() else {
            return Ok(()); // a new line, or the end of the code
        };
        let message = match &token.kind {
            TokenKind::RightBrace if self.blocks > 0 => return Ok(()),
            TokenKind::RightBrace => "unexpected '}'".to_string(),
            TokenKind::RightParen => "unexpected ')'".to_string(),
            TokenKind::RightBracket => "unexpected ']'".to_string(),
            TokenKind::Equals => "'=' can only come after a name, like: total = 5".to_string(),
            TokenKind::LeftBrace => {
                "unexpected '{': a block must follow if, else, while, for or fn".to_string()
            }
            _ => format!(
                "expected an operator (+ - * /) or a new line, found '{}'",
                token.kind
            ),
        };
        Err(ZunoError::new(token.pos, message))
    }

    // ---- values ----

    /// The weakest rule first: everything starts at `or`.
    fn expression(&mut self) -> Result<Expr, ZunoError> {
        self.or_expression()
    }

    /// Rule 1: `a or b`, left to right.
    fn or_expression(&mut self) -> Result<Expr, ZunoError> {
        let mut left = self.and_expression()?;
        while let Some(token) = self.peek().filter(|t| t.kind == TokenKind::Or) {
            let pos = token.pos;
            self.advance();
            let right = self.and_expression()?;
            left = Expr::Logic {
                op: LogicOp::Or,
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        Ok(left)
    }

    /// Rule 2: `a and b`, left to right.
    fn and_expression(&mut self) -> Result<Expr, ZunoError> {
        let mut left = self.not_expression()?;
        while let Some(token) = self.peek().filter(|t| t.kind == TokenKind::And) {
            let pos = token.pos;
            self.advance();
            let right = self.not_expression()?;
            left = Expr::Logic {
                op: LogicOp::And,
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        Ok(left)
    }

    /// Rule 3: `not` in front of a value.
    fn not_expression(&mut self) -> Result<Expr, ZunoError> {
        if let Some(token) = self.peek().filter(|t| t.kind == TokenKind::Not) {
            let pos = token.pos;
            self.advance();
            self.enter(pos)?;
            let inner = self.not_expression();
            self.depth -= 1;
            return Ok(Expr::Not {
                inner: Box::new(inner?),
                pos,
            });
        }
        self.comparison()
    }

    /// Rule 4: one comparison, like `total > 100`. Two in a row
    /// (`1 < x < 5`) is a mistake: write `1 < x and x < 5`.
    fn comparison(&mut self) -> Result<Expr, ZunoError> {
        let left = self.additive()?;
        let Some((op, pos)) = self.comparison_op() else {
            return Ok(left);
        };
        self.advance();
        let right = self.additive()?;
        if let Some((_, second)) = self.comparison_op() {
            return Err(ZunoError::new(
                second,
                "two comparisons in a row: write them with 'and', like: 1 < x and x < 5",
            ));
        }
        Ok(Expr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
            pos,
        })
    }

    fn comparison_op(&self) -> Option<(BinaryOp, Pos)> {
        let token = self.peek()?;
        let op = match token.kind {
            TokenKind::EqualEqual => BinaryOp::Equal,
            TokenKind::NotEqual => BinaryOp::NotEqual,
            TokenKind::Less => BinaryOp::Less,
            TokenKind::LessEqual => BinaryOp::LessEqual,
            TokenKind::Greater => BinaryOp::Greater,
            TokenKind::GreaterEqual => BinaryOp::GreaterEqual,
            _ => return None,
        };
        Some((op, token.pos))
    }

    /// Rule 5: `+` and `-`, left to right.
    fn additive(&mut self) -> Result<Expr, ZunoError> {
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

    /// Rule 6: `*` and `/`, left to right.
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

    /// Rule 7: a minus in front of a value: `-5`, `--5`, `-(1 + 2)`.
    fn unary(&mut self) -> Result<Expr, ZunoError> {
        if let Some(token) = self.peek().filter(|t| t.kind == TokenKind::Minus) {
            let pos = token.pos;
            self.advance();
            self.enter(pos)?;
            let inner = self.unary();
            self.depth -= 1;
            return Ok(Expr::Negate {
                inner: Box::new(inner?),
                pos,
            });
        }
        self.primary()
    }

    /// Rule 8 (strongest): a value, then maybe `[item]` after it, any
    /// number of times: `grid[1][2]`.
    fn primary(&mut self) -> Result<Expr, ZunoError> {
        let mut value = self.atom()?;
        while let Some(open) = self
            .peek()
            .filter(|t| t.kind == TokenKind::LeftBracket)
            .cloned()
        {
            self.advance();
            self.enter(open.pos)?;
            let index = self.item_index(&open);
            self.depth -= 1;
            value = Expr::Item {
                list: Box::new(value),
                index: Box::new(index?),
                pos: open.pos,
            };
        }
        Ok(value)
    }

    /// The position inside `[ ]`, after the `[`.
    fn item_index(&mut self, open: &Token) -> Result<Expr, ZunoError> {
        if self.peek_is(&TokenKind::RightBracket) {
            return Err(ZunoError::new(
                open.pos,
                "expected an item number inside '[ ]', like: prices[1]",
            ));
        }
        let index = self.expression()?;
        match self.peek() {
            Some(t) if t.kind == TokenKind::RightBracket => {
                self.advance();
                Ok(index)
            }
            Some(t) => Err(ZunoError::new(
                t.pos,
                format!("expected ']', found '{}'", t.kind),
            )),
            None => Err(ZunoError::new(open.pos, "this '[' is never closed")),
        }
    }

    /// A list: `[1, 2, 3]` or `[]`. The next token must be `[`.
    fn list(&mut self) -> Result<Expr, ZunoError> {
        let open = self.peek().cloned().expect("callers check for '['");
        self.advance();
        self.enter(open.pos)?;
        let result = self.list_items(&open);
        self.depth -= 1;
        Ok(Expr::List {
            items: result?,
            pos: open.pos,
        })
    }

    fn list_items(&mut self, open: &Token) -> Result<Vec<Expr>, ZunoError> {
        let mut items = Vec::new();
        if self.peek_is(&TokenKind::RightBracket) {
            self.advance();
            return Ok(items);
        }
        loop {
            items.push(self.expression()?);
            match self.peek() {
                Some(t) if t.kind == TokenKind::Comma => {
                    self.advance();
                    // A comma after the last item is fine: `[1, 2,]`.
                    if self.peek_is(&TokenKind::RightBracket) {
                        self.advance();
                        return Ok(items);
                    }
                }
                Some(t) if t.kind == TokenKind::RightBracket => {
                    self.advance();
                    return Ok(items);
                }
                Some(t) => {
                    return Err(ZunoError::new(
                        t.pos,
                        format!("expected ',' or ']', found '{}'", t.kind),
                    ));
                }
                None => return Err(ZunoError::new(open.pos, "this '[' is never closed")),
            }
        }
    }

    /// A map: `{"apple": 120, "pear": 80}` or `{}`. The next token must be `{`.
    fn map(&mut self) -> Result<Expr, ZunoError> {
        let open = self.peek().cloned().expect("callers check for '{'");
        self.advance();
        self.enter(open.pos)?;
        let result = self.map_entries(&open);
        self.depth -= 1;
        Ok(Expr::Map {
            entries: result?,
            pos: open.pos,
        })
    }

    fn map_entries(&mut self, open: &Token) -> Result<Vec<(Expr, Expr)>, ZunoError> {
        let mut entries = Vec::new();
        if self.peek_is(&TokenKind::RightBrace) {
            self.advance();
            return Ok(entries);
        }
        loop {
            let key = self.expression()?;
            match self.peek() {
                Some(t) if t.kind == TokenKind::Colon => {
                    self.advance();
                }
                Some(t) => {
                    return Err(ZunoError::new(
                        t.pos,
                        format!(
                            "expected ':' between a name and its value, like: {{\"apple\": 120}}, found '{}'",
                            t.kind
                        ),
                    ));
                }
                None => return Err(ZunoError::new(open.pos, "this '{' is never closed")),
            }
            let value = self.expression()?;
            entries.push((key, value));
            match self.peek() {
                Some(t) if t.kind == TokenKind::Comma => {
                    self.advance();
                    // A comma after the last pair is fine: `{"a": 1,}`.
                    if self.peek_is(&TokenKind::RightBrace) {
                        self.advance();
                        return Ok(entries);
                    }
                }
                Some(t) if t.kind == TokenKind::RightBrace => {
                    self.advance();
                    return Ok(entries);
                }
                Some(t) => {
                    return Err(ZunoError::new(
                        t.pos,
                        format!("expected ',' or '}}', found '{}'", t.kind),
                    ));
                }
                None => return Err(ZunoError::new(open.pos, "this '{' is never closed")),
            }
        }
    }

    /// A number, true/false, text, a name, a call, a list, a map, or `( ... )`.
    fn atom(&mut self) -> Result<Expr, ZunoError> {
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
                Ok(Expr::Number {
                    value,
                    pos: token.pos,
                })
            }
            TokenKind::Text(value) => {
                self.advance();
                Ok(Expr::Text {
                    value,
                    pos: token.pos,
                })
            }
            TokenKind::True | TokenKind::False => {
                self.advance();
                Ok(Expr::Bool {
                    value: token.kind == TokenKind::True,
                    pos: token.pos,
                })
            }
            TokenKind::Name(name) => {
                self.advance();
                if self.peek_is(&TokenKind::LeftParen) {
                    let args = self.arguments()?;
                    return Ok(Expr::Call {
                        name,
                        args,
                        pos: token.pos,
                    });
                }
                Ok(Expr::Variable {
                    name,
                    pos: token.pos,
                })
            }
            TokenKind::LeftParen => self.bracketed(),
            TokenKind::LeftBracket => self.list(),
            TokenKind::LeftBrace => self.map(),
            TokenKind::RightParen
                if self.previous().is_none_or(|t| t.kind == TokenKind::Newline) =>
            {
                Err(ZunoError::new(token.pos, "unexpected ')'"))
            }
            TokenKind::Let
            | TokenKind::Var
            | TokenKind::Print
            | TokenKind::If
            | TokenKind::While
            | TokenKind::For
            | TokenKind::Fn
            | TokenKind::Return
            | TokenKind::Else => Err(ZunoError::new(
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

    /// The values given to a function: `(1, total + 2)`.
    fn arguments(&mut self) -> Result<Vec<Expr>, ZunoError> {
        let open = self.peek().cloned().expect("callers check for '('");
        self.advance();
        self.enter(open.pos)?;
        let result = self.argument_list(&open);
        self.depth -= 1;
        result
    }

    fn argument_list(&mut self, open: &Token) -> Result<Vec<Expr>, ZunoError> {
        let mut args = Vec::new();
        if self.peek_is(&TokenKind::RightParen) {
            self.advance();
            return Ok(args);
        }
        loop {
            args.push(self.expression()?);
            match self.peek() {
                Some(t) if t.kind == TokenKind::Comma => {
                    self.advance();
                    // A comma after the last value is fine: `f(1, 2,)`.
                    if self.peek_is(&TokenKind::RightParen) {
                        self.advance();
                        return Ok(args);
                    }
                }
                Some(t) if t.kind == TokenKind::RightParen => {
                    self.advance();
                    return Ok(args);
                }
                Some(t) => {
                    return Err(ZunoError::new(
                        t.pos,
                        format!("expected ',' or ')', found '{}'", t.kind),
                    ));
                }
                None => return Err(ZunoError::new(open.pos, "this '(' is never closed")),
            }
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

    /// Goes one level deeper (into brackets, a minus or a block), or stops
    /// with a clear error if the code is too deep.
    fn enter(&mut self, pos: Pos) -> Result<(), ZunoError> {
        if self.depth >= MAX_DEPTH {
            return Err(ZunoError::new(
                pos,
                format!(
                    "too deep: more than {MAX_DEPTH} brackets, minus signs, lists or blocks inside each other"
                ),
            ));
        }
        self.depth += 1;
        Ok(())
    }
}

/// If a value is `name[1]` (or `name[1][2]`...), gives back the name, the
/// item numbers and where the name is, so `name[1] = 5` can change it.
fn item_target(value: &Expr) -> Option<(String, Vec<Expr>, Pos)> {
    let mut indexes = Vec::new();
    let mut current = value;
    while let Expr::Item { list, index, .. } = current {
        indexes.push((**index).clone());
        current = list;
    }
    match current {
        Expr::Variable { name, pos } if !indexes.is_empty() => {
            indexes.reverse();
            Some((name.clone(), indexes, *pos))
        }
        _ => None,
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

    /// The first mistake in some code, found while cutting it into tokens
    /// or while building the tree.
    fn error(text: &str) -> ZunoError {
        tokenize(text).and_then(|t| parse(&t)).unwrap_err()
    }

    // ---- V1: the order rules ----

    #[test]
    fn a_single_number() {
        assert_eq!(show("7"), "7");
        assert_eq!(show("2.5"), "2.5");
    }

    #[test]
    fn star_and_slash_are_stronger() {
        assert_eq!(show("1 + 2 * 3"), "(1 + (2 * 3))");
        assert_eq!(show("8 - 2 * 3"), "(8 - (2 * 3))");
    }

    #[test]
    fn same_strength_goes_left_to_right() {
        assert_eq!(show("10 - 3 - 2"), "((10 - 3) - 2)");
        assert_eq!(show("6 / 2 / 3"), "((6 / 2) / 3)");
    }

    #[test]
    fn brackets_and_minus() {
        assert_eq!(show("(1 + 2) * 3"), "((1 + 2) * 3)");
        assert_eq!(show("((7))"), "7");
        assert_eq!(show("-5 + 2"), "((-5) + 2)");
        assert_eq!(show("--5"), "(-(-5))");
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
        assert_eq!(
            error("1 2").message,
            "expected an operator (+ - * /) or a new line, found '2'"
        );
    }

    // ---- V2: variables ----

    #[test]
    fn let_var_assign_print() {
        assert_eq!(show("let tax = 0.15"), "let tax = 0.15");
        assert_eq!(show("var total = 1 + 2"), "var total = (1 + 2)");
        assert_eq!(show("total = total + 100"), "total = (total + 100)");
        assert_eq!(
            show("print(total * (1 + tax))"),
            "print((total * (1 + tax)))"
        );
    }

    #[test]
    fn let_and_print_mistakes() {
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
            error("let if = 5").message,
            "'if' is a special word in Zuno and cannot be a name"
        );
        assert_eq!(error("let price =").message, "expected a value after '='");
        assert_eq!(
            error("print total").message,
            "expected '(' after print, like: print(total)"
        );
        assert_eq!(
            error("1 = 2").message,
            "'=' can only come after a name, like: total = 5"
        );
        let e = error("print(1) + 2");
        assert!(e.message.contains("or a new line, found '+'"));
    }

    #[test]
    fn errors_have_the_right_line() {
        let e = error("let a = 1\nlet b = (2\nprint(b)");
        assert_eq!(e.pos, Pos::new(2, 9));
    }

    // ---- V3: true/false, comparisons, logic ----

    #[test]
    fn true_false_and_comparisons() {
        assert_eq!(show("true"), "true");
        assert_eq!(show("total > 100"), "(total > 100)");
        assert_eq!(show("a + 1 <= b * 2"), "((a + 1) <= (b * 2))");
        assert_eq!(show("x == 5"), "(x == 5)");
        assert_eq!(show("x != 5"), "(x != 5)");
    }

    #[test]
    fn and_or_not_order() {
        // `and` is stronger than `or`; comparisons are stronger than both.
        assert_eq!(show("a or b and c"), "(a or (b and c))");
        assert_eq!(show("x > 1 and x < 5"), "((x > 1) and (x < 5))");
        assert_eq!(show("not done"), "(not done)");
        assert_eq!(show("not x > 5"), "(not (x > 5))");
        assert_eq!(show("not not ok"), "(not (not ok))");
    }

    #[test]
    fn two_comparisons_in_a_row_is_a_mistake() {
        let e = error("1 < x < 5");
        assert_eq!(e.pos.col, 7);
        assert!(e.message.contains("write them with 'and'"));
    }

    // ---- V3: if / else ----

    #[test]
    fn if_else() {
        assert_eq!(
            show("if total > 100 {\n  print(1)\n}"),
            "if (total > 100) { print(1) }"
        );
        assert_eq!(
            show("if ok {\n  print(1)\n} else {\n  print(2)\n}"),
            "if ok { print(1) } else { print(2) }"
        );
        assert_eq!(
            show("if a {\n} else if b {\n  print(2)\n} else {\n  print(3)\n}"),
            "if a { } else if b { print(2) } else { print(3) }"
        );
        // A block on one line is fine too.
        assert_eq!(show("if ok { print(1) }"), "if ok { print(1) }");
    }

    #[test]
    fn if_mistakes() {
        assert_eq!(error("if {\n}").message, "expected a value after 'if'");
        assert_eq!(
            error("if ok\nprint(1)").message,
            "expected '{' at the end of this line"
        );
        assert_eq!(
            error("if ok {\nprint(1)").message,
            "this '{' is never closed"
        );
        let e = error("if ok {\n}\nelse {\n}");
        assert_eq!(e.pos, Pos::new(3, 1));
        assert!(e.message.contains("same line as the '}'"));
        assert!(
            error("else {\n}")
                .message
                .contains("'else' must come right after")
        );
        assert_eq!(error("}").message, "unexpected '}'");
        assert_eq!(
            error("if ok { print(1) } else print(2)").message,
            "expected '{' or 'if' after 'else', found 'print'"
        );
    }

    // ---- V3: loops ----

    #[test]
    fn while_and_for() {
        assert_eq!(
            show("while n < 5 {\n  n = n + 1\n}"),
            "while (n < 5) { n = (n + 1) }"
        );
        assert_eq!(
            show("for i in 1..5 {\n  print(i)\n}"),
            "for i in 1..5 { print(i) }"
        );
        assert_eq!(
            show("for i in a + 1..b * 2 { }"),
            "for i in (a + 1)..(b * 2) { }"
        );
    }

    #[test]
    fn for_mistakes() {
        assert_eq!(
            error("for i 1..5 { }").message,
            "expected 'in' after 'i', like: for i in 1..5"
        );
        assert_eq!(
            error("for i in 1 5 { }").message,
            "expected '..' between the start and the end (like: 1..5), or a list (like: for p in prices)"
        );
        assert_eq!(
            error("for i in 1.. { }").message,
            "expected a value after '..'"
        );
    }

    // ---- V3: functions ----

    #[test]
    fn functions_and_calls() {
        assert_eq!(
            show("fn price_with_tax(price) {\n  return price * 1.15\n}"),
            "fn price_with_tax(price) { return (price * 1.15) }"
        );
        assert_eq!(show("fn hello() {\n}"), "fn hello() { }");
        assert_eq!(show("f(1, x + 2) * 3"), "(f(1, (x + 2)) * 3)");
        assert_eq!(show("f()"), "f()");
        assert_eq!(show("print(f(g(1)))"), "print(f(g(1)))");
        assert_eq!(show("fn f() {\n  return\n}"), "fn f() { return }");
    }

    #[test]
    fn function_mistakes() {
        assert_eq!(
            error("return 5").message,
            "'return' can only be used inside a function"
        );
        assert_eq!(
            error("if ok {\n  fn f() {\n  }\n}").message,
            "functions must be created at the top level, not inside a block"
        );
        assert_eq!(
            error("fn f() {\n  fn g() {\n  }\n}").message,
            "functions must be created at the top level, not inside a block"
        );
        assert_eq!(error("fn f(a, a) {\n}").message, "'a' is used twice");
        assert_eq!(
            error("fn f(a b) {\n}").message,
            "expected ',' or ')', found 'b'"
        );
        assert_eq!(
            error("fn f {\n}").message,
            "expected '(' after 'f', like: fn f(price) {"
        );
        assert_eq!(error("f(1, 2").message, "this '(' is never closed");
        assert_eq!(error("f(1 2)").message, "expected ',' or ')', found '2'");
    }

    // ---- safety limits ----

    #[test]
    fn very_deep_code_gives_an_error_not_a_crash() {
        // Like the real program (see main.rs), on a thread with a big stack.
        std::thread::Builder::new()
            .stack_size(512 * 1024 * 1024)
            .spawn(deep_code_checks)
            .unwrap()
            .join()
            .unwrap();
    }

    fn deep_code_checks() {
        let deep = format!("{}1{}", "(".repeat(300), ")".repeat(300));
        assert!(error(&deep).message.starts_with("too deep"));
        let nots = format!("{}true", "not ".repeat(300));
        assert!(error(&nots).message.starts_with("too deep"));
        let blocks = format!("{}{}", "if true {\n".repeat(300), "}\n".repeat(300));
        assert!(error(&blocks).message.starts_with("too deep"));
        let lists = format!("{}1{}", "[".repeat(300), "]".repeat(300));
        assert!(error(&lists).message.starts_with("too deep"));
        // `p[1][1]...` is like `1 + 1 + ...`: long, but not deep.
        let items = format!("p{}", "[1]".repeat(300));
        assert!(parse(&tokenize(&items).unwrap()).is_ok());
        let ok = format!("{}1{}", "(".repeat(50), ")".repeat(50));
        assert_eq!(show(&ok), "1");
    }

    #[test]
    fn very_long_lines_give_an_error_not_a_crash() {
        let too_long = vec!["1"; 5001].join("+"); // 10,001 tokens
        assert!(error(&too_long).message.starts_with(
            "too long: more than 10000 numbers, names and symbols in one instruction"
        ));
        let ok = vec!["1"; 5000].join("+"); // 9,999 tokens
        assert!(parse(&tokenize(&ok).unwrap()).is_ok());
    }

    #[test]
    fn text_values() {
        assert_eq!(show("let name = \"Tisa\""), "let name = \"Tisa\"");
        assert_eq!(
            show("print(\"Hello, \" + name)"),
            "print((\"Hello, \" + name))"
        );
        assert_eq!(show("len(\"abc\") == 3"), "(len(\"abc\") == 3)");
    }

    // ---- v0.2: lists ----

    #[test]
    fn lists_and_items() {
        assert_eq!(show("[1, 2 + 3]"), "[1, (2 + 3)]");
        assert_eq!(show("[]"), "[]");
        assert_eq!(show("[[1], [2]]"), "[[1], [2]]");
        assert_eq!(show("prices[1]"), "prices[1]");
        assert_eq!(show("grid[1][2]"), "grid[1][2]");
        assert_eq!(show("prices[i + 1] * 2"), "(prices[(i + 1)] * 2)");
        assert_eq!(show("-prices[1]"), "(-prices[1])");
        assert_eq!(show("f(1)[2]"), "f(1)[2]");
        assert_eq!(show("let p = [1, 2]"), "let p = [1, 2]");
    }

    #[test]
    fn changing_an_item() {
        assert_eq!(show("cart[1] = 100"), "cart[1] = 100");
        assert_eq!(show("grid[1][2] = x + 1"), "grid[1][2] = (x + 1)");
        assert_eq!(
            error("[1][1] = 5").message,
            "'=' can only come after a name, like: total = 5"
        );
        assert_eq!(error("cart[1] =").message, "expected a value after '='");
    }

    #[test]
    fn for_each() {
        assert_eq!(
            show("for p in prices {\n  print(p)\n}"),
            "for p in prices { print(p) }"
        );
        assert_eq!(show("for p in [1, 2] {\n}"), "for p in [1, 2] { }");
    }

    #[test]
    fn list_mistakes() {
        let e = error("let p = [1, 2");
        assert_eq!(
            (e.pos.col, e.message.as_str()),
            (9, "this '[' is never closed")
        );
        assert_eq!(error("[1 2]").message, "expected ',' or ']', found '2'");
        assert_eq!(
            error("[1,,]").message,
            "expected a number or a name, found ','"
        );
        assert_eq!(
            error("[,]").message,
            "expected a number or a name, found ','"
        );
        assert_eq!(
            error("p[]").message,
            "expected an item number inside '[ ]', like: prices[1]"
        );
        assert_eq!(error("p[1)").message, "expected ']', found ')'");
        assert_eq!(error("p[1").message, "this '[' is never closed");
        assert_eq!(error("1 ]").message, "unexpected ']'");
    }

    // ---- v0.2: lists and calls over several lines ----

    #[test]
    fn lists_over_several_lines() {
        let code = "let menu = [
    \"Burger\",
    \"Pizza\", // the best one
    \"Pasta\"
]
print(menu)";
        assert_eq!(
            show(code),
            "let menu = [\"Burger\", \"Pizza\", \"Pasta\"]\nprint(menu)"
        );
        assert_eq!(
            show("let g = [\n  [1, 2],\n  [3, 4],\n]"),
            "let g = [[1, 2], [3, 4]]"
        );
        assert_eq!(show("let e = [\n]"), "let e = []");
        // Windows line endings too.
        assert_eq!(show("let p = [\r\n  1,\r\n  2,\r\n]"), "let p = [1, 2]");
    }

    #[test]
    fn calls_over_several_lines() {
        assert_eq!(
            show("print(total(\n  120,\n  250,\n))"),
            "print(total(120, 250))"
        );
        assert_eq!(show("let x = (1 +\n  2)"), "let x = (1 + 2)");
        assert_eq!(
            show("fn f(a,\n  b) {\n  return a\n}"),
            "fn f(a, b) { return a }"
        );
    }

    #[test]
    fn a_comma_after_the_last_item() {
        assert_eq!(show("[1, 2,]"), "[1, 2]");
        assert_eq!(show("f(1, 2,)"), "f(1, 2)");
        assert_eq!(show("[1,]"), "[1]");
    }

    #[test]
    fn a_bracket_never_closed_is_found_at_the_bracket() {
        // The next instruction starts on a new line: the `(` was never closed.
        let e = error("print(1\nlet x = 2");
        assert_eq!(
            (e.pos, e.message.as_str()),
            (Pos::new(1, 6), "this '(' is never closed")
        );
        let e = error("let menu = [\n  \"Burger\",\n  \"Pizza\"\nprint(menu)");
        assert_eq!(
            (e.pos, e.message.as_str()),
            (Pos::new(1, 12), "this '[' is never closed")
        );
        let e = error("if true {\n  print(1\n}");
        assert_eq!(
            (e.pos, e.message.as_str()),
            (Pos::new(2, 8), "this '(' is never closed")
        );
        let e = error("let a = [1,\n  2");
        assert_eq!(
            (e.pos, e.message.as_str()),
            (Pos::new(1, 9), "this '[' is never closed")
        );
        // The inner bracket is the one reported.
        let e = error("print([1,\nlet x = 1");
        assert_eq!(
            (e.pos, e.message.as_str()),
            (Pos::new(1, 7), "this '[' is never closed")
        );
        // Lines after the list still count, for errors there.
        let e = error("let p = [\n  1,\n]\nlet q = (");
        assert_eq!(e.pos.line, 4);
    }

    #[test]
    fn the_length_limit_counts_one_instruction() {
        // 5,001 numbers over 5,001 lines are still one instruction.
        let items = vec!["1"; 5001].join(",\n");
        let too_long = format!("[\n{items}\n]");
        assert!(error(&too_long).message.starts_with("too long"));
        let items = vec!["1"; 4999].join(",\n");
        assert!(parse(&tokenize(&format!("[\n{items}\n]")).unwrap()).is_ok());
    }

    #[test]
    fn instructions_from_other_languages_get_a_hint() {
        let hint = |code: &str| {
            let e = error(code);
            (e.message, e.hint.unwrap_or_default())
        };
        assert_eq!(
            hint("def tax(p) {\n}"),
            (
                "Zuno doesn't know 'def'".to_string(),
                "use 'fn' to make a function, like: fn tax(...) {".to_string()
            )
        );
        assert_eq!(
            hint("if x > 1 {\n} elif x > 0 {\n}").0,
            "Zuno doesn't know 'elif'"
        );
        assert_eq!(
            hint("if x = 5 {\n}").1,
            "use == to compare, like: if x == 5"
        );
        assert_eq!(hint("while x = 5 {\n}").0, "'=' gives a value to a name");
        assert_eq!(
            hint("x++"),
            (
                "Zuno has no '++'".to_string(),
                "write it in full: x = x + 1".to_string()
            )
        );
        assert_eq!(
            hint("count -= 2").1,
            "write it in full: count = count - ..."
        );
        assert_eq!(hint("import math").0, "Zuno has no 'import'");
        assert_eq!(
            hint("import math").1,
            "to use another file, write: use math"
        );
        assert_eq!(hint("switch x {\n}").1, "use if ... else if ... else");
        assert_eq!(hint("echo \"hi\"").1, "use print, like: print(\"hi\")");
        assert_eq!(hint("puts total").1, "use print, like: print(total)");
        assert_eq!(
            hint("int n = 5").0,
            "Zuno doesn't write types like 'int' first"
        );
        assert_eq!(
            hint("int n = 5").1,
            "write: let n: number = ... (or just let n = ...)"
        );
    }

    #[test]
    fn hints_never_change_good_code() {
        // `x - -3` is a real calculation, and `case` is a fine name.
        assert!(parse(&tokenize("x - -3").unwrap()).is_ok());
        assert!(parse(&tokenize("let case = 1\ncase + 2").unwrap()).is_ok());
        // A word with no hint keeps the usual message.
        assert!(error("price tax").hint.is_none());
    }

    #[test]
    fn print_examples_use_the_real_name() {
        assert_eq!(
            error("print price").message,
            "expected '(' after print, like: print(price)"
        );
    }

    #[test]
    fn maps() {
        assert_eq!(
            show("let m = {\"a\": 1, \"b\": 2}"),
            "let m = {\"a\": 1, \"b\": 2}"
        );
        assert_eq!(show("let m = {}"), "let m = {}");
        // Over several lines, with a comma after the last pair.
        assert_eq!(
            show("let m = {\n  \"a\": 1,\n  \"b\": 2,\n}"),
            "let m = {\"a\": 1, \"b\": 2}"
        );
        // A map in a condition, followed by the block.
        assert_eq!(
            show("if m == {\"a\": 1} {\n  print(1)\n}"),
            "if (m == {\"a\": 1}) { print(1) }"
        );
        assert_eq!(
            show("print({\"a\": [1]}[\"a\"][1])"),
            "print({\"a\": [1]}[\"a\"][1])"
        );
    }

    #[test]
    fn map_mistakes() {
        assert_eq!(
            error("let m = {\"a\" 1}").message,
            "expected ':' between a name and its value, like: {\"apple\": 120}, found '1'"
        );
        assert_eq!(
            error("let m = {\"a\": 1 \"b\": 2}").message,
            "expected ',' or '}', found '\"b\"'"
        );
        assert_eq!(
            error("let m = {\n  \"a\": 1\nprint(m)").message,
            "this '{' is never closed"
        );
        // A block still needs its value first.
        assert_eq!(error("if {\n}").message, "expected a value after 'if'");
    }

    #[test]
    fn use_lines() {
        assert_eq!(show("use tools"), "use tools");
        assert_eq!(show("use shop/tools\nprint(1)"), "use shop/tools\nprint(1)");
    }

    #[test]
    fn use_mistakes() {
        let late = error("print(1)\nuse tools");
        assert_eq!(
            late.message,
            "'use' must be at the top of the file, before other code"
        );
        assert_eq!(
            error("if true {\n  use tools\n}").message,
            "'use' can only be at the top of the file"
        );
        let quoted = error("use \"tools.zn\"");
        assert_eq!(quoted.message, "'use' takes the file name without quotes");
        assert_eq!(quoted.hint.unwrap(), "write: use tools");
        assert_eq!(
            error("use tools, shop").hint.unwrap(),
            "write one 'use' line for each file"
        );
        assert_eq!(
            error("use").message,
            "expected a file name after 'use', like: use tools"
        );
    }

    #[test]
    fn types() {
        assert_eq!(show("let price: number = 120"), "let price: number = 120");
        assert_eq!(
            show("var grid: list of list of text = []"),
            "var grid: list of list of text = []"
        );
        assert_eq!(show("let m: map of bool = {}"), "let m: map of bool = {}");
        assert_eq!(
            show("fn tax(price: number, note) -> number {\n    return price\n}"),
            "fn tax(price: number, note) -> number { return price }"
        );
        // The type words are ordinary names elsewhere: text() still works.
        assert_eq!(show("let number = text(5)"), "let number = text(5)");
    }

    #[test]
    fn type_mistakes() {
        let hint = |code: &str| {
            let e = error(code);
            (e.message, e.hint.unwrap_or_default())
        };
        assert_eq!(
            hint("let x: int = 5"),
            (
                "Zuno has no 'int' type".to_string(),
                "write: number (Zuno has one kind of number, and it is exact)".to_string()
            )
        );
        assert_eq!(hint("let s: string = \"a\"").1, "write: text");
        assert_eq!(hint("let b: boolean = true").1, "write: bool");
        assert_eq!(hint("let a: array = []").1, "write: list of ...");
        assert_eq!(
            hint("let x: numbr = 5"),
            (
                "'numbr' is not a type".to_string(),
                "did you mean 'number'?".to_string()
            )
        );
        assert_eq!(
            hint("let x: list<number> = []"),
            (
                "expected 'of' after 'list'".to_string(),
                "write: list of number".to_string()
            )
        );
        assert_eq!(
            hint("fn f(a): number {\n}").0,
            "a function's type comes after '->'"
        );
        assert_eq!(
            error("let x: = 5").message,
            "expected a type after ':', like: number, found '='"
        );
    }
}
