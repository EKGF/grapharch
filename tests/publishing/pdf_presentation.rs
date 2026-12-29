use {
    crate::definitions,
    anyhow::Result,
    grapharch::{
        app::showcases,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
};

#[tokio::test]
async fn overview_pdf_uses_editorial_presentation_from_its_pinned_profile()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    let fixture = definitions::set_property(
        include_str!("../../examples/showcase/project.ttl"),
        "urn:showcase:spec-profile",
        "https://ekgf.org/ontology/grapharch#theme",
        definitions::iri("https://ekgf.org/ontology/grapharch#OverviewTheme")?,
    )
    .await?;
    let fixture = definitions::set_property(
        &fixture,
        "urn:showcase:spec-profile",
        "https://ekgf.org/ontology/grapharch#showProvenance",
        oxrdf::Literal::from(false).into(),
    )
    .await?;
    async_fs_io::write_bytes(&path, (fixture).as_ref()).await?;
    let (dataset, plans) = showcases::authored(&path).await?;
    let archive = source.path().join("source.nq");
    dataset.export(archive.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    source.close()?;
    let out = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plans[2], out.path())
        .await?
    else {
        panic!("publication required")
    };
    let typst = tokio::fs::read_to_string(publication.typst_source()).await?;
    assert!(!typst.contains("Document provenance"));
    assert!(!typst.contains("Recent committers"));
    assert!(typst.contains(
        "// Theme: https://ekgf.org/ontology/grapharch#OverviewTheme"
    ));
    assert!(typst.contains("  number_headings: false,"));
    assert!(typst.contains("A practical introduction"));
    assert!(
        tokio::fs::read(publication.pdf().expect("published PDF edition"))
            .await?
            .starts_with(b"%PDF-")
    );
    Ok(())
}

#[tokio::test]
async fn reader_pdf_style_is_selected_from_the_pinned_profile() -> Result<()> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    let fixture = definitions::set_property(
        include_str!("../../examples/showcase/project.ttl"),
        "urn:showcase:pdf",
        "https://ekgf.org/ontology/grapharch#profile",
        definitions::iri("urn:showcase:reader-profile")?,
    )
    .await?;
    let fixture = fixture.replace("Literal brackets such as", r"## Coverage\n\n| Term | Count |\n| --- | ---: |\n| Document | 28 |\n\n> [!WARNING]\n> Review annotations must stay together.\n\nLiteral brackets such as");
    let shape_label = "ex-shapes:RejectMixedLifecycleStatusOnOfferShape";
    let fixture = fixture.replace("Literal brackets such as", &format!(r"| Path | Constraints | Shape |\n| --- | --- | --- |\n| status | maxCount: 0 | [{shape_label}](https://example.org/shapes/reject) |\n\nLiteral brackets such as"));
    let long_iri = format!(
        "https://example.org/{}",
        "longidentifier".repeat(30)
    );
    let fixture = fixture.replace(
        "Literal brackets such as",
        &format!(r"```text\n{long_iri}\n```\n\nLiteral brackets such as"),
    );
    std::fs::write(&path, fixture)?;
    let (dataset, plans) = showcases::authored(&path).await?;
    let archive = source.path().join("documentation.nq");
    dataset.export(archive.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    std::fs::remove_file(path)?;
    let plan = &plans[2];
    let out = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(plan, out.path())
        .await?
    else {
        panic!("publication required")
    };
    let typst = std::fs::read_to_string(publication.typst_source())?;
    assert!(
        typst.contains("#ga-wrap("),
        "Long table identifiers require legal line-break opportunities"
    );
    assert!(
        typst
            .replace("\", \"", "")
            .contains(&format!("#ga-wrap(\"{shape_label}\")")),
        "break opportunities must preserve the complete identifier"
    );
    assert!(typst.contains("#link(\"https://example.org/shapes/reject\")"));
    assert!(
        typst.contains(
            "// Theme: https://ekgf.org/ontology/grapharch#ReaderTheme"
        ),
        "reader typography must be selected from its pinned publication \
         profile"
    );
    assert!(typst.contains("#let ga-accent = rgb(\"#116659\")"));
    assert!(typst.contains("Document provenance"));
    assert!(typst.contains("Liberation Sans"));
    assert!(
        typst.contains("#par[#text("),
        "Markdown prose must be real paragraphs so paragraph spacing applies"
    );
    assert!(
        typst.contains("  leading: 0.7em,") &&
            typst.contains("  paragraph_spacing: 1.3em,"),
        "paragraph gaps must exceed line leading"
    );
    assert!(
        typst.contains("body-indent: 0.5em, spacing: 1em"),
        "list items need distinct breathing room"
    );
    assert!(
        !typst.contains("#block(breakable: true)[#text("),
        "inline-only blocks bypass paragraph spacing"
    );

    assert!(
        typst.contains("  justify: true,") &&
            typst.contains("#set par(justify: T.justify, leading:"),
        "body paragraphs must align to both margins"
    );
    assert!(
        typst.contains("#pagebreak(weak: true)\n#[\n#ga-section(1)["),
        "numbered chapter headings start a fresh page without blank duplicates"
    );
    assert!(typst.contains("#show heading: set par(justify: false)"));
    assert!(
        typst.contains("#set par(justify: false, leading: 0.55em"),
        "tables must retain compact, unjustified cells"
    );
    assert!(typst.contains("#let ga-code(runs) = block("));
    assert!(typst.contains("let capacity = calc.max(1"));
    assert!(
        typst.contains(&long_iri),
        "code source must stay complete"
    );
    assert!(typst.contains("header: context"));
    assert!(typst.contains("footer: context"));
    assert!(typst.contains("Documentation vocabulary"));
    assert!(
        typst.contains("#ga-table(columns: (1fr, auto), align: (left, right),"),
        "numeric Markdown column alignment must survive into the PDF"
    );
    assert!(
        typst.contains("#ga-callout(\"Warning\", kind: \"warning\")["),
        "callout titles must use the themed, keep-with-body component"
    );
    assert!(
        std::fs::read(publication.pdf().expect("published PDF edition"))?
            .starts_with(b"%PDF-")
    );
    Ok(())
}

