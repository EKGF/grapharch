//! A website can have many Typst drawings, each in several versions: a light
//! and a dark one, for a wide and a narrow screen.
use {anyhow::Result, tokio::process::Command};

/// Fifteen drawings in four versions.
const DRAWINGS: usize = 60;

#[tokio::test]
async fn a_website_with_sixty_typst_drawings_shows_them_all() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    std::fs::create_dir_all(source.join("drawings"))?;
    let mut page = "# Harbour\n".to_owned();
    for number in 0..DRAWINGS {
        std::fs::write(
            source.join(format!("drawings/berth-{number}.typ")),
            format!(
                "#set page(width: auto, height: auto)\n#rect[Berth {number}]\n"
            ),
        )?;
        page.push_str(&format!(
            "\n![Berth {number}](drawings/berth-{number}.typ)\n"
        ));
    }
    std::fs::write(source.join("index.md"), page)?;
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .arg(&source)
        .arg("--output")
        .arg(root.path().join("output"))
        .output()
        .await?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let html =
        std::fs::read_to_string(root.path().join("output/site/index.html"))?;
    for number in 0..DRAWINGS {
        assert!(
            html.contains(&format!("alt=\"Berth {number}\"")),
            "drawing {number} is not on the page"
        );
    }
    Ok(())
}
