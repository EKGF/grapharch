//! A repository with unreadable source files, or with more code than the
//! reference has pages, still gets a complete website: files that cannot be
//! read are quality issues, and declarations share the page of their module.
use {
    anyhow::Result,
    std::{
        fmt::Write as _,
        path::{Path, PathBuf},
    },
    tokio::process::Command,
};

/// More declarations than the code reference has pages.
const DECLARATIONS: usize = 9000;
const MODULES: usize = 30;

/// Comments with links to every sort of item, of which [`Self::sink`] is the
/// one that does not exist.
const PIER: &str = r#"//! Piers.
use crate::sheds::Shed;
use std::{collections::BTreeMap, sync::Arc};

/// Built by [`Self::extend`] to [`Self::length`], of [`Material::Stone`].
/// Its [`Shed`] has a door, [`Shed::open`], and [`Self::repair`] mends it.
/// It converts with [`Self::from`] and is held in an [`Arc`]. See also
/// [`super::arrive`], [`plank`], [`BTreeMap::new`] and [`Self::sink`].
pub struct Pier {
    /// In metres.
    pub length: u32,
}

/// What piers are made of; [`Self::Wood`] rots.
pub enum Material {
    /// Lasts.
    Stone,
    /// Rots.
    Wood,
}

macro_rules! plank {
    () => {};
}

impl Pier {
    /// Extend it.
    pub fn extend(&mut self) {}

    fn repair(&self) {}
}

impl From<u32> for Pier {
    fn from(length: u32) -> Self { Self { length } }
}
"#;

struct Harbour {
    directory: tempfile::TempDir,
}

impl Harbour {
    fn new(root_module: &str) -> Result<Self> {
        let harbour = Self { directory: tempfile::tempdir()? };
        harbour.write("README.md", "# Harbour\n\nThe quay.\n");
        harbour.write(
            "Cargo.toml",
            "[package]\nname = \"harbour\"\nversion = \"0.1.0\"\nedition = \
             \"2024\"\n",
        );
        harbour.write("src/lib.rs", root_module);
        Ok(harbour)
    }

    fn source(&self) -> PathBuf { self.directory.path().join("source") }

