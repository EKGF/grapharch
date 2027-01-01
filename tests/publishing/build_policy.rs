//! One build policy for every content and source error. By default each
//! error is a typed quality issue: the affected item falls back, the site and
//! its quality-issues report are written, and the build succeeds. `--strict`
//! writes the same output and then fails; `--fail-fast` stops at the first
//! error without publishing.
use {
    anyhow::{Context, Result},
    grapharch_core::issue_kind::IssueKind,
    std::path::Path,
    tokio::process::Command,
};

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

async fn build(root: &Path, extra: &[&str]) -> Result<std::process::Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(root.join("source"))
        .arg("--output")
        .arg(root.join("output"))
        .arg("--offline")
        .args(extra)
        .output()
        .await?)
}

/// One converted error class: the sources that cause it and its code.
struct Case {
    name:  &'static str,
    code:  &'static str,
    /// Whether the default strict threshold (error) fails it.
    error: bool,
    files: &'static [(&'static str, &'static str)],
    /// Text the fallback leaves in the published page.
    shows: &'static str,
}

const CASES: [Case; 10] = [
    Case {
        name:  "heading level skip",
        code:  "markdown-heading-level-skipped",
        error: false,
        files: &[(
            "index.md",
            "# Home\n\n## Parent\n\n#### Skipped level\n\nProse.\n",
        )],
        shows: "Skipped level",
    },
    Case {
        name:  "raw HTML",
        code:  "raw-html-dropped",
        error: false,
        files: &[(
            "index.md",
            "# Home\n\n<div class=\"note\">\n\nKept Markdown.\n\n</div>\n",
        )],
        shows: "Kept Markdown.",
    },
    Case {
        name:  "unresolved link",
        code:  "unresolved-reference",
        error: true,
        files: &[(
            "index.md",
            "# Home\n\nRead the [missing guide](missing.md).\n",
        )],
        shows: "missing guide",
    },
    Case {
        name:  "missing image",
        code:  "image-unresolved",
        error: true,
        files: &[(
            "index.md",
            "# Home\n\n![A lost diagram](gone.svg)\n",
        )],
        shows: "A lost diagram",
    },
    Case {
        name:  "invalid SVG",
        code:  "invalid-image-skipped",
        error: true,
        files: &[
            ("index.md", "# Home\n\nThe diagram follows.\n"),
            (
                "diagram.svg",
                "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)\
                 </script></svg>",
            ),
        ],
        shows: "The diagram follows.",
    },
    Case {
        name:  "external SVG style",
        code:  "svg-external-style-dropped",
        error: false,
        files: &[
            ("index.md", "# Home\n\nThe logo follows.\n"),
            (
                "logo.svg",
                "<svg xmlns=\"http://www.w3.org/2000/svg\"><style>@import \
                 url(https://fonts.example/font.css);\nrect{fill:red}\
                 </style><rect width=\"1\" height=\"1\"/></svg>",
            ),
        ],
        shows: "The logo follows.",
    },
    Case {
        name:  "invalid RDF file",
        code:  "invalid-rdf-file-skipped",
        error: true,
        files: &[
            ("index.md", "# Home\n\nThe model follows.\n"),
            ("model.ttl", "@prefix ex: <https://example.org/> .\nex:a ex:b .\n"),
        ],
        shows: "The model follows.",
    },
    Case {
        name:  "unknown GraphArch term in content",
        code:  "unknown-grapharch-term",
        error: false,
        files: &[
            ("index.md", "# Home\n\nThe records follow.\n"),
            (
                "records.ttl",
                "<https://example.org/r> \
                 <https://ekgf.org/ontology/grapharch#noSuchTerm> \"v\" .\n",
            ),
        ],
        shows: "The records follow.",
    },
    Case {
        name:  "invalid package manifest",
        code:  "repository-manifest-invalid",
        error: false,
        files: &[
            ("index.md", "# Home\n\nThe package follows.\n"),
            ("package.json", "{ \"name\": "),
        ],
        shows: "The package follows.",
    },
    // DPROD: one prefix bound to three namespaces across files.
    Case {
        name:  "namespace prefix conflict",
        code:  "conflicting-namespace-prefix",
        error: false,
        files: &[
            ("index.md", "# Home\n\nThe data products follow.\n"),
            (
                "dprod.ttl",
                "@prefix dprod: <https://www.omg.org/spec/DPROD/dprod/> .\n\
                 @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                 dprod:DataProduct rdfs:label \"Data product\"@en .\n",
            ),
            (
                "develop.ttl",
                "@prefix dprod: <https://ekgf.org/dprod/spec/develop/> .\n\
                 @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                 dprod:Draft rdfs:label \"Draft\"@en .\n",
            ),
            (
                "contracts.ttl",
                "@prefix dprod: <https://www.omg.org/spec/DPROD/contracts/> .\n\
                 @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                 dprod:Contract rdfs:label \"Contract\"@en .\n",
            ),
        ],
        shows: "The data products follow.",
    },
];

