//! What a build does beyond the limits of a whole publication, with limits
//! low enough to reach with a few pages.
use {
    crate::{
        app::{
            quick_build::{BuildOptions, BuildRequest},
            website,
        },
        registry::renderers::Publisher,
    },
    anyhow::Result,
    grapharch_core::{
        build_policy::BuildPolicy,
        diagnostics::Severity,
        pdf_name::Edition,
        publication_capacity::PublicationCapacity,
        writer::GraphWriter,
    },
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
    std::path::Path,
};

const STRICT: BuildPolicy = BuildPolicy::Strict { threshold: Severity::Error };

/// A website of a home page and `files` files with 20 berths each.
struct Site {
    root:   tempfile::TempDir,
    result: Result<()>,
}

impl Site {
    async fn build(
        files: usize,
        capacity: PublicationCapacity,
        policy: BuildPolicy,
        pdf: bool,
    ) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        async_fs_io::ensure_dir(&source).await?;
        async_fs_io::write_bytes(
            source.join("index.md"),
            b"# Home\n\nThe berths follow.\n",
        )
        .await?;
        for file in 0..files {
            let mut turtle = String::from(
                "@prefix ex: <https://example.org/v#> .\n@prefix rdfs: \
                 <http://www.w3.org/2000/01/rdf-schema#> .\n",
            );
            for berth in 0..20 {
                turtle.push_str(&format!(
                    "ex:b{file}-{berth} a ex:Berth ; rdfs:label \"Berth \
                     {file}-{berth}\" ; rdfs:comment \"A quiet berth.\" ; \
                     ex:next ex:b0-{berth}, ex:b{}-{berth} .\n",
                    files - 1
                ));
            }
            async_fs_io::write_bytes(
                source.join(format!("berths-{file}.ttl")),
                turtle.as_bytes(),
            )
            .await?;
        }
        if !pdf {
            async_fs_io::ensure_dir(source.join(".grapharch")).await?;
            async_fs_io::write_bytes(
                source.join(".grapharch/project.ttl"),
                b"@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n\
                  <urn:example:overlay> a ga:SiteOverlay ; \
                  ga:disableRenderer ga:TypstRenderer .\n",
            )
            .await?;
        }
        let request = BuildRequest {
            source,
            output: Some(root.path().join("output")),
            options: BuildOptions { capacity, ..BuildOptions::offline() },
        };
        let result = Box::pin(request.build(policy)).await;
        Ok(Self { root, result })
    }

    async fn page(&self, route: &str) -> Result<String> {
        read(&self.root.path().join("output/site").join(route)).await
    }

    /// How many issues of `code` the quality report lists.
    async fn issues(&self, code: &str) -> Result<usize> {
        let report = self.page("quality-issues.html").await?;
        Ok(
            report.split_once(&format!("id=\"quality-{code}\"")).map_or(
                0,
                |(_, group)| {
                    let group = group.split("</section>").next().unwrap();
                    group.matches("<li class=\"quality-issue ").count()
                },
            ),
        )
    }
}

async fn read(path: &Path) -> Result<String> {
    Ok(String::from_utf8(
        async_fs_io::read_bounded(path, 16 * 1024 * 1024).await?,
    )?)
}

/// `capacity` reports `code` in `count` issues, publishes the website, and
/// fails a strict build.
async fn reports(
    capacity: PublicationCapacity,
    code: &str,
    count: usize,
    pdf: bool,
) -> Result<Site> {
    let strict = Site::build(3, capacity, STRICT, pdf).await?;
    assert!(
        strict.result.is_err(),
        "{code} fails a strict build"
    );
    assert_eq!(strict.issues(code).await?, count, "{code}");
    let site = Site::build(3, capacity, BuildPolicy::Lenient, pdf).await?;
    assert!(site.result.is_ok(), "{:?}", site.result);
    assert_eq!(site.issues(code).await?, count, "{code}");
    assert!(
        site.page("index.html")
            .await?
            .contains("The berths follow.")
    );
    Ok(site)
}

#[tokio::test]
async fn a_site_beyond_its_entries_keeps_every_page_and_counts() -> Result<()> {
    // The website has pages and headings of its own beside the subjects.
    let capacity =
        PublicationCapacity { entries: 45, ..PublicationCapacity::default() };
    let site = reports(capacity, "rdf-pages-too-large", 2, false).await?;
    let first = site.page("data/datasets/berths-0.ttl/index.html").await?;
    assert!(first.contains("Berth 0-19") && !first.contains("not shown"));
    let last = site.page("data/datasets/berths-2.ttl/index.html").await?;
    assert!(last.contains("20 subjects are not shown"));
    // Links to an omitted subject lead to the count.
    assert!(first.contains("berths-2.ttl/#20-subjects-are-not-shown"));
    Ok(())
}