    fn write(&self, path: &str, body: impl AsRef<[u8]>) {
        let path = self.source().join(Path::new(path));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    async fn build(&self) -> Result<PathBuf> {
        let output = self.directory.path().join("output");
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(self.source())
            .arg("--output")
            .arg(&output)
            .output()
            .await?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(output.join("site"))
    }
}

#[tokio::test]
async fn unreadable_rust_files_cost_only_themselves() -> Result<()> {
    let harbour = Harbour::new(
        "//! A harbour.\npub mod quay;\npub mod torn;\npub mod binary;\npub \
         mod twice;\n",
    )?;
    harbour.write(
        "src/quay.rs",
        "/// Moor a ship.\npub fn moor() {}\n",
    );
    harbour.write("src/torn.rs", "pub fn torn( {\n");
    harbour.write("src/binary.rs", [0xff, 0xfe, 0x00]);
    harbour.write("src/twice.rs", "pub fn flat() {}\n");
    harbour.write("src/twice/mod.rs", "pub fn nested() {}\n");
    let site = harbour.build().await?;
    let page = std::fs::read_to_string(site.join(
        "code/rust/harbour/library/function/harbour/quay/moor/index.html",
    ))?;
    assert!(page.contains("Moor a ship."));
    let report = std::fs::read_to_string(site.join("quality-issues.html"))?;
    assert!(
        report.contains("code-source-unreadable"),
        "{report}"
    );
    for file in ["src/torn.rs", "src/binary.rs", "module twice"] {
        assert!(
            report.contains(file),
            "{file} is not reported: {report}"
        );
    }
    let root = harbour.source();
    assert!(
        !report.contains(&root.display().to_string()),
        "the checkout's location is published"
    );
    Ok(())
}

#[tokio::test]
async fn more_declarations_than_pages_share_the_page_of_their_module()
-> Result<()> {
    let mut root = String::from(
        "//! A harbour. The last berth is [`dock_29::berth_29_299`].\n",
    );
    for module in 0..MODULES {
        writeln!(root, "pub mod dock_{module};")?;
    }
    root.push_str(
        "pub mod pier;\nmod sheds;\n/// Moor at a [`pier::Pier`].\npub fn \
         arrive() {}\n",
    );
    let harbour = Harbour::new(&root)?;
    harbour.write("src/pier.rs", PIER);
    harbour.write(
        "src/sheds.rs",
        "/// Not open to the public.\npub(crate) struct Shed;\nimpl Shed { \
         pub fn open() {} }\n",
    );
    for module in 0..MODULES {
        let mut text = String::new();
        for berth in 0..DECLARATIONS / MODULES {
            writeln!(
                text,
                "/// Berth {berth}.\npub fn berth_{module}_{berth}() {{}}"
            )?;
        }
        harbour.write(&format!("src/dock_{module}.rs"), text);
    }
    let site = harbour.build().await?;
    let modules = site.join("code/rust/harbour/library/modules/harbour");
    for module in 0..MODULES {
        let page = std::fs::read_to_string(
            modules.join(format!("dock_{module}/index.html")),
        )?;
        for berth in 0..DECLARATIONS / MODULES {
            assert!(
                page.contains(&format!("berth_{module}_{berth}")),
                "berth_{module}_{berth} is missing"
            );
        }
    }
    assert!(!site.join("code/rust/harbour/library/function").exists());
    // A link to a declaration leads to its section of the page that documents
    // it.
    let page = std::fs::read_to_string(modules.join("index.html"))?;
    assert!(
        page.contains("dock_29/#harbourdock_29berth_29_299\""),
        "{page}"
    );
    // A comment sees the names around its item, not those around the page.
    let pier = std::fs::read_to_string(modules.join("pier/index.html"))?;
    for link in [
        "#harbourpierpierextend\"><code>Self::extend</code>",
        "#harbourpierpierlength\"><code>Self::length</code>",
        "#harbourpiermaterialstone\"><code>Material::Stone</code>",
        "#harbourpiermaterialwood\"><code>Self::Wood</code>",
        "modules/harbour/#harbourarrive\"><code>super::arrive</code>",
        r#"/std/?search=sync%3A%3AArc&amp;go_to_first=true"><code>Arc</code>"#,
        r#"/std/?search=collections%3A%3ABTreeMap%3A%3Anew&amp;go_to"#,
    ] {
        assert!(pier.contains(link), "{link} is missing: {pier}");
    }
    let references = std::fs::read_to_string(site.join("references.nq"))?;
    let kinds = |kind: &str| references.matches(kind).count();
    // A shed, its door, a private method, a conversion and a macro exist but
    // have no page.
    assert_eq!(kinds("#UndocumentedItemLink>"), 5);
    assert_eq!(kinds("#BrokenLink>"), 1);
    let report = std::fs::read_to_string(site.join("quality-issues.html"))?;
    assert!(
        report.contains("code-reference-condensed"),
        "{report}"
    );
    assert!(
        report.contains("undocumented-item-reference"),
        "{report}"
    );
    assert!(report.contains("Self::sink"), "{report}");
    Ok(())
}

/// A router that nests itself under a new path again and again, which doubles
/// its routes beyond any budget.
fn doubling_router() -> String {
    let mut source = String::from(
        "use axum::{Router, routing::get};\npub fn harbour() -> Router {\n    \
         let r = Router::new().route(\"/berths\", get(berths));\n",
    );
    for level in 0..13 {
        source.push_str(&format!(
            "    let r = r.nest(\"/pier{level}\", r);\n"
        ));
    }
    source.push_str("    r\n}\nasync fn berths() {}\n");
    source
}

#[tokio::test]
async fn an_api_with_more_operations_than_its_limit_says_so() -> Result<()> {
    let harbour = Harbour::new("//! A harbour.\npub mod router;\n")?;
    harbour.write("src/router.rs", doubling_router());
    let site = harbour.build().await?;
    let page = |path: &str| std::fs::read_to_string(site.join(path));
    let report = page("quality-issues.html")?;
    assert!(
        report.contains("api-reference-incomplete"),
        "{report}"
    );
    let api = page("code/api/src~2frouter.rs/harbour/index.html")?;
    assert!(api.contains("This API reference is incomplete."));
    assert!(api.contains("more than 4096 operations"));
    let index = page("code/api/index.html")?;
    assert!(index.contains("incomplete reference"));
    assert!(index.contains("GET /berths"));
    Ok(())
}