fn fixture(case: &Case) -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    for (path, body) in case.files {
        write(root.path(), &format!("source/{path}"), body);
    }
    // A page besides the home page, whose footer links the report.
    write(
        root.path(),
        "source/guide.md",
        "# Guide\n\nA page.\n",
    );
    Ok(root)
}

fn site(root: &Path) -> std::path::PathBuf { root.join("output/site") }

#[tokio::test]
async fn lenient_builds_publish_every_error_as_a_quality_issue() -> Result<()> {
    for case in &CASES {
        let root = fixture(case)?;
        let result = build(root.path(), &[]).await?;
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(result.status.success(), "{}: {stderr}", case.name);
        assert!(
            stderr.contains("quality issue(s); see ") &&
                stderr.contains("quality-issues.html"),
            "{}: one-line summary with the report path: {stderr}",
            case.name
        );
        assert!(
            stderr.contains(case.code),
            "{}: {stderr}",
            case.name
        );
        let index =
            std::fs::read_to_string(site(root.path()).join("index.html"))?;
        assert!(
            index.contains(case.shows),
            "{}: fallback output",
            case.name
        );
        assert!(
            !index.contains("quality-issues.html\""),
            "{}: no page links the complete report",
            case.name
        );
        let guide = std::fs::read_to_string(
            site(root.path()).join("guide/index.html"),
        )?;
        assert!(
            !guide.contains("quality-issues.html\""),
            "{}: no page links the complete report",
            case.name
        );
        // The issue is in one chapter's report, which that chapter's
        // sidebar links with its count.
        let chapter_report = std::fs::read_dir(site(root.path()))?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                name.starts_with("quality-issues-") &&
                    !name.starts_with("quality-issues-of-") &&
                    name != "quality-issues-overview.html"
            })
            .find(|name| {
                std::fs::read_to_string(site(root.path()).join(name))
                    .is_ok_and(|html| html.contains(case.code))
            });
        let chapter_report = chapter_report.unwrap_or_else(|| {
            panic!("{}: no chapter report lists the issue", case.name)
        });
        let html =
            std::fs::read_to_string(site(root.path()).join(&chapter_report))?;
        assert!(
            html.contains(&format!(
                "{chapter_report}\" aria-current=\"page\">Quality issues ("
            )),
            "{}: the chapter's sidebar links its report with its count",
            case.name
        );
        let report = std::fs::read_to_string(
            site(root.path()).join("quality-issues.html"),
        )?;
        assert!(
            report.contains(case.code),
            "{}: {report}",
            case.name
        );
        assert!(
            report.contains("Suggested fix:"),
            "{}: the report suggests a fix",
            case.name
        );
        let graph = std::fs::read_to_string(
            root.path().join("output/documentation.nq"),
        )?;
        assert!(
            graph.contains(&format!(
                "<{}>",
                IssueKind::for_code(case.code).iri().as_str()
            )),
            "{}: the issue is RDF in documentation.nq",
            case.name
        );
    }
    Ok(())
}

