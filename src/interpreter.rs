//! Part 3 of Zuno: the interpreter.
//!
//! The interpreter runs the instructions from top to bottom. It has a
//! memory (a notebook) of variables, each with its value and whether it may
//! change (`var`) or not (`let`), and a list of functions.
//!
//! - Variables made inside a block `{ }` disappear when the block ends.
//! - A function sees only its own parameters and variables (and other
//!   functions), never the variables of the code that calls it. What it
//!   needs, you give it.
//!
//! - Lists hold one kind of value, count from 1, and are copied: after
//!   `var b = a`, changing `b` never changes `a`. (Inside, the copy is only
//!   made when one of them really changes, so copying is cheap.)
//!
//! Values are trees, calculated from the bottom up. All numbers are exact
//! (see `number.rs`), so nothing is ever rounded.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use indexmap::IndexMap;

use num_bigint::BigInt;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::error::{Pos, SourceFile, ZunoError};
use crate::files;
use crate::hints;
use crate::lexer;
use crate::lexer::quoted;
use crate::number::{self, Number};
use crate::parser::{self, BinaryOp, Expr, Function, LogicOp, Stmt, Type};

/// A Zuno value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(Number),
    Bool(bool),
    Text(String),
    /// A list. Shared inside until one copy changes (`Rc::make_mut`).
    List(Rc<List>),
    /// A map from names (text) to values, in the order they were added.
    /// Shared inside like a list.
    Map(Rc<Map>),
}

/// The items of a list, and how deep lists go inside it (`[1]` is 1 deep,
/// `[[1]]` is 2 deep), so the depth can be checked without looking inside.
#[derive(Debug, Clone)]
pub struct List {
    items: Vec<Value>,
    depth: usize,
}

impl PartialEq for List {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl List {
    fn new(items: Vec<Value>) -> Self {
        let depth = 1 + items.iter().map(Value::depth).max().unwrap_or(0);
        List { items, depth }
    }

    /// Works out the depth again after the items changed.
    fn update_depth(&mut self) {
        self.depth = 1 + self.items.iter().map(Value::depth).max().unwrap_or(0);
    }
}

/// The names and values of a map, in the order they were added, and how
/// deep lists and maps go inside it.
#[derive(Debug, Clone)]
pub struct Map {
    entries: IndexMap<String, Value>,
    depth: usize,
}

/// Two maps are equal when they have the same names with the same values,
/// in any order.
impl PartialEq for Map {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

impl Map {
    fn new(entries: IndexMap<String, Value>) -> Self {
        let depth = 1 + entries.values().map(Value::depth).max().unwrap_or(0);
        Map { entries, depth }
    }

    fn update_depth(&mut self) {
        self.depth = 1 + self.entries.values().map(Value::depth).max().unwrap_or(0);
    }

    /// The kind of the values, if there are any: a map holds one kind.
    fn first(&self) -> Option<&Value> {
        self.entries.values().next()
    }
}

/// How deep lists may go inside each other, so a loop like
/// `x = [x]` cannot crash Zuno.
pub const MAX_LIST_DEPTH: usize = 200;

fn too_deep(pos: Pos) -> ZunoError {
    ZunoError::new(
        pos,
        format!(
            "too deep: lists and maps can go at most {MAX_LIST_DEPTH} levels inside each other"
        ),
    )
}

impl Value {
    /// How the value is shown: `7`, `2.5`, `true`, `Hello` (text without
    /// its quotes), `[1, 2, 3]`, `["Sat", "Sun"]` (text in a list keeps
    /// its quotes, so the items are easy to see).
    pub fn show(&self) -> String {
        match self {
            Value::Number(n) => number::format(n),
            Value::Bool(b) => b.to_string(),
            Value::Text(t) => t.clone(),
            Value::List(list) => {
                let items: Vec<String> = list
                    .items
                    .iter()
                    .map(|item| match item {
                        Value::Text(t) => quoted(t),
                        other => other.show(),
                    })
                    .collect();
                format!("[{}]", items.join(", "))
            }
            Value::Map(map) => {
                let entries: Vec<String> = map
                    .entries
                    .iter()
                    .map(|(name, value)| match value {
                        Value::Text(t) => format!("{}: {}", quoted(name), quoted(t)),
                        other => format!("{}: {}", quoted(name), other.show()),
                    })
                    .collect();
                format!("{{{}}}", entries.join(", "))
            }
        }
    }

    /// What kind of value it is, for error messages.
    fn kind(&self) -> &'static str {
        match self {
            Value::Number(_) => "a number",
            Value::Bool(_) => "true/false",
            Value::Text(_) => "text",
            Value::List(_) => "a list",
            Value::Map(_) => "a map",
        }
    }

    /// The same, for many: what a list holds.
    fn kinds(&self) -> &'static str {
        match self {
            Value::Number(_) => "numbers",
            Value::Bool(_) => "true/false values",
            Value::Text(_) => "text",
            Value::List(_) => "lists",
            Value::Map(_) => "maps",
        }
    }

    /// How deep lists and maps go inside this value: 0 for a number,
    /// true/false or text.
    fn depth(&self) -> usize {
        match self {
            Value::List(list) => list.depth,
            Value::Map(map) => map.depth,
            _ => 0,
        }
    }

    /// Are both values the same kind (number, true/false, text, list, map)?
    fn same_kind(&self, other: &Value) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// One remembered variable.
#[derive(Debug, Clone)]
struct Variable {
    value: Value,
    /// `true` for `var`, `false` for `let` (and for parameters and `for`
    /// counters).
    can_change: bool,
    /// The type, if one was written (`var price: number = 120`): every new
    /// value is checked against it.
    kind: Option<Type>,
}

type Scope = HashMap<String, Variable>;

/// What happens after an instruction: go on, or leave the function.
enum Flow {
    Next,
    Return(Option<Value>),
}

/// Functions built into Zuno:
/// - `text(5)` turns a value into text
/// - `len("Tisa")` counts the letters in a text (or the items in a list)
/// - `add(cart, 80)` adds an item to the end of a list, and
///   `remove(cart, 2)` removes item number 2
/// - `sum`, `min`, `max` of a list; `has(list, item)`; `sort(list)` gives
///   back a sorted copy
/// - `round(x)` and `round(x, 2)`: school rounding (2.5 → 3)
/// - files (only in the program's folder): `read`, `write`, `append`,
///   `lines`, `exists`
/// - text: `number("12.5")`, `split`, `join`, `trim`, `upper`, `lower`
/// - maps: `keys(prices)` and `values(prices)` give back lists; `len`,
///   `has` and `remove` work on maps too
pub const BUILT_IN: [&str; 23] = [
    "text", "len", "add", "remove", "sum", "min", "max", "has", "sort", "round", "read", "write",
    "append", "lines", "exists", "number", "split", "join", "trim", "upper", "lower", "keys",
    "values",
];

/// The most decimals `round` can keep.
pub const MAX_DECIMALS: u32 = 100;

/// The deepest that function calls may go inside each other.
pub const MAX_CALLS: usize = 1_000;

/// The deepest that calculations (and calls) may go in total. Together
/// with the big stack in `main.rs`, this means Zuno explains instead of
/// crashing.
pub const MAX_DEPTH: usize = 20_000;

/// Runs instructions and remembers variables and functions between them.
#[derive(Debug, Default)]
pub struct Interpreter {
    /// Variables made at the top level, outside any block or function.
    globals: Scope,
    functions: HashMap<String, Rc<Function>>,
    /// The blocks we are inside right now (innermost last). Inside a
    /// function, the first one holds its parameters.
    scopes: Vec<Scope>,
    /// Are we running a function right now? Then the top-level variables
    /// are out of sight.
    in_function: bool,
    calls: usize,
    depth: usize,
    /// The program's folder: the only place its files can be.
    folder: PathBuf,
    /// Files used with `use`, like "tools.zn", with their code. Each is
    /// loaded once.
    modules: HashMap<String, Rc<str>>,
    /// Files being loaded right now, outermost first: to catch two files
    /// that use each other.
    loading: Vec<String>,
    /// The used file whose code is running (None: the program itself).
    current_file: Option<String>,
    /// Where the names from used files come from: "tax" → "tools.zn".
    origins: HashMap<String, String>,
    /// The running function's name and what it must give back, if it has
    /// `-> type`.
    returns: Option<(String, Type)>,
}

impl Interpreter {
    pub fn new() -> Self {
        Self::default()
    }

    /// An interpreter whose program lives in `folder`: `read("a.txt")`
    /// means the file `a.txt` in that folder.
    pub fn in_folder(folder: PathBuf) -> Self {
        Self {
            folder,
            ..Self::default()
        }
    }

    /// Runs one top-level instruction. `show` receives each printed line
    /// as soon as it is printed. A plain value (like `price * 3`, or a call
    /// that gives a value back) is returned, so the `zuno>` prompt can show
    /// it.
    pub fn execute(
        &mut self,
        stmt: &Stmt,
        show: &mut dyn FnMut(&str),
    ) -> Result<Option<Value>, ZunoError> {
        let result = match stmt {
            Stmt::Value {
                value: Expr::Call { name, args, pos },
            } => self.call(name, args, *pos, show),
            Stmt::Value { value } => self.evaluate(value, show).map(Some),
            Stmt::Fn(function) => self.define(function).map(|_| None),
            _ => self.run(stmt, show).map(|_| None),
        };
        if result.is_err() {
            // A mistake can stop us in the middle of a block or a call:
            // tidy up, so the next instruction starts fresh.
            self.scopes.clear();
            self.in_function = false;
            self.calls = 0;
            self.depth = 0;
        }
        result
    }

    /// Adds a function. Used for every `fn` in a file before anything runs,
    /// so a function can be used above the place where it is written.
    pub fn define(&mut self, function: &Rc<Function>) -> Result<(), ZunoError> {
        if BUILT_IN.contains(&function.name.as_str()) {
            return Err(built_in_name(&function.name, function.pos));
        }
        if self.is_known(&function.name) {
            return Err(self.clash(&function.name, function.pos));
        }
        self.functions
            .insert(function.name.clone(), Rc::clone(function));
        if let Some(file) = &self.current_file {
            self.origins.insert(function.name.clone(), file.clone());
        }
        Ok(())
    }

    /// `'tax' already exists`, saying which file it comes from.
    fn clash(&self, name: &str, pos: Pos) -> ZunoError {
        let error = ZunoError::new(pos, format!("'{name}' already exists"));
        match (self.origins.get(name), &self.current_file) {
            (Some(file), _) => {
                error.hint(format!("'{name}' comes from {file}: choose another name"))
            }
            (None, Some(_)) => error.hint(format!(
                "the program also has a '{name}': rename one of them"
            )),
            (None, None) => error,
        }
    }

    // ---- use ----

    /// `use tools`: the functions and `let` values of `tools.zn`, from the
    /// program's folder (or a folder inside it: `use shop/tools`).
    fn use_file(
        &mut self,
        path: &[String],
        pos: Pos,
        show: &mut dyn FnMut(&str),
    ) -> Result<(), ZunoError> {
        let name = format!("{}.zn", path.join("/"));
        if self.modules.contains_key(&name) {
            return Ok(()); // already used: each file is loaded once
        }
        if let Some(start) = self.loading.iter().position(|n| *n == name) {
            // "a.zn uses b.zn, which uses a.zn"
            let mut rest: Vec<&str> = self.loading[start + 1..]
                .iter()
                .map(String::as_str)
                .collect();
            rest.push(&name);
            return Err(ZunoError::new(
                pos,
                format!(
                    "these files use each other in a circle: {} uses {}",
                    self.loading[start],
                    rest.join(", which uses ")
                ),
            )
            .hint("put what they share in a third file, and let both use that one"));
        }
        let text: Rc<str> = files::read(&self.folder, &name)
            .map_err(|message| ZunoError::new(pos, message))?
            .into();

        self.loading.push(name.clone());
        let saved = self.current_file.replace(name.clone());
        let result = self.load(&text, show);
        self.current_file = saved;
        self.loading.pop();
        result.map_err(|e| {
            e.in_file(Some(SourceFile {
                name: name.clone(),
                text: Rc::clone(&text),
            }))
        })?;
        self.modules.insert(name, text);
        Ok(())
    }

    /// Runs a used file: its own `use` lines, then its functions, then its
    /// `let` values. Anything else would run hidden code, so it is a mistake.
    fn load(&mut self, text: &str, show: &mut dyn FnMut(&str)) -> Result<(), ZunoError> {
        let program = parser::parse_lines(&lexer::tokenize(text)?)?;
        for (pos, stmt) in &program {
            match stmt {
                Stmt::Use { .. }
                | Stmt::Fn(_)
                | Stmt::Let {
                    can_change: false, ..
                } => {}
                Stmt::Let { pos, .. } => {
                    return Err(ZunoError::new(
                        *pos,
                        "a file used with 'use' can't share 'var' values",
                    )
                    .hint("use let: values shared between files never change"));
                }
                _ => {
                    return Err(ZunoError::new(
                        *pos,
                        "a file used with 'use' can only have fn, let and use",
                    )
                    .hint("move this into the program that uses the file"));
                }
            }
        }
        for (_, stmt) in &program {
            if let Stmt::Use { path, pos } = stmt {
                self.use_file(path, *pos, show)?;
            }
        }
        for (_, stmt) in &program {
            if let Stmt::Fn(function) = stmt {
                self.define(function)?;
            }
        }
        for (_, stmt) in &program {
            if let Stmt::Let { name, .. } = stmt {
                self.execute(stmt, show)?;
                let file = self.current_file.clone().expect("set by use_file");
                self.origins.insert(name.clone(), file);
            }
        }
        Ok(())
    }

    /// The code of a used file, to show the line of a mistake in it.
    fn source_file(&self, name: &str) -> Option<SourceFile> {
        // A file still loading isn't in `modules` yet: its mistakes are
        // placed by use_file instead.
        self.modules.get(name).map(|text| SourceFile {
            name: name.to_string(),
            text: Rc::clone(text),
        })
    }

