# Zuno design notes

Why Zuno works the way it does. Each choice was made by Zuno's creator, Tisa Akhter.

## Zuno's promise

**Never give a wrong answer silently.** When Zuno cannot do something, it says so clearly,
with the exact place and a hint. Most of the choices below follow from this.

## The reading rule

**Easy to read for beginners, never annoying for programmers.** A beginner can guess what the
code does; a programmer can write it fast. Zuno is a programming language, not English
literature: it uses plain words where they are clearer (`and`, `let`, `for price in prices`),
and short symbols where everyone already knows them (`+`, `==`, `[ ]`). Every new feature is
checked against this rule.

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

## Lists

Decided together in v0.2:

1. **Lists count from 1**: `prices[1]` is the first item. People count from 1, and so does
   `for i in 1..5`, so the language stays consistent. Programmers used to 0 get a friendly
   hint: `prices[0]` says *lists start at 1 in Zuno: use prices[1] for the first item*.
2. **`let` and `var` work the same as always.** A `let` list can't change at all: no
   changing items, no adding, no removing. A `var` list can do all three.
3. **Function style for list tools**: `add(cart, 80)`, `remove(cart, 2)`, `len(cart)`, like
   `len("Tisa")` already was. No new dot syntax to learn. `add` and `remove` give back
   nothing, so `print(add(cart, 1))` is a mistake with a clear message.
4. **`for price in prices { }`** runs once for each item. It is the same `for ... in` as
   `1..5`. The loop uses the list as it was when the loop started, so adding to the list
   inside the loop doesn't make the loop run longer.
5. **One kind of value per list**: `[120, "Tisa"]` is a mistake. Then `total + price` can
   never break halfway through a list, and it is ready for optional types later (`list of
   number`). An empty list `[]` takes its kind from its first `add`. Lists inside a list may
   have different lengths and kinds: `[[1], ["a"]]` is fine.
6. **Lists are copied**: after `var b = a`, changing `b` never changes `a`. Sharing (like
   Python) would break the `let` promise: a fixed list could change through another name.
   Inside, Zuno only makes the copy when one of them really changes, so copying is cheap.

Other details:

- A missing item is an error, never a silent "nothing": *there is no item 10: 'prices' has
  3 items*. A silent wrong answer hides the bug.
- Item numbers must be whole numbers: `prices[1.5]` is a mistake.
- `add` and `remove` are built in, like `text` and `len`, so they can't be used as names.
- Text inside a list is shown with its quotes, `["Sat", "Sun"]`, so the items are easy to
  see. Text on its own is still shown without quotes.
- Lists can't be joined with `+` or compared with `<` yet; `==` and `!=` compare items.

## Maps

Decided together in v0.4:

1. **`{"apple": 120, "pear": 80}`**, written like JSON, Python and JavaScript, which most
   people have already seen. `{}` is an empty map. A `{` where a value is expected (after `=`,
   `(`, `[`, `,`, `:`, `return`, `==` or `!=`) starts a map; anywhere else it starts a block, as
   before. So a map can also go over several lines, like a list.
2. **`prices["apple"]`**: the same brackets as lists. A missing name is a mistake that says how
   to check first, never a silent "nothing": *there is no "kiwi" in 'prices'*, with the hint
   *use has(prices, "kiwi") to check first*.
3. **`let` and `var` as always.** In a `var` map, `stock["kiwi"] = 5` adds the name, or changes
   its value if it is already there. A `let` map can't change.
4. **The same tools as lists**: `len`, `has` and `remove` work on maps too, and `keys(m)` and
   `values(m)` give lists. So `sum(values(stock))` adds up a map. `add` is only for lists: a
   map needs a name, so it says *to add to a map, write: stock["name"] = value*.
5. **Names are text.** `{1: 2}` is a mistake. `{apple: 120}` (from JavaScript) gets a hint:
   *names in a map need quotes*. A variable can still be a name: `{fruit: 80}` uses the value
   of `fruit`, if there is one. A name can be in a map only once.
6. **One kind of value per map**, like lists. An empty map takes its kind from the first value.
7. **The order they were added**, also for `keys`, `values` and `for name in m`. It is easy to
   predict, and Python does the same.
8. **Like lists**: maps are copied (`var b = a` never changes `a`), `==` compares names and
   values (in any order), and `print` shows `{"apple": 120, "pear": 80}`. Lists and maps can go
   inside each other, up to 200 levels together.

