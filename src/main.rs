//! Zuno: the front door.
//!
//! Shows the `zuno>` prompt, reads one line at a time, and answers.
//! Every line goes through the three parts: lexer → parser → interpreter.
//! Numbers are exact (see `number.rs`): `0.1 + 0.2` is `0.3`.

mod interpreter;
mod lexer;
mod number;
mod parser;

use std::io::{self, BufRead, Write};

/// What the prompt should do with one line the user typed.
#[derive(Debug, PartialEq)]
enum Reply {
    /// Print this text.
    Say(String),
    /// Print nothing (the line was empty).
    Nothing,
    /// Leave Zuno.
    Quit,
}

/// Decides what to do with one line. Kept separate from the
/// keyboard and screen so it is easy to test.
fn respond(line: &str) -> Reply {
    // Only the newline at the end is removed: spaces at the start stay,
    // so error positions match what the user sees on the screen.
    let line = line.trim_end_matches(['\n', '\r']);
    match line.trim() {
        "" => Reply::Nothing,
        "exit" | "quit" => Reply::Quit,
        _ => Reply::Say(match run(line) {
            Ok(text) => text,
            Err(error) => error,
        }),
    }
}

/// Stack memory for working on one line. Trees are walked by functions
/// that call themselves, and each level needs a little stack. Windows
/// gives a program only 1 MB, which a long line could use up, so every
/// line gets its own thread with plenty of room (like Rust's own compiler).
const LINE_STACK_SIZE: usize = 64 * 1024 * 1024;

/// Runs one line on its own thread with a big stack.
fn run(line: &str) -> Result<String, String> {
    let line = line.to_string();
    std::thread::Builder::new()
        .name("zuno-line".to_string())
        .stack_size(LINE_STACK_SIZE)
        .spawn(move || run_line(&line))
        .map_err(|e| format!("error: could not start working on the line: {e}"))?
        .join()
        .unwrap_or_else(|_| Err("error: something went wrong inside Zuno".to_string()))
}

/// The three parts, one after the other. Any mistake stops the line and
/// comes back as an error message.
fn run_line(line: &str) -> Result<String, String> {
    let tokens = lexer::tokenize(line).map_err(|e| e.to_string())?;
    let tree = parser::parse(&tokens).map_err(|e| e.to_string())?;
    let answer = interpreter::evaluate(&tree).map_err(|e| e.to_string())?;
    Ok(number::format(&answer))
}

fn main() {
    println!(
        "Zuno {} — type a calculation, or \"exit\" to quit",
        env!("CARGO_PKG_VERSION")
    );

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut line = String::new();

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

        match respond(&line) {
            Reply::Say(text) => println!("{text}"),
            Reply::Nothing => {}
            Reply::Quit => break,
        }
    }

    println!("bye!");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_line_prints_nothing() {
        assert_eq!(respond(""), Reply::Nothing);
        assert_eq!(respond("   \n"), Reply::Nothing);
    }

    #[test]
    fn exit_and_quit_leave() {
        assert_eq!(respond("exit"), Reply::Quit);
        assert_eq!(respond("  quit \n"), Reply::Quit);
    }

    #[test]
    fn a_line_shows_its_answer() {
        assert_eq!(respond("1 + 2 * 3\n"), Reply::Say("7".to_string()));
        assert_eq!(respond("0.1 + 0.2"), Reply::Say("0.3".to_string()));
    }

    #[test]
    fn a_calculation_mistake_shows_where_it_is() {
        assert_eq!(
            respond("8 / 0"),
            Reply::Say("error at 3: division by zero".to_string())
        );
    }

    #[test]
    fn a_parser_mistake_shows_where_it_is() {
        assert_eq!(
            respond("2 +\r\n"),
            Reply::Say("error at 3: expected a number after '+'".to_string())
        );
    }

    #[test]
    fn positions_count_spaces_at_the_start() {
        assert_eq!(
            respond("  2 & 3"),
            Reply::Say("error at 5: unexpected character '&'".to_string())
        );
    }

    #[test]
    fn a_mistake_shows_where_it_is() {
        assert_eq!(
            respond("2 & 3"),
            Reply::Say("error at 3: unexpected character '&'".to_string())
        );
    }

    #[test]
    fn the_longest_allowed_line_works() {
        // 5,000 ones joined by 4,999 pluses: 9,999 tokens, a very deep tree.
        let line = vec!["1"; 5000].join("+");
        assert_eq!(respond(&line), Reply::Say("5000".to_string()));
    }
}