    // ---- instructions ----

    fn run(&mut self, stmt: &Stmt, show: &mut dyn FnMut(&str)) -> Result<Flow, ZunoError> {
        match stmt {
            Stmt::Use { path, pos } => {
                self.use_file(path, *pos, show)?;
                Ok(Flow::Next)
            }
            Stmt::Let {
                name,
                can_change,
                kind,
                value,
                pos,
            } => {
                if BUILT_IN.contains(&name.as_str()) {
                    return Err(built_in_name(name, *pos));
                }
                if self.is_known(name) {
                    return Err(self.clash(name, *pos));
                }
                let value_pos = value.start();
                let value = self.evaluate(value, show)?;
                if let Some(kind) = kind
                    && !fits(&value, kind)
                {
                    return Err(ZunoError::new(
                        value_pos,
                        format!(
                            "'{name}' must be {} (: {kind}), but this is {}",
                            a(kind),
                            describe(&value)
                        ),
                    ));
                }
                self.create(name, value, *can_change, kind.clone());
                Ok(Flow::Next)
            }

            Stmt::Assign { name, value, pos } => {
                self.changeable(name, *pos)?;
                let value_pos = value.start();
                let value = self.evaluate(value, show)?;
                if let Some(variable) = self.find_mut(name) {
                    if let Some(kind) = &variable.kind
                        && !fits(&value, kind)
                    {
                        return Err(ZunoError::new(
                            value_pos,
                            format!(
                                "'{name}' is {} (: {kind}), so it can't become {}",
                                a(kind),
                                describe(&value)
                            ),
                        ));
                    }
                    variable.value = value;
                }
                Ok(Flow::Next)
            }

            Stmt::SetItem {
                name,
                indexes,
                value,
                pos,
            } => {
                self.changeable(name, *pos)?;
                let mut numbers = Vec::new();
                for index in indexes {
                    numbers.push((self.evaluate(index, show)?, index.start()));
                }
                let value_pos = value.start();
                let value = self.evaluate(value, show)?;
                let variable = self.find_mut(name).expect("checked by changeable");
                // `prices[1] = "x"` in a `list of number`: the type one
                // level down for each `[ ]`.
                if let Some(kind) = variable
                    .kind
                    .as_ref()
                    .and_then(|k| inner_type(k, numbers.len()))
                    && !fits(&value, kind)
                {
                    return Err(ZunoError::new(
                        value_pos,
                        format!(
                            "'{name}' holds {} (: {}), so this can't be {}",
                            plural(kind),
                            variable.kind.as_ref().expect("checked"),
                            describe(&value)
                        ),
                    ));
                }
                set_item(&mut variable.value, name, &numbers, value)?;
                Ok(Flow::Next)
            }

            Stmt::Print { value } => {
                let value = self.evaluate(value, show)?;
                show(&value.show());
                Ok(Flow::Next)
            }

            Stmt::Value {
                value: Expr::Call { name, args, pos },
            } => {
                // A call on its own line: its value (if any) is not needed.
                self.call(name, args, *pos, show)?;
                Ok(Flow::Next)
            }

            Stmt::Value { value } => {
                self.evaluate(value, show)?;
                Ok(Flow::Next)
            }

            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                if self.condition(condition, "if", show)? {
                    self.block(then, show)
                } else if let Some(otherwise) = otherwise {
                    self.block(otherwise, show)
                } else {
                    Ok(Flow::Next)
                }
            }

            Stmt::While { condition, body } => {
                while self.condition(condition, "while", show)? {
                    if let Flow::Return(value) = self.block(body, show)? {
                        return Ok(Flow::Return(value));
                    }
                }
                Ok(Flow::Next)
            }

            Stmt::For {
                name,
                start,
                end,
                body,
                pos,
            } => {
                if self.is_known(name) {
                    return Err(ZunoError::new(*pos, format!("'{name}' already exists")));
                }
                let first = self.whole_number(start, show)?;
                let last = self.whole_number(end, show)?;
                let mut i = first;
                while i <= last {
                    // The counter is fixed inside each round, like a `let`.
                    let mut scope = Scope::new();
                    scope.insert(
                        name.clone(),
                        Variable {
                            value: Value::Number(i.clone()),
                            can_change: false,
                            kind: None,
                        },
                    );
                    self.scopes.push(scope);
                    let flow = self.block(body, show);
                    self.scopes.pop();
                    if let Flow::Return(value) = flow? {
                        return Ok(Flow::Return(value));
                    }
                    i += Number::one();
                }
                Ok(Flow::Next)
            }

            Stmt::ForEach {
                name,
                list,
                body,
                pos,
            } => {
                if self.is_known(name) {
                    return Err(ZunoError::new(*pos, format!("'{name}' already exists")));
                }
                // The rounds use the list as it is now: changing the list
                // inside the loop does not change the rounds.
                // A map gives its names, in order: `for name in prices`.
                let items: Vec<Value> = match self.evaluate(list, show)? {
                    Value::List(items) => items.items.clone(),
                    Value::Map(map) => map.entries.keys().cloned().map(Value::Text).collect(),
                    other => {
                        return Err(ZunoError::new(
                            list.start(),
                            format!(
                                "'for ... in' needs a list (like: for p in prices), a map, or a range (like: 1..5), but got {}",
                                other.kind()
                            ),
                        ));
                    }
                };
                for item in &items {
                    let mut scope = Scope::new();
                    scope.insert(
                        name.clone(),
                        Variable {
                            value: item.clone(),
                            can_change: false,
                            kind: None,
                        },
                    );
                    self.scopes.push(scope);
                    let flow = self.block(body, show);
                    self.scopes.pop();
                    if let Flow::Return(value) = flow? {
                        return Ok(Flow::Return(value));
                    }
                }
                Ok(Flow::Next)
            }

            Stmt::Fn(function) => {
                // The parser only allows `fn` at the top level, where
                // `execute` handles it.
                self.define(function)?;
                Ok(Flow::Next)
            }

            Stmt::Return { value, pos } => {
                let result = match value {
                    Some(expr) => Some(self.evaluate(expr, show)?),
                    None => None,
                };
                // `fn tax(p) -> number`: what it gives back is checked.
                if let Some((function, kind)) = &self.returns {
                    let wrong = match &result {
                        Some(v) if !fits(v, kind) => Some(describe(v)),
                        Some(_) => None,
                        None => Some("nothing".to_string()),
                    };
                    if let Some(wrong) = wrong {
                        let at = value.as_ref().map_or(*pos, Expr::start);
                        return Err(ZunoError::new(
                            at,
                            format!(
                                "'{function}' must give back {} (-> {kind}), but this is {wrong}",
                                a(kind)
                            ),
                        ));
                    }
                }
                Ok(Flow::Return(result))
            }
        }
    }

    /// Runs a block in its own scope: its variables disappear at the end.
    fn block(&mut self, stmts: &[Stmt], show: &mut dyn FnMut(&str)) -> Result<Flow, ZunoError> {
        self.scopes.push(Scope::new());
        let mut result = Ok(Flow::Next);
        for stmt in stmts {
            match self.run(stmt, show) {
                Ok(Flow::Next) => {}
                other => {
                    result = other;
                    break;
                }
            }
        }
        self.scopes.pop();
        result
    }

    /// A condition for `if` or `while`: it must be true or false.
    fn condition(
        &mut self,
        expr: &Expr,
        word: &str,
        show: &mut dyn FnMut(&str),
    ) -> Result<bool, ZunoError> {
        match self.evaluate(expr, show)? {
            Value::Bool(b) => Ok(b),
            other => Err(ZunoError::new(
                expr.start(),
                format!(
                    "'{word}' needs true or false, but got {} ({})",
                    other.kind(),
                    other.show()
                ),
            )),
        }
    }

    /// The start or end of a `for` range: it must be a whole number.
    fn whole_number(
        &mut self,
        expr: &Expr,
        show: &mut dyn FnMut(&str),
    ) -> Result<Number, ZunoError> {
        match self.evaluate(expr, show)? {
            Value::Number(n) if n.is_integer() => Ok(n),
            other => Err(ZunoError::new(
                expr.start(),
                format!("'for' needs whole numbers, but got {}", other.show()),
            )),
        }
    }

    // ---- values ----

    /// Calculates the value of a tree.
    fn evaluate(&mut self, expr: &Expr, show: &mut dyn FnMut(&str)) -> Result<Value, ZunoError> {
        if self.depth >= MAX_DEPTH {
            return Err(ZunoError::new(
                expr.start(),
                format!("too deep: more than {MAX_DEPTH} steps inside each other"),
            ));
        }
        self.depth += 1;
        let result = self.evaluate_inner(expr, show);
        self.depth -= 1;
        result
    }

    fn evaluate_inner(
        &mut self,
        expr: &Expr,
        show: &mut dyn FnMut(&str),
    ) -> Result<Value, ZunoError> {
        match expr {
            Expr::Number { value, .. } => Ok(Value::Number(value.clone())),
            Expr::Bool { value, .. } => Ok(Value::Bool(*value)),
            Expr::Text { value, .. } => Ok(Value::Text(value.clone())),

            Expr::Variable { name, pos } => match self.find(name) {
                Some(variable) => Ok(variable.value.clone()),
                None if self.functions.contains_key(name) || BUILT_IN.contains(&name.as_str()) => {
                    Err(ZunoError::new(
                        *pos,
                        format!("'{name}' is a function: call it with brackets, like {name}(...)"),
                    ))
                }
                None => Err(self.unknown_name(name, *pos)),
            },

            Expr::Negate { inner, pos } => match self.evaluate(inner, show)? {
                Value::Number(n) => Ok(Value::Number(-n)),
                other => Err(ZunoError::new(
                    *pos,
                    format!("'-' needs a number, but got {}", other.kind()),
                )),
            },

            Expr::Not { inner, pos } => match self.evaluate(inner, show)? {
                Value::Bool(b) => Ok(Value::Bool(!b)),
                other => Err(ZunoError::new(
                    *pos,
                    format!("'not' needs true or false, but got {}", other.kind()),
                )),
            },

            Expr::Logic {
                op,
                left,
                right,
                pos,
            } => {
                let left = self.truth(left, *op, *pos, show)?;
                // `and` stops at the first false, `or` at the first true.
                match (op, left) {
                    (LogicOp::And, false) => Ok(Value::Bool(false)),
                    (LogicOp::Or, true) => Ok(Value::Bool(true)),
                    _ => Ok(Value::Bool(self.truth(right, *op, *pos, show)?)),
                }
            }

            Expr::Binary {
                op,
                left,
                right,
                pos,
            } => {
                let left = self.evaluate(left, show)?;
                let right = self.evaluate(right, show)?;
                binary(*op, left, right, *pos)
            }

            Expr::Call { name, args, pos } => match self.call(name, args, *pos, show)? {
                Some(value) => Ok(value),
                None if BUILT_IN.contains(&name.as_str()) => Err(ZunoError::new(
                    *pos,
                    format!(
                        "'{name}' {} and gives back nothing: use it on its own line",
                        if name == "add" || name == "remove" {
                            "changes a list"
                        } else {
                            "writes a file"
                        }
                    ),
                )),
                None => Err(ZunoError::new(
                    *pos,
                    format!("'{name}' did not give back a value (it needs: return ...)"),
                )),
            },

            Expr::List { items, .. } => {
                let mut values: Vec<Value> = Vec::with_capacity(items.len());
                for (i, item) in items.iter().enumerate() {
                    let value = self.evaluate(item, show)?;
                    if let Some(first) = values.first()
                        && !first.same_kind(&value)
                    {
                        return Err(ZunoError::new(
                            item.start(),
                            format!(
                                "a list holds one kind of value: item 1 is {}, but item {} is {}",
                                first.kind(),
                                i + 1,
                                value.kind()
                            ),
                        ));
                    }
                    if value.depth() >= MAX_LIST_DEPTH {
                        return Err(too_deep(item.start()));
                    }
                    values.push(value);
                }
                Ok(Value::List(Rc::new(List::new(values))))
            }

            Expr::Map { entries, .. } => {
                let mut map: IndexMap<String, Value> = IndexMap::with_capacity(entries.len());
                for (key, value) in entries {
                    // `{apple: 120}` from JavaScript: names need quotes here.
                    if let Expr::Variable { name, pos } = key
                        && !self.is_known(name)
                    {
                        return Err(
                            ZunoError::new(*pos, format!("'{name}' doesn't exist")).hint(format!(
                                "names in a map need quotes, like: {{\"{name}\": ...}}"
                            )),
                        );
                    }
                    let name = match self.evaluate(key, show)? {
                        Value::Text(t) => t,
                        other => {
                            return Err(ZunoError::new(
                                key.start(),
                                format!(
                                    "the names in a map must be text, like \"apple\", but this is {}",
                                    other.kind()
                                ),
                            ));
                        }
                    };
                    let value_pos = value.start();
                    let value = self.evaluate(value, show)?;
                    if let Some((first_name, first)) = map.first()
                        && !first.same_kind(&value)
                    {
                        return Err(ZunoError::new(
                            value_pos,
                            format!(
                                "a map holds one kind of value: {} is {}, but {} is {}",
                                quoted(first_name),
                                first.kind(),
                                quoted(&name),
                                value.kind()
                            ),
                        ));
                    }
                    if value.depth() >= MAX_LIST_DEPTH {
                        return Err(too_deep(value_pos));
                    }
                    if map.contains_key(&name) {
                        return Err(ZunoError::new(
                            key.start(),
                            format!("{} is in this map twice", quoted(&name)),
                        ));
                    }
                    map.insert(name, value);
                }
                Ok(Value::Map(Rc::new(Map::new(map))))
            }

            Expr::Item { list, index, pos } => {
                let index_value = self.evaluate(index, show)?;
                let label = list_label(list);
                // `prices[1]`: look at the variable without copying it.
                if let Expr::Variable { name, .. } = list.as_ref()
                    && let Some(variable) = self.find(name)
                {
                    return item(&variable.value, &label, &index_value, index.start(), *pos);
                }
                let value = self.evaluate(list, show)?;
                item(&value, &label, &index_value, index.start(), *pos)
            }
        }
    }

