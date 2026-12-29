//! Zuno's mistakes: one kind of error for every part (lexer, parser,
//! interpreter), with the place where it happened.

use std::fmt;
use std::rc::Rc;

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
    /// What to write instead, when Zuno can tell (like: use '==' to
    /// compare). Shown on its own line, after the code.
    pub hint: Option<String>,
    /// The functions the mistake happened inside, innermost first: each
    /// with the place where it was called.
    pub trace: Vec<Call>,
    /// The file the mistake is in, when it is a file used with `use`
    /// (None: the program itself).
    pub file: Option<Box<SourceFile>>,
    /// Is `file` decided yet? Only the innermost file counts: a mistake in
    /// `tools.zn`, called from the program, stays in `tools.zn`.
    placed: bool,
}

/// A file used with `use`: its name and its code, to show the line.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceFile {
    pub name: String,
    pub text: Rc<str>,
}

/// One function call on the way to a mistake.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub name: String,
    pub pos: Pos,
    /// The file the call is in (None: the program itself).
    pub file: Option<String>,
}

/// At most this many calls are listed: a function that calls itself 1000
/// times would fill the screen.
pub const MAX_TRACE: usize = 4;

/// Terminal colours. `Plain` gives the same text with no colours, for
/// files, pipes and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Plain,
    Colour,
}

impl Paint {
    fn red(self, text: &str) -> String {
        self.wrap("1;31", text)
    }
    fn grey(self, text: &str) -> String {
        self.wrap("90", text)
    }
    fn green(self, text: &str) -> String {
        self.wrap("32", text)
    }
    fn wrap(self, code: &str, text: &str) -> String {
        match self {
            Paint::Plain => text.to_string(),
            Paint::Colour => format!("\x1b[{code}m{text}\x1b[0m"),
        }
    }
}

impl ZunoError {
    pub fn new(pos: Pos, message: impl Into<String>) -> Self {
        Self {
            pos,
            message: message.into(),
            hint: None,
            trace: Vec::new(),
            file: None,
            placed: false,
        }
    }

    /// Notes which file the mistake is in, unless an inner file already
    /// did. `None` is the program itself.
    pub fn in_file(mut self, file: Option<SourceFile>) -> Self {
        if !self.placed {
            self.file = file.map(Box::new);
            self.placed = true;
        }
        self
    }

    /// `error at line 3, col 7` or `error in tools.zn at line 3, col 7`.
    fn where_(&self, paint: Paint) -> String {
        let place = match &self.file {
            Some(file) => format!(" in {}", file.name),
            None => String::new(),
        };
        format!(
            "{}{place} at line {}, col {}",
            paint.red("error"),
            self.pos.line,
            self.pos.col
        )
    }

    /// Adds what to write instead.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Notes that the mistake happened inside the function `name`, called
    /// at `pos` in `file` (None: the program itself).
    pub fn called_from(mut self, name: &str, pos: Pos, file: Option<&str>) -> Self {
        self.trace.push(Call {
            name: name.to_string(),
            pos,
            file: file.map(str::to_string),
        });
        self
    }

    /// The short form for the `zuno>` prompt, where every input is one line:
    /// `error at 7: division by zero`
    #[cfg(test)]
    pub fn short(&self) -> String {
        self.short_painted(Paint::Plain)
    }

    pub fn short_painted(&self, paint: Paint) -> String {
        // A mistake in a used file: the prompt line wouldn't help, so the
        // file's own line is shown.
        if self.file.is_some() {
            return self.long_without_code(paint);
        }
        let mut out = format!(
            "{} at {}: {}",
            paint.red("error"),
            self.pos.col,
            self.message
        );
        // At the prompt, functions were typed on other lines, so their
        // line numbers would not help: only the names are shown.
        self.add_trace(&mut out, |_| String::new());
        self.add_hint(&mut out, paint);
        out
    }

    /// The long form for files: the line and column, the line of code, and
    /// a `^` under the exact place.
    ///
    /// ```text
    /// error at line 3, col 7: 'prise' doesn't exist. Did you mean 'price'?
    ///   3 | print(prise)
    ///     |       ^
    /// ```
    #[cfg(test)]
    pub fn with_code(&self, source: &str) -> String {
        self.with_code_painted(source, Paint::Plain)
    }