#[tokio::test]
async fn paired_specification_pdf_uses_the_authority_theme() -> Result<()> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    std::fs::write(
        &path,
        include_str!("../../examples/specification/project.ttl"),
    )?;
    let (dataset, plans) = showcases::specification(&path).await?;
    std::fs::remove_file(path)?;
    let out = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plans[0], out.path())
        .await?
    else {
        panic!("publication required")
    };
    let typst = std::fs::read_to_string(publication.typst_source())?;
    assert!(typst.contains(
        "// Theme: https://ekgf.org/ontology/grapharch#SpecificationTheme"
    ));
    assert!(typst.contains("#let ga-accent = rgb(\"#2b5f9f\")"));
    assert!(
        typst.contains("#let ga-ribbon = \"EKGF Editor's Draft\""),
        "the PDF ribbon must use the pinned authority short name and \
         publication status"
    );
    assert!(typst.contains("rotate(-90deg, reflow: true)"));
    assert!(
        typst.contains("#rect(width: 16mm, height: 1.5mm, fill: ga-accent")
    );
    assert!(
        typst.contains("#ga-section(1)["),
        "component boundaries must carry heading space outside their fragment \
         blocks"
    );
    let footer = typst
        .split("footer: context {")
        .nth(1)
        .expect("running footer")
        .split("  })")
        .next()
        .expect("footer body");
    assert!(
        !footer.contains("ga-publisher"),
        "authority belongs in the header, not twice on each page"
    );
    assert!(typst.contains("Editor's Draft"));
    assert!(typst.contains("Publication requirements"));
    let metadata =
        std::fs::read(publication.pdf().expect("published PDF edition"))?;
    assert!(metadata.starts_with(b"%PDF-"));
    Ok(())
}

#[tokio::test]
async fn unsupported_pdf_style_is_rejected() -> Result<()> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    std::fs::write(
        &path,
        definitions::set_property(
            include_str!("../../examples/showcase/project.ttl"),
            "urn:showcase:spec-profile",
            "https://ekgf.org/ontology/grapharch#theme",
            definitions::iri("urn:example:undeclared-theme")?,
        )
        .await?,
    )?;
    let (dataset, plans) = showcases::authored(&path).await?;
    let plan = &plans[2];
    let out = tempfile::tempdir()?;
    let error = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(plan, out.path())
        .await
        .err()
        .expect("unknown PDF styles must fail");
    assert!(format!("{error:#}").contains("is not a declared ga:Theme"));
    assert!(
        !out.path().join("review").exists(),
        "a rejected theme publishes no PDF"
    );
    Ok(())
}

#[tokio::test]
async fn malformed_pdf_publisher_is_rejected() -> Result<()> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    let original = include_str!("../../examples/showcase/project.ttl");
    let fixture = definitions::set_property(
        original,
        "urn:showcase:pdf",
        "https://ekgf.org/ontology/grapharch#publisher",
        definitions::literal("invalid publisher"),
    )
    .await?;
    std::fs::write(&path, fixture)?;
    let (dataset, plans) = showcases::authored(&path).await?;
    let out = tempfile::tempdir()?;
    let result = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plans[2], out.path())
        .await;
    let error = result.err().expect("publisher literals must fail");
    assert!(format!("{error:#}").contains(
        "which is not an identifier. Write an identifier without quotes, for \
         example `ga:publisher"
    ));
    Ok(())
}

