//! A zero-configuration build removes SVG style rules that load external
//! resources, with a typed warning issue; `--strict=warning` publishes the
//! same site and then fails on it.
use {anyhow::Result, std::process::Command};

const SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='10' \
                   height='10'><style>@font-face{font-family:F;src:url(\
                   https://fonts.example/f.woff2)} .a{fill:red}</style><text \
                   class='a'>x</text></svg>";

fn build(strict: bool) -> Result<(std::process::Output, tempfile::TempDir)> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    std::fs::create_dir_all(&source)?;
    std::fs::write(
        source.join("README.md"),
        "# Diagram\n\n![Diagram](d.svg)\n",
    )?;
    std::fs::write(source.join("d.svg"), SVG)?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
    command.env("RUST_LOG", "warn").args(["build", "--offline"]);
    if strict {
        command.arg("--strict=warning");
    }
    let output = command
        .arg(&source)
        .arg("--output")
        .arg(root.path().join("output"))
        .output()?;
    Ok((output, root))
}

#[test]
fn lenient_builds_drop_external_style_rules_and_strict_builds_fail()
-> Result<()> {
    let (output, root) = build(false)?;
    let log = String::from_utf8_lossy(&output.stderr).into_owned() +
        &String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{log}");
    assert!(
        log.contains("svg-external-style-dropped"),
        "{log}"
    );
    let mut published = Vec::new();
    for entry in walk(&root.path().join("output/site"))? {
        if entry.extension().is_some_and(|ext| ext == "svg") {
            published.push(std::fs::read_to_string(entry)?);
        }
    }
    assert!(!published.is_empty());
    for svg in &published {
        assert!(
            !svg.contains("fonts.example") && svg.contains(".a{fill:red}"),
            "{svg}"
        );
    }
    let (output, root) = build(true)?;
    assert!(!output.status.success());
    assert!(root.path().join("output/site/index.html").is_file());
    Ok(())
}

fn walk(dir: &std::path::Path) -> Result<Vec<std::path::PathBuf>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            files.extend(walk(&path)?);
        } else {
            files.push(path);
        }
    }
    Ok(files)
}