#[tokio::test]
async fn a_site_beyond_its_text_counts_what_it_leaves_out() -> Result<()> {
    let whole =
        Site::build(3, PublicationCapacity::default(), STRICT, false).await?;
    assert!(whole.result.is_ok(), "{:?}", whole.result);
    let capacity = PublicationCapacity {
        content_bytes: 16 * 1024,
        ..PublicationCapacity::default()
    };
    let site = reports(capacity, "rdf-pages-too-large", 2, false).await;
    // Whatever the split between pages, the last one gives room first.
    let last = site?.page("data/datasets/berths-2.ttl/index.html").await?;
    assert!(last.contains("not shown"));
    Ok(())
}

#[tokio::test]
async fn subjects_beyond_the_link_index_are_reported() -> Result<()> {
    let capacity =
        PublicationCapacity { links: 45, ..PublicationCapacity::default() };
    let site = reports(capacity, "rdf-subjects-not-linked", 1, false).await?;
    let report = site.page("quality-issues.html").await?;
    assert!(report.contains("not to the other 15"));
    Ok(())
}

#[tokio::test]
async fn a_full_search_index_is_in_the_report() -> Result<()> {
    let capacity = PublicationCapacity {
        search_bytes: 8 * 1024,
        ..PublicationCapacity::default()
    };
    let site = reports(capacity, "search-text-over-budget", 1, false).await?;
    let index = site.page("search-index.json").await?;
    assert!(index.len() <= 8 * 1024);
    assert!(index.contains("berths-2.ttl"));
    Ok(())
}

#[tokio::test]
async fn pages_beyond_the_search_index_are_reported() -> Result<()> {
    let capacity = PublicationCapacity {
        search_pages: 2,
        ..PublicationCapacity::default()
    };
    let site = reports(capacity, "search-pages-over-budget", 1, false).await?;
    let index = site.page("search-index.json").await?;
    assert_eq!(index.matches("\"title\":").count(), 2, "{index}");
    Ok(())
}

/// Links that find no room are decided when their page is rendered: they
/// work, and a broken one is reported.
#[tokio::test]
async fn references_beyond_the_record_stop_nothing() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    async_fs_io::ensure_dir(&source).await?;
    for (name, text) in [
        (
            "index.md",
            "# Home\n\n[One](one.md) [Two](two.md) [Gone](gone.md)\n",
        ),
        (
            "one.md",
            "# One\n\n[Home](index.md) [Two](two.md) [Lost](lost.md)\n",
        ),
        (
            "two.md",
            "# Two\n\n[Home](index.md) [One](one.md)\n",
        ),
    ] {
        async_fs_io::write_bytes(source.join(name), text.as_bytes()).await?;
    }
    let request = BuildRequest {
        source,
        output: Some(root.path().join("output")),
        options: BuildOptions {
            capacity: PublicationCapacity {
                references: 1,
                ..PublicationCapacity::default()
            },
            ..BuildOptions::offline()
        },
    };
    let result = Box::pin(request.build(BuildPolicy::Lenient)).await;
    let site = Site { root, result };
    if let Err(error) = &site.result {
        anyhow::bail!("{error:#}");
    }
    let home = site.page("index.html").await?;
    for link in ["href=\"one/\"", "href=\"two/\""] {
        assert!(home.contains(link), "{link} is not in {home}");
    }
    let report = site.page("quality-issues.html").await?;
    for lost in ["gone.md", "lost.md"] {
        assert!(report.contains(lost), "{lost} is not reported");
    }
    Ok(())
}

/// The titles in the search index of a use case with four things around it,
/// when the index holds at most `pages` pages.
async fn found(pages: usize) -> Result<Vec<String>> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    async_fs_io::ensure_dir(&source).await?;
    async_fs_io::write_bytes(
        source.join("berths.ttl"),
        b"@prefix uc: <https://ekgf.org/ontology/use-case#> .
@prefix story: <https://ekgf.org/ontology/story#> .
@prefix persona: <https://ekgf.org/ontology/persona#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix h: <https://harbour.example/id/> .
h:berths a uc:UseCase ; rdfs:label \"Berths\" .
h:master a persona:Persona ; rdfs:label \"Harbour master\" .
h:find a story:Story ; rdfs:label \"Find a berth\" ;
  story:partOfUseCase h:berths ; story:playedBy h:master .
",
    )
    .await?;
    let request = BuildRequest {
        source,
        output: Some(root.path().join("output")),
        options: BuildOptions {
            capacity: PublicationCapacity {
                search_pages: pages,
                ..PublicationCapacity::default()
            },
            ..BuildOptions::offline()
        },
    };
    Box::pin(request.build(BuildPolicy::Lenient)).await?;
    let index =
        read(&root.path().join("output/site/search-index.json")).await?;
    Ok(index
        .split("\"title\":\"")
        .skip(1)
        .filter_map(|entry| entry.split('"').next())
        .map(str::to_owned)
        .collect())
}

