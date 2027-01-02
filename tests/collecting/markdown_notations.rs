//! Notations beyond CommonMark, in the website, the PDF and the search text.
use {
    anyhow::Result,
    grapharch::{
        app::{
            quick_build::{BuildOptions, BuildRequest},
            website,
        },
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::{pdf_name::Edition, writer::GraphWriter},
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
    std::path::Path,
};

const PAGE: &str = r#"---
title: Berths
permalink: /
grapharch:
  subject: urn:page
  fragment: urn:page-text
---
# Berths {#top}

Water is H~2~O and an area is x^2^. This is ==marked **well**==, ^^added^^ and
{--gone--}{>>why?<<}. Press ++ctrl+c++ :smile:. See https://quay.example/a_b.

Or <a href="https://quay.example/c">https://quay.example/c</a> and ==then==.

E = mc<sup>2</sup>, <kbd>Tab</kbd>, [up](#top) and [new](#tada-new).

Quay
: Where *ships* lie.

    - with tugs

<details>
<summary>More <b>words</b></summary>

Hidden **text**.

</details>

| Sign | Text |
| --- | --- |
| ==a== | CO~2~ |

<figure markdown>
  ![A ==map==](map.svg){ #map width=300 }
  <figcaption>The ==tide== of H~2~O</figcaption>
</figure>

## :tada: New

It stays: a == b, "5"^^xsd:integer, C++ and i++, ~5 to ~10, `==x==`, $x^2^$.
"#;

struct Files(tempfile::TempDir);

impl Files {
    async fn of(files: &[(&str, &str)]) -> Result<Self> {
        let folder = tempfile::tempdir()?;
        for (path, text) in files {
            let path = folder.path().join(path);
            async_fs_io::ensure_dir(path.parent().expect("a file")).await?;
            async_fs_io::write_bytes(&path, text.as_bytes()).await?;
        }
        Ok(Self(folder))
    }

    fn path(&self) -> &Path { self.0.path() }
}

#[tokio::test]
async fn a_website_and_its_pdf_show_each_notation() -> Result<()> {
    let input = Files::of(&[
        ("index.md", PAGE),
        (
            "map.svg",
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60"><rect width="120" height="60" fill="#4960b7"/></svg>"##,
        ),
        (
            "project.ttl",
            r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#>.
@prefix dct:<http://purl.org/dc/terms/>.
<urn:p> a ga:Project;ga:target <urn:t>,<urn:pdf>.
<urn:s> a ga:Scope. <urn:f> a ga:Profile.
<urn:t> a ga:Target;ga:scope <urn:s>;ga:profile <urn:f>;ga:renderer ga:WebsiteRenderer;ga:destination "site".
<urn:ps> a ga:Scope;ga:include <urn:page>;ga:traverse ga:topic;ga:maxDepth 1.
<urn:pf> a ga:Profile;ga:placement <urn:placement>.
<urn:placement> a ga:Placement;ga:component <urn:component>;ga:order 1.
<urn:component> a ga:Component;dct:title "Detail";ga:fragment <urn:page-text>.
<urn:authority> a <https://ekgf.org/ontology/artifact-governance#Authority>;<http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en;ga:slug "example".
<urn:pdf> a ga:Target;dct:title "Berths";ga:scope <urn:ps>;ga:profile <urn:pf>;ga:renderer ga:TypstRenderer;ga:documentType ga:SpecificationDocument;ga:slug "pdf";ga:publisher <urn:authority>;ga:destination "pdf".
"#,
        ),
    ])
    .await?;
    let output = tempfile::tempdir()?;
    let built = website::collect(
        input.path(),
        &input.path().join("project.ttl"),
        "urn:p",
        "urn:t",
        2,
    )
    .await?;
    let (writer, worker) =
        GraphWriter::spawn(built.dataset.clone(), 4, 1024 * 1024)?;
    let revision = Assembler::new(built.dataset.clone())
        .assemble("urn:p")
        .await?;
    let pdf = TargetPlanner::new(built.dataset.clone(), revision)
        .resolve("urn:p", &NamedNode::new("urn:pdf")?, &writer)
        .await?;
    drop(writer);
    worker.await??;
    let publish = async |plan| -> Result<_> {
        let PublishOutcome::Published(result) =
            Publisher::new(built.dataset.clone())
                .with_edition(Edition::Default)
                .render(plan, output.path())
                .await?
        else {
            anyhow::bail!("superseded")
        };
        Ok(result)
    };
    let site = publish(&built.plan).await?;
    let html =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    for part in [
        "H<sub>2</sub>O",
        "x<sup>2</sup>",
        "<mark>marked <strong>well</strong></mark>",
        "<ins>added</ins>",
        "<del>gone</del>",
        "<span class=\"ga-remark\">why?</span>",
        "<kbd>Ctrl</kbd>+<kbd>C</kbd>",
        "aria-label=\"smile\">😄</span>",
        ">https://quay.example/a_b</a>.",
        "Or <a href=\"https://quay.example/c\">https://quay.example/c</a> and \
         <mark>then</mark>.",
        "mc<sup>2</sup>, <kbd>Tab</kbd>",
        "id=\"top\"",
        "id=\"tada-new\"",
        "<dl class=\"ga-definitions\">",
        "<p>Where <em>ships</em> lie.</p>",
        "<summary>More words</summary>",
        "<p>Hidden <strong>text</strong>.</p>",
        "CO<sub>2</sub>",
        "<figcaption",
        "The <mark>tide</mark> of H<sub>2</sub>O",
        "alt=\"A ==map==\"",
        "a == b, \"5\"^^xsd:integer, C++ and i++, ~5 to ~10, \
         <code>==x==</code>, $x^2^$.",
    ] {
        assert!(html.contains(part), "{part} {html}");
    }
    let mut index = String::new();
    let mut entries = tokio::fs::read_dir(&site.directory).await?;
    while let Some(entry) = entries.next_entry().await? {
        if entry.file_name().to_string_lossy().contains("search-index") {
            index.push_str(&tokio::fs::read_to_string(entry.path()).await?);
        }
    }
    for part in [
        "Water is H2O",
        "marked well",
        "Press Ctrl+C",
        "Hidden text",
        "The tide of H2O",
    ] {
        assert!(index.contains(part), "{part} {index}");
    }
    let document = publish(&pdf).await?;
    let typst = tokio::fs::read_to_string(document.typst_source()).await?;
    for part in [
        "#sub[#text(\"2\")]",
        "#super[#text(\"2\")]",
        "#highlight[",
        "#underline[",
        "#strike[",
        "#text(\":smile:\")",
        "#link(\"https://quay.example/a_b\")[",
        "#text(\"Quay\")",
        "-h-tada-new\")#label(",
        "#text(\"tide\")",
    ] {
        assert!(typst.contains(part), "{part} {typst}");
    }
    assert!(!typst.contains("😄"), "{typst}");
    Ok(())
}

#[tokio::test]
async fn a_project_and_a_page_choose_the_notations() -> Result<()> {
    let text = "Text ==a== ++b++ H~2~O :smile:\n";
    let everything = format!(
        "---\ntitle: All\ngrapharch:\n  markdown_notation: all\n---\n# \
         All\n\n{text}"
    );
    let github = format!("# GitHub\n\n{text}");
    let source = Files::of(&[
        ("README.md", "# Harbour\n\nShips.\n"),
        ("github.md", &github),
        ("all.md", &everything),
        (
            ".grapharch/grapharch.ttl",
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
             .\n<urn:example:website> a ga:Project ; ga:markdownNotation \
             \"github\" .\n",
        ),
    ])
    .await?;
    let output = tempfile::tempdir()?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().to_owned(),
        output:  Some(output.path().to_owned()),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let PublishOutcome::Published(site) = Publisher::new(dataset)
        .with_edition(Edition::Default)
        .render(&plan, &output.path().join("published"))
        .await?
    else {
        panic!("superseded")
    };
    let page = async |path: &str| {
        tokio::fs::read_to_string(site.directory.join(path)).await
    };
    let github = page("github/index.html").await?;
    assert!(
        github.contains("Text ==a== ++b++ H~2~O <span class=\"ga-emoji\""),
        "{github}"
    );
    let all = page("all/index.html").await?;
    assert!(
        all.contains("Text <mark>a</mark> <ins>b</ins> H<sub>2</sub>O <span"),
        "{all}"
    );
    Ok(())
}
