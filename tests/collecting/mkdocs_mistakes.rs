//! A Markdown extension, an option or a slip in a page never stops the build
//! of an MkDocs site: what GraphArch does not show becomes a warning.
use {anyhow::Result, std::path::Path, tokio::process::Command};

struct Built {
    issues: String,
    output: tempfile::TempDir,
}

impl Built {
    /// Build a site of `files` and list every quality issue.
    async fn of(files: &[(&str, &str)]) -> Result<Self> {
        let source = tempfile::tempdir()?;
        let output = tempfile::tempdir()?;
        for (path, text) in files {
            let path = source.path().join(path);
            async_fs_io::ensure_dir(path.parent().unwrap_or(Path::new(".")))
                .await?;
            async_fs_io::write_bytes(path, text.as_bytes()).await?;
        }
        let built = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--verbose", "--output"])
            .arg(output.path())
            .arg(source.path())
            .output()
            .await?;
        let issues = String::from_utf8_lossy(&built.stderr).into_owned();
        assert!(built.status.success(), "{issues}");
        Ok(Self { issues, output })
    }

    async fn page(&self, path: &str) -> Result<String> {
        Ok(tokio::fs::read_to_string(
            self.output.path().join("site").join(path),
        )
        .await?)
    }

    /// The reported issues that contain `text`.
    fn reported(&self, text: &str) -> usize {
        self.issues
            .lines()
            .filter(|line| line.contains(text))
            .count()
    }
}

const HOME: (&str, &str) = ("docs/index.md", "# Home\n\nWelcome.\n");

#[tokio::test]
async fn unsupported_extensions_and_options_are_warnings() -> Result<()> {
    let built = Built::of(&[
        HOME,
        (
            "mkdocs.yml",
            r#"site_name: Orchard
markdown_extensions:
  - admonition
  - sane_lists
  - smarty
  - 7
  - markdown.extensions.footnotes
  - pymdownx.betterem
  - pymdownx.inlinehilite
  - pymdownx.progressbar
  - pymdownx.arithmatex:
      generic: true
  - pymdownx.highlight:
      anchor_linenums: true
      line_spans: __span
  - pymdownx.tasklist:
      custom_checkbox: true
      clickable_checkbox: true
  - pymdownx.superfences:
      custom_fences: [{name: unknown}]
  - pymdownx.snippets:
      base_path: [../outside, missing]
      auto_append: [missing.md]
  - someone.elses_extension: 3
plugins:
  - search
  - exclude: {glob: 3}
  - awesome-pages: 3
  - build_plantuml: {diagram_root: ../outside}
"#,
        ),
    ])
    .await?;
    for named in [
        "pymdownx.inlinehilite",
        "pymdownx.progressbar",
        "pymdownx.arithmatex",
        "someone.elses_extension",
        "anchor_linenums, line_spans",
        "clickable_checkbox",
        "custom_fences",
        "../outside",
        "base_path: missing",
        "missing.md",
        "exclude.glob",
        "awesome-pages",
        "build_plantuml.diagram_root",
    ] {
        assert!(
            built.reported(named) > 0,
            "{named}: {}",
            built.issues
        );
    }
    // GraphArch does what these ask for.
    for named in ["smarty", "markdown.extensions.footnotes"] {
        assert_eq!(
            built.reported(named),
            0,
            "{named}: {}",
            built.issues
        );
    }
    Ok(())
}

#[tokio::test]
async fn smarty_gives_typographic_dashes() -> Result<()> {
    let built = Built::of(&[
        (
            "docs/index.md",
            "# Home\n\nApples --- and pears, 3--4 of them.\n",
        ),
        (
            "mkdocs.yml",
            "site_name: Orchard\nmarkdown_extensions: [smarty]\n",
        ),
    ])
    .await?;
    let home = built.page("index.html").await?;
    assert!(
        home.contains("Apples — and pears, 3–4 of them."),
        "{home}"
    );
    Ok(())
}

#[tokio::test]
async fn an_extension_not_shown_yet_is_one_warning_for_the_project()
-> Result<()> {
    let page = "# Page\n\nWater is H~2~O, ==really==.\n";
    let built = Built::of(&[
        HOME,
        ("docs/one.md", page),
        ("docs/two.md", page),
        (
            "mkdocs.yml",
            "site_name: Orchard\nmarkdown_extensions: [abbr, attr_list, \
             def_list, pymdownx.caret, pymdownx.critic, pymdownx.emoji, \
             pymdownx.keys, pymdownx.magiclink, pymdownx.mark, \
             pymdownx.tilde, tables, pymdownx.details]\n",
        ),
    ])
    .await?;
    for name in ["abbr:", "attr_list:"] {
        assert_eq!(built.reported(name), 1, "{name} {}", built.issues);
    }
    for name in [
        "def_list:",
        "pymdownx.caret:",
        "pymdownx.critic:",
        "pymdownx.details:",
        "pymdownx.emoji:",
        "pymdownx.keys:",
        "pymdownx.magiclink:",
        "pymdownx.mark:",
        "pymdownx.tilde:",
        "tables:",
    ] {
        assert_eq!(built.reported(name), 0, "{name} {}", built.issues);
    }
    Ok(())
}