#[tokio::test]
async fn search_leaves_out_the_pages_of_sections_first() -> Result<()> {
    let is_part = |title: &&String| title.contains(" \u{b7} ");
    let all = found(10_000).await?;
    let parts = all.iter().filter(is_part).count();
    assert!(parts > 3, "{all:?}");
    // With room for all but the sections, only they are missing.
    let kept = found(all.len() - parts).await?;
    let things: Vec<&String> =
        all.iter().filter(|title| !is_part(title)).collect();
    assert_eq!(kept.iter().collect::<Vec<_>>(), things);
    for thing in ["Berths", "Harbour master", "Find a berth"] {
        assert!(
            kept.iter().any(|title| title == thing),
            "{kept:?}"
        );
    }
    // With room for one section more, one is found.
    let kept = found(all.len() - parts + 1).await?;
    assert_eq!(kept.iter().filter(is_part).count(), 1, "{kept:?}");
    Ok(())
}

#[tokio::test]
async fn a_pdf_beyond_its_limits_is_left_out() -> Result<()> {
    for capacity in [
        PublicationCapacity {
            pdf_bytes: 1024,
            ..PublicationCapacity::default()
        },
        PublicationCapacity {
            typst_bytes: 1024,
            ..PublicationCapacity::default()
        },
    ] {
        let site = reports(capacity, "pdf-too-large", 1, true).await?;
        assert!(!site.page("index.html").await?.contains(".pdf\""));
    }
    let site = Site::build(
        3,
        PublicationCapacity::default(),
        BuildPolicy::Lenient,
        true,
    )
    .await?;
    assert!(site.page("index.html").await?.contains(".pdf\""));
    assert_eq!(site.issues("pdf-too-large").await.unwrap_or(0), 0);
    Ok(())
}

#[tokio::test]
async fn a_fail_fast_build_stops_at_a_pdf_that_is_too_large() -> Result<()> {
    let capacity = PublicationCapacity {
        pdf_bytes: 1024,
        ..PublicationCapacity::default()
    };
    let site = Site::build(1, capacity, BuildPolicy::FailFast, true).await?;
    let error = site.result.expect_err("fail-fast stops");
    assert!(format!("{error:#}").contains("pdf-too-large"));
    Ok(())
}

const PDF_TARGET: &str = r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix gov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<urn:p> a ga:Project ; ga:target <urn:t>, <urn:pdf> .
<urn:t> a ga:Target ; ga:scope <urn:s> ; ga:profile <urn:f> ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "site" .
<urn:s> a ga:Scope . <urn:f> a ga:Profile .
<urn:authority> a gov:Authority ; rdfs:label "Example authority"@en ;
    ga:slug "example" .
<urn:pdf> a ga:Target ; ga:scope <urn:ps> ; ga:profile <urn:pf> ;
    ga:renderer ga:TypstRenderer ; ga:documentType ga:SpecificationDocument ;
    ga:slug "berths" ; ga:publisher <urn:authority> ; ga:destination "pdf" .
<urn:ps> a ga:Scope ; ga:include <urn:berths> .
<urn:pf> a ga:Profile ; ga:placement <urn:placement> .
<urn:placement> a ga:Placement ; ga:component <urn:component> ; ga:order 1 .
<urn:component> a ga:Component ; ga:fragment <urn:berths> .
"#;

#[tokio::test]
async fn a_target_that_is_only_a_pdf_fails_with_what_to_do() -> Result<()> {
    let root = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        root.path().join("index.md"),
        b"---\ngrapharch:\n  fragment: urn:berths\n---\n# Berths\n\nQuiet.\n",
    )
    .await?;
    let config = root.path().join("project.ttl");
    async_fs_io::write_bytes(&config, PDF_TARGET.as_bytes()).await?;
    let built =
        website::collect(root.path(), &config, "urn:p", "urn:t", 2).await?;
    let (writer, worker) =
        GraphWriter::spawn(built.dataset.clone(), 4, 1024 * 1024)?;
    let revision = Assembler::new(built.dataset.clone())
        .assemble("urn:p")
        .await?;
    let plan = TargetPlanner::new(built.dataset.clone(), revision)
        .resolve("urn:p", &NamedNode::new("urn:pdf")?, &writer)
        .await?;
    drop(writer);
    worker.await??;
    let output = tempfile::tempdir()?;
    let error = Publisher::new(built.dataset)
        .with_edition(Edition::Default)
        .with_capacity(PublicationCapacity {
            pdf_bytes: 1024,
            ..PublicationCapacity::default()
        })
        .render(&plan, output.path())
        .await
        .err()
        .expect("nothing is left to publish");
    let error = format!("{error:#}");
    for part in [
        "urn:pdf publishes only ",
        "the PDF exceeds",
        "select a smaller scope",
    ] {
        assert!(error.contains(part), "{error}");
    }
    Ok(())
}
