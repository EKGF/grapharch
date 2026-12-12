//! A `.grapharch/project.ttl` holding only `ga:SiteOverlay` statements adds to
//! the zero-configuration website: the generated header, sidebar and footer
//! stay, and the theme, site registry, exclusions and disabled renderers are
//! layered on top. A configuration that needs a scope says so plainly.
use {
    anyhow::Result,
    scraper::{Html, Selector},
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/configuration-overlay"
);

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The fixture's overlay, with line endings normalized: a Windows checkout
/// may convert them, and the cases edit the text line by line.
fn fixture_overlay() -> String {
    std::fs::read_to_string(Path::new(FIXTURE).join(".grapharch/project.ttl"))
        .unwrap()
        .replace("\r\n", "\n")
}

/// The fixture in a fresh directory, with its overlay replaced when given.
fn project(overlay: Option<&str>) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    copy(Path::new(FIXTURE), root.path());
    if let Some(overlay) = overlay {
        std::fs::write(
            root.path().join(".grapharch/project.ttl"),
            overlay,
        )
        .unwrap();
    }
    root
}

/// A `PATH` holding only Git, so no PlantUML or Java launcher is reachable.
fn path_without_plantuml(root: &Path) -> PathBuf {
    let bin = root.join("bin-without-plantuml");
    std::fs::create_dir_all(&bin).unwrap();
    let git = which("git").expect("git on PATH");
    #[cfg(unix)]
    std::os::unix::fs::symlink(git, bin.join("git")).unwrap();
    #[cfg(windows)]
    std::fs::copy(git, bin.join("git.exe")).unwrap();
    bin
}

fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).find_map(|dir| {
        [name.to_owned(), format!("{name}.exe")]
            .into_iter()
            .map(|file| dir.join(file))
            .find(|path| path.is_file())
    })
}

async fn build(root: &Path) -> Result<std::process::Output> {
    let output = root.join("output/grapharch");
    let path = path_without_plantuml(root);
    Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(root)
        .arg("--output")
        .arg(output)
        .arg("--offline")
        .arg("--strict")
        .env("PATH", path)
        .output()
        .await?)
}

fn page(root: &Path, route: &str) -> Html {
    Html::parse_document(
        &std::fs::read_to_string(
            root.join("output/grapharch/site")
                .join(route)
                .join("index.html"),
        )
        .unwrap(),
    )
}

fn texts(document: &Html, selector: &str) -> Vec<String> {
    document
        .select(&Selector::parse(selector).unwrap())
        .map(|element| element.text().collect::<String>().trim().to_owned())
        .collect()
}

fn hrefs(document: &Html, selector: &str) -> Vec<String> {
    document
        .select(&Selector::parse(selector).unwrap())
        .filter_map(|element| element.value().attr("href").map(str::to_owned))
        .collect()
}