    /// One side of `and` / `or`: it must be true or false.
    fn truth(
        &mut self,
        expr: &Expr,
        op: LogicOp,
        pos: Pos,
        show: &mut dyn FnMut(&str),
    ) -> Result<bool, ZunoError> {
        match self.evaluate(expr, show)? {
            Value::Bool(b) => Ok(b),
            other => Err(ZunoError::new(
                pos,
                format!(
                    "'{op}' needs true or false on both sides, but got {}",
                    other.kind()
                ),
            )),
        }
    }

    // ---- functions ----

    /// Calls a function. Gives back its value, or nothing if it has no
    /// `return value`.
    fn call(
        &mut self,
        name: &str,
        args: &[Expr],
        pos: Pos,
        show: &mut dyn FnMut(&str),
    ) -> Result<Option<Value>, ZunoError> {
        if BUILT_IN.contains(&name) {
            return self.built_in(name, args, pos, show);
        }
        let Some(function) = self.functions.get(name).cloned() else {
            if self.find(name).is_some() {
                return Err(ZunoError::new(
                    pos,
                    format!("'{name}' is a variable, not a function"),
                ));
            }
            let names = self.functions.keys().map(String::as_str).chain(BUILT_IN);
            let message = match closest(name, names) {
                Some(close) => format!("'{name}' doesn't exist. Did you mean '{close}'?"),
                None => {
                    format!("'{name}' doesn't exist. Create it first, like: fn {name}() {{ ... }}")
                }
            };
            return Err(ZunoError::new(pos, message));
        };

        if args.len() != function.params.len() {
            let needs = function.params.len();
            let word = if needs == 1 { "value" } else { "values" };
            return Err(ZunoError::new(
                pos,
                format!(
                    "'{name}' needs {needs} {word} ({}), but got {}",
                    function.params.join(", "),
                    args.len()
                ),
            ));
        }
        if self.calls >= MAX_CALLS {
            return Err(ZunoError::new(
                pos,
                format!(
                    "too deep: more than {MAX_CALLS} function calls inside each other. \
                     Does a function keep calling itself forever?"
                ),
            ));
        }

        // The values are calculated where the call is written...
        let mut params = Scope::new();
        for ((param, kind), arg) in function.params.iter().zip(&function.param_types).zip(args) {
            let value = self.evaluate(arg, show)?;
            // `tax(price: number)`: checked where the call is written, so
            // the mistake points at the wrong value.
            if let Some(kind) = kind
                && !fits(&value, kind)
            {
                return Err(ZunoError::new(
                    arg.start(),
                    format!(
                        "'{param}' in {name}() must be {} (: {kind}), but this is {}",
                        a(kind),
                        describe(&value)
                    ),
                ));
            }
            params.insert(
                param.clone(),
                Variable {
                    value,
                    can_change: false,
                    kind: kind.clone(),
                },
            );
        }

        // ...then the function runs in its own, separate notebook.
        // A function from a used file runs as part of that file.
        let callee_file = self.origins.get(name).cloned();
        let caller_file = std::mem::replace(&mut self.current_file, callee_file.clone());
        let saved_scopes = std::mem::replace(&mut self.scopes, vec![params]);
        let saved_in_function = std::mem::replace(&mut self.in_function, true);
        let returns = function
            .returns
            .clone()
            .map(|kind| (name.to_string(), kind));
        let saved_returns = std::mem::replace(&mut self.returns, returns);
        self.calls += 1;
        let mut flow = self.block(&function.body, show);
        // `-> number`, but the function ended without `return`.
        if let (Ok(Flow::Next), Some(kind)) = (&flow, &function.returns) {
            flow = Err(ZunoError::new(
                function.pos,
                format!(
                    "'{name}' must give back {} (-> {kind}), but it ended without 'return'",
                    a(kind)
                ),
            ));
        }
        self.calls -= 1;
        self.returns = saved_returns;
        self.in_function = saved_in_function;
        self.scopes = saved_scopes;
        self.current_file = caller_file;

        // A mistake inside the function is in the function's file, and also
        // tells where it was called.
        let flow = flow.map_err(|e| {
            let file = callee_file.as_deref().and_then(|f| self.source_file(f));
            e.in_file(file)
                .called_from(name, pos, self.current_file.as_deref())
        });
        match flow? {
            Flow::Return(value) => Ok(value),
            Flow::Next => Ok(None),
        }
    }

    /// `text(value)`, `len(text or list)`, `add(list, item)` and
    /// `remove(list, number)`. `add` and `remove` give back nothing.
    fn built_in(
        &mut self,
        name: &str,
        args: &[Expr],
        pos: Pos,
        show: &mut dyn FnMut(&str),
    ) -> Result<Option<Value>, ZunoError> {
        let needs = match name {
            "add" | "remove" | "has" | "write" | "append" | "split" | "join" => 2,
            _ => 1,
        };
        if name == "round" && !matches!(args.len(), 1 | 2) {
            return Err(ZunoError::new(
                pos,
                format!(
                    "'round' needs 1 or 2 values (a number, and maybe how many decimals, like: round(3.345, 2)), but got {}",
                    args.len()
                ),
            ));
        }
        if name != "round" && args.len() != needs {
            let example = match name {
                "add" => " (a list and an item, like: add(cart, 80))",
                "remove" => " (a list and an item number, like: remove(cart, 2))",
                "has" => " (a list and an item, like: has(prices, 250))",
                "write" | "append" => {
                    " (a file name and some text, like: write(\"report.txt\", \"Total: 450\"))"
                }
                "split" => " (a text and what to cut at, like: split(\"a,b\", \",\"))",
                "join" => " (a list of text and what goes between, like: join(names, \", \"))",
                _ => "",
            };
            let word = if needs == 1 { "value" } else { "values" };
            return Err(ZunoError::new(
                pos,
                format!(
                    "'{name}' needs {needs} {word}{example}, but got {}",
                    args.len()
                ),
            ));
        }

        if name == "add" || name == "remove" {
            return self.change_list(name, args, show).map(|_| None);
        }

        let value = self.evaluate(&args[0], show)?;
        let at = args[0].start();
        match name {
            "read" | "write" | "append" | "lines" | "exists" => {
                let file = needs_text(name, value, at)?;
                let fail = |message: String| ZunoError::new(at, message);
                return match name {
                    "read" => files::read(&self.folder, &file)
                        .map(|t| Some(Value::Text(t)))
                        .map_err(fail),
                    "lines" => files::lines(&self.folder, &file)
                        .map(|lines| {
                            let items = lines.into_iter().map(Value::Text).collect();
                            Some(Value::List(Rc::new(List::new(items))))
                        })
                        .map_err(fail),
                    "exists" => files::exists(&self.folder, &file)
                        .map(|e| Some(Value::Bool(e)))
                        .map_err(fail),
                    _ => {
                        let content = self.evaluate(&args[1], show)?;
                        let Value::Text(content) = content else {
                            return Err(ZunoError::new(
                                args[1].start(),
                                format!(
                                    "'{name}' needs text to write, but got {}: use text(...) first",
                                    content.kind()
                                ),
                            ));
                        };
                        files::save(&self.folder, &file, &content, name == "append")
                            .map(|_| None)
                            .map_err(fail)
                    }
                };
            }
            "number" => {
                return match value {
                    Value::Number(n) => Ok(Some(Value::Number(n))),
                    Value::Text(t) => match text_to_number(&t) {
                        Some(n) => Ok(Some(Value::Number(n))),
                        None => Err(ZunoError::new(
                            at,
                            format!("can't turn {} into a number", quoted(&t)),
                        )),
                    },
                    other => Err(ZunoError::new(
                        at,
                        format!(
                            "'number' needs text, like: number(\"120\"), but got {}",
                            other.kind()
                        ),
                    )),
                };
            }
            "trim" | "upper" | "lower" => {
                let t = needs_text(name, value, at)?;
                return Ok(Some(Value::Text(match name {
                    "trim" => t.trim().to_string(),
                    "upper" => t.to_uppercase(),
                    _ => t.to_lowercase(),
                })));
            }
            "split" => {
                let t = needs_text(name, value, at)?;
                let sep = self.evaluate(&args[1], show)?;
                let sep = needs_text(name, sep, args[1].start())?;
                if sep.is_empty() {
                    return Err(ZunoError::new(
                        args[1].start(),
                        "'split' needs something to cut at, like \",\"",
                    ));
                }
                let items = t
                    .split(sep.as_str())
                    .map(|p| Value::Text(p.to_string()))
                    .collect();
                return Ok(Some(Value::List(Rc::new(List::new(items)))));
            }
            "join" => {
                let Value::List(list) = value else {
                    return Err(ZunoError::new(
                        at,
                        format!("'join' needs a list, but got {}", value.kind()),
                    ));
                };
                let sep = self.evaluate(&args[1], show)?;
                let sep = needs_text(name, sep, args[1].start())?;
                let mut parts = Vec::with_capacity(list.items.len());
                for item in &list.items {
                    match item {
                        Value::Text(t) => parts.push(t.as_str()),
                        other => {
                            return Err(ZunoError::new(
                                at,
                                format!(
                                    "'join' needs a list of text, but it holds {}: use text(...) on each item first",
                                    other.kinds()
                                ),
                            ));
                        }
                    }
                }
                return Ok(Some(Value::Text(parts.join(&sep))));
            }
            "keys" | "values" => {
                let Value::Map(map) = value else {
                    return Err(ZunoError::new(
                        at,
                        format!(
                            "'{name}' needs a map, like: {name}(prices), but got {}",
                            value.kind()
                        ),
                    ));
                };
                let items: Vec<Value> = if name == "keys" {
                    map.entries.keys().cloned().map(Value::Text).collect()
                } else {
                    map.entries.values().cloned().collect()
                };
                return Ok(Some(Value::List(Rc::new(List::new(items)))));
            }
            "has" if matches!(value, Value::Map(_)) => {
                let Value::Map(map) = value else {
                    unreachable!("checked above")
                };
                let key = self.evaluate(&args[1], show)?;
                // A name that isn't text can't be in a map: simply false.
                let found = matches!(&key, Value::Text(t) if map.entries.contains_key(t));
                return Ok(Some(Value::Bool(found)));
            }
            "sum" | "min" | "max" | "sort" if matches!(value, Value::Map(_)) => {
                let label = list_label(&args[0]);
                let label = label.trim_matches('\'');
                return Err(
                    ZunoError::new(at, format!("'{name}' needs a list, but got a map")).hint(
                        format!("use {name}(values({label})) or {name}(keys({label}))"),
                    ),
                );
            }
            "sum" | "min" | "max" | "sort" | "has" => {
                let Value::List(list) = value else {
                    return Err(ZunoError::new(
                        args[0].start(),
                        format!("'{name}' needs a list, but got {}", value.kind()),
                    ));
                };
                if name == "has" {
                    let item = self.evaluate(&args[1], show)?;
                    return Ok(Some(Value::Bool(list.items.contains(&item))));
                }
                return list_tool(name, &list.items, at).map(Some);
            }
            "round" => {
                let decimals = match args.get(1) {
                    None => 0,
                    Some(arg) => decimals(&self.evaluate(arg, show)?, arg.start())?,
                };
                let Value::Number(n) = value else {
                    return Err(ZunoError::new(
                        args[0].start(),
                        format!("'round' needs a number, but got {}", value.kind()),
                    ));
                };
                let scale = Number::from_integer(BigInt::from(10u32).pow(decimals));
                return Ok(Some(Value::Number((n * &scale).round() / scale)));
            }
            _ => {}
        }
        match (name, value) {
            ("text", value) => Ok(Some(Value::Text(value.show()))),
            ("len", Value::Text(t)) => Ok(Some(Value::Number(Number::from_integer(
                t.chars().count().into(),
            )))),
            ("len", Value::List(list)) => Ok(Some(Value::Number(Number::from_integer(
                list.items.len().into(),
            )))),
            ("len", Value::Map(map)) => Ok(Some(Value::Number(Number::from_integer(
                map.entries.len().into(),
            )))),
            (_, other) => Err(ZunoError::new(
                args[0].start(),
                format!(
                    "'{name}' needs text, a list or a map, but got {}",
                    other.kind()
                ),
            )),
        }
    }

