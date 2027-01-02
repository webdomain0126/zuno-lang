# Changelog

All notable changes to Zuno are listed here.

## [Unreleased]

### Added

- Optional types: `let price: number = 120`, `var cart: list of number = []`,
  `fn tax(price: number) -> number { ... }`. Type words: `number`, `text`, `bool`,
  `list of ...`, `map of ...`.
- Types are checked while running: in `let`, changes, list and map items, `add()`, calls and
  `return`, with the mistake shown at the wrong value.
- Hints for types from other languages (`int`, `string`, `boolean`, `array`, `list<number>`,
  `fn f(a): number`, `int n = 5`) and for typos (`numbr` → `number`).
- `examples/types.zn`.

## [0.4.0] - 2026-12-30

### Added

- **Maps:** `{"apple": 120, "pear": 80}`, a name (text) for each value, in the order they were
  added. `prices["apple"]` looks a value up, and `stock["kiwi"] = 5` adds or changes one in a
  `var` map. `len`, `has` and `remove` work on maps; `keys(m)` and `values(m)` give lists; `for
  name in m` goes through the names. Maps hold one kind of value, are copied like lists, and
  `==` compares their contents in any order. Maps can go over several lines, like lists.
- A missing name explains how to check first: `there is no "kiwi" in 'prices'` with the hint
  `use has(prices, "kiwi") to check first`.
- Hints for dots from other languages: `cart.push(5)` → `use add(cart, ...)`, `name.length` →
  `use len(name)`, `prices.apple` → `prices["apple"]`.
- `examples/maps.zn`.
- **Modules:** `use tools` gives a program the functions and `let` values of `tools.zn`, from
  the program's folder (or a folder inside it: `use shop/tools`). A used file can only have
  `fn`, `let` and `use`, so using it never runs hidden code. `use` lines go at the top. Each file
  is loaded once; two files that use each other get a clear mistake; a name in two files is a
  mistake that says where each comes from. Mistakes in a used file show that file's name and
  line, and calls between files are listed: `in tax(), called at tools.zn line 4`.
- `examples/shop/`: a bill that uses the shop's tools.

### Changed

- `keys` and `values` are now built in, and `use` is a keyword, so they can't be used as names.
- The hint for `import` (and `include`, `require`) now says: `to use another file, write: use
  tools`.

## [0.3.0] - 2026-12-25

### Added

- **Files:** `read`, `write`, `append`, `lines` and `exists`. A program can only use files in
  its own folder (and the folders inside it), so running someone else's `.zn` file can't touch
  your other files. Files must be text, up to 100 MB.
- **Text tools:** `number("120")`, `split`, `join`, `trim`, `upper`, `lower`.
- The reading rule in DESIGN.md: easy to read for beginners, never annoying for programmers.
- **Better errors:**
  - Hints for code from other languages, on their own `hint:` line: `elif`, `def`,
    `function`, `x++`, `x += 1`, `if x = 5`, `null`, `None`, `True`, `;`, `#`, `'text'`,
    `import`, `switch`, `const`, `int x`, `echo` and more.
  - A mistake inside a function shows the calls that led there: `in tax(), called at line 9`.
    Repeated calls are one line (`999 times`), and at most 4 lines are shown.
  - Colours in the terminal: red `error`, grey line numbers, green hints. Off in files and pipes,
    and with `NO_COLOR`.

### Changed

- `print price` now gives the example with your own name: `print(price)`.
- `read`, `write`, `append`, `lines`, `exists`, `number`, `split`, `join`, `trim`, `upper` and
  `lower` are now built in, so they can't be used as names.

## [0.2.0] - 2026-12-20

### Added

- **Lists:** `[120, 250, 80]`, counting from 1: `prices[1]` is the first item.
  - `let` lists are fully fixed; `var` lists can change: `cart[1] = 100`, `add(cart, 80)`,
    `remove(cart, 2)`.
  - `len(list)` counts the items.
  - `for price in prices { ... }` runs once for each item.
  - A list holds one kind of value; lists inside lists work: `grid[2][1]`.
  - Lists are copied: after `var b = a`, changing `b` never changes `a`.
  - Friendly errors: `prices[0]` explains that lists start at 1, and a missing item says how
    many items the list has.
  - Lists can go at most 200 levels inside each other.

- **More built-ins:** `sum`, `min`, `max`, `has(list, item)`, `sort(list)` (gives back a sorted
  copy; text A to Z ignoring capitals), and `round(x)` / `round(x, 2)` (school rounding: 2.5 → 3).

- **Long lists and calls over several lines:** inside `[ ]` and `( )`, new lines don't end
  the instruction, and a comma after the last item is fine. A bracket that is never closed is
  reported at the bracket. The `zuno>` prompt waits until `[` and `(` are closed too.

### Changed

- The length limit now counts one instruction (which can span several lines), not one line.
- `add`, `remove`, `sum`, `min`, `max`, `has`, `sort` and `round` are now built in, so they can't be used as names for variables or
  functions. Using a built-in name now says *'add' is built into Zuno: choose another name*.

## [0.1.0] - 2026-12-17

The first release of Zuno, a small, friendly programming language written in Rust.

### Added

- **Exact numbers** with no size limit: `0.1 + 0.2` is exactly `0.3`, and `1 / 3 * 3` is
  exactly `1`. Never-ending decimals show 30 digits and `…`.
- **Variables:** `let` (fixed) and `var` (can change), changed with `name = value`.
- **Text:** `"Hello"`, joined with `+`, with escapes `\n`, `\t`, `\"` and `\\`.
  Text + number is an error; `text(value)` turns a value into text, and `len(text)` counts
  letters.
- **True/false**, comparisons (`== != < <= > >=`) and `and`, `or`, `not`.
- **Choices and loops:** `if` / `else if` / `else`, `while`, and `for i in 1..5` (both ends
  included).
- **Functions** with `fn` and `return`, including functions that call themselves. A function
  only sees what you give it.
- `print(value)` and `// comments`.
- **The `zuno` command:** `zuno run file.zn` runs a file; `zuno` opens the `zuno>` prompt,
  which remembers variables and functions and accepts blocks over several lines.
- **Friendly errors** with the line, the column, the code and a `^` marker, plus hints like
  "Did you mean 'price'?" and "use 'and' instead of '&&'".
- **Safety limits**, so strange programs get a clear error instead of crashing.
- Examples: `hello`, `shop`, `exact`, `discount`, `loops`, `factorial`, `mistake`.
- Downloads for Windows, Linux and macOS on every GitHub release.
