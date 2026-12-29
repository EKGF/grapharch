//! With `format_strings`, rustfmt can cut the `\n` of a long text in two: a
//! backslash that ends the line, and an `n` that starts the next one. The
//! text then has a backslash and an `n` instead of a line break. In a style
//! sheet, that makes a browser skip the rule after it.
use {
    anyhow::{Result, ensure},
    std::path::{Path, PathBuf},
};

const FOLDERS: [&str; 3] = ["src", "crates", "tests"];

fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            if entry.file_name() != "target" {
                rust_files(&path, files)?;
            }
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

/// The lines, counted from one, that end with half of a line break.
fn cut_line_breaks(source: &str) -> Vec<usize> {
    let lines: Vec<&str> = source.lines().collect();
    lines
        .iter()
        .enumerate()
        .filter(|(number, line)| {
            let backslashes = line.len() - line.trim_end_matches('\\').len();
            // An even number: the last one doesn't continue the text.
            backslashes > 0 &&
                backslashes % 2 == 0 &&
                !line.trim_start().starts_with("//") &&
                lines[number + 1..]
                    .iter()
                    .map(|next| next.trim_start())
                    .find(|next| *next != "\\")
                    .is_some_and(|next| next.starts_with('n'))
        })
        .map(|(number, _)| number + 1)
        .collect()
}

#[test]
fn a_cut_line_break_is_found() {
    assert_eq!(cut_line_breaks("a(\"b\\\\\n   n{c}\")"), [1]);
    assert_eq!(cut_line_breaks("a(\"b\\n\\\\\n  \\\n  nc\")"), [
        1
    ]);
    assert!(cut_line_breaks("a(\"b\\n\\\n   no\")").is_empty());
}

#[test]
fn no_text_has_a_cut_line_break() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for folder in FOLDERS {
        rust_files(&root.join(folder), &mut files)?;
    }
    ensure!(
        files.len() > 500,
        "only {} Rust files found",
        files.len()
    );
    let mut cut = Vec::new();
    for file in &files {
        for line in cut_line_breaks(&std::fs::read_to_string(file)?) {
            cut.push(format!("{}:{line}", file.display()));
        }
    }
    ensure!(
        cut.is_empty(),
        "rustfmt cut a \\n in two; pass that part of the text as an argument \
         of its own:\n{}",
        cut.join("\n")
    );
    Ok(())
}
