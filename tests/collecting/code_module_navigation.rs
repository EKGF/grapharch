//! Code navigation is independent of source file placement and retained in the
//! KG.
use {
    anyhow::Result,
    std::path::Path,
    tokio::{fs, process::Command},
};

async fn write(root: &Path, path: &str, body: &str) -> Result<()> {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).await?;
    fs::write(file, body).await?;
    Ok(())
}

#[tokio::test]
async fn code_modules_and_items_have_semantic_routes() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(
        root.path(),
        "Cargo.toml",
        "[package]\nname='catalog'\nversion='0.1.0'\n",
    )
    .await?;
    write(
        root.path(),
        "README.md",
        "# Catalog\n\nA handbook.\n",
    )
    .await?;
    write(
        root.path(),
        "src/lib.rs",
        "//! Catalog API.\npub mod parser {\n/// A token.\npub struct \
         Token;\npub type Alias = Token;\npub struct Café;\n}\n",
    )
    .await?;
    write(
        root.path(),
        "src/main.rs",
        "pub struct Runner;\nfn main() {}\n",
    )
    .await?;
    let output = tempfile::tempdir()?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .arg(root.path())
        .arg("--output")
        .arg(output.path())
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let home =
        fs::read_to_string(output.path().join("site/index.html")).await?;
    assert!(home.contains(">Code</a>"), "Code tab missing");
    for route in [
        "code/modules/",
        "code/rust/catalog/library/modules/catalog/",
        "code/rust/catalog/library/modules/catalog/parser/",
        "code/rust/catalog/library/struct/catalog/parser/Token/",
        "code/rust/catalog/binary/modules/catalog/",
        "code/rust/catalog/library/type~20alias/catalog/parser/Alias/",
        "code/rust/catalog/library/struct/catalog/parser/Caf~c3~a9/",
    ] {
        let html = fs::read_to_string(
            output.path().join("site").join(route).join("index.html"),
        )
        .await?;
        assert!(
            html.contains("Modules"),
            "missing module navigation at {route}"
        );
        assert!(html.contains("aria-current=\"page\""));
        assert!(
            !html.contains("Rust ·"),
            "single-language label at {route}"
        );
        // Modules is a heading of the Code sidebar, after Deliverables (the
        // fixture's crate is publishable), linking the overview; it is not
        // repeated inside its own tree.
        let tree = html
            .split("data-section=\"https://ekgf.org/ontology/grapharch#CodeChapter\">")
            .nth(1)
            .unwrap()
            .split("<summary class=\"sidebar-heading\">")
            .find(|group| group.contains(">Modules</a></summary>"))
            .unwrap()
            .split("</nav>")
            .next()
            .unwrap();
        assert!(
            tree.starts_with("<a class=\"sidebar-link\" href=") &&
                tree.contains("code/modules/\"") &&
                tree.contains(
                    "<nav aria-label=\"Modules\"><ul \
                     class=\"sidebar-tree\"><li class=\"sidebar-item\">"
                ),
            "Modules heading must link to overview: {tree}"
        );
        assert_eq!(
            tree.matches(">Modules</a>").count(),
            1,
            "redundant Modules tree root"
        );
    }
    let module = fs::read_to_string(output.path().join(
        "site/code/rust/catalog/library/modules/catalog/parser/index.html",
    ))
    .await?;
    assert!(module.contains("Token"));
    assert!(module.contains("A token."));
    Ok(())
}

