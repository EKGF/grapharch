//! The companion PDF of a zero-configuration website: the header icon opens
//! it and a separate control downloads it; the title page carries the
//! discovered description, version and last-modified date; the contents list
//! two heading levels unless RDF asks for more; and the licence is the last
//! appendix, typeset as justified notice text rather than a code block.
#[allow(dead_code)]
#[path = "support/pdf.rs"]
mod pdf;
#[allow(dead_code, unused_imports)]
#[path = "support/pdf_pages/mod.rs"]
mod pdf_pages;
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::{Context, Result, ensure},
    grapharch::publication::{
        app::website,
        core::pdf_name::Edition,
        renderers::registry::{PublishOutcome, Publisher},
    },
    pdf::PdfFacts,
    pdf_pages::{PageText, PdfPages},
    site_fixture::{Built, build_prepared, page, prepare},
    std::{path::Path, process::Command},
};

const PDF: &str = "example-lighthouse-2.3.4.pdf";

fn git(source: &Path, args: &[&str]) -> Result<()> {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=Example",
            "-c",
            "user.email=example@example.test",
        ])
        .args(args)
        .env("GIT_COMMITTER_DATE", "2026-05-04T10:00:00Z")
        .current_dir(source)
        .status()?;
    ensure!(status.success(), "git {args:?} failed");
    Ok(())
}

/// Build the fixture as a committed repository, with an optional overlay.
async fn build(overlay: Option<&str>) -> Result<Built> {
    let (root, source) = prepare("companion-pdf")?;
    if let Some(overlay) = overlay {
        std::fs::create_dir_all(source.join(".grapharch"))?;
        std::fs::write(source.join(".grapharch/project.ttl"), overlay)?;
    }
    commit_fixture(&source)?;
    build_prepared(root, source).await
}

fn commit_fixture(source: &Path) -> Result<()> {
    git(source, &["init", "--quiet"])?;
    git(source, &["add", "."])?;
    git(source, &[
        "commit",
        "--quiet",
        "-m",
        "Light the lamp",
        "--date",
        "2026-05-04T10:00:00Z",
    ])
}

fn pages(built: &Built) -> Result<Vec<PageText>> {
    let pdf = PdfPages::read(std::fs::read(built.site().join(PDF))?)?;
    (0..pdf.len()).map(|index| pdf.text(index)).collect()
}

fn lines(page: &PageText) -> Vec<String> {
    page.lines.iter().map(|line| line.text.clone()).collect()
}

/// The text lines of the contents pages, between the title and first chapter.
fn contents(pages: &[PageText]) -> Vec<String> {
    pages
        .iter()
        .filter(|page| page.lines.iter().any(|line| line.text == "Contents"))
        .flat_map(lines)
        .collect()
}

fn entry<'a>(contents: &'a [String], title: &str) -> Option<&'a String> {
    contents.iter().find(|line| {
        line.split_whitespace()
            .skip(1)
            .take_while(|word| !word.starts_with('.'))
            .collect::<Vec<_>>()
            .join(" ") ==
            title
    })
}

