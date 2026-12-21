//! Files: `read`, `write`, `append`, `lines` and `exists`.
//!
//! A Zuno program can only use files in its own folder (and the folders
//! inside it). So running someone else's `.zn` file can never touch your
//! other files. For a file run with `zuno run`, "its folder" is the folder
//! the `.zn` file is in; for the `zuno>` prompt, it is the folder the prompt
//! was started in.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

/// The biggest file Zuno will read, so a huge file can't freeze it.
pub const MAX_FILE_SIZE: u64 = 100 * 1024 * 1024;

/// Turns a name like `"data/prices.txt"` into a path inside `folder`, or
/// explains why it isn't allowed.
pub fn inside(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let outside = || "Zuno can only use files in the program's folder".to_string();
    if name.is_empty() {
        return Err("a file name can't be empty".to_string());
    }
    // Both kinds of slash, so `..\secret.txt` is caught on every computer.
    let relative = PathBuf::from(name.replace('\\', "/"));
    for part in relative.components() {
        match part {
            Component::Normal(_) | Component::CurDir => {}
            // `/x`, `C:/x`, `../x`
            Component::RootDir | Component::Prefix(_) | Component::ParentDir => {
                return Err(outside());
            }
        }
    }
    if name.contains(':') {
        return Err(outside()); // `C:x` on Windows
    }
    let path = folder.join(&relative);

    // A link inside the folder could still point outside: check where the
    // file (or, for a new file, its folder) really is.
    let real_folder = real(folder).map_err(|_| outside())?;
    let checked = if path.exists() {
        Some(path.clone())
    } else {
        path.parent().filter(|p| p.exists()).map(Path::to_path_buf)
    };
    if let Some(checked) = checked {
        let real_path = real(&checked).map_err(|_| outside())?;
        if !real_path.starts_with(&real_folder) {
            return Err(outside());
        }
    }
    Ok(path)
}

fn real(path: &Path) -> std::io::Result<PathBuf> {
    let path = if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    };
    fs::canonicalize(path)
}

/// A friendly message for a file that couldn't be used.
fn problem(name: &str, e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::NotFound => format!("can't find '{name}' in the program's folder"),
        ErrorKind::PermissionDenied => format!("not allowed to open '{name}'"),
        ErrorKind::IsADirectory => format!("'{name}' is a folder, not a file"),
        _ => format!("can't open '{name}': {e}"),
    }
}

/// `read(name)`: the whole file as text.
pub fn read(folder: &Path, name: &str) -> Result<String, String> {
    read_up_to(folder, name, MAX_FILE_SIZE)
}

fn read_up_to(folder: &Path, name: &str, limit: u64) -> Result<String, String> {
    let path = inside(folder, name)?;
    if path.is_dir() {
        return Err(format!("'{name}' is a folder, not a file"));
    }
    let size = fs::metadata(&path).map_err(|e| problem(name, &e))?.len();
    if size > limit {
        return Err(format!(
            "'{name}' is too big: Zuno reads files up to 100 MB"
        ));
    }
    let bytes = fs::read(&path).map_err(|e| problem(name, &e))?;
    String::from_utf8(bytes).map_err(|_| format!("'{name}' is not a text file"))
}

/// `write(name, text)` (replaces the file) and `append(name, text)` (adds
/// to its end). Both create the file if it isn't there yet.
pub fn save(folder: &Path, name: &str, text: &str, add_to_end: bool) -> Result<(), String> {
    let path = inside(folder, name)?;
    if path.is_dir() {
        return Err(format!("'{name}' is a folder, not a file"));
    }
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(add_to_end)
        .truncate(!add_to_end)
        .open(&path)
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => format!("can't find the folder for '{name}'"),
            _ => problem(name, &e),
        })?;
    file.write_all(text.as_bytes())
        .map_err(|e| format!("can't write '{name}': {e}"))
}

/// `lines(name)`: the file's lines. Windows line endings work, and a new
/// line at the very end doesn't make an empty last line.
pub fn lines(folder: &Path, name: &str) -> Result<Vec<String>, String> {
    let text = read(folder, name)?;
    Ok(split_lines(&text))
}

pub fn split_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
        .collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// `exists(name)`: is there a file (or folder) with this name?