    /// `add(cart, 80)` and `remove(cart, 2)`: the first value must be the
    /// name of a list made with `var`.
    fn change_list(
        &mut self,
        name: &str,
        args: &[Expr],
        show: &mut dyn FnMut(&str),
    ) -> Result<(), ZunoError> {
        let Expr::Variable {
            name: list_name,
            pos: list_pos,
        } = &args[0]
        else {
            return Err(ZunoError::new(
                args[0].start(),
                format!(
                    "'{name}' needs the name of a list first, like: {name}(cart, {})",
                    if name == "add" { "80" } else { "2" }
                ),
            ));
        };
        self.changeable(list_name, *list_pos)?;
        let second = self.evaluate(&args[1], show)?;
        let variable = self.find_mut(list_name).expect("checked by changeable");
        // `add(cart, "x")` to a `list of number`.
        if name == "add"
            && let Some(kind) = &variable.kind
            && let Some(inner) = inner_type(kind, 1)
            && !fits(&second, inner)
        {
            return Err(ZunoError::new(
                args[1].start(),
                format!(
                    "'{list_name}' holds {} (: {kind}), so it can't take {}",
                    plural(inner),
                    describe(&second)
                ),
            ));
        }
        if let Value::Map(map) = &mut variable.value {
            if name == "add" {
                return Err(ZunoError::new(
                    *list_pos,
                    format!("'add' is for lists, but '{list_name}' is a map"),
                )
                .hint(format!(
                    "to add to a map, write: {list_name}[\"name\"] = value"
                )));
            }
            let Value::Text(key) = &second else {
                return Err(ZunoError::new(
                    args[1].start(),
                    format!(
                        "'remove' needs a name (text) for a map, like: remove({list_name}, \"apple\"), but got {}",
                        second.kind()
                    ),
                ));
            };
            if !map.entries.contains_key(key) {
                return Err(missing_name(
                    key,
                    &format!("'{list_name}'"),
                    args[1].start(),
                ));
            }
            let map = Rc::make_mut(map);
            map.entries.shift_remove(key);
            map.update_depth();
            return Ok(());
        }
        let Value::List(list) = &mut variable.value else {
            return Err(ZunoError::new(
                *list_pos,
                format!(
                    "'{name}' needs a list, but '{list_name}' is {}",
                    variable.value.kind()
                ),
            ));
        };
        if name == "add" {
            if let Some(first) = list.items.first()
                && !first.same_kind(&second)
            {
                return Err(ZunoError::new(
                    args[1].start(),
                    format!(
                        "'{list_name}' holds {}, so it can't take {} (a list holds one kind of value)",
                        first.kinds(),
                        second.kind()
                    ),
                ));
            }
            if second.depth() >= MAX_LIST_DEPTH {
                return Err(too_deep(args[1].start()));
            }
            let list = Rc::make_mut(list);
            list.depth = list.depth.max(1 + second.depth());
            list.items.push(second);
        } else {
            let label = format!("'{list_name}'");
            let at = position(&second, list.items.len(), &label, args[1].start())?;
            let list = Rc::make_mut(list);
            list.items.remove(at);
            list.update_depth();
        }
        Ok(())
    }

    /// A variable that exists and may change (made with `var`).
    fn changeable(&self, name: &str, pos: Pos) -> Result<(), ZunoError> {
        match self.find(name) {
            None => Err(self.unknown_name(name, pos)),
            Some(v) if !v.can_change => Err(ZunoError::new(
                pos,
                format!("'{name}' is fixed (made with let). Use var if it should change."),
            )),
            Some(_) => Ok(()),
        }
    }

    // ---- the notebook ----

    /// Writes a new variable in the innermost block (or the top level).
    fn create(&mut self, name: &str, value: Value, can_change: bool, kind: Option<Type>) {
        let variable = Variable {
            value,
            can_change,
            kind,
        };
        match self.scopes.last_mut() {
            Some(scope) => scope.insert(name.to_string(), variable),
            None => self.globals.insert(name.to_string(), variable),
        };
    }

    /// Is this name already used by a variable in sight, a function, or a
    /// function built into Zuno?
    fn is_known(&self, name: &str) -> bool {
        self.find(name).is_some() || self.functions.contains_key(name) || BUILT_IN.contains(&name)
    }

    /// The variables in sight right now: the blocks we are inside (newest
    /// first), then the top level (only outside functions).
    fn visible(&self) -> impl Iterator<Item = &Scope> {
        let globals = (!self.in_function).then_some(&self.globals);
        self.scopes.iter().rev().chain(globals)
    }

    fn find(&self, name: &str) -> Option<&Variable> {
        self.visible().find_map(|scope| scope.get(name))
    }

    fn find_mut(&mut self, name: &str) -> Option<&mut Variable> {
        let in_function = self.in_function;
        let scopes = self.scopes.iter_mut().rev();
        let globals = (!in_function).then_some(&mut self.globals);
        scopes.chain(globals).find_map(|scope| scope.get_mut(name))
    }

    /// The error for a name that was never created, with a suggestion if
    /// a known name looks almost the same (like `prise` and `price`).
    fn unknown_name(&self, name: &str, pos: Pos) -> ZunoError {
        if self.in_function && self.globals.contains_key(name) {
            return ZunoError::new(
                pos,
                format!(
                    "'{name}' is outside this function. A function only sees what you give it: \
                     add '{name}' to its parameters"
                ),
            );
        }
        let known: Vec<&str> = self
            .visible()
            .flat_map(|scope| scope.keys().map(String::as_str))
            .collect();
        if let Some((message, hint)) = hints::value_word(name) {
            return ZunoError::new(pos, message).hint(hint);
        }
        let message = match closest(name, known.into_iter()) {
            Some(close) => format!("'{name}' doesn't exist. Did you mean '{close}'?"),
            None => format!("'{name}' doesn't exist. Create it first, like: let {name} = 0"),
        };
        ZunoError::new(pos, message)
    }
}

/// Text for a built-in that needs text, or a clear error.
fn needs_text(name: &str, value: Value, at: Pos) -> Result<String, ZunoError> {
    match value {
        Value::Text(t) => Ok(t),
        other => Err(ZunoError::new(
            at,
            format!("'{name}' needs text, but got {}", other.kind()),
        )),
    }
}

/// `number("12.5")`: text written like a Zuno number (maybe with a minus
/// sign, and spaces around it) becomes that exact number.
fn text_to_number(text: &str) -> Option<Number> {
    let t = text.trim();
    let (negative, digits) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let (whole, decimals) = digits.split_once('.').unwrap_or((digits, ""));
    let ok = |part: &str| part.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty()
        || !ok(whole)
        || !ok(decimals)
        || (digits.contains('.') && decimals.is_empty())
    {
        return None;
    }
    let n = number::parse(digits);
    Some(if negative { -n } else { n })
}

/// `sum`, `min`, `max` and `sort` of a list's items. `at` is where the list
/// is written, for errors.
fn list_tool(name: &str, items: &[Value], at: Pos) -> Result<Value, ZunoError> {
    let holds = |kind: &str| {
        ZunoError::new(
            at,
            format!(
                "'{name}' needs a list of {kind}, but it holds {}",
                items[0].kinds()
            ),
        )
    };
    match name {
        "sum" => {
            let mut total = Number::zero();
            for item in items {
                match item {
                    Value::Number(n) => total += n,
                    _ => return Err(holds("numbers")),
                }
            }
            Ok(Value::Number(total))
        }
        _ => {
            if let Some(Value::Bool(_) | Value::List(_)) = items.first() {
                return Err(holds("numbers or text"));
            }
            let mut sorted = items.to_vec();
            sorted.sort_by(order);
            match name {
                "sort" => Ok(Value::List(Rc::new(List::new(sorted)))),
                _ => {
                    let pick = if name == "min" {
                        sorted.first()
                    } else {
                        sorted.last()
                    };
                    pick.cloned().ok_or_else(|| {
                        ZunoError::new(at, format!("'{name}' needs a list with at least 1 item"))
                    })
                }
            }
        }
    }
}

/// The order `sort`, `min` and `max` use: numbers smallest first; text A to
/// Z, ignoring capitals (`"Apple"` before `"banana"`), then capitals first.
fn order(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.cmp(y),
        (Value::Text(x), Value::Text(y)) => x
            .to_lowercase()
            .cmp(&y.to_lowercase())
            .then_with(|| x.cmp(y)),
        _ => std::cmp::Ordering::Equal,
    }
}

/// How many decimals `round` keeps: a whole number from 0 to 100.
fn decimals(value: &Value, pos: Pos) -> Result<u32, ZunoError> {
    let wrong = || {
        ZunoError::new(
            pos,
            format!("the number of decimals must be a whole number from 0 to {MAX_DECIMALS}"),
        )
    };
    match value {
        Value::Number(n) if n.is_integer() => match n.to_integer().to_u32() {
            Some(d) if d <= MAX_DECIMALS => Ok(d),
            _ => Err(wrong()),
        },
        _ => Err(wrong()),
    }
}

/// The error for using a built-in name like `add` for something else.
fn built_in_name(name: &str, pos: Pos) -> ZunoError {
    ZunoError::new(
        pos,
        format!("'{name}' is built into Zuno: choose another name"),
    )
}

/// How a list is named in error messages: `'prices'`, or `the list`.
fn list_label(list: &Expr) -> String {
    match list {
        Expr::Variable { name, .. } => format!("'{name}'"),
        _ => "the list".to_string(),
    }
}

/// Turns a Zuno item number (counting from 1) into a place in the list
/// (counting from 0), or explains why there is no such item.
fn position(index: &Value, len: usize, label: &str, pos: Pos) -> Result<usize, ZunoError> {
    let Value::Number(n) = index else {
        return Err(ZunoError::new(
            pos,
            format!("an item number must be a number, but got {}", index.kind()),
        ));
    };
    if !n.is_integer() {
        return Err(ZunoError::new(
            pos,
            format!(
                "an item number must be a whole number, but got {}",
                number::format(n)
            ),
        ));
    }
    if n.is_zero() {
        let example = if label == "the list" {
            "list[1]".to_string()
        } else {
            format!("{}[1]", label.trim_matches('\''))
        };
        return Err(ZunoError::new(
            pos,
            format!("lists start at 1 in Zuno: use {example} for the first item"),
        ));
    }
    let word = if len == 1 { "item" } else { "items" };
    let missing = || {
        ZunoError::new(
            pos,
            format!(
                "there is no item {}: {label} has {len} {word}",
                number::format(n)
            ),
        )
    };
    if n.is_negative() {
        return Err(missing());
    }
    match n.to_integer().to_usize() {
        Some(i) if i <= len => Ok(i - 1),
        _ => Err(missing()),
    }
}

/// `list[index]`: one item of a list.
fn item(
    list: &Value,
    label: &str,
    index: &Value,
    index_pos: Pos,
    pos: Pos,
) -> Result<Value, ZunoError> {
    if let Value::Map(map) = list {
        let key = map_key(index, label, index_pos)?;
        return match map.entries.get(&key) {
            Some(value) => Ok(value.clone()),
            None => Err(missing_name(&key, label, index_pos)),
        };
    }
    let Value::List(list) = list else {
        let what = if label == "the list" { "this" } else { label };
        return Err(ZunoError::new(
            pos,
            format!(
                "'[ ]' picks an item from a list or a map, but {what} is {}",
                list.kind()
            ),
        ));
    };
    if let Value::Text(t) = index {
        return Err(list_by_name(t, label, index_pos));
    }
    let at = position(index, list.items.len(), label, index_pos)?;
    Ok(list.items[at].clone())
}

/// The name used to look something up in a map: it must be text.
fn map_key(index: &Value, label: &str, pos: Pos) -> Result<String, ZunoError> {
    match index {
        Value::Text(t) => Ok(t.clone()),
        other => {
            let example = if label == "the list" {
                "prices"
            } else {
                label.trim_matches('\'')
            };
            Err(ZunoError::new(
                pos,
                format!(
                    "a map is looked up by name (text), like {example}[\"apple\"], but this is {}",
                    other.kind()
                ),
            ))
        }
    }
}

/// `there is no "kiwi" in 'prices'`, with how to check first.
fn missing_name(name: &str, label: &str, pos: Pos) -> ZunoError {
    let what = if label == "the list" {
        "this map"
    } else {
        label
    };
    let example = if label == "the list" {
        "map"
    } else {
        label.trim_matches('\'')
    };
    ZunoError::new(pos, format!("there is no {} in {what}", quoted(name))).hint(format!(
        "use has({example}, {}) to check first",
        quoted(name)
    ))
}

/// `prices["apple"]` on a list: lists are looked up by item number.
fn list_by_name(name: &str, label: &str, pos: Pos) -> ZunoError {
    let example = if label == "the list" {
        "list"
    } else {
        label.trim_matches('\'')
    };
    ZunoError::new(
        pos,
        format!(
            "a list is looked up by item number, like {example}[1], not by a name like {}",
            quoted(name)
        ),
    )
}

/// `name[1][2] = value`: changes one item, deep inside if needed. The new
/// item must be the same kind as the old one (a list holds one kind).
fn set_item(
    target: &mut Value,
    name: &str,
    indexes: &[(Value, Pos)],
    value: Value,
) -> Result<(), ZunoError> {
    let label = format!("'{name}'");
    let Some(((index, index_pos), rest)) = indexes.split_first() else {
        *target = value;
        return Ok(());
    };
    let kind = target.kind();
    if let Value::Map(map) = target {
        let key = map_key(index, &label, *index_pos)?;
        if indexes.len() + value.depth() > MAX_LIST_DEPTH {
            return Err(too_deep(*index_pos));
        }
        if rest.is_empty() {
            // A new name is added; an old one gets a new value. Either way
            // the map keeps one kind of value.
            let old = map.entries.get(&key).or(map.first());
            if let Some(old) = old
                && !old.same_kind(&value)
            {
                return Err(ZunoError::new(
                    *index_pos,
                    format!(
                        "{label} holds {}, so it can't take {} (a map holds one kind of value)",
                        old.kinds(),
                        value.kind()
                    ),
                ));
            }
            let map = Rc::make_mut(map);
            map.entries.insert(key, value);
            map.update_depth();
            return Ok(());
        }
        if !map.entries.contains_key(&key) {
            return Err(missing_name(&key, &label, *index_pos));
        }
        let map = Rc::make_mut(map);
        let inner = map.entries.get_mut(&key).expect("checked above");
        set_item(inner, name, rest, value)?;
        map.update_depth();
        return Ok(());
    }
    let Value::List(list) = target else {
        return Err(ZunoError::new(
            *index_pos,
            format!("'[ ]' picks an item from a list or a map, but {label} is {kind}"),
        ));
    };
    if let Value::Text(t) = index {
        return Err(list_by_name(t, &label, *index_pos));
    }
    let at = position(index, list.items.len(), &label, *index_pos)?;
    let items = &list.items;
    if rest.is_empty() && !items[at].same_kind(&value) {
        return Err(ZunoError::new(
            *index_pos,
            format!(
                "{label} holds {}, so this item can't become {} (a list holds one kind of value)",
                items[at].kinds(),
                value.kind()
            ),
        ));
    }
    // The whole list must stay within the depth limit.
    if indexes.len() + value.depth() > MAX_LIST_DEPTH {
        return Err(too_deep(*index_pos));
    }
    let list = Rc::make_mut(list);
    set_item(&mut list.items[at], name, rest, value)?;
    list.update_depth();
    Ok(())
}