#[tokio::test]
async fn decision_records_form_the_last_appendix_and_list_only_titles()
-> Result<()> {
    let (root, source) = prepare("companion-pdf")?;
    tokio::fs::create_dir_all(source.join("adrs")).await?;
    for (path, body) in [
        (
            "guide.md",
            "# User guide\n\n## Routine procedure\n\nUse the guide.\n",
        ),
        (
            "adrs/index.md",
            "# Architecture decisions\n\n## Decision introduction\n\nThe \
             decisions follow.\n",
        ),
        (
            "adrs/0001-record.md",
            "# Record a decision\n\n## Decision context\n\nDetailed decision \
             text.\n",
        ),
        (
            "adrs/0002-later.md",
            "# Finish the job\n\n## Consequences\n\nThe second decision stays \
             in the final part.\n",
        ),
    ] {
        async_fs_io::write_bytes(source.join(path), body.as_bytes()).await?;
    }
    commit_fixture(&source)?;
    let built = build_prepared(root, source).await?;
    let home = page(&built.site(), "");
    let selector = scraper::Selector::parse("a.site-pdf-download").unwrap();
    let path = home
        .select(&selector)
        .next()
        .context("missing PDF link")?
        .value()
        .attr("href")
        .context("missing PDF href")?;
    let pdf = PdfPages::read(tokio::fs::read(built.site().join(path)).await?)?;
    let pages = (0..pdf.len())
        .map(|index| pdf.text(index))
        .collect::<Result<Vec<_>>>()?;
    let listed = contents(&pages);
    let guide = entry(&listed, "User guide").context("missing guide")?;
    let licence =
        entry(&listed, "LICENSE").context("missing licence appendix")?;
    let quality = entry(&listed, "Quality issues")
        .context("missing generated quality appendix")?;
    let provenance = entry(&listed, "Document provenance")
        .context("missing generated provenance appendix")?;
    let index = entry(&listed, "Architecture decisions")
        .context("missing ADR index")?;
    let record =
        entry(&listed, "Record a decision").context("missing decision")?;
    let second_record =
        entry(&listed, "Finish the job").context("missing second decision")?;
    let position = |line| listed.iter().position(|item| item == line);
    assert!(
        position(guide) < position(licence) &&
            position(licence) < position(quality) &&
            position(quality) < position(provenance) &&
            position(provenance) < position(index) &&
            position(index) < position(record) &&
            position(record) < position(second_record),
        "{listed:?}"
    );
    // Every appendix is lettered in order, the generated ones included.
    assert!(licence.starts_with("A "), "{licence}");
    assert!(quality.starts_with("B "), "{quality}");
    assert!(provenance.starts_with("C "), "{provenance}");
    assert!(index.starts_with("D "), "{index}");
    assert!(record.starts_with("D.1 "), "{record}");
    assert!(
        second_record.starts_with("D.2 "),
        "{second_record}"
    );
    assert!(entry(&listed, "Routine procedure").is_some());
    assert!(entry(&listed, "Decision introduction").is_none());
    assert!(entry(&listed, "Decision context").is_none());
    assert!(entry(&listed, "Consequences").is_none());
    assert!(
        pdf.outline()?
            .iter()
            .any(|bookmark| bookmark.title.ends_with("Decision context"))
    );
    assert!(
        lines(pages.last().context("missing final decision page")?)
            .iter()
            .any(|line| {
                line.contains("The second decision stays in the final part.")
            })
    );
    Ok(())
}

#[tokio::test]
async fn printed_contents_only_include_shallow_rust_modules() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    tokio::fs::create_dir_all(source.join("src")).await?;
    async_fs_io::write_bytes(
        source.join("Cargo.toml"),
        b"[package]\nname = 'catalogue'\nversion = '0.1.0'\n",
    )
    .await?;
    async_fs_io::write_bytes(
        source.join("README.md"),
        b"# Catalogue Guide\n\n## Ordinary section\n\nA handbook.\n",
    )
    .await?;
    async_fs_io::write_bytes(
        source.join("src/lib.rs"),
        br#"//! Catalogue crate.
pub mod parser {
    pub mod lexer {
        /// A declaration in a deep module.
        pub struct Token;
    }
}
"#,
    )
    .await?;
    let built = build_prepared(root, source).await?;
    let pdf = PdfPages::read(
        tokio::fs::read(built.site().join("catalogue-0.1.0.pdf")).await?,
    )?;
    let pages = (0..pdf.len())
        .map(|index| pdf.text(index))
        .collect::<Result<Vec<_>>>()?;
    let listed = contents(&pages);
    for title in [
        "Ordinary section",
        "catalogue (library)",
        "catalogue::parser",
    ] {
        assert!(
            entry(&listed, title).is_some(),
            "{title}: {listed:?}"
        );
    }
    for title in [
        "catalogue::parser::lexer",
        "catalogue::parser::lexer::Token",
        "struct",
    ] {
        assert!(
            entry(&listed, title).is_none(),
            "{title}: {listed:?}"
        );
    }
    assert_eq!(
        listed
            .iter()
            .filter(|line| line.contains(" Modules "))
            .count(),
        1,
        "only the Modules index belongs in the printed contents: {listed:?}"
    );
    let bookmarks = pdf.outline()?;
    for title in [
        "catalogue::parser::lexer",
        "catalogue::parser::lexer::Token",
    ] {
        assert!(
            bookmarks
                .iter()
                .any(|bookmark| bookmark.title.ends_with(title)),
            "missing bookmark for {title}: {bookmarks:?}"
        );
    }
    assert!(
        pages
            .iter()
            .flat_map(lines)
            .any(|line| line.contains("A declaration in a deep module."))
    );
    Ok(())
}