#[tokio::test]
async fn strict_builds_publish_then_fail_at_their_threshold() -> Result<()> {
    for case in &CASES {
        let root = fixture(case)?;
        let warning = build(root.path(), &["--strict=warning"]).await?;
        assert!(!warning.status.success(), "{}", case.name);
        assert!(
            site(root.path()).join("quality-issues.html").is_file(),
            "{}: a failed strict build still writes its output",
            case.name
        );
        let error = build(root.path(), &["--strict"]).await?;
        assert_eq!(
            error.status.success(),
            !case.error,
            "{}: --strict fails only on errors: {}",
            case.name,
            String::from_utf8_lossy(&error.stderr)
        );
        assert!(site(root.path()).join("index.html").is_file());
    }
    Ok(())
}

#[tokio::test]
async fn fail_fast_builds_stop_at_the_first_error() -> Result<()> {
    for case in &CASES {
        let root = fixture(case)?;
        let result = build(root.path(), &["--fail-fast"]).await?;
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{}", case.name);
        assert!(
            stderr.contains(case.code),
            "{}: {stderr}",
            case.name
        );
        assert!(
            !site(root.path()).join("index.html").exists(),
            "{}: nothing is published",
            case.name
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_clean_build_reports_no_issues_and_links_no_report() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(
        root.path(),
        "source/index.md",
        "# Home\n\n## Part\n\nProse.\n",
    );
    let result = build(root.path(), &["--strict=warning"]).await?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{stderr}");
    assert!(stderr.contains("No quality issues"), "{stderr}");
    assert!(!site(root.path()).join("quality-issues.html").exists());
    Ok(())
}

#[tokio::test]
async fn strict_and_fail_fast_are_exclusive() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(root.path(), "source/index.md", "# Home\n");
    let result = build(root.path(), &["--strict", "--fail-fast"]).await?;
    assert!(!result.status.success());
    Ok(())
}

/// An image a page cannot show costs neither the page nor the site: the
/// reader gets its alternative text, and an issue names the page.
#[tokio::test]
async fn images_that_cannot_be_published_leave_their_alternative_text()
-> Result<()> {
    let root = tempfile::tempdir()?;
    write(
        root.path(),
        "source/index.md",
        "# Home\n\nThe pictures follow.\n",
    );
    write(
        root.path(),
        "source/guide/pictures.md",
        "# Pictures\n\n\
         ![Missing file](gone.svg)\n\n\
         ![Outside the site](../../outside.svg)\n\n\
         ![Unsupported format](photo.webp)\n\n\
         ![Malformed address](https://[broken/a.png)\n\n\
         ![Inline data](data:image/png;base64,AAAA)\n\n\
         ![Insecure host](http://example.org/a.png)\n\n\
         ![Unreadable drawing](drawing.svg)\n\n\
         ![Unreadable navigation](drawing.svg \"grapharch:interactive-svg\")\n\n\
         [![Linked thumbnail](thumb.png)](thumb.png)\n\n\
         ![](untitled.png)\n\n\
         ![Present drawing](present.svg)\n\n\
         The last paragraph.\n",
    );
    write(root.path(), "outside.svg", SVG);
    write(root.path(), "source/guide/photo.webp", "RIFF");
    write(root.path(), "source/guide/present.svg", SVG);
    write(
        root.path(),
        "source/guide/drawing.svg",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><script/></svg>",
    );
    let result = build(root.path(), &["--verbose"]).await?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{stderr}");
    let page = std::fs::read_to_string(
        site(root.path()).join("guide/pictures/index.html"),
    )?;
    for text in [
        "Missing file",
        "Outside the site",
        "Unsupported format",
        "Malformed address",
        "Inline data",
        "Insecure host",
        "Unreadable drawing",
        "Unreadable navigation",
        "Linked thumbnail",
        "The last paragraph.",
    ] {
        assert!(page.contains(text), "{text}: {page}");
        assert!(
            !page.contains(&format!("alt=\"{text}\"")),
            "{text} is no broken image"
        );
    }
    assert!(page.contains("alt=\"Present drawing\""), "{page}");
    for (line, image) in [
        (3, "gone.svg"),
        (5, "../../outside.svg"),
        (7, "photo.webp"),
        (9, "https://[broken/a.png"),
        (11, "data:image/png;base64,AAAA"),
        (15, "drawing.svg"),
        (19, "thumb.png"),
        (21, "untitled.png"),
    ] {
        assert!(
            stderr.lines().any(|issue| {
                issue.contains("image-unresolved") &&
                    issue.contains(&format!("guide/pictures.md:{line}: ")) &&
                    issue.contains(image)
            }),
            "{image}: {stderr}"
        );
    }
    assert!(
        !stderr.contains(&*root.path().to_string_lossy()) ||
            !stderr.lines().any(|issue| {
                issue.contains("image-unresolved") &&
                    issue.contains(&*root.path().to_string_lossy())
            }),
        "no issue publishes a path of the build machine: {stderr}"
    );
    Ok(())
}

const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" \
                   height=\"10\"><rect width=\"10\" height=\"10\"/></svg>";

/// Many issues of one kind take a few lines, unless all are asked for. A
/// strict build says which kinds fail it.
#[tokio::test]
async fn issues_are_summarized_by_kind() -> Result<()> {
    let root = tempfile::tempdir()?;
    let links: String = (1..=20)
        .map(|berth| format!("[Berth {berth}](berth-{berth}.md)\n\n"))
        .collect();
    write(
        root.path(),
        "source/index.md",
        &format!("# Harbour\n\n{links}"),
    );
    let said = async |options: &[&str]| {
        let result = build(root.path(), options).await?;
        anyhow::Ok((
            result.status.success(),
            String::from_utf8_lossy(&result.stderr).into_owned(),
        ))
    };
    let (passed, summary) = said(&[]).await?;
    assert!(passed, "{summary}");
    let listed = |text: &str| {
        (1..=20)
            .filter(|berth| text.contains(&format!("berth-{berth}.md")))
            .count()
    };
    assert!(
        summary.contains(": 20 issues, for example\n"),
        "{summary}"
    );
    assert_eq!(listed(&summary), 3, "{summary}");
    assert!(
        summary.contains("20 quality issue(s); see ") &&
            summary.contains("; --verbose lists every issue"),
        "{summary}"
    );
    let (_, all) = said(&["--verbose"]).await?;
    assert_eq!(listed(&all), 20, "{all}");
    let (passed, strict) = said(&["--strict=warning"]).await?;
    assert!(!passed);
    assert_eq!(listed(&strict), 10, "{strict}");
    let reason = strict.lines().last().context("a reason")?;
    assert!(
        reason.starts_with(
            "error: strict build failed: 20 quality issue(s) at or above \
             warning: 20 "
        ),
        "{reason}"
    );
    Ok(())
}

#[test]
fn build_policy_flags_are_global_and_mutually_exclusive() {
    use {
        clap::Parser,
        grapharch::cli::Cli,
        grapharch_core::{build_policy::BuildPolicy, diagnostics::Severity},
    };
    let parse = |flags: &[&str]| {
        let mut args = vec!["grapharch", "build", "docs"];
        args.extend_from_slice(flags);
        Cli::try_parse_from(args)
    };
    assert_eq!(parse(&[]).unwrap().policy(), BuildPolicy::Lenient);
    assert_eq!(
        parse(&["--strict"]).unwrap().policy(),
        BuildPolicy::Strict { threshold: Severity::Error }
    );
    assert_eq!(
        parse(&["--strict=warning"]).unwrap().policy(),
        BuildPolicy::Strict { threshold: Severity::Warning }
    );
    assert_eq!(
        parse(&["--fail-fast"]).unwrap().policy(),
        BuildPolicy::FailFast
    );
    assert!(parse(&["--strict=fatal"]).is_err());
    assert!(parse(&["--keep-going"]).is_err());
    let conflict = Cli::try_parse_from([
        "grapharch",
        "--fail-fast",
        "--strict",
        "build",
        "docs",
    ]);
    assert!(
        conflict
            .err()
            .unwrap()
            .to_string()
            .contains("cannot be used with")
    );
}
