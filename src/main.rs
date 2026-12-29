//! Zuno: the front door.
//!
//! - `zuno` opens the `zuno>` prompt: type one line, see the answer.
//! - `zuno run shop.zn` runs a whole file, from top to bottom.
//!
//! Every piece of code goes through the three parts:
//! lexer (cut into tokens) → parser (build instructions) → interpreter (run).

mod error;
mod files;
mod hints;
mod interpreter;
mod lexer;
mod number;
mod parser;

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use error::Paint;
use interpreter::Interpreter;
use lexer::TokenKind;
use parser::Stmt;

/// Stack memory for running Zuno. Trees are walked by functions that call
/// themselves, and each level needs some stack: under 1 KB in a release
/// build, but up to about 12 KB in a debug build (`cargo run`). Windows
/// gives a program only 1 MB, so Zuno runs on its own thread with a big
/// reservation (like Rust's own compiler). This is address space, not
/// memory: real memory is only used as deep as a program actually goes.
/// The limits in `parser.rs` and `interpreter.rs` keep every program inside it.
const STACK_SIZE: usize = 512 * 1024 * 1024;

const USAGE: &str = "\
Zuno, a small friendly programming language

Usage:
  zuno              open the zuno> prompt
  zuno run FILE     run a Zuno file, like: zuno run shop.zn
  zuno --version    show the version
  zuno --help       show this help";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let worker = std::thread::Builder::new()
        .name("zuno".to_string())
        .stack_size(STACK_SIZE)
        .spawn(move || start(&args));
    match worker.map(|handle| handle.join()) {
        Ok(Ok(code)) => code,
        Ok(Err(_)) => {
            eprintln!("error: something went wrong inside Zuno");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("error: could not start Zuno: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Decides what to do from the words after `zuno`.
fn start(args: &[String]) -> ExitCode {
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => {
            prompt();
            ExitCode::SUCCESS
        }
        ["run", file] => run_file(file),
        ["--version" | "-V" | "version"] => {
            println!("zuno {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["--help" | "-h" | "help"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        ["run"] => {
            eprintln!("error: which file? Like: zuno run shop.zn");
            ExitCode::FAILURE
        }
        _ => {
            eprintln!("error: unknown command: zuno {}\n\n{USAGE}", args.join(" "));
            ExitCode::FAILURE
        }
    }
}

// ---- zuno run FILE ----

/// Runs a whole file. Mistakes in how the code is written are found before
/// anything runs; mistakes while running (like dividing by zero) stop it
/// at that line.
fn run_file(path: &str) -> ExitCode {
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(e) => {
            eprintln!("error: could not read '{path}': {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut stdout = io::stdout();
    // The program's files are next to it: `read("a.txt")` in
    // `shop/bill.zn` means `shop/a.txt`.
    let folder = Path::new(path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let result = run_source(&source, folder, &mut |line| {
        // A closed output (like `zuno run x.zn | head`) is not a Zuno error.
        let _ = writeln!(stdout, "{line}");
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = stdout.flush();
            let paint = colours(io::stderr().is_terminal());
            eprintln!("{}", error.with_code_painted(&source, paint));
            ExitCode::FAILURE
        }
    }
}

/// Runs the code of a file, sending each printed line to `show` as soon as
/// it is printed. All functions are created first, so a function can be
/// used above the place where it is written.
fn run_source(
    source: &str,
    folder: PathBuf,
    show: &mut dyn FnMut(&str),
) -> Result<(), error::ZunoError> {
    let tokens = lexer::tokenize(source)?;
    let program = parser::parse(&tokens)?;
    let mut interpreter = Interpreter::in_folder(folder);
    for stmt in &program {
        if let Stmt::Fn(function) = stmt {
            interpreter.define(function)?;
        }
    }
    for stmt in &program {
        if !matches!(stmt, Stmt::Fn(_)) {
            // A plain value in a file is calculated but not shown.
            interpreter.execute(stmt, show)?;
        }
    }
    Ok(())
}

// ---- the zuno> prompt ----

/// What the prompt should do with one line the user typed.
#[derive(Debug, PartialEq)]
enum Reply {
    /// Print these lines.
    Say(Vec<String>),
    /// Print nothing (an empty line, or `let price = 120`).
    Nothing,
    /// Leave Zuno.
    Quit,
}

/// Decides what to do with what the user typed (one line, or several when
/// a block `{ }` spans lines). The interpreter remembers variables and
/// functions from earlier input. Kept separate from the keyboard and screen
/// so it is easy to test.
/// Colours only on a screen that shows them, and never when the user
/// asks for none (the NO_COLOR setting, see no-color.org). The old Windows
/// console shows colour codes as strange symbols, so on Windows only
/// Windows Terminal, the VS Code terminal and Git Bash get colours.
fn colours(terminal: bool) -> Paint {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let shows_colours = !cfg!(windows) || set("WT_SESSION") || set("TERM_PROGRAM") || set("TERM");
    if terminal && shows_colours && !set("NO_COLOR") {
        Paint::Colour
    } else {
        Paint::Plain
    }
}

#[cfg(test)]
fn respond(interpreter: &mut Interpreter, input: &str) -> Reply {
    respond_painted(interpreter, input, Paint::Plain)
}

fn respond_painted(interpreter: &mut Interpreter, input: &str, paint: Paint) -> Reply {
    // Only the newline at the end is removed: spaces at the start stay,
    // so error positions match what the user sees on the screen.
    let input = input.trim_end_matches(['\n', '\r']);
    match input.trim() {
        "" => return Reply::Nothing,
        "exit" | "quit" => return Reply::Quit,
        _ => {}
    }
    // One line: `error at 7: ...`. Several lines: with the line number.
    let several_lines = input.contains('\n');
    let describe = |error: error::ZunoError| {
        if several_lines {
            error.long_without_code(paint)
        } else {
            error.short_painted(paint)
        }
    };
    let program = match lexer::tokenize(input).and_then(|tokens| parser::parse(&tokens)) {
        Ok(program) => program,
        Err(error) => return Reply::Say(vec![describe(error)]),
    };
    let mut shown = Vec::new();
    for stmt in &program {
        match interpreter.execute(stmt, &mut |line| shown.push(line.to_string())) {
            Ok(Some(value)) => shown.push(value.show()),
            Ok(None) => {}
            Err(error) => {
                shown.push(describe(error));
                break;
            }
        }
    }
    if shown.is_empty() {
        Reply::Nothing
    } else {
        Reply::Say(shown)
    }
}

/// Is a block, list or call still open (more `{`, `[` or `(` than closed)?
/// Then the prompt waits for
/// more lines before running anything.
fn needs_more(input: &str) -> bool {
    let Ok(tokens) = lexer::tokenize(input) else {
        return false; // a mistake: show it now
    };
    let mut open = 0i64; // `{`, `(` and `[` not closed yet
    for t in &tokens {
        match t.kind {
            TokenKind::LeftBrace | TokenKind::LeftParen | TokenKind::LeftBracket => open += 1,
            TokenKind::RightBrace | TokenKind::RightParen | TokenKind::RightBracket => open -= 1,
            _ => {}
        }
    }
    open > 0
}

/// The `zuno>` prompt: reads one line at a time until `exit`.
fn prompt() {
    println!(
        "Zuno {} — type code, or \"exit\" to quit",
        env!("CARGO_PKG_VERSION")
    );
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut line = String::new();
    let mut waiting = String::new(); // lines of a block that is still open
    let mut interpreter = Interpreter::new();
    let paint = colours(io::stdout().is_terminal());

    loop {
        print!(
            "{}",
            if waiting.is_empty() {
                "zuno> "
            } else {
                "  ... "
            }
        );
        io::stdout().flush().expect("could not write to the screen");

        line.clear();
        // 0 bytes means the input ended (Ctrl+Z on Windows, Ctrl+D on Linux/Mac).
        match input.read_line(&mut line) {
            Ok(0) => {
                println!();
                break;
            }
            Ok(_) => {}
            Err(err) => {
                eprintln!("error: could not read input: {err}");
                break;
            }
        }

        waiting.push_str(&line);
        if needs_more(&waiting) {
            continue;
        }
        let typed = std::mem::take(&mut waiting);

        match respond_painted(&mut interpreter, &typed, paint) {
            Reply::Say(lines) => {
                for text in lines {
                    println!("{text}");
                }
            }
            Reply::Nothing => {}
            Reply::Quit => break,
        }
    }

    println!("bye!");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(text: &str) -> Reply {
        Reply::Say(vec![text.to_string()])
    }

    /// Runs file code and returns what it printed, plus the error in its
    /// long form (if any).
    fn run(source: &str) -> (Vec<String>, Option<String>) {
        let mut printed = Vec::new();
        let result = run_source(source, PathBuf::new(), &mut |line| {
            printed.push(line.to_string())
        });
        (printed, result.err().map(|e| e.with_code(source)))
    }

    // ---- the prompt ----

    #[test]
    fn empty_line_and_exit() {
        let mut z = Interpreter::new();
        assert_eq!(respond(&mut z, ""), Reply::Nothing);
        assert_eq!(respond(&mut z, "   \n"), Reply::Nothing);
        assert_eq!(respond(&mut z, "exit"), Reply::Quit);
        assert_eq!(respond(&mut z, "  quit \n"), Reply::Quit);
    }

    #[test]
    fn calculations_still_work() {
        let mut z = Interpreter::new();
        assert_eq!(respond(&mut z, "1 + 2 * 3\n"), say("7"));
        assert_eq!(respond(&mut z, "0.1 + 0.2"), say("0.3"));
        assert_eq!(
            respond(&mut z, "8 / 0"),
            say("error at 3: division by zero")
        );
    }

    #[test]
    fn the_prompt_remembers_variables() {
        let mut z = Interpreter::new();
        assert_eq!(respond(&mut z, "let price = 120"), Reply::Nothing);
        assert_eq!(respond(&mut z, "price * 3"), say("360"));
        assert_eq!(respond(&mut z, "var total = price"), Reply::Nothing);
        assert_eq!(respond(&mut z, "total = total + 1"), Reply::Nothing);
        assert_eq!(respond(&mut z, "print(total)"), say("121"));
        assert_eq!(respond(&mut z, "total"), say("121"));
    }

    #[test]
    fn prompt_errors_are_short() {
        let mut z = Interpreter::new();
        assert_eq!(
            respond(&mut z, "2 & 3"),
            say("error at 3: unexpected character '&'")
        );
        assert_eq!(
            respond(&mut z, "  2 & 3"),
            say("error at 5: unexpected character '&'")
        );
        respond(&mut z, "let tax = 0.15");
        assert_eq!(
            respond(&mut z, "tax = 0.2"),
            say("error at 1: 'tax' is fixed (made with let). Use var if it should change.")
        );
    }

    #[test]
    fn the_longest_allowed_line_works() {
        // Run like the real program does: on a thread with the big stack.
        let reply = std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(|| {
                let mut z = Interpreter::new();
                let line = vec!["1"; 5000].join("+"); // 9,999 tokens: a very deep tree
                respond(&mut z, &line)
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(reply, say("5000"));
    }

    // ---- files ----

    #[test]
    fn a_file_runs_from_top_to_bottom() {
        let source = "\
// shop.zn
let tax = 0.15
var total = 0

total = total + 120
total = total + 80

print(total)              // 200
print(total * (1 + tax))  // 230
";
        assert_eq!(
            run(source),
            (vec!["200".to_string(), "230".to_string()], None)
        );
    }

    #[test]
    fn plain_values_in_a_file_are_not_shown() {
        assert_eq!(run("1 + 2\nprint(3)"), (vec!["3".to_string()], None));
    }

    #[test]
    fn a_running_mistake_stops_the_file_at_its_line() {
        let source = "print(1)\nprint(2 / 0)\nprint(3)\n";
        let (printed, error) = run(source);
        assert_eq!(printed, vec!["1"]); // line 1 ran, line 3 did not
        assert_eq!(
            error.unwrap(),
            "error at line 2, col 9: division by zero\n  2 | print(2 / 0)\n    |         ^"
        );
    }

    #[test]
    fn a_writing_mistake_is_found_before_anything_runs() {
        let source = "print(1)\nlet = 5\n";
        let (printed, error) = run(source);
        assert!(printed.is_empty()); // nothing ran
        assert!(
            error
                .unwrap()
                .starts_with("error at line 2, col 5: expected a name after 'let'")
        );
    }

    #[test]
    fn did_you_mean_in_a_file() {
        let source = "let price = 100\nprint(prise)\n";
        assert_eq!(
            run(source).1.unwrap(),
            "error at line 2, col 7: 'prise' doesn't exist. Did you mean 'price'?\n  2 | print(prise)\n    |       ^"
        );
    }

    #[test]
    fn windows_line_endings_work() {
        assert_eq!(
            run("let a = 2\r\nprint(a * 3)\r\n"),
            (vec!["6".to_string()], None)
        );
    }

    #[test]
    fn an_empty_file_does_nothing() {
        assert_eq!(run(""), (vec![], None));
        assert_eq!(run("// just a comment\n\n"), (vec![], None));
    }

    // ---- V3 ----

    #[test]
    fn the_prompt_runs_blocks_typed_over_several_lines() {
        let mut z = Interpreter::new();
        assert!(needs_more("if true {\n"));
        assert!(needs_more("fn f(x) {\n  if x > 1 {\n"));
        assert!(!needs_more("if true {\n  print(1)\n}\n"));
        assert!(!needs_more("print(1)"));
        assert_eq!(
            respond(&mut z, "for i in 1..3 {\n  print(i)\n}\n"),
            Reply::Say(vec!["1".into(), "2".into(), "3".into()])
        );
    }

    #[test]
    fn the_prompt_remembers_functions() {
        let mut z = Interpreter::new();
        assert_eq!(
            respond(&mut z, "fn double(x) {\n  return x * 2\n}\n"),
            Reply::Nothing
        );
        assert_eq!(respond(&mut z, "double(21)"), say("42"));
        assert_eq!(respond(&mut z, "double(2) > 3"), say("true"));
    }

    #[test]
    fn errors_in_several_lines_show_the_line() {
        let mut z = Interpreter::new();
        assert_eq!(
            respond(&mut z, "if true {\n  print(1 / 0)\n}\n"),
            Reply::Say(vec!["error at line 2, col 11: division by zero".into()])
        );
    }

    #[test]
    fn a_whole_v3_program() {
        let source = "\
// grades.zn
fn grade(mark) {
    if mark >= 80 {
        return 4
    } else if mark >= 60 {
        return 3
    } else {
        return 0
    }
}

var passed = 0
for student in 1..4 {
    let mark = student * 25
    if grade(mark) > 0 and mark != 100 {
        passed = passed + 1
    }
}
print(passed)
";
        // Marks 25, 50, 75, 100: only 75 has grade > 0 and is not 100.
        assert_eq!(run(source), (vec!["1".to_string()], None));
    }

    #[test]
    fn the_lists_example_runs() {
        let (shown, error) = run(include_str!("../examples/lists.zn"));
        assert_eq!(error, None);
        assert_eq!(
            shown,
            [
                "[120, 250, 80]",
                "120",
                "3",
                "[120, 250]",
                "[100, 80]",
                "item 1: 100",
                "item 2: 80",
                "total: 180",
                "[\"Sat\", \"Sun\"]",
                "450",
                "250",
                "[80, 120, 250]",
                "true",
                "64.29",
            ]
        );
    }

    #[test]
    fn the_prompt_waits_for_lists_and_calls_to_close() {
        assert!(needs_more("let menu = [\n"));
        assert!(needs_more("let menu = [\n  \"Burger\",\n"));
        assert!(needs_more("print(sum(\n"));
        assert!(!needs_more("let menu = [\n  \"Burger\",\n]\n"));
        // A bracket that is surely never closed: show the mistake now.
        assert!(!needs_more("print(1\nlet x = 2\n"));
        let mut z = Interpreter::new();
        assert_eq!(
            respond(&mut z, "let menu = [\n  \"Burger\",\n  \"Pizza\",\n]\n"),
            Reply::Nothing
        );
        assert_eq!(respond(&mut z, "menu"), say("[\"Burger\", \"Pizza\"]"));
    }

    #[test]
    fn a_long_list_in_a_file() {
        let code = "let prices = [
    120,
    250,
    80,
]
print(sum(prices))
print(prices[4])";
        let (shown, error) = run(code);
        assert_eq!(shown, ["450"]);
        // The mistake is on line 7, even though the list took 5 lines.
        assert_eq!(
            error.unwrap(),
            "error at line 7, col 14: there is no item 4: 'prices' has 3 items\n  7 | print(prices[4])\n    |              ^"
        );
    }

    #[test]
    fn a_file_uses_files_in_its_own_folder() {
        let dir = std::env::temp_dir().join(format!("zuno-main-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("name.txt"), "Tisa").unwrap();
        let mut shown = Vec::new();
        run_source("print(read(\"name.txt\"))", dir, &mut |l| {
            shown.push(l.to_string())
        })
        .unwrap();
        assert_eq!(shown, ["Tisa"]);
    }

    #[test]
    fn the_files_example_runs() {
        // In a copy, so the test doesn't write into the examples folder.
        let dir = std::env::temp_dir().join(format!("zuno-example-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("prices.txt"),
            include_str!("../examples/prices.txt"),
        )
        .unwrap();
        let mut shown = Vec::new();
        run_source(
            include_str!("../examples/files.zn"),
            dir.clone(),
            &mut |l| shown.push(l.to_string()),
        )
        .unwrap();
        assert_eq!(
            shown,
            [
                "Total: 450",
                "Total: 450\nItems: 3\n",
                "Burger | Pizza | Pasta",
                "BURGER"
            ]
        );
        assert!(dir.join("total.txt").exists());
    }

    // ---- v0.4: use ----

    /// A new folder with these files in it.
    fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zuno-use-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, code) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, code).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Runs `code` as a program in `dir`: the printed lines, or the
    /// mistake as `zuno run` shows it.
    fn run_in(dir: PathBuf, code: &str) -> Result<Vec<String>, String> {
        let mut shown = Vec::new();
        run_source(code, dir, &mut |l| shown.push(l.to_string()))
            .map(|_| shown)
            .map_err(|e| e.with_code(code))
    }

    const TOOLS: &str = "use shop/rates\n\nfn tax(price) {\n    return price * rate()\n}\n\nfn share(total, people) {\n    return total / people\n}\n\nlet shop_name = \"Tisa's Shop\"\n";

    #[test]
    fn use_shares_functions_and_let_values() {
        let dir = project(
            "basic",
            &[
                ("tools.zn", TOOLS),
                ("shop/rates.zn", "fn rate() {\n    return 0.15\n}\n"),
            ],
        );
        let shown = run_in(dir, "use tools\n\nprint(shop_name)\nprint(tax(200))").unwrap();
        assert_eq!(shown, ["Tisa's Shop", "30"]);
    }

    #[test]
    fn a_file_used_twice_is_loaded_once() {
        let dir = project(
            "twice",
            &[
                ("tools.zn", "fn one() {\n    return 1\n}\n"),
                (
                    "more.zn",
                    "use tools\nfn two() {\n    return one() + 1\n}\n",
                ),
            ],
        );
        let shown = run_in(dir, "use tools\nuse more\nuse tools\nprint(two())").unwrap();
        assert_eq!(shown, ["2"]);
    }

    #[test]
    fn mistakes_in_a_used_file_show_that_file() {
        let dir = project(
            "mistake",
            &[
                ("tools.zn", TOOLS),
                ("shop/rates.zn", "fn rate() {\n    return 0.15\n}\n"),
            ],
        );
        let error = run_in(dir, "use tools\n\nprint(share(10, 0))").unwrap_err();
        assert_eq!(
            error,
            "error in tools.zn at line 8, col 18: division by zero\n  8 |     return total / people\n    |                  ^\n  in share(), called at line 3"
        );
        // A mistake while loading: the line in the used file.
        let dir = project("broken", &[("broken.zn", "let x = 1 +\n")]);
        assert!(
            run_in(dir, "use broken")
                .unwrap_err()
                .starts_with("error in broken.zn at line 1, col 11:")
        );
    }

    #[test]
    fn calls_between_files_say_which_file() {
        let dir = project(
            "chain",
            &[
                ("a.zn", "use b\nfn outer(x) {\n    return inner(x)\n}\n"),
                ("b.zn", "fn inner(x) {\n    return x / 0\n}\n"),
            ],
        );
        let error = run_in(dir, "use a\nprint(outer(1))").unwrap_err();
        assert!(error.starts_with("error in b.zn at line 2, col 14: division by zero"));
        assert!(
            error.ends_with("  in inner(), called at a.zn line 3\n  in outer(), called at line 2")
        );
    }

    #[test]
    fn files_cant_use_each_other() {
        let dir = project("circle", &[("a.zn", "use b\n"), ("b.zn", "use a\n")]);
        let error = run_in(dir, "use a").unwrap_err();
        assert!(error.starts_with(
            "error in b.zn at line 1, col 1: these files use each other in a circle: a.zn uses b.zn, which uses a.zn"
        ));
    }

    #[test]
    fn used_files_only_have_fn_let_and_use() {
        let dir = project(
            "only",
            &[
                ("bad.zn", "fn f() {\n    return 1\n}\nprint(\"hidden\")\n"),
                ("v.zn", "var count = 1\n"),
            ],
        );
        let error = run_in(dir.clone(), "use bad").unwrap_err();
        assert!(error.starts_with(
            "error in bad.zn at line 4, col 1: a file used with 'use' can only have fn, let and use"
        ));
        assert!(error.ends_with("hint: move this into the program that uses the file"));
        let error = run_in(dir, "use v").unwrap_err();
        assert!(error.contains("a file used with 'use' can't share 'var' values"));
    }

    #[test]
    fn the_same_name_twice_is_a_clear_mistake() {
        let dir = project(
            "clash",
            &[(
                "tools.zn",
                "fn tax(p) {\n    return p\n}\nlet shop = \"x\"\n",
            )],
        );
        let error = run_in(dir.clone(), "use tools\nfn tax(p) {\n    return 0\n}").unwrap_err();
        assert!(error.starts_with("error in tools.zn at line 1, col 4: 'tax' already exists"));
        assert!(error.ends_with("hint: the program also has a 'tax': rename one of them"));
        let error = run_in(dir, "use tools\nlet shop = 1").unwrap_err();
        assert!(error.ends_with("hint: 'shop' comes from tools.zn: choose another name"));
    }

    #[test]
    fn use_only_reads_the_programs_folder() {
        let dir = project("missing", &[]);
        assert!(run_in(dir.clone(), "use nothere").unwrap_err().starts_with(
            "error at line 1, col 1: can't find 'nothere.zn' in the program's folder"
        ));
        // `..` can't even be written after use.
        assert!(
            run_in(dir, "use ../secret")
                .unwrap_err()
                .contains("expected a file name after 'use'")
        );
    }

    #[cfg(unix)]
    #[test]
    fn use_cant_follow_a_link_out_of_the_folder() {
        let outside = project("outside", &[("secret.zn", "let secret = 1\n")]);
        let dir = project("linked", &[]);
        std::os::unix::fs::symlink(outside.join("secret.zn"), dir.join("secret.zn")).unwrap();
        assert!(
            run_in(dir, "use secret")
                .unwrap_err()
                .contains("Zuno can only use files in the program's folder")
        );
    }

    #[test]
    fn use_at_the_prompt_shows_the_used_file() {
        let dir = project(
            "prompt",
            &[("tools.zn", "fn half(x) {\n    return x / 0\n}\n")],
        );
        let mut z = Interpreter::in_folder(dir);
        assert_eq!(respond(&mut z, "use tools"), Reply::Nothing);
        let Reply::Say(lines) = respond(&mut z, "half(4)") else {
            panic!("expected an error")
        };
        assert_eq!(
            lines,
            ["error in tools.zn at line 2, col 14: division by zero\n  in half()"]
        );
    }

    #[test]
    fn the_shop_example_runs() {
        let dir = project(
            "example",
            &[("tools.zn", include_str!("../examples/shop/tools.zn"))],
        );
        let shown = run_in(dir, include_str!("../examples/shop/bill.zn")).unwrap();
        assert_eq!(
            shown,
            [
                "Tisa's Shop",
                "apple: 138",
                "pear: 92",
                "Pear with 10% off: 72"
            ]
        );
    }
}
