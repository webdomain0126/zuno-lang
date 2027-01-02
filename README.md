# Zuno

**Zuno** is a small, friendly programming language, written in Rust by Tisa Akhter.

> Status: **v0.4.0**: maps and modules (`use`). Zuno is young: it is great for learning and small
> scripts, and it will grow a version at a time. See [CHANGELOG.md](CHANGELOG.md).

The goal: code that reads easily like **Python**, with optional types like **TypeScript**,
safety like **Rust**, and simple concurrency like **Go**. Zuno runs Zuno code (`.zn` files);
it borrows *ideas* from those languages, not their code.

## A taste of Zuno

```
// shop.zn: a small shop bill
let tax = 0.15        // fixed: made with let
var total = 0         // can change: made with var

for price in 100..102 {
    total = total + price
}

fn discount(amount) {
    if amount > 300 and amount < 1000 {
        return 30
    } else {
        return 0
    }
}

print(total)                                   // 303
print((total - discount(total)) * (1 + tax))   // 313.95
```

## Install

**Download (no Rust needed):** open the
[latest release](https://github.com/webdomain0126/zuno-lang/releases/latest), download the
file for your computer, and unzip it:

| Computer | File |
|---|---|
| Windows | `zuno-…-x86_64-pc-windows-msvc.zip` |
| Linux | `zuno-…-x86_64-unknown-linux-gnu.tar.gz` |
| Mac (M1 and newer) | `zuno-…-aarch64-apple-darwin.tar.gz` |
| Mac (Intel) | `zuno-…-x86_64-apple-darwin.tar.gz` |

Then, in that folder:

```
zuno run examples/hello.zn        (Windows: zuno.exe run examples\hello.zn)
```

On a Mac, the first run may say the developer can't be verified, because Zuno isn't signed by
Apple yet. Right-click `zuno` → Open once, or run `xattr -d com.apple.quarantine zuno`.

## Try it from the source code

You need [Rust](https://www.rust-lang.org/tools/install).

```
git clone https://github.com/webdomain0126/zuno-lang.git
cd zuno-lang
cargo run -- run examples/shop.zn
```

Or open the `zuno>` prompt and type code line by line:

```
cargo run
Zuno 0.4.0 — type code, or "exit" to quit
zuno> let price = 120
zuno> price * 3
360
zuno> 0.1 + 0.2
0.3
zuno> exit
```

## The language so far

| Write | Meaning |
|---|---|
| `let tax = 0.15` | create a variable that **never changes** |
| `var total = 0` | create a variable that **can change** |
| `total = total + 120` | change a `var` |
| `print(total)` | show a value |
| `+ - * /` and `( )` | calculate, in the usual math order |
| `"Hello"` | text, in double quotes (`\n` = new line, `\"` = a quote) |
| `"Hello, " + name` | join two texts |
| `text(200)`, `len("Tisa")` | turn a value into text; count the letters in a text |
| `true`, `false` | yes and no |
| `== != < <= > >=` | compare two values |
| `and`, `or`, `not` | combine true/false |
| `if total > 100 { ... } else if ... { ... } else { ... }` | choose |
| `while n > 0 { ... }` | repeat while something is true |
| `for i in 1..5 { ... }` | count from 1 to 5 (both included) |
| `fn tax(price) { return price * 0.15 }` | create a function |
| `tax(200)` | call a function |
| `let prices = [120, 250, 80]` | a list (one kind of value; `[]` is an empty list) |
| `prices[1]` | item 1: lists count from 1 |
| `cart[1] = 100`, `add(cart, 80)`, `remove(cart, 2)` | change a `var` list |
| `len(prices)` | how many items |
| `for price in prices { ... }` | once for each item |
| `sum(prices)`, `min(prices)`, `max(prices)` | add up, smallest, biggest |
| `has(prices, 250)` | is the item in the list? (`true`/`false`) |
| `sort(prices)` | a sorted copy: numbers small to big, text A to Z |
| `round(10 / 3, 2)`, `round(2.5)` | round like at school: `3.33`, `3` |
| `read("notes.txt")`, `lines("prices.txt")` | a file's text, or its lines as a list |
| `write("total.txt", "450")`, `append(...)` | replace a file, or add to its end |
| `exists("notes.txt")` | is the file there? |
| `number("120")`, `split("a,b", ",")`, `join(list, ", ")` | text to a number; cut text; join text |
| `trim(" hi ")`, `upper("hi")`, `lower("HI")` | remove spaces; capitals; small letters |
| `let prices = {"apple": 120, "pear": 80}` | a map: a name (text) for each value (`{}` is an empty map) |
| `prices["apple"]` | the value for a name |
| `stock["kiwi"] = 5`, `remove(stock, "kiwi")` | add or change, and remove, in a `var` map |
| `keys(prices)`, `values(prices)` | the names, or the values, as a list |
| `for fruit in prices { ... }` | once for each name, in the order they were added |
| `use tools` | the functions and `let` values of `tools.zn` (next to the program) |
| `use shop/tools` | the same, from a folder inside the program's folder |
| `let price: number = 120` | a type (optional): `number`, `text`, `bool`, `list of number`, `map of text` |
| `fn tax(price: number) -> number { ... }` | types for a function's values and what it gives back |
| `// a note` | a comment: Zuno ignores it |

One instruction per line, with no `;`. Inside `[ ]` and `( )`, an instruction can go over
several lines, and a comma after the last item is fine:

```
let menu = [
    "Burger",
    "Pizza",
]
```

 Blocks use `{ }`, and `else` goes on the same line as
the `}` before it. Names use letters, digits and `_`, start with a letter or `_`, and `Price`
and `price` are different names.

**Rules that keep programs safe:**

- `if` and `while` only accept `true` or `false` (`if 5 { }` is a mistake)
- variables made inside `{ }` disappear when the block ends
- a function only sees its own parameters and variables: what it needs, you give it
- parameters and `for` counters are fixed, like `let`
- text and numbers don't mix by accident: `"Total: " + 200` is a mistake; write `"Total: " + text(200)`
- a list holds one kind of value, and a `let` list can't change at all
- lists are copied: after `var b = a`, changing `b` never changes `a`
- a program can only use files in its own folder, so running someone else's `.zn` file is safe

## Friendly errors

Zuno points to the exact place and says what to do:

```
error at line 5, col 7: 'prise' doesn't exist. Did you mean 'price'?
  5 | print(prise)
    |       ^
```

Code from other languages gets a hint, and a mistake inside a function shows where it was called:

```
error at line 3, col 3: Zuno doesn't know 'elif'
  3 | } elif x > 2 {
    |   ^
  hint: use 'else if', right after the '}', like: } else if x > 2 {

error at line 2, col 12: division by zero
  2 |   return price / count
    |            ^
  in average(), called at line 9
```

Other examples: `'tax' is fixed (made with let). Use var if it should change.`,
`'price' already exists`, `division by zero`, `'if' needs true or false, but got a number (5)`,
`'plus' needs 2 values (a, b), but got 1`, `lists start at 1 in Zuno: use prices[1] for the first item`,
`there is no item 10: 'prices' has 3 items`, and `use 'and' instead of '&&'` for people coming from
other languages. Mistakes in how the code is written are found before anything runs.

## Exact numbers

Most languages store numbers in binary, so `0.1 + 0.2` gives `0.30000000000000004`.
Zuno keeps every number as an **exact fraction of whole numbers of any size**:

- `0.1 + 0.2` is exactly `0.3`
- `1 / 3 * 3` is exactly `1`
- there is no size limit: `99999999999999999999 * 99999999999999999999` works

A decimal that never ends, like `10 / 3`, is shown with 30 digits and `…` ("it keeps going"),
but Zuno still keeps the exact value inside.

## How it works

Every piece of code goes through three parts:

1. **Lexer** (`src/lexer.rs`): cuts the text into tokens: `let price = 2.5` → `let` `price` `=` `2.5`
2. **Parser** (`src/parser.rs`): builds instructions, and a tree for each value, so `*` happens before `+`
3. **Interpreter** (`src/interpreter.rs`): runs the instructions and remembers variables

Why Zuno looks the way it does: see [DESIGN.md](DESIGN.md).

## Roadmap

- [x] **V1** calculator: exact numbers, `+ - * /`, brackets, clear errors
- [x] **V2** variables (`let` / `var`), `print`, comments, running `.zn` files
- [x] **V3** `true`/`false`, comparisons, `and`/`or`/`not`, `if`/`else`, `while`, `for`, functions
- [x] Text: `"Hello"`, joining with `+`, `text()` and `len()`
- [x] **v0.1** release: downloads for Windows, Linux and macOS
- [x] **v0.2**: lists, `sum` / `min` / `max` / `has` / `sort` / `round`, long lists over several lines
- [x] **v0.3**: reading and writing files, text tools, better errors (hints for other languages, colours)
- [x] **v0.4**: maps (key → value) and modules (`use`)
- [ ] **v0.5**: optional types (`let x: number`): done in `main`, not released yet
- [ ] **v1.0** (Dec 2027): a faster engine, a docs website, stable

## License

MIT