#[tokio::test]
async fn header_icon_opens_the_pdf_and_a_separate_control_downloads_it()
-> Result<()> {
    let built = build(None).await?;
    let home = page(&built.site(), "");
    let select = |css| scraper::Selector::parse(css).unwrap();
    let opens: Vec<_> = home.select(&select("a.site-pdf-download")).collect();
    assert_eq!(opens.len(), 1);
    let open = opens[0].value();
    assert_eq!(open.attr("href"), Some(PDF));
    assert_eq!(
        open.attr("download"),
        None,
        "the icon opens the viewer"
    );
    assert_eq!(open.attr("target"), Some("_blank"));
    assert_eq!(open.attr("rel"), Some("noopener"));
    let saves: Vec<_> = home.select(&select("a.site-pdf-save")).collect();
    assert_eq!(saves.len(), 1);
    let save = saves[0].value();
    assert_eq!(save.attr("href"), Some(PDF));
    assert_eq!(save.attr("download"), Some(""));
    assert!(
        save.attr("aria-label")
            .is_some_and(|l| l.contains("Download"))
    );
    Ok(())
}

#[tokio::test]
async fn licence_is_the_last_appendix_set_as_justified_notice_text()
-> Result<()> {
    let built = build(None).await?;
    let pages = pages(&built)?;
    let contents = contents(&pages);
    let licence = entry(&contents, "LICENSE")
        .with_context(|| format!("no licence entry in {contents:#?}"))?;
    assert!(licence.starts_with("A "), "{licence}");
    let main = entry(&contents, "Keeper guide").context("guide entry")?;
    assert!(
        main.starts_with(|c: char| c.is_ascii_digit()),
        "{main}"
    );
    let position = |line: &String| contents.iter().position(|l| l == line);
    assert!(position(main) < position(licence));
    let text = pages
        .iter()
        .find(|page| {
            page.lines
                .iter()
                .any(|line| line.text.starts_with("Permission is hereby"))
        })
        .context("licence page")?;
    let body: Vec<_> = text
        .lines
        .iter()
        .skip_while(|line| !line.text.starts_with("Permission is hereby"))
        .take_while(|line| !line.text.starts_with("The above copyright"))
        .collect();
    ensure!(
        body.len() >= 3,
        "licence paragraph wraps: {body:#?}"
    );
    for line in &body {
        let font = line.font.as_ref().context("licence font")?;
        assert!(
            !font.as_str().contains("Mono"),
            "licence set in {font}"
        );
    }
    // A justified paragraph fills every line but the last to one measure;
    // glyph edges at the measure differ by under a few points.
    let right = body[0].right;
    for line in &body[..body.len() - 1] {
        assert!(
            (line.right - right).abs() < 3.0,
            "ragged licence line {line:?} in {:?}",
            body.iter().map(|line| line.right).collect::<Vec<_>>()
        );
    }
    Ok(())
}

