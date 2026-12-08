//! A Material for MkDocs import renders navigation, palette, and page dates.
use {
    anyhow::Result,
    std::{path::Path, process::Command},
};

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn git(root: &Path, args: &[&str], date: Option<&str>) {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    if let Some(date) = date {
        command
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

const MATERIAL_CONFIGURATION: &str = r#"site_name: Orchard Principles
site_url: https://orchard.example.org/
repo_url: https://github.com/example/orchard
copyright: Copyright © 2026 Orchard Association
theme:
  name: material
  palette:
    - media: "(prefers-color-scheme: light)"
      scheme: default
      primary: indigo
      accent: light-blue
      toggle:
        icon: material/weather-night
        name: Switch to dark mode
    - media: "(prefers-color-scheme: dark)"
      scheme: slate
      primary: indigo
      accent: deep orange
      toggle:
        icon: material/weather-sunny
        name: Switch to light mode
  features:
    - navigation.tabs
    - navigation.indexes
    - toc.integrate
extra:
  generator: false
  social:
    - icon: fontawesome/brands/twitter
      link: https://twitter.com/orchard
    - icon: fontawesome/brands/github
      link: https://github.com/example/orchard
plugins:
  - git-revision-date-localized:
      enable_creation_date: true
markdown_extensions:
  - pymdownx.smartsymbols
"#;

/// A two-commit repository: `guide/pruning.md` changes in the second.
fn material_site(root: &Path, configuration: &str) {
    write(root, "mkdocs.yml", configuration);
    write(
        root,
        "docs/index.md",
        "---\nhide:\n  - navigation\n  - toc\n---\n# Manifesto\n\nMany---if \
         not most--pages (c) 2026 --> \
         [pruning](guide/pruning.md).\n\n`a---b`\n",
    );
    write(
        root,
        "docs/guide/index.md",
        "---\ngrapharch:\n  hero: introduction\n---\n# Guide\n\nStart here.\n",
    );
    write(
        root,
        "docs/guide/pruning.md",
        "# Pruning\n\n## Winter\n\nCut.\n",
    );
    git(root, &["init", "-q", "-b", "main"], None);
    git(root, &["config", "user.name", "Ada"], None);
    git(
        root,
        &["config", "user.email", "a@example.org"],
        None,
    );
    git(root, &["add", "."], None);
    git(
        root,
        &["commit", "-q", "-m", "one"],
        Some("2022-03-04T05:06:07Z"),
    );
    write(
        root,
        "docs/guide/pruning.md",
        "# Pruning\n\n## Winter\n\nCut back.\n",
    );
    git(root, &["add", "."], None);
    git(
        root,
        &["commit", "-q", "-m", "two"],
        Some("2025-06-07T08:09:10Z"),
    );
}

fn build(root: &Path) -> std::path::PathBuf {
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(root)
        .arg("--output")
        .arg(root.join("output/grapharch"))
        .arg("--offline")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    root.join("output/grapharch/site")
}

fn page(site: &Path, path: &str) -> String {
    std::fs::read_to_string(site.join(path)).unwrap()
}

fn assert_profile_switch(site: &Path, property: &str, enabled: bool) {
    let dataset = page(site.parent().unwrap(), "documentation.nq");
    let statement = format!(
        "<https://ekgf.org/ontology/grapharch#{property}> \"{enabled}\"^^<http://www.w3.org/2001/XMLSchema#boolean>"
    );
    assert!(
        dataset.lines().any(|line| {
            line.starts_with("<urn:grapharch:mkdocs-profile:") &&
                line.contains(&statement)
        }),
        "expected {property} = {enabled} on the imported profile"
    );
}

#[test]
fn material_features_select_the_navigation_layout() -> Result<()> {
    let root = tempfile::tempdir()?;
    material_site(root.path(), MATERIAL_CONFIGURATION);
    let site = build(root.path());
    for (property, enabled) in [
        ("primaryNavigation", true),
        ("sidebarFollowsTab", true),
        ("outlineInSidebar", true),
        ("breadcrumbs", false),
        ("pageNeighbors", false),
        ("generatorCredit", false),
    ] {
        assert_profile_switch(&site, property, enabled);
    }
    Ok(())
}

#[test]
fn material_options_enable_chrome_on_the_imported_profile() -> Result<()> {
    let root = tempfile::tempdir()?;
    let configuration = MATERIAL_CONFIGURATION
        .replace(
            "    - toc.integrate\n",
            "    - navigation.path\n    - navigation.footer\n",
        )
        .replace("  generator: false\n", "  generator: true\n");
    material_site(root.path(), &configuration);
    let site = build(root.path());
    for property in ["breadcrumbs", "pageNeighbors", "generatorCredit"] {
        assert_profile_switch(&site, property, true);
    }
    Ok(())
}

#[test]
fn material_palette_and_typography_follow_the_live_site() -> Result<()> {
    let root = tempfile::tempdir()?;
    material_site(root.path(), MATERIAL_CONFIGURATION);
    let site = build(root.path());
    let style = page(&site, "style.css");
    // Material's indigo primary colours links; deep orange is the dark accent.
    assert!(style.contains("#4051b5"), "indigo primary");
    let home = page(&site, "index.html");
    // pymdownx.smartsymbols plus em and en dashes, never inside code.
    assert!(home.contains("Many—if not most–pages © 2026 →"));
    assert!(home.contains("<code>a---b</code>"));
    Ok(())
}

#[test]
fn pages_show_relative_created_and_updated_dates() -> Result<()> {
    let root = tempfile::tempdir()?;
    material_site(root.path(), MATERIAL_CONFIGURATION);
    let site = build(root.path());
    let pruning = page(&site, "guide/pruning/index.html");
    let dates = pruning.find("class=\"page-dates\"").expect("page dates");
    let dates = &pruning[dates..];
    let updated = dates
        .find("datetime=\"2025-06-07T08:09:10")
        .expect("updated date");
    let created = dates
        .find("datetime=\"2022-03-04T05:06:07")
        .expect("created date");
    assert!(updated < created);
    assert!(dates.contains("title=\"Last update: 7 June 2025\""));
    assert!(dates.contains("title=\"Created: 4 March 2022\""));
    assert!(pruning.contains("data-relative-time"));
    // The home page never changed after it was created.
    let home = page(&site, "index.html");
    assert!(home.contains("title=\"Created: 4 March 2022\""));
    assert!(home.contains("title=\"Last update: 4 March 2022\""));
    Ok(())
}

#[test]
fn material_linked_tabs_opt_in_on_each_page() -> Result<()> {
    let root = tempfile::tempdir()?;
    let config = MATERIAL_CONFIGURATION.replace(
        "    - toc.integrate",
        "    - toc.integrate\n    - content.tabs.link",
    );
    material_site(root.path(), &config);
    let site = build(root.path());
    assert!(page(&site, "index.html").contains("data-link-content-tabs"));
    assert!(
        page(&site, "guide/pruning/index.html")
            .contains("data-link-content-tabs")
    );
    Ok(())
}

#[test]
fn tabs_mode_sidebar_lists_only_the_active_tab() -> Result<()> {
    let root = tempfile::tempdir()?;
    material_site(root.path(), MATERIAL_CONFIGURATION);
    write(
        root.path(),
        "docs/appendix/glossary.md",
        "# Glossary\n",
    );
    let site = build(root.path());
    let pruning = page(&site, "guide/pruning/index.html");
    let start = pruning
        .find("<aside class=\"site-navigation")
        .expect("sidebar");
    let end = start + pruning[start..].find("</aside>").unwrap();
    let sidebar = &pruning[start..end];
    assert!(
        sidebar.contains(
            r#"<p class="sidebar-heading"><a class="sidebar-link" href="../../guide/">Guide</a></p>"#
        ),
        "{sidebar}"
    );
    assert!(
        sidebar.contains("aria-current=\"page\">Pruning</a>"),
        "{sidebar}"
    );
    let landing = page(&site, "guide/index.html");
    assert!(landing.contains(r#"<p class="sidebar-heading"><span class="sidebar-label">Guide</span></p>"#));
    let glossary = page(&site, "appendix/glossary/index.html");
    assert!(
        glossary.contains(r#"<p class="sidebar-heading"><span class="sidebar-label">appendix</span></p>"#)
    );
    let css = page(&site, "style.css");
    let shared_style = css
        .split_once(".sidebar-heading{")
        .and_then(|(_, rule)| rule.split_once('}'))
        .map(|(declarations, _)| declarations)
        .expect("tab and repository sidebar headings share typography");
    assert!(shared_style.contains("text-transform:uppercase"));
    assert!(shared_style.contains("font-weight:650"));
    assert!(css.contains(
        ".sidebar-tree :is(.sidebar-link,.sidebar-label){font-weight:400}"
    ));
    assert!(!css.contains("sidebar-label){color:var(--ink);font-weight:650}"));
    assert!(!css.contains("sidebar-label){font-weight:700;color:var(--ink)}"));
    // The other tabs are not repeated in the sidebar.
    assert!(!sidebar.contains("Manifesto"), "{sidebar}");
    Ok(())
}

#[test]
fn material_search_highlighting_is_enabled_only_when_requested() -> Result<()> {
    for enabled in [false, true] {
        let root = tempfile::tempdir()?;
        let config = if enabled {
            MATERIAL_CONFIGURATION.replace(
                "    - toc.integrate",
                "    - toc.integrate\n    - search.highlight",
            )
        } else {
            MATERIAL_CONFIGURATION.to_owned()
        };
        material_site(root.path(), &config);
        let site = build(root.path());
        for route in ["index.html", "guide/pruning/index.html"] {
            assert_eq!(
                page(&site, route).contains("data-search-highlight"),
                enabled,
                "{route}"
            );
        }
    }
    Ok(())
}