## Modules

Decided together in v0.4:

1. **`use tools`** uses `tools.zn` from the program's folder; `use shop/tools` uses one from a
   folder inside it. No quotes and no `.zn`, and mistakes like `use "tools.zn"` or
   `use tools.zn` get a hint. Every `use` is relative to the program's folder, also inside a
   used file.
2. **Functions and `let` values are shared.** Never `var`: a value that another file can change
   would be confusing. (As everywhere in Zuno, a function sees only its parameters, so a shared
   value is for the program that uses it.)
3. **Called directly**: `with_tax(120)`, not `tools.with_tax(120)`. If two files have the same
   name, that is a mistake that says where each one comes from, never a silent winner.
4. **A used file has only `fn`, `let` and `use`.** Using a file never runs a hidden `print` or
   loop.
5. **`use` lines go at the top**, so a reader sees at once what a file needs.
6. **Safe like files**: only files in the program's folder (`..` can't be written, and links
   that point outside are refused); each file is loaded once; two files that use each other get
   a clear mistake instead of loading forever.

A mistake in a used file shows that file's name and line, and the calls that led there say
which file each call is in:

```
error in tools.zn at line 8, col 18: division by zero
  8 |     return total / people
    |                  ^
  in share(), called at line 3
```

## Types

Decided together in v0.5:

1. **Optional.** `let price = 120` works as before. A type is extra: `let price: number = 120`.
   Typed and untyped names can be mixed in one program, even in one function.
2. **Five type words**: `number`, `text`, `bool`, `list of ...` and `map of ...`, which can go
   inside each other (`list of list of number`, `map of list of text`). Plain words, so a
   beginner can read them aloud. There is one `number`, because Zuno's numbers are exact.
3. **Functions**: `fn tax(price: number) -> number { ... }`. The `->` says what the function
   gives back.
4. **Checked while running**, at the place of the mistake: the wrong value in a `let`, a
   change (`price = "cheap"`), a list item (`add(cart, "apple")`, `grid[1][1] = "x"`), a call
   (`tax("hello")`), or a `return`. A function with `-> number` that ends without `return`
   is a mistake too. A type stays with its name, so a typed `var` keeps its type forever.
5. **A list or map fits when every value in it fits**, so `[]` and `{}` fit any list or map.
6. **Other languages' types get a hint**: `int`, `float` → `number`; `string` → `text`;
   `boolean` → `bool`; `array` → `list of ...`; `list<number>` → `list of number`;
   `fn f(a): number` → `fn f(a) -> number`; `int n = 5` → `let n: number = 5`.
7. `number`, `text` and the other type words are still ordinary names everywhere else, so
   `text(5)` keeps working.

```
error at line 2, col 9: 'price' is a number (: number), so it can't become text
  2 | price = "cheap"
    |         ^
```

## More built-ins

Decided together in v0.2: `sum`, `min`, `max`, `has`, `sort` and `round`, all in the same
function style as `len`.

- **`sort` gives back a sorted copy**, and the original stays the same, like `sum`, `min` and
  `max` give back an answer. So it works with `let` lists too. To sort a `var` list itself,
  write `prices = sort(prices)`.
- `sum([])` is `0`. `min([])` and `max([])` are mistakes: an empty list has no smallest item.
- `sum` needs numbers. `min`, `max` and `sort` work on numbers or text.
- Text is ordered A to Z **ignoring capitals**, so `"apple"` comes before `"Banana"` (plain
  computer order would put every capital first). The same word with a capital comes first.
- `has(prices, "Tisa")` is simply `false`: an item of a different kind is not in the list.
- `round` rounds like at school: halves go away from zero (`round(2.5)` is `3`,
  `round(-2.5)` is `-3`). `round(x)` gives a whole number; `round(x, 2)` keeps 2 decimals (at
  most 100). Zuno numbers are exact, so `round(3.345, 2)` is really `3.35`, not `3.34` as in
  languages with binary numbers.
- The six names are built in, so they can't be used for variables or functions.

## Lists and calls over several lines

Decided together in v0.2:

- Inside `[ ]` and `( )`, a new line does not end the instruction, so long lists and calls can
  be written one item per line, like in Python. Inside `{ }` (blocks), new lines still end
  instructions, as always.
