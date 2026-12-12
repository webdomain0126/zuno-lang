//! Zuno: the front door.
//!
//! Shows the `zuno>` prompt, reads one line at a time, and answers.
//! For now (V1, Task 1) it only repeats what you typed; the lexer,
//! parser and interpreter come in the next tasks.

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
    let line = line.trim();
    match line {
        "" => Reply::Nothing,
        "exit" | "quit" => Reply::Quit,
        _ => Reply::Say(format!(
            "you typed: {line}  (calculating comes in the next task)"
        )),
    }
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
    fn other_lines_are_repeated() {
        assert_eq!(
            respond("1 + 2\n"),
            Reply::Say("you typed: 1 + 2  (calculating comes in the next task)".to_string())
        );
    }
}
