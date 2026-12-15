//! Part 3 of Zuno: the interpreter.
//!
//! The interpreter runs the instructions from top to bottom. It has a
//! memory: a table of variables, each with its value and whether it may
//! change (`var`) or not (`let`).
//!
//! Values are trees, calculated from the bottom up:
//!
//! ```text
//!       +          step 1: 2 * 3 = 6
//!      / \         step 2: 1 + 6 = 7
//!     1   *
//!        / \
//!       2   3
//! ```
//!
//! All numbers are exact (see `number.rs`), so nothing is ever rounded.

use std::collections::HashMap;

use num_traits::Zero;

use crate::error::{Pos, ZunoError};
use crate::number::{self, Number};
use crate::parser::{BinaryOp, Expr, Stmt};

/// One remembered variable.
#[derive(Debug, Clone)]
struct Variable {
    value: Number,
    /// `true` for `var`, `false` for `let`.
    can_change: bool,
}

/// What an instruction shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// Nothing to show (like `let price = 120`).
    Nothing,
    /// `print(...)` wants this shown, always.
    Printed(String),
    /// A plain value like `price * 3`: the `zuno>` prompt shows it,
    /// a file does not.
    Value(String),
}

/// Runs instructions and remembers variables between them.
#[derive(Debug, Default)]
pub struct Interpreter {
    variables: HashMap<String, Variable>,
}

impl Interpreter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs one instruction. If it fails, nothing in the memory changes.
    pub fn execute(&mut self, stmt: &Stmt) -> Result<Output, ZunoError> {
        match stmt {
            Stmt::Let {
                name,
                can_change,
                value,
                pos,
            } => {
                if self.variables.contains_key(name) {
                    return Err(ZunoError::new(*pos, format!("'{name}' already exists")));
                }
                let value = self.evaluate(value)?;
                self.variables.insert(
                    name.clone(),
                    Variable {
                        value,
                        can_change: *can_change,
                    },
                );
                Ok(Output::Nothing)
            }

            Stmt::Assign { name, value, pos } => {
                match self.variables.get(name) {
                    None => return Err(self.unknown_name(name, *pos)),
                    Some(v) if !v.can_change => {
                        return Err(ZunoError::new(
                            *pos,
                            format!(
                                "'{name}' is fixed (made with let). Use var if it should change."
                            ),
                        ));
                    }
                    Some(_) => {}
                }
                let value = self.evaluate(value)?;
                if let Some(variable) = self.variables.get_mut(name) {
                    variable.value = value;
                }
                Ok(Output::Nothing)
            }

            Stmt::Print { value } => Ok(Output::Printed(number::format(&self.evaluate(value)?))),

            Stmt::Value { value } => Ok(Output::Value(number::format(&self.evaluate(value)?))),
        }
    }

    /// Calculates the value of a tree.
    pub fn evaluate(&self, expr: &Expr) -> Result<Number, ZunoError> {
        match expr {
            // A number is simply its own value.
            Expr::Number(value) => Ok(value.clone()),

            // A name: look it up in the memory.
            Expr::Variable { name, pos } => match self.variables.get(name) {
                Some(variable) => Ok(variable.value.clone()),
                None => Err(self.unknown_name(name, *pos)),
            },

            // A minus in front: calculate the inside, then flip the sign.
            Expr::Negate(inner) => Ok(-self.evaluate(inner)?),

            // Calculate the left side, then the right side, then join them.
            Expr::Binary {
                op,
                left,
                right,
                pos,
            } => {
                let left = self.evaluate(left)?;
                let right = self.evaluate(right)?;
                match op {
                    BinaryOp::Add => Ok(left + right),
                    BinaryOp::Subtract => Ok(left - right),
                    BinaryOp::Multiply => Ok(left * right),
                    BinaryOp::Divide => {
                        if right.is_zero() {
                            return Err(ZunoError::new(*pos, "division by zero"));
                        }
                        Ok(left / right)
                    }
                }
            }
        }
    }

    /// The error for a name that was never created, with a suggestion if
    /// a known name looks almost the same (like `prise` and `price`).
    fn unknown_name(&self, name: &str, pos: Pos) -> ZunoError {
        let message = match self.closest_name(name) {
            Some(close) => format!("'{name}' doesn't exist. Did you mean '{close}'?"),
            None => format!("'{name}' doesn't exist. Create it first, like: let {name} = 0"),
        };
        ZunoError::new(pos, message)
    }

    /// The known name that is closest to `name`, if it is close enough to
    /// be a typo: at most 2 letters different, and fewer than all of them.
    fn closest_name(&self, name: &str) -> Option<&str> {
        let limit = 2.min(name.chars().count().saturating_sub(1));
        self.variables
            .keys()
            .map(|known| (edit_distance(name, known), known.as_str()))
            .filter(|(distance, _)| *distance <= limit)
            .min() // smallest distance; ties go to the first name A–Z
            .map(|(_, known)| known)
    }
}

