//! Zuno's mistakes: one kind of error for every part (lexer, parser,
//! interpreter), with the place where it happened.

use std::fmt;

/// A place in the code: line and column, both counting from 1 (for humans).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

impl Pos {
    pub fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

/// A mistake, with where it is and what is wrong.
#[derive(Debug, Clone, PartialEq)]
pub struct ZunoError {
    pub pos: Pos,
    pub message: String,
}

impl ZunoError {
    pub fn new(pos: Pos, message: impl Into<String>) -> Self {
        Self {
            pos,
            message: message.into(),
        }
    }

    /// The short form for the `zuno>` prompt, where every input is one line:
    /// `error at 7: division by zero`
    pub fn short(&self) -> String {
        format!("error at {}: {}", self.pos.col, self.message)
    }

    /// The long form for files: the line and column, the line of code, and
    /// a `^` under the exact place.
    ///
    /// ```text
    /// error at line 3, col 7: 'prise' doesn't exist. Did you mean 'price'?
    ///   3 | print(prise)
    ///     |       ^
    /// ```
    pub fn with_code(&self, source: &str) -> String {
        let code = source.lines().nth(self.pos.line - 1).unwrap_or("");
        let number = self.pos.line.to_string();
        let gutter = " ".repeat(number.len());
        // The `^` goes under the column, counting characters, not bytes.
        let before: String = code
            .chars()
            .take(self.pos.col.saturating_sub(1))
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        format!(
            "error at line {}, col {}: {}\n  {number} | {code}\n  {gutter} | {before}^",
            self.pos.line, self.pos.col, self.message
        )
    }
}

impl fmt::Display for ZunoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "error at line {}, col {}: {}",
            self.pos.line, self.pos.col, self.message
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_form_shows_only_the_column() {
        let e = ZunoError::new(Pos::new(1, 3), "division by zero");
        assert_eq!(e.short(), "error at 3: division by zero");
    }

    #[test]
    fn long_form_shows_the_code_and_a_marker() {
        let source = "let price = 1\nprint(prise)\n";
        let e = ZunoError::new(Pos::new(2, 7), "'prise' doesn't exist");
        assert_eq!(
            e.with_code(source),
            "error at line 2, col 7: 'prise' doesn't exist\n  2 | print(prise)\n    |       ^"
        );
    }

    #[test]
    fn the_marker_follows_tabs() {
        let e = ZunoError::new(Pos::new(1, 3), "oops");
        assert!(e.with_code("\tx$").ends_with("| \t ^"));
    }
}