#[tokio::test]
async fn source_moves_preserve_urls_and_source_free_rendering() -> Result<()> {
    use {
        grapharch::{
            app::quick_build::{BuildOptions, BuildRequest},
            registry::renderers::{PublishOutcome, Publisher},
        },
        grapharch_core::dataset::Dataset,
    };
    let root = tempfile::tempdir()?;
    write(
        root.path(),
        "Cargo.toml",
        "[package]\nname='catalog'\nversion='0.1.0'\n",
    )
    .await?;
    write(
        root.path(),
        "README.md",
        "# Catalog\n\nHandbook.\n",
    )
    .await?;
    write(
        root.path(),
        "pyproject.toml",
        "[project]\nname='scraper'\nversion='0.1.0'\n",
    )
    .await?;
    write(root.path(), "src/lib.rs", "pub mod parser;\n").await?;
    write(
        root.path(),
        "src/parser.rs",
        "/// A token.\npub struct Token;\n",
    )
    .await?;
    let output = tempfile::tempdir()?;
    write(
        root.path(),
        "src/scraper/__init__.py",
        "\"\"\"Scraper package.\"\"\"\n",
    )
    .await?;
    write(
        root.path(),
        "src/scraper/cli.py",
        "class Crawler:\n    pass\n",
    )
    .await?;
    for moved in [false, true] {
        if moved {
            write(
                root.path(),
                "src/lib.rs",
                "#[path = \"internal/parse.rs\"]\npub mod parser;\n",
            )
            .await?;
            fs::create_dir(root.path().join("src/internal")).await?;
            fs::rename(
                root.path().join("src/parser.rs"),
                root.path().join("src/internal/parse.rs"),
            )
            .await?;
            fs::rename(
                root.path().join("src/scraper"),
                root.path().join("scraper"),
            )
            .await?;
        }
        let (dataset, plan) = BuildRequest {
            source:  root.path().into(),
            output:  Some(output.path().join("build")),
            options: BuildOptions::offline(),
        }
        .collect()
        .await?;
        let archive = output.path().join("graph.nq");
        dataset.export(archive.clone()).await?;
        if moved {
            fs::remove_dir_all(root.path()).await?;
        }
        let restored = Dataset::memory()?;
        restored.import(archive).await?;
        let PublishOutcome::Published(site) = Publisher::new(restored)
            .render(
                &plan,
                &output.path().join(if moved { "after" } else { "before" }),
            )
            .await?
        else {
            panic!("website expected")
        };
        let route =
            "code/rust/catalog/library/struct/catalog/parser/Token/index.html";
        let html = fs::read_to_string(site.directory.join(route)).await?;
        assert!(html.contains("A token."));
        assert!(html.contains("Rust · catalog (library)"));
        assert!(html.contains("Python · scraper"));
        assert!(html.contains("Rust · struct"));
        assert!(html.contains(
            if moved {
                "src/internal/parse.rs:2"
            } else {
                "src/parser.rs:2"
            }
        ));
        let search =
            fs::read_to_string(site.directory.join("search-index.json"))
                .await?;
        assert!(search.contains(
            "code/rust/catalog/library/struct/catalog/parser/Token/"
        ));
        let python =
            fs::read_to_string(site.directory.join(
                "code/python/modules/scraper/cli/class/Crawler/index.html",
            ))
            .await?;
        assert!(python.contains(
            if moved {
                "scraper/cli.py:1"
            } else {
                "src/scraper/cli.py:1"
            }
        ));
        if moved {
            break;
        }
    }
    Ok(())
}

#[tokio::test]
async fn ambiguous_semantic_urls_are_reported_and_get_no_numeric_suffixes()
-> Result<()> {
    let source = tempfile::tempdir()?;
    write(
        source.path(),
        "Cargo.toml",
        "[package]\nname='catalog'\nversion='0.1.0'\n",
    )
    .await?;
    write(source.path(), "README.md", "# Catalog\n").await?;
    write(
        source.path(),
        "src/lib.rs",
        "pub struct Token;\npub struct Token;\n",
    )
    .await?;
    let output = tempfile::tempdir()?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path())
        .output()
        .await?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{stderr}");
    let site = output.path().join("site");
    let token = site.join("code/rust/catalog/library/struct/catalog/Token");
    let page = tokio::fs::read_to_string(token.join("index.html")).await?;
    assert!(page.contains("src/lib.rs:1"));
    let report =
        tokio::fs::read_to_string(site.join("quality-issues.html")).await?;
    assert!(
        report.contains("code-reference-ambiguous") &&
            report.contains("catalog::Token"),
        "{report}"
    );
    Ok(())
}

