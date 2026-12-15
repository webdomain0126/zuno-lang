# Zuno design notes

Why Zuno works the way it does. Each choice was made by Zuno's creator, Tisa Akhter.

## Zuno's promise

**Never give a wrong answer silently.** When Zuno cannot do something, it says so clearly,
with the exact place and a hint. Most of the choices below follow from this.

## Exact numbers

`0.1 + 0.2` is `0.3`, not `0.30000000000000004`. Every number is an exact fraction of
whole numbers of any size (Rust crates `num-bigint` and `num-rational`).

- **Why:** a rounded answer that looks right is a silent wrong answer. Exact numbers also
  make money and school maths safe.
- **Cost:** slower than the computer's own numbers (`f64`). Fine for Zuno's goals; a fast
  number type can be added later next to it.
- **Never-ending decimals** (`10 / 3`) show 30 digits and `…`. The `…` is honest: it says
  "it keeps going". The value inside stays exact.

## `let` and `var`

```
let tax = 0.15    // never changes
var total = 0     // can change
```

- **Why a word at all** (instead of Python's `total = 0`): with a word, a typo like
  `prise = 120` is an error ("did you mean 'price'?") instead of silently creating a new
  variable and giving a wrong answer.
- **Why two words:** values that must not change (a tax rate, a price list) are protected
  from accidental changes. The same idea as Rust's `let` / `let mut`, with the friendlier
  words used by Swift.
- A name can be created only once. Changing a `var` is written `total = total + 1`.

## Comments: `//`

Used by Rust, Go and TypeScript, three of Zuno's four inspirations.

## One instruction per line, no `;`

Like Python and Go. Less to type, and the end of a line is the end of an instruction.

## `print(value)`

Like Python: clear, and easy to find in code.

## Errors

- Positions count from 1 (line 1, column 1), because people count from 1.
- Files show the line of code and a `^` under the mistake. The `zuno>` prompt shows the short
  form: `error at 3: division by zero`.
- Mistakes in how code is written are reported **before** anything runs. Mistakes while
  running (like dividing by zero) stop the program at that line.
- A failed instruction changes nothing: `let price = 1 / 0` does not create `price`.

## Safety limits

Zuno never crashes on strange input; it explains instead:

- at most 200 brackets or minus signs inside each other
- at most 10,000 numbers, names and symbols on one line
- Zuno runs on a thread with a 64 MB stack, because Windows gives programs only 1 MB