    pub fn with_code_painted(&self, source: &str, paint: Paint) -> String {
        let source = self.file.as_ref().map_or(source, |f| &f.text);
        let code = source.lines().nth(self.pos.line - 1).unwrap_or("");
        let number = self.pos.line.to_string();
        let gutter = " ".repeat(number.len());
        // The `^` goes under the column, counting characters, not bytes.
        let before: String = code
            .chars()
            .take(self.pos.col.saturating_sub(1))
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        let mut out = format!(
            "{}: {}\n  {} {code}\n  {} {before}{}",
            self.where_(paint),
            self.message,
            paint.grey(&format!("{number} |")),
            paint.grey(&format!("{gutter} |")),
            paint.red("^"),
        );
        self.add_trace(&mut out, |call| match &call.file {
            Some(file) => format!(", called at {file} line {}", call.pos.line),
            None => format!(", called at line {}", call.pos.line),
        });
        self.add_hint(&mut out, paint);
        out
    }

    /// `in tax(), called at line 9` for each function, innermost first.
    /// The same call many times in a row (a function calling itself) is
    /// one line: `in count(), called at line 2 (999 times)`.
    fn add_trace(&self, out: &mut String, place: impl Fn(&Call) -> String) {
        let mut groups: Vec<(&Call, usize)> = Vec::new();
        for call in &self.trace {
            match groups.last_mut() {
                Some((last, times)) if *last == call => *times += 1,
                _ => groups.push((call, 1)),
            }
        }
        for (call, times) in groups.iter().take(MAX_TRACE) {
            let repeat = if *times > 1 {
                format!(" ({times} times)")
            } else {
                String::new()
            };
            out.push_str(&format!("\n  in {}(){}{repeat}", call.name, place(call)));
        }
        if groups.len() > MAX_TRACE {
            let more: usize = groups[MAX_TRACE..].iter().map(|(_, times)| times).sum();
            let word = if more == 1 { "call" } else { "calls" };
            out.push_str(&format!("\n  ...and {more} more {word}"));
        }
    }

    fn add_hint(&self, out: &mut String, paint: Paint) {
        if let Some(hint) = &self.hint {
            out.push_str(&format!("\n  {}", paint.green(&format!("hint: {hint}"))));
        }
    }
}

impl fmt::Display for ZunoError {
    /// One line with the line number (and any calls and hint below it),
    /// for the prompt when several lines were typed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.long_without_code(Paint::Plain))
    }
}

impl ZunoError {
    pub fn long_without_code(&self, paint: Paint) -> String {
        let mut out = format!("{}: {}", self.where_(paint), self.message);
        self.add_trace(&mut out, |_| String::new());
        self.add_hint(&mut out, paint);
        out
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
    fn hints_and_calls_come_after_the_code() {
        let source = "fn f(a) {\n  return a / 0\n}\nprint(f(3))\n";
        let e = ZunoError::new(Pos::new(2, 12), "division by zero")
            .called_from("f", Pos::new(4, 7), None)
            .hint("check the number first");
        assert_eq!(
            e.with_code(source),
            "error at line 2, col 12: division by zero\n  2 |   return a / 0\n    |            ^\n  \
             in f(), called at line 4\n  hint: check the number first"
        );
        assert_eq!(
            e.short(),
            "error at 12: division by zero\n  in f()\n  hint: check the number first"
        );
    }

    #[test]
    fn long_traces_are_cut_short() {
        let mut e = ZunoError::new(Pos::new(1, 1), "too deep");
        for line in 1..=10 {
            e = e.called_from("count", Pos::new(line, 1), None);
        }
        let text = e.short();
        assert_eq!(text.matches("in count()").count(), MAX_TRACE);
        assert!(text.ends_with("...and 6 more calls"));
    }

    #[test]
    fn repeated_calls_are_one_line() {
        let mut e = ZunoError::new(Pos::new(2, 10), "too deep");
        for _ in 0..999 {
            e = e.called_from("count", Pos::new(2, 10), None);
        }
        e = e.called_from("count", Pos::new(4, 7), None);
        assert_eq!(
            e.with_code("fn count(n) {\n  return count(n + 1)\n}\nprint(count(1))"),
            "error at line 2, col 10: too deep\n  2 |   return count(n + 1)\n    |          ^\n  \
             in count(), called at line 2 (999 times)\n  in count(), called at line 4"
        );
    }

    #[test]
    fn colours_only_when_asked() {
        let e = ZunoError::new(Pos::new(1, 1), "oops").hint("try this");
        assert!(!e.short().contains('\x1b'));
        let painted = e.short_painted(Paint::Colour);
        assert!(painted.starts_with("\x1b[1;31merror\x1b[0m"));
        assert!(painted.contains("\x1b[32mhint: try this\x1b[0m"));
    }

    #[test]
    fn the_marker_follows_tabs() {
        let e = ZunoError::new(Pos::new(1, 3), "oops");
        assert!(e.with_code("\tx$").ends_with("| \t ^"));
    }
}
