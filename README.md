# Zuno

**Zuno** is a small, friendly programming language, written in Rust by Tisa Akhter.

> Status: very early. Milestone **V1** (a calculator) is being built.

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
tree: (1 + (2 * 3))
zuno> (1 + 2) * 3
tree: ((1 + 2) * 3)
zuno> 2 +
error at 3: expected a number after '+'
zuno> exit
bye!
```

## How it works

Every line goes through three parts:

1. **Lexer**: cuts the text into tokens: `1 + 2 * 3` → `[1] [+] [2] [*] [3]`
2. **Parser**: builds a tree, so `*` happens before `+`
3. **Interpreter**: walks the tree and calculates: `7`

## Roadmap

- [ ] **V1** calculator: numbers, `+ - * /`, brackets, clear errors
- [ ] **V2** variables and `print`, running `.zn` files
- [ ] **V3** `if`, loops, functions
- [ ] Later: optional types, a faster VM, concurrency

## License

MIT