#[tokio::test]
async fn a_diagram_fence_without_a_drawing_is_shown_as_code() -> Result<()> {
    let page = "# Home\n\n```plantuml\n@startuml\nApple -> \
                Pear\n@enduml\n```\n\n!!! note\n\n    ```dot\n    digraph { \
                plum }\n    ```\n\n````markdown\n```d2\nx -> y\n```\n````\n";
    for configuration in [Some("site_name: Orchard\n"), None] {
        let mut files = vec![("docs/index.md", page)];
        files.extend(configuration.map(|text| ("mkdocs.yml", text)));
        let built = Built::of(&files).await?;
        let home = built
            .page(
                if configuration.is_some() {
                    "index.html"
                } else {
                    "docs/index.html"
                },
            )
            .await?;
        assert!(home.contains("@startuml"), "{home}");
        assert!(home.contains("digraph"), "{home}");
        assert_eq!(
            built.reported("index.md:3: "),
            1,
            "{}",
            built.issues
        );
        assert_eq!(
            built.reported("index.md:11: "),
            1,
            "{}",
            built.issues
        );
        assert_eq!(built.reported("d2"), 0, "{}", built.issues);
    }
    Ok(())
}

#[tokio::test]
async fn a_slip_in_an_admonition_keeps_the_page() -> Result<()> {
    let built = Built::of(&[
        (
            "docs/index.md",
            r#"---
title: Home
---

# Home

!!! note Pick ripe fruit
    First body.

!!! warning
Not indented.

??? tip "No closing quote
    Third body.

=== unquoted

!!! note annotate "Known option"
    Fifth body.

!!! note "A path C:\dir"
    Sixth body.

--8<-- "part.md"
"#,
        ),
        (
            "part.md",
            "Shared text.\n\n!!! info Shared title\n    Shared body.\n",
        ),
        (
            "mkdocs.yml",
            "site_name: Orchard\nmarkdown_extensions: [admonition, \
             pymdownx.snippets]\n",
        ),
    ])
    .await?;
    let home = built.page("index.html").await?;
    for text in [
        "<strong>Pick ripe fruit</strong>",
        "First body.",
        "<strong>Warning</strong>",
        "Not indented.",
        "No closing quote",
        "Third body.",
        "=== unquoted",
        "<strong>Known option</strong>",
        r"A path C:\dir",
        "<strong>Shared title</strong>",
        "Shared body.",
    ] {
        assert!(home.contains(text), "{text}: {home}");
    }
    for place in [
        "index.md:7: ",
        "index.md:10: ",
        "index.md:13: ",
        "index.md:16: ",
        "part.md:3: ",
    ] {
        assert_eq!(
            built.reported(place),
            1,
            "{place} {}",
            built.issues
        );
    }
    for place in ["index.md:18: ", "index.md:21: "] {
        assert_eq!(
            built.reported(place),
            0,
            "{place} {}",
            built.issues
        );
    }
    Ok(())
}

#[tokio::test]
async fn settings_without_an_equivalent_are_warnings() -> Result<()> {
    let built = Built::of(&[
        HOME,
        (
            "docs/guide/pruning.md",
            "# Pruning\n\nIn winter.\n",
        ),
        (
            "mkdocs.yml",
            "site_name: Orchard\nuse_directory_urls: false\nremote_branch: \
             pages\nsome_new_setting: 3\nnot_in_nav: |\n  /guide/\n",
        ),
    ])
    .await?;
    for name in ["use_directory_urls:", "remote_branch:", "some_new_setting:"] {
        assert_eq!(built.reported(name), 1, "{name} {}", built.issues);
    }
    assert_eq!(
        built.reported("not_in_nav"),
        0,
        "{}",
        built.issues
    );
    assert!(built.page("guide/pruning/index.html").await.is_ok());
    Ok(())
}

#[tokio::test]
async fn files_that_mkdocs_leaves_out_are_no_pages() -> Result<()> {
    let page = "# Page\n\nText.\n";
    let built = Built::of(&[
        HOME,
        ("docs/drafts/plan.md", page),
        ("docs/guide/drafts/idea.md", page),
        ("docs/guide/note.tmp.md", page),
        ("docs/guide/shown.md", page),
        ("docs/guide/later.md", page),
        ("docs/secret.md", page),
        ("docs/guide/secret.md", page),
        (
            "mkdocs.yml",
            r#"site_name: Orchard
nav:
  - Home: index.md
  - Plan: drafts/plan.md
  - Shown: guide/shown.md
exclude_docs: |
  # Not ready
  drafts/
  *.tmp.md
  /secret.md
  !guide/kept.md
  ../outside.md
draft_docs: |
  guide/later.md
plugins:
  - exclude:
      glob: ["/absolute.md"]
"#,
        ),
    ])
    .await?;
    for path in ["index.html", "guide/shown/index.html"] {
        assert!(built.page(path).await.is_ok(), "{path}");
    }
    assert!(built.page("guide/secret/index.html").await.is_ok());
    for path in [
        "drafts/plan/index.html",
        "guide/drafts/idea/index.html",
        "guide/note.tmp/index.html",
        "guide/later/index.html",
        "secret/index.html",
    ] {
        assert!(built.page(path).await.is_err(), "{path}");
    }
    let home = built.page("index.html").await?;
    assert!(!home.contains("drafts/plan"), "{home}");
    for text in ["!guide/kept.md", "../outside.md", "/absolute.md"] {
        assert_eq!(built.reported(text), 1, "{text} {}", built.issues);
    }
    Ok(())
}

#[tokio::test]
async fn an_unreadable_configuration_is_still_an_error() -> Result<()> {
    for text in ["site_name: [\n", "- a list\n"] {
        let source = tempfile::tempdir()?;
        let output = tempfile::tempdir()?;
        async_fs_io::ensure_dir(source.path().join("docs")).await?;
        async_fs_io::write_bytes(source.path().join(HOME.0), HOME.1.as_ref())
            .await?;
        async_fs_io::write_bytes(
            source.path().join("mkdocs.yml"),
            text.as_bytes(),
        )
        .await?;
        let built = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--output"])
            .arg(output.path())
            .arg(source.path())
            .output()
            .await?;
        assert!(!built.status.success(), "{text}");
    }
    Ok(())
}
