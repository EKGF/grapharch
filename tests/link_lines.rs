//! A warning about a link names the line of the file that has the link, also
//! when collection rewrites the page.
use {
    anyhow::{Result, ensure},
    std::{path::Path, process::Command},
};

const DEFINITIONS: &str = "\
@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                           .
@prefix dct: <http://purl.org/dc/terms/> .
[] a ga:Project \
                           ; dct:title \"Harbour\" ;
    ga:publicationUrl <https://example.org/harbour/> \
                           .
";

/// What a build of a harbour website with the page `name` reports, and its
/// documentation graph.
fn build(name: &str, page: &str) -> Result<(String, String)> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    for (name, text) in [
        ("README.md", "# Harbour\n\nBoats.\n"),
        ("quay.md", "# Quay\n\n## Deep water\n\nHere.\n"),
        (".grapharch/grapharch.ttl", DEFINITIONS),
        (name, page),
    ] {
        let path = source.join(name);
        std::fs::create_dir_all(path.parent().expect("a file has a folder"))?;
        std::fs::write(path, text)?;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["--verbose", "build", "source", "--output", "output"])
        .arg("--offline")
        .current_dir(root.path())
        .output()?;
    let log = String::from_utf8_lossy(&output.stderr).into_owned();
    ensure!(output.status.success(), "{log}");
    let graph = Path::new("output/documentation.nq");
    Ok((
        log,
        std::fs::read_to_string(root.path().join(graph))?,
    ))
}

/// The one line of `log` about `link`, which a warning about dropped HTML
/// quotes too.
fn issue<'a>(log: &'a str, link: &str) -> &'a str {
    let found: Vec<_> = log
        .lines()
        .filter(|line| {
            line.contains(": ") &&
                line.contains(link) &&
                !line.contains("raw-html-dropped")
        })
        .collect();
    assert_eq!(found.len(), 1, "{link}: {log}");
    found[0]
}

#[test]
fn a_warning_about_a_link_names_its_line() -> Result<()> {
    let (log, graph) = build(
        "boats.md",
        "---\ntitle: Boats\n---\n# Boats\n\nSee `(gone.md)`, [a quay]\
         (quay.md) and\n[a file](gone.md).\n\n!!! note\n    Read [another]\
         (lost.md).\n\n[Heading](quay.md#shallow)\n[Ours]\
         (https://example.org/harbour/gallery/)\n<a href=\"astray.md\">it\
         </a>\n![Chart](https://images.example/chart.png)\n",
    )?;
    for (link, line) in [
        ("gone.md", 7),
        ("lost.md", 10),
        ("quay.md#shallow", 12),
        ("harbour/gallery/", 13),
        ("astray.md", 14),
        ("chart.png", 15),
    ] {
        let issue = issue(&log, link);
        assert!(
            issue.contains(&format!("boats.md:{line}: ")),
            "{link}: {issue}"
        );
    }
    // A link that cannot fail has no line in the graph.
    let lines = graph
        .lines()
        .filter(|quad| quad.contains("grapharch#sourceLine>"))
        .count();
    assert_eq!(
        lines,
        6 + 6,
        "one for each link, one for each issue: {graph}"
    );
    Ok(())
}

#[test]
fn a_link_on_an_mdx_page_has_the_line_of_that_page() -> Result<()> {
    let (log, _) = build(
        "boats.mdx",
        "---\ntitle: Boats\n---\nimport { Note } from './note'\n\n# \
         Boats\n\n<Note>\n  Read [another](lost.md).\n</Note>\n\n[A \
         file](gone.md)\n",
    )?;
    for (link, line) in [("lost.md", 9), ("gone.md", 12)] {
        let issue = issue(&log, link);
        assert!(
            issue.contains(&format!("boats.mdx:{line}: ")),
            "{link}: {issue}"
        );
    }
    Ok(())
}
