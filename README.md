# Zuno

**Zuno** is a small, friendly programming language, written in Rust by Tisa Akhter.

> Status: very early. Milestone **V1** (a calculator with exact numbers) is done; **V2** (variables and `print`) is next.

The goal: code that reads easily like **Python**, with optional types like **TypeScript**,
safety like **Rust**, and simple concurrency like **Go**. Zuno runs Zuno code (`.zn` files);
it borrows *ideas* from those languages, not their code.

## Try it

You need [Rust](https://www.rust-lang.org/tools/install).

```
git clone https://github.com/webdomain0126/zuno-lang.git
cd zuno-lang
cargo run
```

```
Zuno 0.1.0 — type a calculation, or "exit" to quit
zuno> 1 + 2 * 3
7
zuno> (1 + 2) * 3
9
zuno> 0.1 + 0.2
0.3
zuno> 1 / 3 * 3
1
zuno> 10 / 3
3.333333333333333333333333333333…
zuno> 8 / 0
error at 3: division by zero
zuno> exit
bye!
```

## Exact numbers

Most languages store numbers in binary, so `0.1 + 0.2` gives `0.30000000000000004`.
Zuno keeps every number as an **exact fraction of whole numbers of any size**:

- `0.1 + 0.2` is exactly `0.3`
- `1 / 3 * 3` is exactly `1`
- there is no size limit: `99999999999999999999999999999999 * 99999999999999999999999999999999` works

A decimal that never ends, like `10 / 3`, is shown with 30 digits and `…` ("it keeps going"),
but Zuno still keeps the exact value inside, so `10 / 3 * 3` is exactly `10`.

## How it works

Every line goes through three parts:

1. **Lexer**: cuts the text into tokens: `1 + 2 * 3` → `[1] [+] [2] [*] [3]`
2. **Parser**: builds a tree, so `*` happens before `+`
3. **Interpreter**: walks the tree and calculates: `7`

## Roadmap

- [x] **V1** calculator: exact numbers, `+ - * /`, brackets, clear errors
- [ ] **V2** variables and `print`, running `.zn` files
- [ ] **V3** `if`, loops, functions
- [ ] Later: optional types, a faster VM, concurrency

## License

MIT