#[tokio::test]
async fn long_authority_and_status_fit_the_pdf_ribbon() -> Result<()> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    let authority =
        "International Council for Open Standards and Interoperability";
    let status =
        "Public review documentation preview for implementing organizations";
    let fixture = definitions::set_property(
        include_str!("../../examples/specification/project.ttl"),
        "urn:uuid:6c1408aa-039c-42f9-8dee-9c3f0009d61a",
        "https://ekgf.org/ontology/grapharch#shortName",
        definitions::literal(authority),
    )
    .await?;
    let fixture = definitions::set_property(
        &fixture,
        "urn:specification:target",
        "https://ekgf.org/ontology/grapharch#publicationStatus",
        definitions::literal(status),
    )
    .await?;
    std::fs::write(&path, fixture)?;
    let (dataset, plans) = showcases::specification(&path).await?;
    std::fs::remove_file(path)?;
    let out = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plans[0], out.path())
        .await?
    else {
        panic!("publication required")
    };
    let typst = std::fs::read_to_string(publication.typst_source())?;
    assert!(typst.contains(&format!(
        "#let ga-ribbon = \"{authority} {status}\""
    )));
    assert!(
        typst.contains("(ribbon-height - 2 * ribbon-padding) / ribbon-measure"),
        "ribbon text must fit its available measure without truncating \
         metadata"
    );
    assert!(
        std::fs::read(publication.pdf().expect("published PDF edition"))?
            .starts_with(b"%PDF-")
    );
    Ok(())
}

#[tokio::test]
async fn independent_standards_pdf_preserves_publication_metadata() -> Result<()>
{
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    let fixture = definitions::set_property(
        include_str!("../../examples/specification/project.ttl"),
        "urn:specification:target",
        "https://ekgf.org/ontology/grapharch#renderer",
        definitions::iri("https://ekgf.org/ontology/grapharch#TypstRenderer")?,
    )
    .await?;
    let fixture =
        format!("{fixture}\nex:profile ga:theme ga:SpecificationTheme .\n");
    std::fs::write(&path, fixture)?;
    let (dataset, plans) = showcases::specification(&path).await?;
    std::fs::remove_file(path)?;
    let out = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plans[0], out.path())
        .await?
    else {
        panic!("publication required")
    };
    let typst = std::fs::read_to_string(publication.typst_source())?;
    assert!(
        typst.contains("Alex Example"),
        "standalone standards PDF must retain its editor"
    );
    assert!(
        typst.contains("https://example.org/spec/2026-10-24/"),
        "standalone standards PDF must retain its version URL"
    );
    Ok(())
}

#[tokio::test]
async fn publisher_preface_is_unnumbered_in_specification_and_pdf() -> Result<()>
{
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    std::fs::write(
        &path,
        format!(
            "{}\nex:intro ga:sectionKind \"preface\" .\n",
            include_str!("../../examples/specification/project.ttl")
        ),
    )?;
    let (dataset, plans) = showcases::specification(&path).await?;
    std::fs::remove_file(path)?;
    let out = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plans[0], out.path())
        .await?
    else {
        panic!("publication required")
    };
    let typst = std::fs::read_to_string(publication.typst_source())?;
    assert!(typst.contains(
        "#heading(level: 1, numbering: none)[#text(\"Introduction\")]"
    ));
    assert!(
        typst.contains(
            "#[\n#set heading(numbering: \
             none)\n#ga-section(1)[#heading(level: 1, numbering: \
             none)[#text(\"Introduction\")]"
        ),
        "preface subheadings need scoped unnumbered typography"
    );
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    let html = scraper::Html::parse_document(&html);
    let headings = scraper::Selector::parse("main h2").unwrap();
    let heading = html
        .select(&headings)
        .find(|e| e.text().collect::<String>().contains("Introduction"))
        .expect("preface heading");
    assert!(!heading.text().collect::<String>().contains("1."));
    Ok(())
}

/// The one PDF edition published in `directory`.
#[allow(dead_code)]
fn only_pdf(directory: &std::path::Path) -> std::path::PathBuf {
    let mut pdfs = std::fs::read_dir(directory)
        .expect("PDF directory")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pdf"))
        .collect::<Vec<_>>();
    assert_eq!(
        pdfs.len(),
        1,
        "one PDF edition in {}",
        directory.display()
    );
    pdfs.remove(0)
}