#[tokio::test]
async fn contents_list_two_heading_levels_by_default() -> Result<()> {
    let built = build(None).await?;
    let contents = contents(&pages(&built)?);
    let guide = entry(&contents, "Keeper guide").context("guide chapter")?;
    let number = guide.split_whitespace().next().unwrap().to_owned();
    let lamp = entry(&contents, "Lamp").context("second level")?;
    assert_eq!(
        lamp.split_whitespace().next(),
        Some(&*format!("{number}.1"))
    );
    assert!(
        entry(&contents, "Lens").is_none(),
        "{contents:#?}"
    );
    assert_eq!(
        contents
            .iter()
            .filter(|line| {
                entry(std::slice::from_ref(line), "Keeper guide").is_some()
            })
            .count(),
        1,
        "the page title is the chapter heading only: {contents:#?}"
    );
    Ok(())
}

#[tokio::test]
async fn overlay_toc_depth_lists_deeper_headings() -> Result<()> {
    let built = build(Some(
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n@prefix xsd: \
         <http://www.w3.org/2001/XMLSchema#> .\n<urn:example:overlay> a \
         ga:SiteOverlay ; ga:tocDepth \"3\"^^xsd:integer .\n",
    ))
    .await?;
    let contents = contents(&pages(&built)?);
    let lens = entry(&contents, "Lens").context("third level")?;
    assert!(lens.split_whitespace().next().unwrap().ends_with(".1.1"));
    assert!(
        entry(&contents, "Prisms").is_none(),
        "{contents:#?}"
    );
    Ok(())
}

#[tokio::test]
async fn title_page_shows_description_version_and_last_modified_date()
-> Result<()> {
    let built = build(None).await?;
    let pages = pages(&built)?;
    let title = lines(&pages[0]).join("\n");
    assert!(
        title.contains("Beacons that keep ships off the rocks"),
        "{title}"
    );
    assert!(title.contains("Version 2.3.4"), "{title}");
    assert!(
        title.contains("Last modified 4 May 2026"),
        "{title}"
    );
    Ok(())
}

#[tokio::test]
async fn an_overlay_tagline_then_description_outranks_the_manifest()
-> Result<()> {
    for (statement, expected) in [
        (
            "ga:tagline \"Lights for every harbour\" ; dct:description \
             \"Ignored\"",
            "Lights for every harbour",
        ),
        (
            "dct:description \"Lights described by the overlay\"",
            "Lights described by the overlay",
        ),
    ] {
        let built = build(Some(&format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n@prefix \
             dct: <http://purl.org/dc/terms/> .\n<urn:example:overlay> a \
             ga:SiteOverlay ; {statement} .\n"
        )))
        .await?;
        let title = lines(&pages(&built)?[0]).join("\n");
        assert!(title.contains(expected), "{title}");
        assert!(!title.contains("Beacons that keep"), "{title}");
    }
    Ok(())
}

