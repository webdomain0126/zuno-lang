//! Zuno: the front door.
//!
//! Shows the `zuno>` prompt, reads one line at a time, and answers.
//! For now (V1, Task 3) it shows the tree the parser built, with brackets
//! that show the order; the interpreter (calculating) comes in Task 4.

mod lexer;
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

/// The three parts, one after the other. Any mistake stops the line and
/// comes back as an error message.
fn run(line: &str) -> Result<String, String> {
    let tokens = lexer::tokenize(line).map_err(|e| e.to_string())?;
    let tree = parser::parse(&tokens).map_err(|e| e.to_string())?;
    Ok(format!("tree: {tree}"))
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
    fn a_line_shows_its_tree() {
        assert_eq!(
            respond("1 + 2 * 3\n"),
            Reply::Say("tree: (1 + (2 * 3))".to_string())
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
}