#[tokio::test]
async fn conditional_items_and_module_members_get_distinct_routes() -> Result<()>
{
    let source = tempfile::tempdir()?;
    write(
        source.path(),
        "Cargo.toml",
        "[package]\nname='catalog'\nversion='0.1.0'\n",
    )
    .await?;
    write(source.path(), "README.md", "# Catalog\n").await?;
    write(
        source.path(),
        "src/lib.rs",
        r#"
        #[cfg(feature = "a")]
        pub mod imp { pub fn value() {} }
        #[cfg(not(feature = "a"))]
        pub mod imp { pub fn value() {} }
        pub struct Token;
        impl Token {
            #[cfg(feature = "a")]
            pub fn new() -> Self { Self }
            #[cfg(not(feature = "a"))]
            pub fn new() -> Self { Self }
        }
    "#,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path())
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let modules = output
        .path()
        .join("site/code/rust/catalog/library/modules/catalog");
    let mut variants = tokio::fs::read_dir(modules).await?;
    let mut count = 0;
    while let Some(entry) = variants.next_entry().await? {
        if !entry.file_name().to_string_lossy().starts_with("imp--cfg-") {
            continue;
        }
        let html =
            tokio::fs::read_to_string(entry.path().join("index.html")).await?;
        assert!(html.contains("value--cfg-"), "{html}");
        count += 1;
    }
    assert_eq!(count, 2);
    Ok(())
}

#[tokio::test]
async fn configured_themes_keep_code_outside_authored_sections() -> Result<()> {
    use {
        grapharch::{
            app::website,
            registry::renderers::{PublishOutcome, Publisher},
        },
        grapharch_core::dataset::Dataset,
    };
    for theme in [
        "RepositoryTheme",
        "ReaderTheme",
        "EkgfDocumentationTheme",
        "EkgfProjectTheme",
    ] {
        let source = tempfile::tempdir()?;
        write(
            source.path(),
            "index.md",
            "---\ngrapharch:\n  subject: urn:home\n---\n# Home\n",
        )
        .await?;
        let definitions = format!(
            r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>.
@prefix dct:<http://purl.org/dc/terms/>.
<urn:p> a ga:Project; dct:title "Catalog"; ga:target <urn:t>; ga:codePackage <urn:package>.
<urn:t> a ga:Target; ga:scope <urn:s>; ga:profile <urn:f>; ga:renderer ga:WebsiteRenderer; ga:destination "site".
<urn:s> a ga:Scope.
<urn:f> a ga:Profile; ga:theme ga:{theme}; ga:layout "sectioned"; ga:navigation <urn:nav>.
<urn:nav> a ga:Navigation; dct:title "Main"; ga:navigationRegion "primary"; ga:navigationEntry <urn:entry>.
<urn:entry> a ga:NavigationEntry; ga:order 1; dct:title "Documentation"; ga:page <urn:home>.
<urn:package> a ga:CodePackage; <http://usefulinc.com/ns/doap#name> "catalog"; ga:manifestPath "Cargo.toml"; ga:ecosystem ga:CargoEcosystem; ga:rustModule <urn:root>.
<urn:root> a ga:RustModule; ga:rustQualifiedName "catalog"; ga:rustKind "library"; ga:rustSourceFile <urn:file>; ga:sourceLine 1; ga:rustDeclaration <urn:item>.
<urn:file> a ga:RustSourceFile; ga:sourcePath "src/lib.rs".
<urn:item> a ga:RustDeclaration; ga:rustQualifiedName "catalog::Token"; ga:rustKind "struct"; ga:rustSourceFile <urn:file>; ga:sourceLine 2.
"#
        );
        write(source.path(), "project.ttl", &definitions).await?;
        let built = website::collect(
            source.path(),
            &source.path().join("project.ttl"),
            "urn:p",
            "urn:t",
            2,
        )
        .await?;
        let output = tempfile::tempdir()?;
        let archive = output.path().join("graph.nq");
        built.dataset.export(archive.clone()).await?;
        source.close()?;
        let restored = Dataset::memory()?;
        restored.import(archive).await?;
        let PublishOutcome::Published(site) = Publisher::new(restored)
            .render(&built.plan, output.path())
            .await?
        else {
            panic!("website expected")
        };
        let html =
            fs::read_to_string(site.directory.join(
                "code/rust/catalog/library/struct/catalog/Token/index.html",
            ))
            .await?;
        assert!(
            html.contains(">Code</a>"),
            "{theme}: missing Code tab"
        );
        assert!(
            html.contains("grapharch#CodeChapter"),
            "{theme}: missing code hierarchy"
        );
        assert!(
            html.contains("code/modules/\">Modules</a>"),
            "{theme}: missing module breadcrumb"
        );
        let doc = scraper::Html::parse_document(&html);
        let trail = scraper::Selector::parse(".breadcrumbs a").unwrap();
        assert!(
            doc.select(&trail).any(|a| {
                a.value()
                    .attr("href")
                    .is_some_and(|v| v.ends_with("code/modules/"))
            }),
            "{theme}: missing canonical module breadcrumbs"
        );
    }
    Ok(())
}

#[tokio::test]
async fn code_roots_identify_packages_with_the_same_crate_name() -> Result<()> {
    let source = tempfile::tempdir()?;
    write(
        source.path(),
        "Cargo.toml",
        "[workspace]\nmembers=['core','bindings']\n",
    )
    .await?;
    write(source.path(), "README.md", "# Catalog\n").await?;
    for (folder, package, item) in [
        ("core", "catalog-core", "Core"),
        ("bindings", "catalog-bindings", "Binding"),
    ] {
        write(
            source.path(),
            &format!("{folder}/Cargo.toml"),
            &format!(
                "[package]\nname='{package}'\nversion='0.1.0'\n[lib]\nname='\
                 catalog'\n"
            ),
        )
        .await?;
        write(
            source.path(),
            &format!("{folder}/src/lib.rs"),
            &format!("pub struct {item};\n"),
        )
        .await?;
    }
    let output = tempfile::tempdir()?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path())
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let html =
        fs::read_to_string(output.path().join("site/code/modules/index.html"))
            .await?;
    for package in ["catalog-core", "catalog-bindings"] {
        assert!(
            html.contains(&format!("{package} / catalog (library)")),
            "missing package identity {package}"
        );
        assert!(
            output
                .path()
                .join(format!(
                    "site/code/rust/{package}/library/modules/catalog/index.\
                     html"
                ))
                .exists()
        );
    }
    Ok(())
}