pub fn exists(folder: &Path, name: &str) -> Result<bool, String> {
    Ok(inside(folder, name)?.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new, empty folder for one test.
    pub fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zuno-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn names_inside_the_folder_are_allowed() {
        let dir = folder("inside");
        assert_eq!(inside(&dir, "a.txt").unwrap(), dir.join("a.txt"));
        assert_eq!(inside(&dir, "data/a.txt").unwrap(), dir.join("data/a.txt"));
        assert_eq!(inside(&dir, "./a.txt").unwrap(), dir.join("./a.txt"));
    }

    #[test]
    fn names_outside_the_folder_are_not() {
        let dir = folder("outside");
        let no = "Zuno can only use files in the program's folder";
        for name in [
            "../secret.txt",
            "data/../../secret.txt",
            "..\\secret.txt",
            "/etc/passwd",
            "\\Windows\\x.txt",
            "C:/Windows/x.txt",
            "C:x.txt",
            "..",
        ] {
            assert_eq!(inside(&dir, name).unwrap_err(), no, "{name}");
        }
        assert_eq!(inside(&dir, "").unwrap_err(), "a file name can't be empty");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_pointing_outside_is_not_followed() {
        let dir = folder("link");
        let other = folder("link-target");
        fs::write(other.join("secret.txt"), "secret").unwrap();
        std::os::unix::fs::symlink(&other, dir.join("door")).unwrap();
        let no = "Zuno can only use files in the program's folder";
        assert_eq!(read(&dir, "door/secret.txt").unwrap_err(), no);
        assert_eq!(save(&dir, "door/new.txt", "x", false).unwrap_err(), no);
        assert!(!other.join("new.txt").exists());
    }

    #[test]
    fn write_read_and_append() {
        let dir = folder("rw");
        save(&dir, "a.txt", "one\n", false).unwrap();
        save(&dir, "a.txt", "two\n", true).unwrap();
        assert_eq!(read(&dir, "a.txt").unwrap(), "one\ntwo\n");
        save(&dir, "a.txt", "new", false).unwrap();
        assert_eq!(read(&dir, "a.txt").unwrap(), "new");
        save(&dir, "b.txt", "made by append", true).unwrap();
        assert_eq!(read(&dir, "b.txt").unwrap(), "made by append");
    }

    #[test]
    fn friendly_file_problems() {
        let dir = folder("problems");
        assert_eq!(
            read(&dir, "nope.txt").unwrap_err(),
            "can't find 'nope.txt' in the program's folder"
        );
        assert_eq!(
            save(&dir, "no-folder/a.txt", "x", false).unwrap_err(),
            "can't find the folder for 'no-folder/a.txt'"
        );
        fs::create_dir(dir.join("sub")).unwrap();
        assert_eq!(
            read(&dir, "sub").unwrap_err(),
            "'sub' is a folder, not a file"
        );
        assert_eq!(
            save(&dir, "sub", "x", false).unwrap_err(),
            "'sub' is a folder, not a file"
        );
        fs::write(dir.join("photo.jpg"), [0xFF, 0xD8, 0xFF, 0x00]).unwrap();
        assert_eq!(
            read(&dir, "photo.jpg").unwrap_err(),
            "'photo.jpg' is not a text file"
        );
    }

    #[test]
    fn files_that_are_too_big() {
        let dir = folder("big");
        fs::write(dir.join("big.txt"), "12345678901").unwrap();
        assert_eq!(
            read_up_to(&dir, "big.txt", 10).unwrap_err(),
            "'big.txt' is too big: Zuno reads files up to 100 MB"
        );
        assert_eq!(read_up_to(&dir, "big.txt", 11).unwrap(), "12345678901");
    }

    #[test]
    fn lines_of_a_file() {
        assert_eq!(split_lines("a\nb\n"), ["a", "b"]);
        assert_eq!(split_lines("a\r\nb"), ["a", "b"]);
        assert_eq!(split_lines("a\n\nb\n"), ["a", "", "b"]);
        assert_eq!(split_lines(""), Vec::<String>::new());
        assert_eq!(split_lines("\n"), [""]);
    }

    #[test]
    fn exists_checks_names_too() {
        let dir = folder("exists");
        fs::write(dir.join("here.txt"), "").unwrap();
        assert_eq!(exists(&dir, "here.txt"), Ok(true));
        assert_eq!(exists(&dir, "gone.txt"), Ok(false));
        assert!(exists(&dir, "../here.txt").is_err());
    }
}
