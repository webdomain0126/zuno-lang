//! Zuno: the front door.
//!
//! - `zuno` opens the `zuno>` prompt: type one line, see the answer.
//! - `zuno run shop.zn` runs a whole file, from top to bottom.
//!
//! Every piece of code goes through the three parts:
//! lexer (cut into tokens) → parser (build instructions) → interpreter (run).

mod error;
mod interpreter;
mod lexer;
mod number;
mod parser;

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use interpreter::{Interpreter, Output};

/// Stack memory for running Zuno. Trees are walked by functions that call
/// themselves, and each level needs a little stack. Windows gives a
/// program only 1 MB, which a long line could use up, so Zuno runs on its
/// own thread with plenty of room (like Rust's own compiler).
const STACK_SIZE: usize = 64 * 1024 * 1024;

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
    let result = run_source(&source, &mut |line| {
        // A closed output (like `zuno run x.zn | head`) is not a Zuno error.
        let _ = writeln!(stdout, "{line}");
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = stdout.flush();
            eprintln!("{}", error.with_code(&source));
            ExitCode::FAILURE
        }
    }
}

/// Runs the code of a file, sending each printed line to `show` as soon as
/// it is printed.
fn run_source(source: &str, show: &mut dyn FnMut(&str)) -> Result<(), error::ZunoError> {
    let tokens = lexer::tokenize(source)?;
    let program = parser::parse(&tokens)?;
    let mut interpreter = Interpreter::new();
    for stmt in &program {
        match interpreter.execute(stmt)? {
            Output::Printed(text) => show(&text),
            // A plain value in a file is calculated but not shown.
            Output::Value(_) | Output::Nothing => {}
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

/// Decides what to do with one line. The interpreter remembers variables
/// from earlier lines. Kept separate from the keyboard and screen so it is
/// easy to test.
fn respond(interpreter: &mut Interpreter, line: &str) -> Reply {
    // Only the newline at the end is removed: spaces at the start stay,
    // so error positions match what the user sees on the screen.
    let line = line.trim_end_matches(['\n', '\r']);
    match line.trim() {
        "" => return Reply::Nothing,
        "exit" | "quit" => return Reply::Quit,
        _ => {}
    }
    let program = match lexer::tokenize(line).and_then(|tokens| parser::parse(&tokens)) {
        Ok(program) => program,
        Err(error) => return Reply::Say(vec![error.short()]),
    };
    let mut shown = Vec::new();
    for stmt in &program {
        match interpreter.execute(stmt) {
            Ok(Output::Printed(text) | Output::Value(text)) => shown.push(text),
            Ok(Output::Nothing) => {}
            Err(error) => {
                shown.push(error.short());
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

/// The `zuno>` prompt: reads one line at a time until `exit`.
fn prompt() {
    println!(
        "Zuno {} — type code, or \"exit\" to quit",
        env!("CARGO_PKG_VERSION")
    );
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut line = String::new();
    let mut interpreter = Interpreter::new();

    loop {
        print!("zuno> ");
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

        match respond(&mut interpreter, &line) {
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
        let result = run_source(source, &mut |line| printed.push(line.to_string()));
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
}