/// Calculations and comparisons between two values.
fn binary(op: BinaryOp, left: Value, right: Value, pos: Pos) -> Result<Value, ZunoError> {
    use BinaryOp::*;
    match op {
        Equal | NotEqual => {
            if std::mem::discriminant(&left) != std::mem::discriminant(&right) {
                return Err(ZunoError::new(
                    pos,
                    format!("can't compare {} with {}", left.kind(), right.kind()),
                ));
            }
            let same = left == right;
            Ok(Value::Bool(if op == Equal { same } else { !same }))
        }
        // `+` joins two texts.
        Add if matches!((&left, &right), (Value::Text(_), Value::Text(_))) => {
            let (Value::Text(a), Value::Text(b)) = (left, right) else {
                unreachable!("checked above")
            };
            Ok(Value::Text(a + &b))
        }
        Add if matches!(left, Value::Text(_)) || matches!(right, Value::Text(_)) => {
            Err(ZunoError::new(
                pos,
                "'+' can't join text and a number. Turn the number into text first, \
                 like: \"Total: \" + text(200)",
            ))
        }
        _ => {
            let (Value::Number(a), Value::Number(b)) = (&left, &right) else {
                let wrong = if matches!(left, Value::Number(_)) {
                    &right
                } else {
                    &left
                };
                return Err(ZunoError::new(
                    pos,
                    format!("'{op}' needs numbers, but got {}", wrong.kind()),
                ));
            };
            Ok(match op {
                Add => Value::Number(a + b),
                Subtract => Value::Number(a - b),
                Multiply => Value::Number(a * b),
                Divide => {
                    if b.is_zero() {
                        return Err(ZunoError::new(pos, "division by zero"));
                    }
                    Value::Number(a / b)
                }
                Less => Value::Bool(a < b),
                LessEqual => Value::Bool(a <= b),
                Greater => Value::Bool(a > b),
                GreaterEqual => Value::Bool(a >= b),
                Equal | NotEqual => unreachable!("handled above"),
            })
        }
    }
}

// ---- types ----

/// Does the value fit the type? A list or map fits when every value in it
/// does, so an empty list fits any `list of ...`.
fn fits(value: &Value, kind: &Type) -> bool {
    match (value, kind) {
        (Value::Number(_), Type::Number)
        | (Value::Text(_), Type::Text)
        | (Value::Bool(_), Type::Bool) => true,
        (Value::List(list), Type::List(inner)) => list.items.iter().all(|v| fits(v, inner)),
        (Value::Map(map), Type::Map(inner)) => map.entries.values().all(|v| fits(v, inner)),
        _ => false,
    }
}

/// The type in words, for one value: "a number", "a list of numbers".
fn a(kind: &Type) -> String {
    match kind {
        Type::Number => "a number".to_string(),
        Type::Text => "text".to_string(),
        Type::Bool => "true/false".to_string(),
        Type::List(inner) => format!("a list of {}", plural(inner)),
        Type::Map(inner) => format!("a map of {}", plural(inner)),
    }
}

/// The type in words, for many values: "numbers", "lists of text".
fn plural(kind: &Type) -> String {
    match kind {
        Type::Number => "numbers".to_string(),
        Type::Text => "text".to_string(),
        Type::Bool => "true/false values".to_string(),
        Type::List(inner) => format!("lists of {}", plural(inner)),
        Type::Map(inner) => format!("maps of {}", plural(inner)),
    }
}

/// A value in words, for a type mistake: "text", "a list of text".
fn describe(value: &Value) -> String {
    match value {
        Value::List(list) => match list.items.first() {
            Some(first) => format!("a list of {}", first.kinds()),
            None => "an empty list".to_string(),
        },
        Value::Map(map) => match map.first() {
            Some(first) => format!("a map of {}", first.kinds()),
            None => "an empty map".to_string(),
        },
        other => other.kind().to_string(),
    }
}

/// The type `levels` steps inside: `list of list of number` one step in
/// is `list of number`. None when the type doesn't go that deep.
fn inner_type(kind: &Type, levels: usize) -> Option<&Type> {
    let mut kind = kind;
    for _ in 0..levels {
        kind = match kind {
            Type::List(inner) | Type::Map(inner) => inner,
            _ => return None,
        };
    }
    Some(kind)
}

/// The known name that is closest to `name`, if it is close enough to be a
/// typo: 1 letter different for short names (2 to 4 letters), 2 for longer
/// ones, and never for 1-letter names.
pub fn closest<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let limit = match name.chars().count() {
        0..=1 => 0,
        2..=4 => 1,
        _ => 2,
    };
    known
        .map(|k| (edit_distance(name, k), k))
        .filter(|(distance, _)| *distance <= limit)
        .min() // smallest distance; ties go to the first name A–Z
        .map(|(_, k)| k)
}

