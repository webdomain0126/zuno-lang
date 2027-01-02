//! Help for people who know other languages: words and symbols from
//! Python, JavaScript, C and others, with what to write in Zuno instead.
//!
//! These only change the error message for code that is already a
//! mistake. They never make other code a mistake.

/// A word from another language used as a value, like `null` or `True`.
/// Gives back the message and the hint.
pub fn value_word(word: &str) -> Option<(String, String)> {
    let found = |m: &str, h: &str| Some((m.to_string(), h.to_string()));
    match word {
        "null" | "nil" | "None" | "undefined" | "NULL" | "Nothing" => found(
            &format!("Zuno has no '{word}'"),
            "every name needs a real value, like 0 or \"\"",
        ),
        "True" | "TRUE" => found(&format!("Zuno doesn't know '{word}'"), "write true"),
        "False" | "FALSE" => found(&format!("Zuno doesn't know '{word}'"), "write false"),
        _ => None,
    }
}

/// A word from another language at the start of an instruction, like
/// `def tax(p) {` or `elif x > 2 {`. `next` is the name that comes after
/// it, if there is one (`tax` in `def tax`).
pub fn statement_word(word: &str, next: Option<&str>) -> Option<(String, String)> {
    let name = next.unwrap_or("x");
    let unknown = format!("Zuno doesn't know '{word}'");
    let hint = match word {
        "def" | "func" | "function" | "fun" | "sub" => {
            format!("use 'fn' to make a function, like: fn {name}(...) {{")
        }
        "elif" | "elsif" | "elseif" => {
            "use 'else if', right after the '}', like: } else if x > 2 {".to_string()
        }
        "const" | "val" => {
            format!("use 'let' for a value that never changes, like: let {name} = 0")
        }
        "int" | "float" | "double" | "string" | "str" | "bool" | "char" | "long" | "auto" => {
            let zuno = match word {
                "int" | "float" | "double" | "long" => Some("number"),
                "string" | "str" | "char" => Some("text"),
                "bool" => Some("bool"),
                _ => None,
            };
            let hint = match zuno {
                Some(t) => format!("write: let {name}: {t} = ... (or just let {name} = ...)"),
                None => format!("just write: let {name} = ... (or var if it changes)"),
            };
            return Some((
                format!("Zuno doesn't write types like '{word}' first"),
                hint,
            ));
        }
        "switch" | "match" | "case" => "use if ... else if ... else".to_string(),
        "import" | "include" | "require" | "using" | "from" => {
            return Some((
                format!("Zuno has no '{word}'"),
                format!("to use another file, write: use {name}"),
            ));
        }
        "echo" | "puts" | "println" | "printf" | "say" => {
            let example = next.map_or("\"hi\"".to_string(), str::to_string);
            format!("use print, like: print({example})")
        }
        "foreach" => "use for, like: for p in prices {".to_string(),
        "until" | "loop" | "do" | "repeat" => "use while, like: while x < 10 {".to_string(),
        _ => return None,
    };
    Some((unknown, hint))
}

/// `x++`, `x += 2` and friends. `op` is the symbol, like `++` or `+=`.
pub fn short_change(name: &str, op: &str) -> (String, String) {
    let sign = &op[..1];
    let amount = if op.ends_with('=') { "..." } else { "1" };
    (
        format!("Zuno has no '{op}'"),
        format!("write it in full: {name} = {name} {sign} {amount}"),
    )
}

/// `prices.apple`, `cart.push(5)`, `name.length`: Zuno uses tools like
/// `len(name)` and brackets like `prices["apple"]` instead of dots.
pub fn dot(name: &str, word: &str) -> (String, String) {
    let hint = match word {
        "push" | "append" | "add" => format!("use add({name}, ...)"),
        "length" | "len" | "size" | "count" => format!("use len({name})"),
        "keys" | "values" | "sort" | "upper" | "lower" | "trim" => format!("use {word}({name})"),
        "remove" => format!("use remove({name}, ...)"),
        "contains" | "includes" | "has" | "has_key" => format!("use has({name}, ...)"),
        "split" | "join" => format!("use {word}({name}, ...)"),
        "toUpperCase" => format!("use upper({name})"),
        "toLowerCase" => format!("use lower({name})"),
        _ => format!("to look up a name in a map, write {name}[\"{word}\"]"),
    };
    ("Zuno doesn't use '.' after a name".to_string(), hint)
}

/// A word that is not a Zuno type, after `:` or `->`. Types from other
/// languages get the Zuno word.
pub fn type_word(word: &str) -> (String, String) {
    let zuno = match word {
        "int" | "integer" | "float" | "double" | "decimal" | "long" | "i32" | "i64" | "u32"
        | "u64" | "f32" | "f64" | "usize" | "Number" | "num" => "number",
        "string" | "str" | "String" | "char" | "Text" => "text",
        "boolean" | "Boolean" | "Bool" => "bool",
        "array" | "Array" | "Vec" | "vec" | "List" => "list of ...",
        "dict" | "Dict" | "object" | "HashMap" | "Map" | "Record" => "map of ...",
        _ => {
            let close = crate::interpreter::closest(
                word,
                ["number", "text", "bool", "list", "map"].into_iter(),
            );
            let hint = match close {
                Some(close) => format!("did you mean '{close}'?"),
                None => "the types are: number, text, bool, list of ..., map of ...".to_string(),
            };
            return (format!("'{word}' is not a type"), hint);
        }
    };
    let extra = if zuno == "number" {
        " (Zuno has one kind of number, and it is exact)"
    } else {
        ""
    };
    (
        format!("Zuno has no '{word}' type"),
        format!("write: {zuno}{extra}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_from_other_languages() {
        assert_eq!(value_word("null").unwrap().0, "Zuno has no 'null'");
        assert_eq!(value_word("True").unwrap().1, "write true");
        assert_eq!(value_word("False").unwrap().1, "write false");
        assert_eq!(value_word("price"), None);
    }

    #[test]
    fn instructions_from_other_languages() {
        let (message, hint) = statement_word("def", Some("tax")).unwrap();
        assert_eq!(message, "Zuno doesn't know 'def'");
        assert_eq!(hint, "use 'fn' to make a function, like: fn tax(...) {");
        assert!(statement_word("elif", None).unwrap().1.contains("else if"));
        assert!(
            statement_word("int", Some("n"))
                .unwrap()
                .1
                .contains("let n =")
        );
        assert_eq!(statement_word("price", Some("x")), None);
    }

    #[test]
    fn dots_from_other_languages() {
        assert_eq!(dot("cart", "push").1, "use add(cart, ...)");
        assert_eq!(dot("name", "length").1, "use len(name)");
        assert_eq!(
            dot("prices", "apple").1,
            "to look up a name in a map, write prices[\"apple\"]"
        );
    }

    #[test]
    fn short_changes() {
        assert_eq!(
            short_change("x", "++"),
            (
                "Zuno has no '++'".to_string(),
                "write it in full: x = x + 1".to_string()
            )
        );
        assert_eq!(
            short_change("total", "*=").1,
            "write it in full: total = total * ..."
        );
    }
}