#[tokio::test]
async fn configured_website_pdf_uses_target_or_project_title() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let source = fixture.path();
    async_fs_io::write_bytes(
        source.join("index.md"),
        b"# Welcome\n\nThe project documentation.\n",
    )
    .await?;
    let project = "urn:test:companion";
    let target = "urn:test:companion:site";
    let definitions =
        oxrdfio::RdfParser::from_format(oxrdfio::RdfFormat::Turtle)
            .for_slice(include_bytes!("../docs/grapharch.ttl"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
    let grapharch_title = definitions
        .into_iter()
        .find(|quad| {
            matches!(
                quad.subject.as_ref(),
                oxrdf::NamedOrBlankNodeRef::NamedNode(subject)
                    if subject.as_str() == "urn:grapharch:docs:website"
            ) && quad.predicate.as_str() == "http://purl.org/dc/terms/title"
        })
        .context("the published GraphArch website must declare a title")?;
    let grapharch_property = format!(" ; dct:title {}", grapharch_title.object);
    for (name, title, property) in [
        ("default", "Project title", ""),
        (
            "explicit",
            "Explicit PDF title",
            " ; dct:title \"Explicit PDF title\"",
        ),
        (
            "grapharch",
            "GraphArch",
            grapharch_property.as_str(),
        ),
    ] {
        let defs = source.join("project.ttl");
        let data = format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> .
             @prefix \
             dct: <http://purl.org/dc/terms/> .
             <{project}> a ga:Project ; dct:title \"Project title\" ;
                 ga:target <{target}> .
             <{target}> a ga:Target ; ga:scope <urn:test:scope> ;
                 ga:profile <urn:test:profile> ; ga:renderer \
             ga:WebsiteRenderer ;
                 ga:destination \"site\"{property} .
             <urn:test:scope> a ga:Scope .
             <urn:test:profile> a ga:Profile ."
        );
        async_fs_io::write_bytes(&defs, data.as_bytes()).await?;
        let built = website::collect(source, &defs, project, target, 2).await?;
        let output = tempfile::tempdir()?;
        let PublishOutcome::Published(result) = Publisher::new(built.dataset)
            .with_edition(Edition::Default)
            .render(&built.plan, output.path())
            .await?
        else {
            anyhow::bail!("configured website did not publish");
        };
        let name_in_manifest =
            result.manifest.pdf.as_ref().context("no companion PDF")?;
        let bytes =
            tokio::fs::read(result.directory.join(name_in_manifest)).await?;
        let metadata = PdfFacts::read(bytes.clone())?;
        assert_eq!(metadata.title.as_deref(), Some(title), "{name}");
        let pdf = PdfPages::read(bytes)?;
        let first = pdf.text(0)?;
        let cover = lines(&first);
        assert!(
            cover.iter().any(|line| line == title),
            "{name}: {cover:?}"
        );
        assert!(
            !cover.iter().any(|line| line == target),
            "{name}: {cover:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn companion_pdf_groups_terms_below_the_configured_chapter() -> Result<()>
{
    let input = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    tokio::fs::create_dir(input.path().join("glos")).await?;
    for (path, content) in [
        (
            "glos/index.md",
            "---\ntitle: Glossary\n---\n# Glossary\n\n[API](api.md)\n",
        ),
        (
            "glos/api.md",
            "---\ntitle: API\n---\n# API\n\nAn interface between \
             applications.\n",
        ),
        (
            "index.md",
            "---\ntitle: Guide\n---\n# Guide\n\nUse the guide.\n",
        ),
    ] {
        async_fs_io::write_bytes(input.path().join(path), content.as_bytes())
            .await?;
    }
    let definitions = input.path().join("project.ttl");
    async_fs_io::write_bytes(
        &definitions,
        br#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:p> a ga:Project; dct:title "Catalog"; ga:target <urn:t> .
<urn:t> a ga:Target; ga:scope <urn:s>; ga:profile <urn:profile>;
    ga:renderer ga:WebsiteRenderer; ga:tocDepth 1;
    ga:pdfChapterPath "glos/index.md"; ga:destination "site" .
<urn:s> a ga:Scope .
<urn:profile> a ga:Profile .
"#
        .as_ref(),
    )
    .await?;
    let built =
        website::collect(input.path(), &definitions, "urn:p", "urn:t", 2)
            .await?;
    let PublishOutcome::Published(result) = Publisher::new(built.dataset)
        .with_edition(Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        anyhow::bail!("catalog did not publish");
    };
    assert!(result.directory.join("glos/api/index.html").is_file());
    let home = page(&result.directory, "glos");
    let selector = scraper::Selector::parse("a[href$='api/']").unwrap();
    assert!(home.select(&selector).next().is_some());
    let selector = scraper::Selector::parse("a.site-pdf-download").unwrap();
    let path = page(&result.directory, "")
        .select(&selector)
        .next()
        .context("missing PDF link")?
        .value()
        .attr("href")
        .context("missing PDF href")?
        .to_owned();
    let pdf =
        PdfPages::read(tokio::fs::read(result.directory.join(path)).await?)?;
    let pages = (0..pdf.len())
        .map(|index| pdf.text(index))
        .collect::<Result<Vec<_>>>()?;
    let listed = contents(&pages);
    assert!(entry(&listed, "Glossary").is_some());
    assert!(entry(&listed, "API").is_none());
    assert!(pages.iter().any(|page| {
        let body = lines(page).join("\n");
        body.contains("Glossary") &&
            body.contains("An interface between applications.")
    }));
    Ok(())
}
