# Zuno

**Zuno** is a small, friendly programming language, written in Rust by Tisa Akhter.

> Status: early. **V1** (a calculator with exact numbers) and **V2** (variables, `print`
> and running `.zn` files) are done; **V3** (`if`, loops, functions) is next.

The goal: code that reads easily like **Python**, with optional types like **TypeScript**,
safety like **Rust**, and simple concurrency like **Go**. Zuno runs Zuno code (`.zn` files);
it borrows *ideas* from those languages, not their code.

## A taste of Zuno

```
// shop.zn: a small shop bill
let tax = 0.15        // fixed: made with let
var total = 0         // can change: made with var

total = total + 120
total = total + 80

print(total)              // 200
print(total * (1 + tax))  // 230
```

## Try it

You need [Rust](https://www.rust-lang.org/tools/install).

```
git clone https://github.com/webdomain0126/zuno-lang.git
cd zuno-lang
cargo run -- run examples/shop.zn
```

Or open the `zuno>` prompt and type code line by line:

```
cargo run
Zuno 0.1.0 — type code, or "exit" to quit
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
| `// a note` | a comment: Zuno ignores it |

One instruction per line, with no `;`. Names use letters, digits and `_`, start with a letter
or `_`, and `Price` and `price` are different names.

## Friendly errors

Zuno points to the exact place and says what to do:

```
error at line 5, col 7: 'prise' doesn't exist. Did you mean 'price'?
  5 | print(prise)
    |       ^
```

Other examples: `'tax' is fixed (made with let). Use var if it should change.`,
`'price' already exists`, `division by zero`. Mistakes in how the code is written are found
before anything runs.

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
- [ ] **V3** `if`, loops, functions
- [ ] Text, lists, and better error messages
- [ ] **v0.1** release
- [ ] Later: optional types, a faster VM, concurrency

## License

MIT
