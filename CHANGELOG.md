# Changelog

All notable changes to Zuno are listed here.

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
