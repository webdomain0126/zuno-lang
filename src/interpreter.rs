//! Part 3 of Zuno: the interpreter.
//!
//! The interpreter walks the tree from the parser and calculates the
//! answer. Deeper parts of the tree are calculated first:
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

use std::fmt;

use num_traits::Zero;

use crate::number::Number;
use crate::parser::{BinaryOp, Expr};

/// A calculation that has no answer, like dividing by zero.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeError {
    /// Position of the operator that failed, counting from 1.
    pub pos: usize,
    pub message: String,
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error at {}: {}", self.pos, self.message)
    }
}

/// Calculates the value of a tree.
pub fn evaluate(expr: &Expr) -> Result<Number, RuntimeError> {
    match expr {
        // A number is simply its own value.
        Expr::Number(value) => Ok(value.clone()),

        // A minus in front: calculate the inside, then flip the sign.
        Expr::Negate(inner) => Ok(-evaluate(inner)?),

        // Calculate the left side, then the right side, then join them.
        Expr::Binary {
            op,
            left,
            right,
            pos,
        } => {
            let left = evaluate(left)?;
            let right = evaluate(right)?;
            match op {
                BinaryOp::Add => Ok(left + right),
                BinaryOp::Subtract => Ok(left - right),
                BinaryOp::Multiply => Ok(left * right),
                BinaryOp::Divide => {
                    if right.is_zero() {
                        return Err(RuntimeError {
                            pos: *pos,
                            message: "division by zero".to_string(),
                        });
                    }
                    Ok(left / right)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;
    use crate::number::format;
    use crate::parser::parse;

    /// Runs a line all the way and shows the answer.
    fn calc(text: &str) -> String {
        let tree = parse(&tokenize(text).unwrap()).unwrap();
        format(&evaluate(&tree).unwrap())
    }

    fn error(text: &str) -> RuntimeError {
        let tree = parse(&tokenize(text).unwrap()).unwrap();
        evaluate(&tree).unwrap_err()
    }

    #[test]
    fn the_four_operations() {
        assert_eq!(calc("2 + 3"), "5");
        assert_eq!(calc("10 - 4"), "6");
        assert_eq!(calc("6 * 7"), "42");
        assert_eq!(calc("10 / 4"), "2.5");
    }

    #[test]
    fn the_order_rules() {
        assert_eq!(calc("1 + 2 * 3"), "7");
        assert_eq!(calc("(1 + 2) * 3"), "9");
        assert_eq!(calc("8 - 2 * 3"), "2");
        assert_eq!(calc("10 - 3 - 2"), "5");
        assert_eq!(calc("6 / 2 / 3"), "1");
    }

    #[test]
    fn negative_numbers() {
        assert_eq!(calc("-5 + 2"), "-3");
        assert_eq!(calc("--5"), "5");
        assert_eq!(calc("3 * -2"), "-6");
        assert_eq!(calc("-(1 + 2) * 2"), "-6");
        assert_eq!(calc("1 - 1"), "0");
        assert_eq!(calc("-0"), "0");
    }

    #[test]
    fn decimals_are_exact() {
        assert_eq!(calc("0.1 + 0.2"), "0.3");
        assert_eq!(calc("0.3 - 0.1"), "0.2");
        assert_eq!(calc("1.1 * 1.1"), "1.21");
        assert_eq!(calc("0.1 * 3"), "0.3");
    }

    #[test]
    fn fractions_stay_exact_inside() {
        assert_eq!(calc("1 / 3 * 3"), "1");
        assert_eq!(calc("10 / 3 * 3"), "10");
        assert_eq!(calc("2 / 3 + 1 / 3"), "1");
        assert_eq!(calc("10 / 3"), "3.333333333333333333333333333333…");
    }

    #[test]
    fn no_size_limit() {
        let nines = "99999999999999999999999999999999";
        assert_eq!(
            calc(&format!("{nines} * {nines}")),
            "9999999999999999999999999999999800000000000000000000000000000001"
        );
    }

    #[test]
    fn division_by_zero_points_at_the_slash() {
        let e = error("8 / 0");
        assert_eq!(e.to_string(), "error at 3: division by zero");
        assert_eq!(error("1 + 2 / (3 - 3)").pos, 7);
        assert_eq!(error("5 / 0.0").message, "division by zero");
    }

    #[test]
    fn zero_divided_by_something_is_fine() {
        assert_eq!(calc("0 / 5"), "0");
    }
}