/// How many single-letter changes (add, remove, replace) turn `a` into `b`.
/// `prise` → `price` is 1. Upper and lower case count as different letters.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let replace = previous[j] + usize::from(ca != cb);
            let remove = previous[j + 1] + 1;
            let add = current[j] + 1;
            current.push(replace.min(remove).min(add));
        }
        previous = current;
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;
    use crate::parser::parse;

    /// Runs code and returns everything it showed (printed and plain
    /// values), or the first error in its short form.
    fn run(code: &str) -> Result<Vec<String>, String> {
        let mut interpreter = Interpreter::new();
        let program = parse(&tokenize(code).map_err(|e| e.short())?).map_err(|e| e.short())?;
        let mut shown = Vec::new();
        for stmt in &program {
            match interpreter.execute(stmt).map_err(|e| e.short())? {
                Output::Nothing => {}
                Output::Printed(text) | Output::Value(text) => shown.push(text),
            }
        }
        Ok(shown)
    }

    /// The answer of a single calculation.
    fn calc(code: &str) -> String {
        run(code).unwrap().join("\n")
    }

    fn error(code: &str) -> String {
        run(code).unwrap_err()
    }

    // ---- V1: calculating ----

    #[test]
    fn the_four_operations_and_order() {
        assert_eq!(calc("2 + 3"), "5");
        assert_eq!(calc("10 / 4"), "2.5");
        assert_eq!(calc("1 + 2 * 3"), "7");
        assert_eq!(calc("(1 + 2) * 3"), "9");
        assert_eq!(calc("10 - 3 - 2"), "5");
        assert_eq!(calc("-(1 + 2) * 2"), "-6");
    }

    #[test]
    fn exact_numbers() {
        assert_eq!(calc("0.1 + 0.2"), "0.3");
        assert_eq!(calc("1 / 3 * 3"), "1");
        assert_eq!(calc("10 / 3"), "3.333333333333333333333333333333…");
    }

    #[test]
    fn division_by_zero_points_at_the_slash() {
        assert_eq!(error("8 / 0"), "error at 3: division by zero");
    }

    // ---- V2: variables ----

    #[test]
    fn let_remembers_a_value() {
        assert_eq!(calc("let price = 120\nprice * 3"), "360");
    }

    #[test]
    fn var_can_change() {
        let code = "var total = 0\ntotal = total + 120\ntotal = total + 80\nprint(total)";
        assert_eq!(calc(code), "200");
    }

    #[test]
    fn the_shop_example() {
        let code = "let tax = 0.15\nvar total = 0\ntotal = total + 120\ntotal = total + 80\nprint(total)\nprint(total * (1 + tax))";
        assert_eq!(run(code).unwrap(), vec!["200", "230"]);
    }

    #[test]
    fn let_is_fixed() {
        assert_eq!(
            error("let tax = 0.15\ntax = 0.20"),
            "error at 1: 'tax' is fixed (made with let). Use var if it should change."
        );
    }

    #[test]
    fn a_name_can_be_created_only_once() {
        assert_eq!(
            error("let price = 1\nlet price = 2"),
            "error at 5: 'price' already exists"
        );
        assert_eq!(
            error("var price = 1\nlet price = 2"),
            "error at 5: 'price' already exists"
        );
    }

    #[test]
    fn did_you_mean() {
        assert_eq!(
            error("let price = 100\nprint(prise)"),
            "error at 7: 'prise' doesn't exist. Did you mean 'price'?"
        );
        assert_eq!(
            error("var price = 100\nprise = 120"),
            "error at 1: 'prise' doesn't exist. Did you mean 'price'?"
        );
        assert_eq!(
            error("let price = 1\nPrice + 1"),
            "error at 1: 'Price' doesn't exist. Did you mean 'price'?"
        );
    }

    #[test]
    fn no_suggestion_when_nothing_is_close() {
        assert_eq!(
            error("let price = 1\ntotal + 1"),
            "error at 1: 'total' doesn't exist. Create it first, like: let total = 0"
        );
        // Short names are not "corrected" into other short names.
        assert_eq!(
            error("let a = 1\nb"),
            "error at 1: 'b' doesn't exist. Create it first, like: let b = 0"
        );
    }

    #[test]
    fn a_failed_instruction_changes_nothing() {
        let mut interpreter = Interpreter::new();
        let mut step = |code: &str| {
            let program = parse(&tokenize(code).unwrap()).unwrap();
            interpreter.execute(&program[0])
        };
        assert!(step("let price = 1 / 0").is_err());
        // `price` was not created, so it can be created now.
        assert!(step("let price = 5").is_ok());
        assert!(step("var total = 1").is_ok());
        assert!(step("total = total / 0").is_err());
        assert_eq!(step("total").unwrap(), Output::Value("1".to_string()));
    }

    #[test]
    fn using_a_variable_in_its_own_creation_is_a_mistake() {
        assert_eq!(
            error("let x = x + 1"),
            "error at 9: 'x' doesn't exist. Create it first, like: let x = 0"
        );
    }

    #[test]
    fn print_and_plain_values_are_shown() {
        let mut interpreter = Interpreter::new();
        let program = parse(&tokenize("let a = 2\nprint(a)\na * 2").unwrap()).unwrap();
        let outputs: Vec<Output> = program
            .iter()
            .map(|s| interpreter.execute(s).unwrap())
            .collect();
        assert_eq!(
            outputs,
            vec![
                Output::Nothing,
                Output::Printed("2".to_string()),
                Output::Value("4".to_string())
            ]
        );
    }

    #[test]
    fn edit_distances() {
        assert_eq!(edit_distance("prise", "price"), 1);
        assert_eq!(edit_distance("total", "totl"), 1);
        assert_eq!(edit_distance("tax", "tax"), 0);
        assert_eq!(edit_distance("abc", ""), 3);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }
}
