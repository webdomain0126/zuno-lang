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

## Blocks: `{ }`

Like Go, Rust and TypeScript (three of Zuno's four inspirations). It is always clear where a
block starts and ends, and copy-pasting code cannot break it (with indentation it can).
`else` goes on the same line as the `}` before it, like Go: `} else {`.

## `and`, `or`, `not` as words

Like Python. Words read more easily than `&&`, `||`, `!`, which fits "readable like Python".
People who type `&&` get a friendly hint: `use 'and' instead of '&&'`.

## `if` and `while` only accept `true` or `false`

Like Go and Rust. In some languages `if 5 { }` or `if name { }` quietly means "yes", which
hides mistakes. In Zuno it is an error that says what was found.

## `for i in 1..5` counts from 1 to 5, both included

People count "1 to 5" with both ends. (Rust's `1..5` stops at 4; Zuno chose the human
meaning.) If the start is after the end, the loop runs zero times. The counter is fixed inside
the loop, like a `let`.

## Functions see only what you give them

A function sees its own parameters and variables, and other functions, but not the variables
of the code around it. What it needs, you pass in. This makes a function easy to understand
and test on its own: nothing outside can change what it does. Parameters are fixed, like `let`.
Functions are created at the top level, and can be used above where they are written.

## Blocks keep their variables

Variables made inside `{ }` disappear when the block ends. A name that is still in sight
cannot be created again (no hidden "shadowing"), so one name always means one thing.

## Text

- Text goes in double quotes, `"Hello"`, like Go, Rust and TypeScript. Escapes: `\n` (new
  line), `\t` (tab), `\"` and `\\`. Text must end on the same line.
- `+` joins two texts. **Text + number is an error**: in some languages `"5" + 1` quietly
  gives `"51"` or `6`, a classic silent wrong answer. In Zuno you write `"Total: " + text(200)`,
  so the intent is always clear.
- `len(text)` counts letters, not bytes: `len("ঢাকা")` is 4.
- `text` and `len` are built in, so they cannot be used as names.

## Errors

- Positions count from 1 (line 1, column 1), because people count from 1.
- Files show the line of code and a `^` under the mistake. The `zuno>` prompt shows the short
  form: `error at 3: division by zero`.
- Mistakes in how code is written are reported **before** anything runs. Mistakes while
  running (like dividing by zero) stop the program at that line.
- A failed instruction changes nothing: `let price = 1 / 0` does not create `price`.

## Safety limits

Zuno never crashes on strange input; it explains instead:

- at most 200 brackets, minus signs or blocks inside each other
- at most 10,000 numbers, names and symbols on one line
- at most 1,000 function calls inside each other ("does a function keep calling itself
  forever?"), and at most 20,000 steps inside each other in total
- Zuno runs on a thread with a 512 MB stack reservation, because Windows gives programs only
  1 MB and debug builds need up to about 12 KB per step. It is address space, not memory: real
  memory is only used as deep as a program actually goes. The limits above keep every program
  inside it (tested in debug and release builds).