/// How many single-letter changes turn `a` into `b`: add, remove, replace,
/// or swap two letters next to each other. `prise` → `price` is 1, and
/// `lne` → `len` is 1. Upper and lower case count as different letters.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    // d[i][j] = the changes from the first i letters of a to the first j of b.
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let replace = d[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let remove = d[i - 1][j] + 1;
            let add = d[i][j - 1] + 1;
            let mut best = replace.min(remove).min(add);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1); // a swap
            }
            d[i][j] = best;
        }
    }
    d[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;
    use crate::parser::parse;

    /// Runs code like a file (functions first) and returns everything it
    /// showed, or the first error in its short form.
    fn run(code: &str) -> Result<Vec<String>, String> {
        run_in(PathBuf::new(), code)
    }

    /// The same, for a program whose files are in `folder`.
    fn run_in(folder: PathBuf, code: &str) -> Result<Vec<String>, String> {
        let mut interpreter = Interpreter::in_folder(folder);
        let program = parse(&tokenize(code).map_err(|e| e.short())?).map_err(|e| e.short())?;
        let mut shown = Vec::new();
        for stmt in &program {
            if let Stmt::Fn(function) = stmt {
                interpreter.define(function).map_err(|e| e.short())?;
            }
        }
        for stmt in &program {
            if matches!(stmt, Stmt::Fn(_)) {
                continue;
            }
            let value = interpreter
                .execute(stmt, &mut |line| shown.push(line.to_string()))
                .map_err(|e| e.short())?;
            if let (Some(value), Stmt::Value { .. }) = (value, stmt) {
                shown.push(value.show());
            }
        }
        Ok(shown)
    }

    fn calc(code: &str) -> String {
        run(code).unwrap().join("\n")
    }

    fn error(code: &str) -> String {
        run(code).unwrap_err()
    }

    /// Runs a test on a thread with a big stack, like the real program.
    fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .stack_size(512 * 1024 * 1024)
            .spawn(f)
            .unwrap()
            .join()
            .unwrap()
    }

    // ---- V1 and V2 still work ----

    #[test]
    fn calculating() {
        assert_eq!(calc("1 + 2 * 3"), "7");
        assert_eq!(calc("0.1 + 0.2"), "0.3");
        assert_eq!(calc("1 / 3 * 3"), "1");
        assert_eq!(error("8 / 0"), "error at 3: division by zero");
    }

    #[test]
    fn variables() {
        let code = "let tax = 0.15\nvar total = 0\ntotal = total + 120\ntotal = total + 80\nprint(total)\nprint(total * (1 + tax))";
        assert_eq!(run(code).unwrap(), vec!["200", "230"]);
        assert_eq!(
            error("let tax = 0.15\ntax = 0.20"),
            "error at 1: 'tax' is fixed (made with let). Use var if it should change."
        );
        assert_eq!(
            error("let price = 1\nlet price = 2"),
            "error at 5: 'price' already exists"
        );
        assert_eq!(
            error("let price = 100\nprint(prise)"),
            "error at 7: 'prise' doesn't exist. Did you mean 'price'?"
        );
    }

    // ---- V3: true/false, comparisons, logic ----

    #[test]
    fn comparisons_give_true_or_false() {
        assert_eq!(calc("3 > 2"), "true");
        assert_eq!(calc("3 < 2"), "false");
        assert_eq!(calc("2 <= 2"), "true");
        assert_eq!(calc("2 >= 3"), "false");
        assert_eq!(calc("0.1 + 0.2 == 0.3"), "true"); // exact numbers!
        assert_eq!(calc("1 != 1"), "false");
        assert_eq!(calc("true == false"), "false");
    }

    #[test]
    fn and_or_not() {
        assert_eq!(calc("true and false"), "false");
        assert_eq!(calc("true or false"), "true");
        assert_eq!(calc("not true"), "false");
        assert_eq!(calc("let x = 3\nx > 1 and x < 5"), "true");
    }

    #[test]
    fn and_or_stop_early() {
        // The right side is never calculated, so 1 / 0 never happens.
        assert_eq!(calc("false and 1 / 0 == 1"), "false");
        assert_eq!(calc("true or 1 / 0 == 1"), "true");
    }

    #[test]
    fn mixing_numbers_and_true_false_is_a_mistake() {
        assert_eq!(
            error("1 + true"),
            "error at 3: '+' needs numbers, but got true/false"
        );
        assert_eq!(
            error("true < 1"),
            "error at 6: '<' needs numbers, but got true/false"
        );
        assert_eq!(
            error("1 == true"),
            "error at 3: can't compare a number with true/false"
        );
        assert_eq!(
            error("1 and true"),
            "error at 3: 'and' needs true or false on both sides, but got a number"
        );
        assert_eq!(
            error("not 5"),
            "error at 1: 'not' needs true or false, but got a number"
        );
        assert_eq!(
            error("-true"),
            "error at 1: '-' needs a number, but got true/false"
        );
    }

    // ---- V3: if / else ----

    #[test]
    fn if_else_if_else() {
        let code = "\
fn discount(total) {
    if total > 1000 {
        return 100
    } else if total > 500 {
        return 50
    } else {
        return 0
    }
}
print(discount(1200))
print(discount(700))
print(discount(100))";
        assert_eq!(run(code).unwrap(), vec!["100", "50", "0"]);
    }

    #[test]
    fn if_needs_true_or_false() {
        assert_eq!(
            error("if 5 {\n  print(1)\n}"),
            "error at 4: 'if' needs true or false, but got a number (5)"
        );
    }

    #[test]
    fn block_variables_disappear_after_the_block() {
        let code = "if true {\n  let inside = 1\n  print(inside)\n}\nprint(inside)";
        assert_eq!(
            error(code),
            "error at 7: 'inside' doesn't exist. Create it first, like: let inside = 0"
        );
        // ...so the same name can be created again later.
        assert_eq!(calc("if true {\n  let a = 1\n}\nlet a = 2\nprint(a)"), "2");
    }

    #[test]
    fn a_block_can_change_an_outer_var() {
        assert_eq!(
            calc("var total = 0\nif true {\n  total = total + 5\n}\nprint(total)"),
            "5"
        );
    }

    #[test]
    fn a_name_in_sight_cannot_be_created_again_in_a_block() {
        assert_eq!(
            error("let a = 1\nif true {\n  let a = 2\n}"),
            "error at 7: 'a' already exists"
        );
    }

    // ---- V3: loops ----

    #[test]
    fn while_loops() {
        let code = "var n = 1\nwhile n <= 3 {\n  print(n)\n  n = n + 1\n}";
        assert_eq!(run(code).unwrap(), vec!["1", "2", "3"]);
        assert_eq!(
            error("while 1 {\n}"),
            "error at 7: 'while' needs true or false, but got a number (1)"
        );
    }

    #[test]
    fn for_counts_from_start_to_end_both_included() {
        assert_eq!(
            run("for i in 1..5 {\n  print(i)\n}").unwrap(),
            vec!["1", "2", "3", "4", "5"]
        );
        assert_eq!(run("for i in 3..3 {\n  print(i)\n}").unwrap(), vec!["3"]);
        // Start after the end: no rounds.
        assert!(run("for i in 5..1 {\n  print(i)\n}").unwrap().is_empty());
        assert_eq!(
            run("let n = 2\nfor i in n - 1..n * 2 {\n  print(i)\n}").unwrap(),
            vec!["1", "2", "3", "4"]
        );
    }

    #[test]
    fn the_for_counter_is_fixed_and_disappears() {
        assert!(error("for i in 1..2 {\n  i = 5\n}").contains("'i' is fixed"));
        assert!(error("for i in 1..2 {\n}\nprint(i)").contains("'i' doesn't exist"));
    }

    #[test]
    fn for_needs_whole_numbers() {
        assert_eq!(
            error("for i in 1..2.5 {\n}"),
            "error at 13: 'for' needs whole numbers, but got 2.5"
        );
        assert_eq!(
            error("for i in true..2 {\n}"),
            "error at 10: 'for' needs whole numbers, but got true"
        );
    }

    #[test]
    fn sum_with_a_loop() {
        let code = "var total = 0\nfor i in 1..100 {\n  total = total + i\n}\nprint(total)";
        assert_eq!(calc(code), "5050");
    }

    // ---- V3: functions ----

    #[test]
    fn a_function_gives_back_a_value() {
        let code =
            "fn price_with_tax(price) {\n  return price * 1.15\n}\nprint(price_with_tax(200))";
        assert_eq!(calc(code), "230");
    }

    #[test]
    fn functions_can_be_used_above_where_they_are_written() {
        let code = "print(double(21))\nfn double(x) {\n  return x * 2\n}";
        assert_eq!(calc(code), "42");
    }

    #[test]
    fn several_parameters_and_calls_inside_calls() {
        let code = "\
fn plus(a, b) {
    return a + b
}
fn square(x) {
    return x * x
}
print(square(plus(1, 2)))";
        assert_eq!(calc(code), "9");
    }

    #[test]
    fn recursion() {
        let code = "\
fn factorial(n) {
    if n <= 1 {
        return 1
    }
    return n * factorial(n - 1)
}
print(factorial(5))
print(factorial(30))";
        assert_eq!(
            run(code).unwrap(),
            vec!["120", "265252859812191058636308480000000"]
        );
    }

    #[test]
    fn a_function_without_return_value() {
        let code = "fn hello() {\n  print(1)\n}\nhello()";
        assert_eq!(calc(code), "1");
        assert_eq!(
            error("fn hello() {\n}\nprint(hello())"),
            "error at 7: 'hello' did not give back a value (it needs: return ...)"
        );
        // An empty `return` leaves the function early.
        assert_eq!(
            run("fn f() {\n  print(1)\n  return\n  print(2)\n}\nf()").unwrap(),
            vec!["1"]
        );
    }

    #[test]
    fn return_leaves_loops_too() {
        let code = "\
fn first_over(limit) {
    for i in 1..100 {
        if i * i > limit {
            return i
        }
    }
    return 0
}
print(first_over(50))";
        assert_eq!(calc(code), "8");
    }

    #[test]
    fn a_function_sees_only_what_it_is_given() {
        let code = "let tax = 0.15\nfn f(x) {\n  return x * tax\n}\nprint(f(100))";
        assert_eq!(
            error(code),
            "error at 14: 'tax' is outside this function. A function only sees what you give it: add 'tax' to its parameters\n  in f()"
        );
    }

    #[test]
    fn mistakes_inside_functions_show_the_calls() {
        let code = "fn f(a) {\n  return a / 0\n}\nfn g() {\n  return f(3) + 1\n}\nprint(g())";
        let program = parse(&tokenize(code).unwrap()).unwrap();
        let mut z = Interpreter::new();
        let mut error = None;
        for stmt in &program {
            if let Err(e) = z.execute(stmt, &mut |_| {}) {
                error = Some(e);
                break;
            }
        }
        let error = error.expect("a mistake");
        let names: Vec<_> = error
            .trace
            .iter()
            .map(|c| (c.name.as_str(), c.pos.line))
            .collect();
        // Innermost first: f was called on line 5, g on line 7.
        assert_eq!(names, [("f", 5), ("g", 7)]);
    }

    #[test]
    fn values_from_other_languages_get_a_hint() {
        let e = parse(&tokenize("let y = null").unwrap()).unwrap();
        let mut z = Interpreter::new();
        let error = z.execute(&e[0], &mut |_| {}).unwrap_err();
        assert_eq!(error.message, "Zuno has no 'null'");
        assert!(error.hint.unwrap().contains("real value"));
    }

    #[test]
    fn suggestions_are_not_silly_for_short_names() {
        assert!(
            error(
                "let x = 1
tax"
            )
            .contains("Create it first")
        );
        assert!(
            error(
                "let price = 1
Price"
            )
            .contains("Did you mean 'price'?")
        );
        assert!(
            error(
                "let plus = 1
plu"
            )
            .contains("Did you mean 'plus'?")
        );
    }

    #[test]
    fn parameters_are_fixed() {
        assert!(error("fn f(x) {\n  x = 1\n}\nf(2)").contains("'x' is fixed"));
    }

    #[test]
    fn calling_mistakes() {
        let code = "fn plus(a, b) {\n  return a + b\n}\n";
        assert_eq!(
            error(&format!("{code}plus(1)")),
            "error at 1: 'plus' needs 2 values (a, b), but got 1"
        );
        assert_eq!(
            error(&format!("{code}print(plu(1, 2))")),
            "error at 7: 'plu' doesn't exist. Did you mean 'plus'?"
        );
        assert_eq!(
            error("nope()"),
            "error at 1: 'nope' doesn't exist. Create it first, like: fn nope() { ... }"
        );
        assert_eq!(
            error("let x = 1\nx()"),
            "error at 1: 'x' is a variable, not a function"
        );
        assert_eq!(
            error(&format!("{code}print(plus)")),
            "error at 7: 'plus' is a function: call it with brackets, like plus(...)"
        );
        assert_eq!(
            error(&format!("{code}let plus = 1")),
            "error at 5: 'plus' already exists"
        );
        assert_eq!(
            error(&format!("{code}fn plus(x) {{\n}}")),
            "error at 4: 'plus' already exists"
        );
    }

    #[test]
    fn endless_recursion_gives_an_error_not_a_crash() {
        let message =
            on_big_stack(|| error("fn forever(n) {\n  return forever(n + 1)\n}\nforever(1)"));
        assert!(
            message.contains("more than 1000 function calls"),
            "{message}"
        );
    }

    #[test]
    fn deep_recursion_within_the_limit_works() {
        let shown = on_big_stack(|| {
            calc(
                "fn count(n) {\n  if n == 0 {\n    return 0\n  }\n  return 1 + count(n - 1)\n}\nprint(count(999))",
            )
        });
        assert_eq!(shown, "999");
    }

    #[test]
    fn a_mistake_inside_a_call_does_not_break_the_next_line() {
        let mut interpreter = Interpreter::new();
        let mut step = |code: &str| {
            let program = parse(&tokenize(code).unwrap()).unwrap();
            interpreter.execute(&program[0], &mut |_| {})
        };
        step("fn bad(x) {\n  let y = 1\n  return x / 0\n}").unwrap();
        step("let a = 5").unwrap();
        assert!(step("bad(1)").is_err());
        // Back at the top level: `a` is in sight, `y` and `x` are gone.
        assert_eq!(step("a").unwrap(), Some(Value::Number(number::parse("5"))));
        assert!(step("y").is_err());
    }

    #[test]
    fn edit_distances() {
        assert_eq!(edit_distance("prise", "price"), 1);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("lne", "len"), 1); // a swap
        assert_eq!(edit_distance("totla", "total"), 1);
        assert_eq!(edit_distance("abc", ""), 3);
        assert_eq!(edit_distance("", ""), 0);
    }

    // ---- text ----

    #[test]
    fn text_values_and_joining() {
        assert_eq!(calc("print(\"Hello\")"), "Hello");
        assert_eq!(
            calc("let name = \"Tisa\"\nprint(\"Hello, \" + name)"),
            "Hello, Tisa"
        );
        assert_eq!(calc("\"a\" + \"b\" + \"c\""), "abc");
        assert_eq!(calc("print(\"line 1\\nline 2\")"), "line 1\nline 2");
    }

    #[test]
    fn text_and_numbers_do_not_mix_silently() {
        assert_eq!(
            error("\"Total: \" + 200"),
            "error at 11: '+' can't join text and a number. Turn the number into text first, like: \"Total: \" + text(200)"
        );
        assert_eq!(
            error("\"a\" * 2"),
            "error at 5: '*' needs numbers, but got text"
        );
        assert_eq!(
            error("\"a\" < \"b\""),
            "error at 5: '<' needs numbers, but got text"
        );
        assert_eq!(
            error("\"5\" == 5"),
            "error at 5: can't compare text with a number"
        );
        assert_eq!(
            error("if \"yes\" {\n}"),
            "error at 4: 'if' needs true or false, but got text (yes)"
        );
    }

    #[test]
    fn text_function() {
        assert_eq!(calc("\"Total: \" + text(200)"), "Total: 200");
        assert_eq!(calc("text(0.1 + 0.2)"), "0.3");
        assert_eq!(calc("text(1 / 3)"), "0.333333333333333333333333333333…");
        assert_eq!(calc("text(3 > 2)"), "true");
        assert_eq!(calc("text(\"hi\")"), "hi");
    }

    #[test]
    fn len_counts_letters() {
        assert_eq!(calc("len(\"Tisa\")"), "4");
        assert_eq!(calc("len(\"\")"), "0");
        assert_eq!(calc("len(\"ঢাকা\")"), "4"); // letters, not bytes
        assert_eq!(
            error("len(5)"),
            "error at 5: 'len' needs text, a list or a map, but got a number"
        );
        assert_eq!(
            error("len(\"a\", \"b\")"),
            "error at 1: 'len' needs 1 value, but got 2"
        );
    }

    #[test]
    fn text_equality() {
        assert_eq!(calc("\"Tisa\" == \"Tisa\""), "true");
        assert_eq!(calc("\"Tisa\" != \"tisa\""), "true");
    }

    #[test]
    fn built_in_names_are_taken() {
        assert_eq!(
            error("let text = 1"),
            "error at 5: 'text' is built into Zuno: choose another name"
        );
        assert_eq!(
            error("fn len(x) {\n}"),
            "error at 4: 'len' is built into Zuno: choose another name"
        );
        assert_eq!(
            error("print(lne(\"a\"))"),
            "error at 7: 'lne' doesn't exist. Did you mean 'len'?"
        );
        assert!(error("print(len)").contains("is a function"));
    }

    #[test]
    fn text_in_functions_and_loops() {
        let code = "\
fn greet(name) {
    return \"Hello, \" + name + \"!\"
}
for i in 1..2 {
    print(greet(\"student \" + text(i)))
}";
        assert_eq!(
            run(code).unwrap(),
            vec!["Hello, student 1!", "Hello, student 2!"]
        );
    }

    // ---- v0.2: lists ----

    #[test]
    fn lists_are_shown_and_counted() {
        assert_eq!(calc("[120, 250, 80]"), "[120, 250, 80]");
        assert_eq!(calc("[]"), "[]");
        assert_eq!(calc("[\"Sat\", \"Sun\"]"), "[\"Sat\", \"Sun\"]");
        assert_eq!(calc("[0.1 + 0.2, 1 / 3 * 3]"), "[0.3, 1]");
        assert_eq!(calc("[[1, 2], [3]]"), "[[1, 2], [3]]");
        assert_eq!(calc("len([1, 2, 3])"), "3");
        assert_eq!(calc("len([])"), "0");
        assert_eq!(calc("text([1, 2])"), "[1, 2]");
        assert_eq!(calc("print([true, false])"), "[true, false]");
    }

    #[test]
    fn items_count_from_1() {
        let code = "let prices = [120, 250, 80]\n";
        assert_eq!(calc(&format!("{code}prices[1]")), "120");
        assert_eq!(calc(&format!("{code}prices[3]")), "80");
        assert_eq!(calc(&format!("{code}prices[len(prices)]")), "80");
        assert_eq!(calc(&format!("{code}prices[1] + prices[2]")), "370");
        assert_eq!(calc(&format!("{code}-prices[1]")), "-120");
        assert_eq!(calc("[[1, 2], [3, 4]][2][1]"), "3");
        assert_eq!(calc("[5, 6][2]"), "6");
    }

    #[test]
    fn item_mistakes() {
        let code = "let prices = [120, 250, 80]\n";
        assert_eq!(
            error(&format!("{code}prices[0]")),
            "error at 8: lists start at 1 in Zuno: use prices[1] for the first item"
        );
        assert_eq!(
            error("[1][0]"),
            "error at 5: lists start at 1 in Zuno: use list[1] for the first item"
        );
        assert_eq!(
            error(&format!("{code}prices[10]")),
            "error at 8: there is no item 10: 'prices' has 3 items"
        );
        assert_eq!(
            error(&format!("{code}prices[-1]")),
            "error at 8: there is no item -1: 'prices' has 3 items"
        );
        assert_eq!(
            error(&format!("{code}prices[99999999999999999999999]")),
            "error at 8: there is no item 99999999999999999999999: 'prices' has 3 items"
        );
        assert_eq!(
            error("let one = [5]\none[2]"),
            "error at 5: there is no item 2: 'one' has 1 item"
        );
        assert_eq!(
            error(&format!("{code}prices[1.5]")),
            "error at 8: an item number must be a whole number, but got 1.5"
        );
        assert_eq!(
            error(&format!("{code}prices[\"a\"]")),
            "error at 8: a list is looked up by item number, like prices[1], not by a name like \"a\""
        );
        assert_eq!(
            error("let x = 5\nx[1]"),
            "error at 2: '[ ]' picks an item from a list or a map, but 'x' is a number"
        );
    }

    #[test]
    fn a_list_holds_one_kind_of_value() {
        assert_eq!(
            error("[120, \"Tisa\"]"),
            "error at 7: a list holds one kind of value: item 1 is a number, but item 2 is text"
        );
        assert_eq!(
            error("[1, 2, true]"),
            "error at 8: a list holds one kind of value: item 1 is a number, but item 3 is true/false"
        );
        assert_eq!(
            error("[[1], 2]"),
            "error at 7: a list holds one kind of value: item 1 is a list, but item 2 is a number"
        );
        // Lists inside a list may be different lengths, or hold different kinds.
        assert_eq!(calc("[[1], [\"a\", \"b\"]]"), "[[1], [\"a\", \"b\"]]");
    }

    #[test]
    fn var_lists_can_change() {
        let code = "var cart = [120, 250]
cart[1] = 100
add(cart, 80)
print(cart)
remove(cart, 2)
print(cart)
cart = [1]
print(cart)";
        assert_eq!(calc(code), "[100, 250, 80]\n[100, 80]\n[1]");
    }

    #[test]
    fn an_empty_list_takes_its_kind_from_the_first_add() {
        assert_eq!(calc("var c = []\nadd(c, \"a\")\nc"), "[\"a\"]");
        assert_eq!(
            error("var c = []\nadd(c, 1)\nadd(c, \"a\")"),
            "error at 8: 'c' holds numbers, so it can't take text (a list holds one kind of value)"
        );
        // Empty again: any kind may come next.
        assert_eq!(
            calc("var c = [1]\nremove(c, 1)\nadd(c, \"a\")\nc"),
            "[\"a\"]"
        );
    }

    #[test]
    fn let_lists_are_fully_fixed() {
        let fixed = "error at 1: 'days' is fixed (made with let). Use var if it should change.";
        let code = "let days = [\"Sat\", \"Sun\"]\n";
        assert_eq!(error(&format!("{code}days[1] = \"Mon\"")), fixed);
        assert_eq!(
            error(&format!("{code}add(days, \"Mon\")")),
            fixed.replace("at 1:", "at 5:")
        );
        assert_eq!(
            error(&format!("{code}remove(days, 1)")),
            fixed.replace("at 1:", "at 8:")
        );
    }

    #[test]
    fn changing_items_keeps_one_kind() {
        assert_eq!(
            error("var c = [1]\nc[1] = \"x\""),
            "error at 3: 'c' holds numbers, so this item can't become text (a list holds one kind of value)"
        );
        assert_eq!(
            error("var g = [[1]]\ng[1] = 5"),
            "error at 3: 'g' holds lists, so this item can't become a number (a list holds one kind of value)"
        );
        assert_eq!(
            calc("var g = [[1, 2], [3, 4]]\ng[2][1] = 30\ng"),
            "[[1, 2], [30, 4]]"
        );
        assert_eq!(calc("var g = [[1]]\ng[1] = [\"a\"]\ng"), "[[\"a\"]]");
        assert_eq!(
            error("var c = [1]\nc[2] = 5"),
            "error at 3: there is no item 2: 'c' has 1 item"
        );
        assert_eq!(
            error("var x = 1\nx[1] = 5"),
            "error at 3: '[ ]' picks an item from a list or a map, but 'x' is a number"
        );
        assert_eq!(
            error("nope[1] = 5"),
            "error at 1: 'nope' doesn't exist. Create it first, like: let nope = 0"
        );
    }

    #[test]
    fn lists_are_copied() {
        // Decision 6: `var b = a` makes a copy.
        assert_eq!(
            calc("var a = [1, 2, 3]\nvar b = a\nadd(b, 4)\nb[1] = 9\nprint(a)\nprint(b)"),
            "[1, 2, 3]\n[9, 2, 3, 4]"
        );
        // A fixed list stays fixed, even through a copy.
        assert_eq!(
            calc("let days = [\"Sat\"]\nvar more = days\nadd(more, \"Sun\")\ndays"),
            "[\"Sat\"]"
        );
        // Lists inside lists are copied too.
        assert_eq!(
            calc("var a = [[1]]\nvar b = a\nb[1][1] = 2\nprint(a)\nprint(b)"),
            "[[1]]\n[[2]]"
        );
        // A function gets a copy.
        let code = "fn grow(list) {
    var mine = list
    add(mine, 0)
    return mine
}
var a = [1]
print(grow(a))
print(a)";
        assert_eq!(calc(code), "[1, 0]\n[1]");
    }

    #[test]
    fn for_each_item() {
        assert_eq!(
            calc("for p in [120, 250, 80] {\n  print(p * 2)\n}"),
            "240\n500\n160"
        );
        assert_eq!(calc("for p in [] {\n  print(p)\n}"), "");
        // The rounds use the list as it was when the loop started.
        let code = "var c = [1, 2]
for x in c {
    add(c, x * 10)
}
print(c)";
        assert_eq!(calc(code), "[1, 2, 10, 20]");
        // The item is fixed, and disappears after the loop.
        assert_eq!(
            error("for p in [1] {\n  p = 2\n}"),
            "error at 3: 'p' is fixed (made with let). Use var if it should change."
        );
        assert_eq!(
            error("for x in 5 {\n}"),
            "error at 10: 'for ... in' needs a list (like: for p in prices), a map, or a range (like: 1..5), but got a number"
        );
        assert_eq!(
            error("let p = 1\nfor p in [1] {\n}"),
            "error at 5: 'p' already exists"
        );
        // Positions, the other way.
        assert_eq!(
            calc("let d = [\"a\", \"b\"]\nfor i in 1..len(d) {\n  print(text(i) + d[i])\n}"),
            "1a\n2b"
        );
    }

    #[test]
    fn list_tool_mistakes() {
        assert_eq!(
            error("var c = [1]\nprint(add(c, 2))"),
            "error at 7: 'add' changes a list and gives back nothing: use it on its own line"
        );
        assert_eq!(
            error("add([1], 2)"),
            "error at 5: 'add' needs the name of a list first, like: add(cart, 80)"
        );
        assert_eq!(
            error("var c = [1]\nadd(c)"),
            "error at 1: 'add' needs 2 values (a list and an item, like: add(cart, 80)), but got 1"
        );
        assert_eq!(
            error("var c = [1]\nremove(c)"),
            "error at 1: 'remove' needs 2 values (a list and an item number, like: remove(cart, 2)), but got 1"
        );
        assert_eq!(
            error("var c = [1]\nremove(c, 0)"),
            "error at 11: lists start at 1 in Zuno: use c[1] for the first item"
        );
        assert_eq!(
            error("var n = 1\nadd(n, 2)"),
            "error at 5: 'add' needs a list, but 'n' is a number"
        );
        assert_eq!(
            error("var cart = [1]\nadd(crat, 2)"),
            "error at 5: 'crat' doesn't exist. Did you mean 'cart'?"
        );
        assert_eq!(
            error("let add = 1"),
            "error at 5: 'add' is built into Zuno: choose another name"
        );
        assert_eq!(
            error("fn remove(x) {\n}"),
            "error at 4: 'remove' is built into Zuno: choose another name"
        );
    }

    #[test]
    fn list_comparisons() {
        assert_eq!(calc("[1, 2] == [1, 2]"), "true");
        assert_eq!(calc("[1, 2] != [2, 1]"), "true");
        assert_eq!(calc("[] == []"), "true");
        assert_eq!(
            error("[1] == 1"),
            "error at 5: can't compare a list with a number"
        );
        assert_eq!(
            error("[1] + [2]"),
            "error at 5: '+' needs numbers, but got a list"
        );
        assert_eq!(
            error("if [1] {\n}"),
            "error at 4: 'if' needs true or false, but got a list ([1])"
        );
    }

    #[test]
    fn very_deep_lists_give_an_error_not_a_crash() {
        let code = "var x = []
for i in 1..1000 {
    x = [x]
}";
        assert_eq!(
            on_big_stack(move || error(code)),
            "error at 10: too deep: lists and maps can go at most 200 levels inside each other"
        );
        // Exactly 200 deep is fine.
        let code = "var x = []\nfor i in 1..199 {\n  x = [x]\n}\nlen(x)";
        assert_eq!(on_big_stack(move || calc(code)), "1");
        let code = "var x = []\nfor i in 1..199 {\n  x = [x]\n}\nvar y = []\nadd(y, x)";
        assert!(on_big_stack(move || error(code)).contains("too deep"));
        let code = "var x = [1]\nfor i in 1..198 {\n  x = [x]\n}\nvar z = [[[1]]]\nz[1][1] = x";
        assert!(on_big_stack(move || error(code)).contains("too deep"));
    }

    // ---- v0.2: more built-ins ----

    #[test]
    fn sum_min_max() {
        let code = "let prices = [120, 250, 80]\n";
        assert_eq!(calc(&format!("{code}sum(prices)")), "450");
        assert_eq!(calc(&format!("{code}min(prices)")), "80");
        assert_eq!(calc(&format!("{code}max(prices)")), "250");
        assert_eq!(calc("sum([0.1, 0.2])"), "0.3");
        assert_eq!(calc("sum([])"), "0");
        assert_eq!(calc("min([-1, -5, 2])"), "-5");
        assert_eq!(calc("max([\"pear\", \"Apple\"])"), "pear");
        assert_eq!(calc("min([\"b\", \"A\"])"), "A");
        assert_eq!(
            error("min([])"),
            "error at 5: 'min' needs a list with at least 1 item"
        );
        assert_eq!(
            error("max([])"),
            "error at 5: 'max' needs a list with at least 1 item"
        );
        assert_eq!(
            error("sum([\"a\"])"),
            "error at 5: 'sum' needs a list of numbers, but it holds text"
        );
        assert_eq!(
            error("max([[1]])"),
            "error at 5: 'max' needs a list of numbers or text, but it holds lists"
        );
        assert_eq!(
            error("sum(5)"),
            "error at 5: 'sum' needs a list, but got a number"
        );
        assert_eq!(error("sum()"), "error at 1: 'sum' needs 1 value, but got 0");
    }

    #[test]
    fn has_an_item() {
        let code = "let prices = [120, 250, 80]\n";
        assert_eq!(calc(&format!("{code}has(prices, 250)")), "true");
        assert_eq!(calc(&format!("{code}has(prices, 251)")), "false");
        assert_eq!(calc(&format!("{code}has(prices, 500 / 2)")), "true");
        // A different kind is simply not there.
        assert_eq!(calc(&format!("{code}has(prices, \"Tisa\")")), "false");
        assert_eq!(calc("has([], 1)"), "false");
        assert_eq!(calc("has([[1, 2]], [1, 2])"), "true");
        assert_eq!(calc("has([\"Sat\"], \"sat\")"), "false");
        assert_eq!(
            error("has([1])"),
            "error at 1: 'has' needs 2 values (a list and an item, like: has(prices, 250)), but got 1"
        );
        assert_eq!(
            error("has(\"Tisa\", \"T\")"),
            "error at 5: 'has' needs a list, but got text"
        );
        assert_eq!(
            calc("let p = [1]\nif has(p, 1) {\n  print(\"yes\")\n}"),
            "yes"
        );
    }

    #[test]
    fn sort_gives_back_a_sorted_copy() {
        // Decision 2: the original stays the same, so `let` lists work too.
        assert_eq!(
            calc("let prices = [120, 250, 80]\nprint(sort(prices))\nprint(prices)"),
            "[80, 120, 250]\n[120, 250, 80]"
        );
        assert_eq!(calc("var p = [3, 1, 2]\np = sort(p)\np"), "[1, 2, 3]");
        assert_eq!(calc("sort([])"), "[]");
        assert_eq!(
            calc("sort([1 / 3, 0.3, -1])"),
            "[-1, 0.3, 0.333333333333333333333333333333…]"
        );
        // A to Z, ignoring capitals; the same word with a capital comes first.
        assert_eq!(
            calc("sort([\"banana\", \"Apple\", \"cherry\", \"apple\"])"),
            "[\"Apple\", \"apple\", \"banana\", \"cherry\"]"
        );
        // Without ignoring capitals, "Banana" would come before "apple".
        assert_eq!(
            calc("sort([\"apple\", \"Banana\"])"),
            "[\"apple\", \"Banana\"]"
        );
        assert_eq!(calc("max([\"pear\", \"Zoo\"])"), "Zoo");
        assert_eq!(
            error("sort([true, false])"),
            "error at 6: 'sort' needs a list of numbers or text, but it holds true/false values"
        );
    }

    #[test]
    fn round_like_at_school() {
        assert_eq!(calc("round(10 / 3, 2)"), "3.33");
        assert_eq!(calc("round(3.345, 2)"), "3.35");
        assert_eq!(calc("round(2.5)"), "3");
        assert_eq!(calc("round(-2.5)"), "-3");
        assert_eq!(calc("round(2.4)"), "2");
        assert_eq!(calc("round(7)"), "7");
        assert_eq!(calc("round(2 / 3, 0)"), "1");
        assert_eq!(calc("round(0.125, 2)"), "0.13");
        assert_eq!(calc("round(1.5, 5)"), "1.5");
        assert_eq!(calc("round(1 / 3, 100) == round(1 / 3, 100)"), "true");
        let wrong = "the number of decimals must be a whole number from 0 to 100";
        assert_eq!(error("round(1, 1.5)"), format!("error at 10: {wrong}"));
        assert_eq!(error("round(1, -1)"), format!("error at 10: {wrong}"));
        assert_eq!(error("round(1, 101)"), format!("error at 10: {wrong}"));
        assert_eq!(error("round(1, \"2\")"), format!("error at 10: {wrong}"));
        assert_eq!(
            error("round(\"a\")"),
            "error at 7: 'round' needs a number, but got text"
        );
        assert_eq!(
            error("round(1, 2, 3)"),
            "error at 1: 'round' needs 1 or 2 values (a number, and maybe how many decimals, like: round(3.345, 2)), but got 3"
        );
    }

    #[test]
    fn the_new_names_are_built_in() {
        for name in ["sum", "min", "max", "has", "sort", "round"] {
            assert_eq!(
                error(&format!("let {name} = 1")),
                format!("error at 5: '{name}' is built into Zuno: choose another name")
            );
        }
    }

    // ---- v0.3: files and text tools ----

    /// A new, empty folder for one test.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zuno-it-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_program_adds_up_a_file() {
        let dir = folder("shop");
        std::fs::write(dir.join("prices.txt"), "120\n250\r\n 80 \n").unwrap();
        let code = "var total = 0