fn stderr(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[tokio::test]
async fn an_overlay_keeps_the_generated_header_sidebar_and_footer() -> Result<()>
{
    let root = project(None);
    let result = build(root.path()).await?;
    assert!(result.status.success(), "{}", stderr(&result));
    let home = page(root.path(), "");
    assert_eq!(
        texts(&home, ".repository-tabs a"),
        vec!["Documentation", "Data", "Repository"],
        "generated header tabs"
    );
    assert_eq!(
        texts(&home, ".repository-sidebar .sidebar-heading"),
        Vec::<String>::new(),
        "a flat generated sidebar has no generic heading"
    );
    assert_eq!(
        hrefs(&home, ".repository-tabs a[href='repository/']"),
        ["repository/"]
    );
    assert_eq!(
        texts(
            &page(root.path(), "repository"),
            ".repository-sidebar nav[aria-label='Repository'] a"
        ),
        [
            "Releases",
            "Packages & downloads",
            "Licensing & copyright",
            "Contributing"
        ]
    );
    let columns = texts(
        &home,
        ".repository-footer .site-footer-grid > * > h2",
    );
    assert_eq!(
        columns,
        vec!["Documentation", "Resources", "Related sites"],
        "generated footer columns, then the registered sites"
    );
    Ok(())
}

#[tokio::test]
async fn an_overlay_theme_registry_exclusion_and_disabled_diagrams_apply()
-> Result<()> {
    let root = project(None);
    let result = build(root.path()).await?;
    assert!(result.status.success(), "{}", stderr(&result));
    let site = root.path().join("output/grapharch/site");
    let style = std::fs::read_to_string(site.join("style.css"))?;
    assert!(style.contains("#0b6e4f"), "overlay accent token");
    let home = page(root.path(), "");
    assert_eq!(hrefs(&home, ".repository-related-sites a"), vec![
        "https://example.github.io/lighthouse/",
        "https://example.github.io/quay/"
    ]);
    assert_eq!(texts(&home, ".repository-related-sites a"), vec![
        "Lighthouse",
        "Quay"
    ]);
    assert!(
        hrefs(&home, "main a")
            .contains(&"https://example.github.io/lighthouse/intro/".into()),
        "a link into a registered sibling repository leads to its site: {:?}",
        hrefs(&home, "main a")
    );
    assert!(
        !site.join("drafts/unfinished/index.html").exists(),
        "ga:excludeSourcePath drops the drafts"
    );
    let graph = std::fs::read_to_string(
        root.path().join("output/grapharch/documentation.nq"),
    )?;
    assert!(!graph.contains("Unfinished draft"));
    assert!(
        graph.contains("<https://example.org/harbour/Boat>"),
        "the ontology is still documented, without a class diagram"
    );
    Ok(())
}

/// The control for the disabled renderer: the same build without
/// `ga:disableRenderer` still draws natively without external tools.
#[tokio::test]
async fn without_the_switch_class_diagrams_use_native_svg() -> Result<()> {
    let overlay = fixture_overlay().replace(
        " ;\n    ga:disableRenderer ga:OwlClassDiagramRenderer .",
        " .",
    );
    assert!(!overlay.contains("disableRenderer"));
    let root = project(Some(&overlay));
    let result = build(root.path()).await?;
    assert!(result.status.success(), "{}", stderr(&result));
    let graph = std::fs::read_to_string(
        root.path().join("output/grapharch/documentation.nq"),
    )?;
    assert!(graph.contains("owl-uml-class-diagram-svg"));
    Ok(())
}

#[tokio::test]
async fn the_related_sites_column_title_is_configurable() -> Result<()> {
    let overlay = fixture_overlay().replace(
        "ga:excludeSourcePath \"drafts\" ;",
        "ga:excludeSourcePath \"drafts\" ; ga:relatedSitesTitle \"Our \
         repositories\" ;",
    );
    let root = project(Some(&overlay));
    let result = build(root.path()).await?;
    assert!(result.status.success(), "{}", stderr(&result));
    assert_eq!(
        texts(
            &page(root.path(), ""),
            ".repository-related-sites h2"
        ),
        vec!["Our repositories"]
    );
    Ok(())
}

#[tokio::test]
async fn an_overlay_footer_navigation_replaces_only_the_footer_columns()
-> Result<()> {
    let overlay = fixture_overlay()
    .replace(
        "ga:disableRenderer ga:OwlClassDiagramRenderer .",
        r#"ga:disableRenderer ga:OwlClassDiagramRenderer ;
    ga:navigation <urn:example:harbour:footer> ;
    ga:footerGroup <urn:example:harbour:contact> .
<urn:example:harbour:footer> a ga:Navigation ; dct:title "Footer" ;
    ga:navigationRegion "footer" ;
    ga:navigationEntry <urn:example:harbour:about>, <urn:example:harbour:site> .
<urn:example:harbour:about> a ga:NavigationEntry ; dct:title "About" ; ga:order 1 .
<urn:example:harbour:site> a ga:NavigationEntry ; dct:title "Example" ;
    ga:url "https://example.org/" ; ga:parentEntry <urn:example:harbour:about> ; ga:order 1 .
<urn:example:harbour:contact> dct:title "Contact" ; ga:order 1 ;
    dct:description "Write to the harbour master." ."#,
    );
    let root = project(Some(&overlay));
    let result = build(root.path()).await?;
    assert!(result.status.success(), "{}", stderr(&result));
    let home = page(root.path(), "");
    assert_eq!(
        texts(&home, ".repository-tabs a"),
        vec!["Documentation", "Data", "Repository"],
        "the header is not declared, so it stays generated"
    );
    assert_eq!(
        texts(&home, ".repository-sidebar .sidebar-heading"),
        Vec::<String>::new()
    );
    assert_eq!(
        texts(
            &home,
            ".repository-footer .site-footer-grid > * > h2"
        ),
        vec!["About", "Related sites", "Contact"],
        "the declared footer replaces the generated columns"
    );
    assert_eq!(hrefs(&home, ".footer-navigation-column a"), vec![
        "https://example.org/"
    ]);
    Ok(())
}

#[tokio::test]
async fn a_theme_without_an_overlay_or_project_names_the_overlay() -> Result<()>
{
    let root = project(Some(
        r##"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:example:brand> a ga:Theme ; ga:baseTheme ga:RepositoryTheme ;
    ga:accent "#0b6e4f" ; ga:linkColor "accent" ."##,
    ));
    let result = build(root.path()).await?;
    assert!(!result.status.success());
    let message = stderr(&result);
    assert!(!message.contains("scope IRI"), "{message}");
    assert!(message.contains("ga:SiteOverlay"), "{message}");
    Ok(())
}

#[tokio::test]
async fn an_overlay_theme_may_bring_its_own_layout() -> Result<()> {
    // A theme with its own header and footer keeps its chrome; the
    // generated chapters take the standard sidebar body.
    let overlay = fixture_overlay().replace(
        "ga:baseTheme ga:RepositoryTheme",
        "ga:baseTheme ga:EkgfDocumentationTheme",
    );
    let root = project(Some(&overlay));
    let result = build(root.path()).await?;
    assert!(result.status.success(), "{}", stderr(&result));
    Ok(())
}

#[tokio::test]
async fn an_overlay_with_a_scope_says_a_scope_is_not_needed() -> Result<()> {
    let overlay = format!(
        "{}\n<urn:example:harbour:scope> a ga:Scope .\n",
        fixture_overlay()
    );
    let root = project(Some(&overlay));
    let result = build(root.path()).await?;
    assert!(!result.status.success());
    let message = stderr(&result);
    assert!(
        message.contains("ga:Scope") && message.contains("ga:SiteOverlay"),
        "{message}"
    );
    Ok(())
}

#[tokio::test]
async fn a_project_target_without_a_scope_explains_what_is_needed() -> Result<()>
{
    let root = project(Some(
        r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:example:project> a ga:Project ; dct:title "Harbour" ; ga:target <urn:example:target> .
<urn:example:target> a ga:Target ; ga:profile <urn:example:profile> ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "site" .
<urn:example:profile> a ga:Profile ."#,
    ));
    let result = build(root.path()).await?;
    assert!(!result.status.success());
    let message = stderr(&result);
    assert!(
        !message.contains("missing or invalid scope IRI"),
        "{message}"
    );
    assert!(
        message.contains("needs a ga:scope") &&
            message.contains("ga:SiteOverlay"),
        "{message}"
    );
    Ok(())
}

/// An overlay at the conventional root `grapharch.ttl` configures the
/// website; it is not data, so Data → Datasets neither lists nor pages it.
#[tokio::test]
async fn a_root_overlay_file_is_not_a_dataset() -> Result<()> {
    let root = project(None);
    std::fs::rename(
        root.path().join(".grapharch/project.ttl"),
        root.path().join("grapharch.ttl"),
    )?;
    std::fs::remove_dir(root.path().join(".grapharch"))?;
    let result = build(root.path()).await?;
    assert!(result.status.success(), "{}", stderr(&result));
    let site = root.path().join("output/grapharch/site");
    assert!(
        !site.join("data/datasets/grapharch-ttl/index.html").exists() &&
            !site.join("grapharch-ttl/index.html").exists(),
        "the overlay file has no page of its own"
    );
    let graph = std::fs::read_to_string(
        root.path().join("output/grapharch/documentation.nq"),
    )?;
    assert!(
        !graph.lines().any(|line| {
            line.contains("<https://ekgf.org/ontology/grapharch#sourcePath>") &&
                line.contains("\"grapharch.ttl\"")
        }),
        "no page documents the overlay file"
    );
    let overview = page(root.path(), "data/ontologies/harbour");
    assert!(
        !texts(&overview, ".repository-sidebar a")
            .iter()
            .any(|label| label.contains("grapharch")),
        "the Data sidebar does not list the overlay: {:?}",
        texts(&overview, ".repository-sidebar a")
    );
    Ok(())
}
