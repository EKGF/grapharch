//! Links in Rust documentation whose name is not in scope, or whose item no
//! source shows directly.
use {
    anyhow::Result,
    tokio::{fs, process::Command},
};

const LIBRARY: &str = r#"//! The harbour. See [`Crane`] and [`Hook`].
pub mod cranes {
    pub struct Crane;
    pub struct Hook;
    struct Rope;
}
pub mod nets {
    pub struct Hook;
}
pub mod depths {
    pub enum Fault { Shallow }
    pub type Problem = Fault;
    type Trouble = Fault;
    /// Fails with [`Problem::Shallow`] or [`Trouble::Shallow`].
    pub fn measure() {}
}
pub mod made {
    //! Holds [`CREW`] and [`BerthId::parse`].
    tokio::task_local! { static CREW: u32; }
    identifier!(BerthId, "a berth");
}
pub mod wrong {
    //! Ties [`Rope`], [`Anchor`], and [`Dock`].
    pub enum Dock {}
    #[allow(non_snake_case)]
    pub fn Dock() {}
}
pub mod tables {
    //! Holds [`DEPTHS`].
    include!(concat!(env!("OUT_DIR"), "/depths.rs"));
}
/// Beside [`Crew`], which holds [`Bosun`].
pub mod crews {
    pub struct Bosun;
}
pub struct Crew;
#[cfg(unix)]
mod unix { pub struct Socket; }
#[cfg(windows)]
mod windows { pub struct Socket; }
#[cfg(unix)]
pub use unix::Socket;
#[cfg(windows)]
pub use windows::Socket;
/// Opens a [`Socket`].
pub fn open() {}
#[cfg(test)]
mod tests {
    //! Uses [`Sandbox`] and [`Vanished`].
    struct Sandbox;
}
"#;

#[tokio::test]
async fn links_out_of_scope_say_what_to_write() -> Result<()> {
    let source = tempfile::tempdir()?;
    fs::create_dir(source.path().join("src")).await?;
    for (path, text) in [
        (
            "Cargo.toml",
            "[package]\nname='harbour'\nversion='0.1.0'\n",
        ),
        (
            "README.md",
            "# Harbour\n\nSee [`Crane`] and [`Hook`], by [Default] a [test].\n",
        ),
        ("src/lib.rs", LIBRARY),
    ] {
        fs::write(source.path().join(path), text).await?;
    }
    let output = tempfile::tempdir()?;
    let built = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path().join("build"))
        .output()
        .await?;
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let site = output.path().join("build/site");
    let references = fs::read_to_string(site.join("references.nq")).await?;
    let reasons: Vec<_> = references
        .lines()
        .filter(|line| line.contains("Reason>"))
        .collect();
    let page = |path: &str| fs::read_to_string(site.join(path));
    let library =
        page("code/rust/harbour/library/modules/harbour/index.html").await?;
    assert!(
        library.contains("struct/harbour/cranes/Crane/"),
        "{library}"
    );
    let home = page("index.html").await?;
    assert!(
        home.contains("struct/harbour/cranes/Crane/"),
        "{home}"
    );
    assert!(home.contains("[<code>Hook</code>]"), "{home}");
    assert!(home.contains("by [Default] a [test]"), "{home}");
    let measure = page(
        "code/rust/harbour/library/function/harbour/depths/measure/index.html",
    )
    .await?;
    assert!(
        measure.contains("variant/harbour/depths/Fault/Shallow/"),
        "{measure}"
    );
    let open =
        page("code/rust/harbour/library/function/harbour/open/index.html")
            .await?;
    assert!(
        open.contains("struct/harbour/unix/Socket--cfg-"),
        "{open}"
    );

    let say = |text: &str| reasons.iter().any(|line| line.contains(text));
    for text in [
        "write [`crate::cranes::Crane`]",
        "may be any of [`harbour::cranes::Hook`], [`harbour::nets::Hook`]",
        "harbour::cranes::Rope exists, but has no page",
        "write [`crate::crews::Bosun`]",
        "write [`enum@Dock`] or [`fn@Dock`]",
    ] {
        assert!(say(text), "{text}: {reasons:#?}");
    }
    // What exists nowhere is the only error.
    let broken: Vec<_> = reasons
        .iter()
        .filter(|line| line.contains("unresolved"))
        .collect();
    assert!(!broken.is_empty());
    assert!(
        broken.iter().all(|line| line.contains("Anchor")),
        "{broken:#?}"
    );
    Ok(())
}