for row in lines(\"prices.txt\") {
    total = total + number(row)
}
write(\"total.txt\", \"Total: \" + text(total))
append(\"total.txt\", \"!\")
print(read(\"total.txt\"))
print(exists(\"total.txt\"))
print(exists(\"nope.txt\"))";
        assert_eq!(
            run_in(dir.clone(), code).unwrap(),
            ["Total: 450!", "true", "false"]
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("total.txt")).unwrap(),
            "Total: 450!"
        );
    }

    #[test]
    fn files_stay_in_the_programs_folder() {
        let dir = folder("safe");
        let no = "Zuno can only use files in the program's folder";
        for code in [
            "read(\"../x.txt\")",
            "write(\"../x.txt\", \"x\")",
            "append(\"/tmp/x.txt\", \"x\")",
            "lines(\"C:/x.txt\")",
            "exists(\"..\")",
        ] {
            let e = run_in(dir.clone(), code).unwrap_err();
            assert!(e.ends_with(no), "{code}: {e}");
        }
        assert!(!dir.parent().unwrap().join("x.txt").exists());
    }

    #[test]
    fn file_mistakes() {
        let dir = folder("mistakes");
        let e = |code: &str| run_in(dir.clone(), code).unwrap_err();
        assert_eq!(
            e("read(\"nope.txt\")"),
            "error at 6: can't find 'nope.txt' in the program's folder"
        );
        assert_eq!(
            e("read(5)"),
            "error at 6: 'read' needs text, but got a number"
        );
        assert_eq!(
            e("print(write(\"a.txt\", \"x\"))"),
            "error at 7: 'write' writes a file and gives back nothing: use it on its own line"
        );
        assert_eq!(
            e("write(\"a.txt\", 450)"),
            "error at 16: 'write' needs text to write, but got a number: use text(...) first"
        );
        assert_eq!(
            e("write(\"a.txt\")"),
            "error at 1: 'write' needs 2 values (a file name and some text, like: write(\"report.txt\", \"Total: 450\")), but got 1"
        );
    }

    #[test]
    fn text_to_numbers() {
        assert_eq!(calc("number(\"120\")"), "120");
        assert_eq!(calc("number(\" 12.5 \")"), "12.5");
        assert_eq!(calc("number(\"-0.1\") + number(\"0.3\")"), "0.2");
        assert_eq!(calc("number(7)"), "7");
        for bad in [
            "abc", "12,5", "1.", ".5", "", "-", "1e5", "+1", "1.2.3", "12 5",
        ] {
            assert_eq!(
                error(&format!("number({})", crate::lexer::quoted(bad))),
                format!(
                    "error at 8: can't turn {} into a number",
                    crate::lexer::quoted(bad)
                ),
                "{bad}"
            );
        }
        assert_eq!(
            error("number(true)"),
            "error at 8: 'number' needs text, like: number(\"120\"), but got true/false"
        );
    }

    #[test]
    fn text_tools() {
        assert_eq!(calc("split(\"a,b,c\", \",\")"), "[\"a\", \"b\", \"c\"]");
        assert_eq!(calc("split(\"a, b\", \", \")"), "[\"a\", \"b\"]");
        assert_eq!(calc("split(\"abc\", \",\")"), "[\"abc\"]");
        assert_eq!(calc("split(\"a,,b\", \",\")"), "[\"a\", \"\", \"b\"]");
        assert_eq!(calc("join([\"a\", \"b\"], \", \")"), "a, b");
        assert_eq!(calc("join([], \", \")"), "");
        assert_eq!(calc("trim(\"  hi \\n\")"), "hi");
        assert_eq!(calc("upper(\"zuno\")"), "ZUNO");
        assert_eq!(calc("lower(\"Tisa\")"), "tisa");
        assert_eq!(
            error("split(\"a\", \"\")"),
            "error at 12: 'split' needs something to cut at, like \",\""
        );
        assert_eq!(
            error("join([1, 2], \",\")"),
            "error at 6: 'join' needs a list of text, but it holds numbers: use text(...) on each item first"
        );
        assert_eq!(
            error("upper(5)"),
            "error at 7: 'upper' needs text, but got a number"
        );
        assert_eq!(
            error("join(\"ab\", \",\")"),
            "error at 6: 'join' needs a list, but got text"
        );
    }

    #[test]
    fn the_newest_names_are_built_in() {
        for name in [
            "read", "write", "append", "lines", "exists", "number", "split", "join", "trim",
            "upper", "lower",
        ] {
            assert_eq!(
                error(&format!("let {name} = 1")),
                format!("error at 5: '{name}' is built into Zuno: choose another name")
            );
        }
    }

    // ---- maps ----

    #[test]
    fn maps_look_up_by_name() {
        let code =
            "let prices = {\"apple\": 120, \"pear\": 80}\nprint(prices[\"apple\"])\nprint(prices)";
        assert_eq!(calc(code), "120\n{\"apple\": 120, \"pear\": 80}");
        assert_eq!(calc("print({})"), "{}");
        // Text values keep their quotes, like in a list.
        assert_eq!(calc("print({\"day\": \"Sat\"})"), "{\"day\": \"Sat\"}");
    }

    #[test]
    fn maps_over_several_lines() {
        let code = "let prices = {\n    \"apple\": 120,\n    \"pear\": 80,\n}\nprint(len(prices))";
        assert_eq!(calc(code), "2");
        // A map inside a list, and a list inside a map.
        assert_eq!(
            calc("let shop = [{\"a\": [1, 2]}, {\"b\": [3]}]\nprint(shop[2][\"b\"][1])"),
            "3"
        );
    }

    #[test]
    fn missing_names_explain_how_to_check() {
        assert_eq!(
            error("let prices = {\"apple\": 120}\nprint(prices[\"kiwi\"])"),
            "error at 14: there is no \"kiwi\" in 'prices'\n  hint: use has(prices, \"kiwi\") to check first"
        );
        assert_eq!(
            error("let prices = {\"apple\": 120}\nprint(prices[1])"),
            "error at 14: a map is looked up by name (text), like prices[\"apple\"], but this is a number"
        );
        assert_eq!(
            error("let p = [1]\nprint(p[\"a\"])"),
            "error at 9: a list is looked up by item number, like p[1], not by a name like \"a\""
        );
    }

    #[test]
    fn var_maps_add_and_change_let_maps_dont() {
        let code = "var prices = {\"apple\": 120}\nprices[\"kiwi\"] = 150\nprices[\"apple\"] = 100\nprint(prices)";
        assert_eq!(calc(code), "{\"apple\": 100, \"kiwi\": 150}");
        assert_eq!(
            error("let prices = {\"apple\": 120}\nprices[\"kiwi\"] = 150"),
            "error at 1: 'prices' is fixed (made with let). Use var if it should change."
        );
        // Deep inside: the outer name must exist.
        assert_eq!(
            calc("var m = {\"a\": {\"x\": 1}}\nm[\"a\"][\"y\"] = 2\nprint(m)"),
            "{\"a\": {\"x\": 1, \"y\": 2}}"
        );
        assert!(
            error("var m = {\"a\": {\"x\": 1}}\nm[\"b\"][\"y\"] = 2")
                .contains("there is no \"b\" in 'm'")
        );
    }

    #[test]
    fn maps_hold_one_kind_of_value() {
        assert_eq!(
            error("let m = {\"a\": 1, \"b\": \"x\"}"),
            "error at 23: a map holds one kind of value: \"a\" is a number, but \"b\" is text"
        );
        assert_eq!(
            error("var m = {\"a\": 1}\nm[\"b\"] = \"x\""),
            "error at 3: 'm' holds numbers, so it can't take text (a map holds one kind of value)"
        );
        // An empty map takes its kind from the first value.
        assert_eq!(
            calc("var m = {}\nm[\"a\"] = \"x\"\nprint(m)"),
            "{\"a\": \"x\"}"
        );
    }

    #[test]
    fn map_names_are_text_and_appear_once() {
        assert_eq!(
            error("let m = {1: 2}"),
            "error at 10: the names in a map must be text, like \"apple\", but this is a number"
        );
        assert_eq!(
            error("let m = {\"a\": 1, \"a\": 2}"),
            "error at 18: \"a\" is in this map twice"
        );
        // From JavaScript: names without quotes.
        assert_eq!(
            error("let m = {apple: 120}"),
            "error at 10: 'apple' doesn't exist\n  hint: names in a map need quotes, like: {\"apple\": ...}"
        );
        // A real variable can be a name.
        assert_eq!(
            calc("let fruit = \"pear\"\nlet m = {fruit: 80}\nprint(m)"),
            "{\"pear\": 80}"
        );
    }

    #[test]
    fn map_tools() {
        let start = "var prices = {\"apple\": 120, \"pear\": 80, \"kiwi\": 150}\n";
        assert_eq!(calc(&format!("{start}print(len(prices))")), "3");
        assert_eq!(
            calc(&format!("{start}print(has(prices, \"pear\"))")),
            "true"
        );
        assert_eq!(calc(&format!("{start}print(has(prices, 5))")), "false");
        assert_eq!(
            calc(&format!("{start}print(keys(prices))")),
            "[\"apple\", \"pear\", \"kiwi\"]"
        );
        assert_eq!(
            calc(&format!("{start}print(values(prices))")),
            "[120, 80, 150]"
        );
        assert_eq!(calc(&format!("{start}print(sum(values(prices)))")), "350");
        // Removing keeps the order of the rest.
        assert_eq!(
            calc(&format!("{start}remove(prices, \"pear\")\nprint(prices)")),
            "{\"apple\": 120, \"kiwi\": 150}"
        );
        assert_eq!(
            error(&format!("{start}remove(prices, \"plum\")")),
            "error at 16: there is no \"plum\" in 'prices'\n  hint: use has(prices, \"plum\") to check first"
        );
        assert_eq!(
            error(&format!("{start}add(prices, 5)")),
            "error at 5: 'add' is for lists, but 'prices' is a map\n  hint: to add to a map, write: prices[\"name\"] = value"
        );
        assert_eq!(
            error(&format!("{start}print(sum(prices))")),
            "error at 11: 'sum' needs a list, but got a map\n  hint: use sum(values(prices)) or sum(keys(prices))"
        );
        assert_eq!(
            error("print(keys([1]))"),
            "error at 12: 'keys' needs a map, like: keys(prices), but got a list"
        );
    }

    #[test]
    fn for_goes_through_the_names_in_order() {
        let code = "let prices = {\"pear\": 80, \"apple\": 120}\nfor fruit in prices {\n    print(fruit + \": \" + text(prices[fruit]))\n}";
        assert_eq!(calc(code), "pear: 80\napple: 120");
    }

    #[test]
    fn maps_are_copied_and_compared_by_content() {
        let code = "var a = {\"x\": 1}\nvar b = a\nb[\"x\"] = 2\nprint(a)\nprint(b)";
        assert_eq!(calc(code), "{\"x\": 1}\n{\"x\": 2}");
        // The order doesn't matter for ==.
        assert_eq!(
            calc("print({\"a\": 1, \"b\": 2} == {\"b\": 2, \"a\": 1})"),
            "true"
        );
        assert_eq!(calc("print({\"a\": 1} != {\"a\": 2})"), "true");
        assert_eq!(
            error("print({\"a\": 1} == [1])"),
            "error at 16: can't compare a map with a list"
        );
    }

    #[test]
    fn keys_and_values_are_built_in() {
        assert_eq!(
            error("let keys = 1"),
            "error at 5: 'keys' is built into Zuno: choose another name"
        );
    }

    // ---- v0.5: optional types ----

    #[test]
    fn typed_code_runs_like_untyped_code() {
        let code = "var price: number = 120\nprice = 150\nfn tax(p: number) -> number {\n    return p * 0.15\n}\nprint(tax(price))\nvar cart: list of number = []\nadd(cart, 5)\nlet m: map of text = {\"a\": \"x\"}\nlet ok: bool = 1 > 0\nprint(cart)\nprint(m)\nprint(ok)";
        assert_eq!(calc(code), "22.5\n[5]\n{\"a\": \"x\"}\ntrue");
        // Types are optional: mixing typed and untyped names is fine.
        assert_eq!(
            calc("fn f(a, b: number) {\n    return a + b\n}\nprint(f(1, 2))"),
            "3"
        );
    }

    #[test]
    fn a_typed_name_keeps_its_type() {
        assert_eq!(
            error("let name: text = 5"),
            "error at 18: 'name' must be text (: text), but this is a number"
        );
        assert_eq!(
            error("var price: number = 120\nprice = \"cheap\""),
            "error at 9: 'price' is a number (: number), so it can't become text"
        );
        // Without a type, a var can still change kind, as before.
        assert_eq!(calc("var x = 1\nx = \"a\"\nprint(x)"), "a");
    }

    #[test]
    fn lists_and_maps_check_every_value() {
        assert_eq!(
            error("let p: list of number = [1, \"a\"]"),
            "error at 29: a list holds one kind of value: item 1 is a number, but item 2 is text"
        );
        assert_eq!(
            error("let p: list of number = [\"a\"]"),
            "error at 25: 'p' must be a list of numbers (: list of number), but this is a list of text"
        );
        assert_eq!(
            error("var cart: list of number = []\nadd(cart, \"apple\")"),
            "error at 11: 'cart' holds numbers (: list of number), so it can't take text"
        );
        assert_eq!(
            error("var grid: list of list of number = [[1]]\ngrid[1][1] = \"x\""),
            "error at 14: 'grid' holds numbers (: list of list of number), so this can't be text"
        );
        assert_eq!(
            error("var m: map of number = {}\nm[\"a\"] = \"x\""),
            "error at 10: 'm' holds numbers (: map of number), so this can't be text"
        );
        // An empty list fits any list type.
        assert_eq!(calc("let e: list of text = []\nprint(len(e))"), "0");
    }

    #[test]
    fn typed_parameters_are_checked_at_the_call() {
        assert_eq!(
            error("fn tax(p: number) -> number {\n    return p * 0.15\n}\nprint(tax(\"hello\"))"),
            "error at 11: 'p' in tax() must be a number (: number), but this is text"
        );
    }

    #[test]
    fn typed_results_are_checked_at_the_return() {
        assert_eq!(
            error("fn f(x) -> text {\n    return 5\n}\nprint(f(1))"),
            "error at 12: 'f' must give back text (-> text), but this is a number\n  in f()"
        );
        assert_eq!(
            error("fn f(x) -> number {\n    return\n}\nf(1)"),
            "error at 5: 'f' must give back a number (-> number), but this is nothing\n  in f()"
        );
        assert_eq!(
            error("fn f(x) -> number {\n    print(x)\n}\nf(1)"),
            "error at 4: 'f' must give back a number (-> number), but it ended without 'return'\n  in f()"
        );
        // Inside a function, a call to another function keeps its own rules.
        assert_eq!(
            calc(
                "fn inner() -> text {\n    return \"a\"\n}\nfn outer() -> number {\n    let s = inner()\n    return len(s)\n}\nprint(outer())"
            ),
            "1"
        );
    }
}