- A comma after the last item is fine: `[1, 2,]` and `f(1, 2,)`. Adding, removing or moving
  a line then never needs a comma fixed on another line. Rust, Go, Python and TypeScript all
  allow it.
- If a new line inside a bracket starts with something that begins a new instruction (`let`,
  `print`, `if`, `}`, ...), the bracket was surely never closed. The error points at that
  bracket (*this '(' is never closed*), not at the place the parser got confused.
- The `zuno>` prompt waits with `...` until every `{`, `[` and `(` is closed.
- The length limit (10,000 numbers, names and symbols) now counts one instruction, even when it
  goes over several lines. A list can have about 5,000 items written in the code; bigger data
  will come from files.

## Files

Decided together in v0.3: `read`, `write`, `append`, `lines` and `exists`, plus text tools
to work with what's inside: `number`, `split`, `join`, `trim`, `upper` and `lower`.

```
var total = 0
for row in lines("prices.txt") {
    total = total + number(row)
}
write("total.txt", "Total: " + text(total))
```

- **A program can only use files in its own folder** (and the folders inside it). Then running
  someone else's `.zn` file can never touch your other files. `read("../secret.txt")`,
  `read("/etc/passwd")` and `read("C:/x.txt")` all say *Zuno can only use files in the
  program's folder*, and a link inside the folder that points outside isn't followed. For
  `zuno run shop/bill.zn`, the folder is `shop`; for the `zuno>` prompt, it's the folder the
  prompt was started in.
- `write` replaces a file, and `append` adds to its end; both create the file if needed. Like
  `add`, they give back nothing, so they go on their own line.
- `write` needs text: `write("total.txt", 450)` says to use `text(...)` first, like `+` does.
- `lines` works with Windows line endings, and a new line at the very end doesn't make an empty
  last line.
- `number("120")` turns text into an exact number. Spaces around it are fine; anything else
  that isn't written like a Zuno number (`"12,5"`, `"abc"`) is a clear error, never a silent 0.
  `number` is a common name, but `number(row)` reads best, so it is built in like `text`.
- `split` cuts text at a separator; `join` puts a list of text back together. `join` needs
  text items, like `+` does.
- Files must be text (UTF-8) and at most 100 MB, so a huge or binary file gives an error
  instead of freezing Zuno.

## Errors

- Positions count from 1 (line 1, column 1), because people count from 1.
- Files show the line of code and a `^` under the mistake. The `zuno>` prompt shows the short
  form: `error at 3: division by zero`.
- Mistakes in how code is written are reported **before** anything runs. Mistakes while
  running (like dividing by zero) stop the program at that line.
- A failed instruction changes nothing: `let price = 1 / 0` does not create `price`.
- **Hints for other languages.** Code written the way Python, JavaScript or C would write it
  gets a `hint:` line with the Zuno way: `elif` → `else if`, `def` → `fn`, `x++` →
  `x = x + 1`, `if x = 5` → `==`, `null` → a real value, `;` → a new line, `#` → `//`.
  Hints only change the message of code that is already a mistake: `case` and `say` are still
  fine names, and `x - -3` is still a calculation.
- **Where inside functions.** A mistake inside a function also lists the calls that led there,
  innermost first: `in tax(), called at line 9`. A function calling itself many times is one
  line, `(999 times)`, and at most 4 lines are shown.
- **Colours.** `error` and the `^` are red, the line numbers grey, the hint green. Colours are
  only used on a screen that shows them: never in files, pipes, or when `NO_COLOR` is set
  (no-color.org). The old Windows console shows colour codes as strange symbols, so on Windows
  only Windows Terminal, the VS Code terminal and Git Bash get colours.

## Safety limits

Zuno never crashes on strange input; it explains instead:

- at most 200 brackets, minus signs or blocks inside each other
- at most 10,000 numbers, names and symbols in one instruction
- lists at most 200 levels inside each other (`[[[...]]]`), so a loop like `x = [x]` stops
  with an error instead of crashing. Each list remembers its own depth, so the check is quick.
- at most 1,000 function calls inside each other ("does a function keep calling itself
  forever?"), and at most 20,000 steps inside each other in total
- Zuno runs on a thread with a 512 MB stack reservation, because Windows gives programs only
  1 MB and debug builds need up to about 12 KB per step. It is address space, not memory: real
  memory is only used as deep as a program actually goes. The limits above keep every program
  inside it (tested in debug and release builds).
