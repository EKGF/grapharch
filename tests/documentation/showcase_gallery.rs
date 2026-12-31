use {
    crate::{
        definitions,
        family_repository,
        family_showcase,
        revision_fixture,
    },
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
    std::path::Path,
};

#[tokio::test]
async fn gallery_preserves_live_showcase_artifacts_in_the_exported_graph()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    copy_tree(
        &repo.join("examples"),
        &source.path().join("examples"),
    )?;
    // Exercise an HTML-only publication alongside genuine multi-PDF examples.
    let authored = source.path().join("examples/showcase/project.ttl");
    let text = std::fs::read_to_string(&authored)?;
    assert_eq!(
        text.matches(
            "ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer>"
        )
        .count(),
        1
    );
    std::fs::write(
        &authored,
        text.replace(
            "ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer>",
            "ga:renderer <https://ekgf.org/ontology/grapharch#HtmlRenderer>",
        ),
    )?;
    let registry = source.path().join("examples/showcases.ttl");

    // The acceptance test explicitly selects a local bare repository, never the
    // network.
    let family = source.path().join("examples/ekg-ontologies");
    let repository = tempfile::tempdir()?;
    let (url, commit) = family_repository::bare_copy(
        &family.join("sources"),
        repository.path(),
    )?;
    // This old acceptance corpus predates upstream-owned publication hints.
    // Its explicit test override is distinct from the transport-only live
    // configuration.
    std::fs::write(
        family.join("showcase.ttl"),
        format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
             .\n<urn:grapharch:showcase:ekgf> a ga:Showcase ; \
             ga:definitionsPath \"project.ttl\" ; ga:showcaseProject \
             <urn:ekgf-family:project> ; ga:showcaseTargets ( \
             <urn:ekgf-family:specification> ) ; ga:gitRepository \"{url}\" ; \
             ga:gitRef \"{commit}\" .\n"
        ),
    )?;
    let ekgf_case = "urn:grapharch:showcase:ekgf";
    let text = definitions::set_property(
        &tokio::fs::read_to_string(&registry).await?,
        ekgf_case,
        "https://ekgf.org/ontology/grapharch#showcaseRunner",
        definitions::iri(
            "https://ekgf.org/ontology/grapharch#OntologyFamilyShowcaseRunner",
        )?,
    )
    .await?;
    let text = definitions::set_property(
        &text,
        ekgf_case,
        "https://ekgf.org/ontology/grapharch#previewPath",
        definitions::literal("specification/index.html"),
    )
    .await?;
    // The themes of this old corpus follow a lifecycle and do not say which
    // state they are in. Upstream has completed them.
    let text = definitions::set_property(
        &text,
        ekgf_case,
        "https://ekgf.org/ontology/grapharch#expectedDiagnostic",
        definitions::literal("shacl:SPARQLConstraintComponent"),
    )
    .await?;
    // The local corpus selects only its specification target, with no
    // separately configured PDF edition at the live production path.
    let text = definitions::remove_property(
        &text,
        ekgf_case,
        "https://ekgf.org/ontology/grapharch#pdfPath",
    )
    .await?;
    async_fs_io::write_bytes(&registry, (text).as_ref()).await?;
    // Live HTTP corpora use explicit synthetic local transports in this offline
    // gallery test; their dedicated acceptance tests exercise original sources.
    let fibo_repository = family_showcase::configure(
        &source.path().join("examples/fibo-be"),
        "urn:fibo-be:family",
        "https://spec.edmcouncil.org/fibo/ontology/BE/LegalEntities/LegalPersons/",
    ).await?;
    let dprod = revision_fixture::RevisionFixture::new(
        &source.path().join("examples/dprod"),
    )?;
    dprod.showcase(&source.path().join("examples/dprod/showcase.ttl"))?;
    let mkdocs_repository = tempfile::tempdir()?;
    let mkdocs_root = mkdocs_repository.path();
    async_fs_io::create_dir(mkdocs_root.join("docs")).await?;
    async_fs_io::write_bytes(
        mkdocs_root.join("docs/index.md"),
        ("# Independent documentation\n\nOriginal public-site fixture.\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        mkdocs_root.join("mkdocs.yml"),
        ("site_name: Independent documentation\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        mkdocs_root.join("LICENSE"),
        ("Copyright original authors. Redistribution permitted.\n").as_ref(),
    )
    .await?;
    family_repository::git(mkdocs_root, &["init", "-b", "main"])?;
    family_repository::git(mkdocs_root, &["add", "."])?;
    family_repository::git(mkdocs_root, &[
        "commit",
        "-m",
        "Independent documentation fixture",
    ])?;
    let commit = family_repository::git(mkdocs_root, &["rev-parse", "HEAD"])?;
    let url = url::Url::from_directory_path(mkdocs_root).unwrap();
    async_fs_io::write_bytes(
        source
            .path()
            .join("examples/mkdocs-bootswatch/showcase.ttl"),
        (format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
             .\n<urn:grapharch:showcase:mkdocs-bootswatch> a ga:Showcase ; \
             ga:gitRepository \"{url}\" ; ga:gitCommit \"{commit}\" ; \
             ga:mkdocsConfiguration \"mkdocs.yml\" ; ga:materializedPath \
             \"docs\", \"mkdocs.yml\", \"LICENSE\" ; ga:licensePath \
             \"LICENSE\" .\n"
        ))
        .as_ref(),
    )
    .await?;
    // Zero-configuration repository showcases read synthetic local
    // repositories with the selected paths their live configuration names.
    let dotenvage_repository = repository_showcase(
        &source.path().join("examples/dotenvage/showcase.ttl"),
        "urn:grapharch:showcase:dotenvage",
        &[
            "README.md",
            "CONTRIBUTING.md",
            "npm/README.md",
            "python/README.md",
        ],
        &["LICENSE-MIT", "LICENSE-APACHE"],
    )?;
    let versioning_repository = repository_showcase(
        &source.path().join("examples/dr-ts-versioning/showcase.ttl"),
        "urn:grapharch:showcase:dr-ts-versioning",
        &["README.md", "CHANGELOG.md", "docs/cli-usage.md"],
        &["LICENSE"],
    )?;
    let docs = source.path().join("docs");
    std::fs::create_dir(&docs)?;
    std::fs::write(
        docs.join("grapharch.ttl"),
        definitions::edit_definitions(
            include_str!("../../docs/grapharch.ttl"),
            &[
                "ontologySource",
                "navigation",
                "layout",
                "collector",
                "include",
            ],
            None,
        )
        .await?,
    )?;
    let configuration =
        tokio::fs::read_to_string(docs.join("grapharch.ttl")).await?;
    async_fs_io::write_bytes(
        docs.join("grapharch.ttl"), (format!(
            "{configuration}\n@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n@prefix dct: <http://purl.org/dc/terms/> .\n<urn:grapharch:docs:profile> ga:layout \
             \"sectioned\"; ga:navigation <urn:gallery:sections> \
             .\n<urn:gallery:sections> a ga:Navigation; dct:title \
             \"Sections\"; ga:navigationRegion \"primary\"; \
             ga:navigationEntry <urn:gallery:tab> .\n<urn:gallery:tab> a \
             ga:NavigationEntry; dct:title \"Gallery\"; ga:order 1; ga:page \
             <urn:gallery:page> .\n"
        )).as_ref())
    .await?;
    std::fs::write(
        docs.join("index.md"),
        "---\ntitle: Gallery\ngrapharch:\n  subject: urn:gallery:page\n  \
         showcase_gallery: true\n---\n# Showcase gallery\n",
    )?;
    let built = website::collect(
        &docs,
        &docs.join("grapharch.ttl"),
        "urn:grapharch:docs",
        "urn:grapharch:docs:website",
        4,
    )
    .await?;
    let mut placeholders = built
        .dataset
        .select(
            "PREFIX ga: <https://ekgf.org/ontology/grapharch#> SELECT ?asset \
             WHERE { GRAPH ?g { ?asset a ga:BinaryAsset, ga:Fragment } } \
             LIMIT 1"
                .into(),
        )
        .await?;
    assert!(
        placeholders.next().await?.is_none(),
        "binary artifacts must be explicit assets, not empty documentation \
         fragments"
    );
    let mut assets = built
        .dataset
        .select(format!(
            "PREFIX ga: <https://ekgf.org/ontology/grapharch#> SELECT ?asset \
             WHERE {{ GRAPH ?g {{ {} ga:asset ?asset }} }} LIMIT 1",
            built.plan.id
        ))
        .await?;
    assert!(
        assets.next().await?.is_some(),
        "the publication plan must explicitly select its assets"
    );
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    std::fs::remove_dir_all(source.path())?;
    std::fs::remove_dir_all(repository.path())?;
    async_fs_io::remove_dir_all(fibo_repository.path()).await?;
    dprod.close()?;
    async_fs_io::remove_dir_all(mkdocs_repository.path()).await?;
    async_fs_io::remove_dir_all(dotenvage_repository.path()).await?;
    async_fs_io::remove_dir_all(versioning_repository.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("expected gallery publication")
    };
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    if std::env::var_os("GRAPHARCH_GALLERY_PREVIEW").is_some() {
        copy_tree(
            &publication.directory,
            &repo.join("output/gallery-review"),
        )?;
    }
    let document = scraper::Html::parse_document(&html);
    let cards = scraper::Selector::parse(".showcase-card").unwrap();
    assert_eq!(document.select(&cards).count(), 13);
    assert!(!html.contains("Open HTML"));
    assert!(!html.contains("class=\"site-navigation\""));
    assert!(html.contains("gallery-home"));
    for card in document.select(&cards) {
        let primary = scraper::Selector::parse("a.showcase-primary").unwrap();
        let links = card.select(&primary).collect::<Vec<_>>();
        assert_eq!(links.len(), 1, "one named primary card link");
        assert!(!links[0].text().collect::<String>().trim().is_empty());
        assert_eq!(
            card.select(&scraper::Selector::parse("a a").unwrap())
                .count(),
            0
        );
        assert!(links[0].value().attr("href").unwrap().ends_with(".html"));
    }

    assert_eq!(
        document
            .select(
                &scraper::Selector::parse("iframe[sandbox][loading=lazy]")
                    .unwrap()
            )
            .count(),
        13
    );
    let mut detail_html = String::new();
    for link in
        document.select(&scraper::Selector::parse(".showcase-primary").unwrap())
    {
        let route = link.value().attr("href").unwrap();
        assert!(route.contains("showcase-"));
        let detail =
            tokio::fs::read_to_string(publication.directory.join(route))
                .await?;
        let parsed = scraper::Html::parse_document(&detail);
        let active = parsed
            .select(
                &scraper::Selector::parse(
                    ".primary-navigation .active-section",
                )
                .unwrap(),
            )
            .next()
            .expect("detail keeps its gallery section");
        assert_eq!(active.text().collect::<String>(), "Gallery");
        assert_eq!(
            active.value().attr("aria-current"),
            Some("location")
        );
        assert!(!detail.contains("class=\"site-navigation\""));
        assert!(!detail.contains("All showcases"));
        let trail = parsed
            .select(&scraper::Selector::parse(".breadcrumbs").unwrap())
            .next()
            .unwrap();
        assert!(trail.text().collect::<String>().starts_with("Showcase"));
        let links = parsed
            .select(
                &scraper::Selector::parse(".showcase-detail a[data-artifact]")
                    .unwrap(),
            )
            .map(|a| a.value().attr("href").unwrap())
            .collect::<Vec<_>>();
        let unique = links
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            links.len(),
            unique.len(),
            "outputs must appear exactly once"
        );
        detail_html.push_str(&detail);
    }
    assert!(!html.contains("Download KG"));
    assert!(!html.contains("All publication outputs"));
    let details = scraper::Html::parse_document(&detail_html);
    for link in details.select(
        &scraper::Selector::parse(".showcase-detail a[data-artifact]").unwrap(),
    ) {
        let path = publication
            .directory
            .join(link.value().attr("href").unwrap());
        assert!(
            path.is_file(),
            "missing artifact {}",
            path.display()
        );
        if path.extension().is_some_and(|ext| ext == "pdf") {
            assert!(std::fs::read(path)?.starts_with(b"%PDF-"));
        }
    }
    let html_only = details
        .select(
            &scraper::Selector::parse(
                "[data-showcase='urn:grapharch:showcase:authored']",
            )
            .unwrap(),
        )
        .next()
        .unwrap();
    assert_eq!(
        html_only.value().attr("data-output"),
        Some("HTML|KG")
    );
    assert!(!html_only.html().contains(".pdf"));
    for card in
        details.select(&scraper::Selector::parse(".showcase-detail").unwrap())
    {
        let outputs =
            scraper::Selector::parse(".showcase-outputs a[href$='.pdf']")
                .unwrap();
        let pdfs = card.select(&outputs).collect::<Vec<_>>();
        if pdfs.len() > 1 {
            for link in pdfs {
                assert_ne!(link.text().collect::<String>(), "PDF");
            }
        }
    }

    assert!(html.contains("id=\"showcase-search\""));
    assert!(html.contains("aria-live=\"polite\""));
    assert!(html.contains("data-gallery-filter=\"input\""));
    assert!(html.contains("data-gallery-filter=\"capability\""));
    assert!(html.contains("data-gallery-filter=\"output\""));
    assert!(html.contains("No showcases match"));
    assert!(html.contains("data-input=\"OWL|SHACL\""));
    assert!(detail_html.contains("Source and credits"));
    assert!(detail_html.contains("https://github.com/EKGF/dprod"));
    assert!(html.contains("artifacts/dprod/"));
    assert!(html.contains("DPROD: native ontology and SHACL"));
    assert!(!html.contains("artifacts/rdf11/"));
    assert!(!html.contains("W3C RDF 1.1 N-Triples"));
    assert!(html.contains("1 known issue in the source document"));
    assert!(!html.contains("expected source diagnostic"));
    Ok(())
}

fn copy_tree(source: &Path, destination: &Path) -> Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            copy_tree(
                &entry.path(),
                &destination.join(entry.file_name()),
            )?;
        } else {
            std::fs::copy(entry.path(), destination.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// Create a local Git repository holding Markdown `pages` and `licenses`, and
/// point the showcase at it with the same materialized selection.
fn repository_showcase(
    configuration: &Path,
    id: &str,
    pages: &[&str],
    licenses: &[&str],
) -> Result<tempfile::TempDir> {
    let repository = tempfile::tempdir()?;
    let root = repository.path();
    for page in pages {
        let path = root.join(page);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, format!("# {page}\n\nRepository page.\n"))?;
    }
    for license in licenses {
        std::fs::write(
            root.join(license),
            "Copyright original authors. Redistribution permitted.\n",
        )?;
    }
    family_repository::git(root, &["init", "-b", "main"])?;
    family_repository::git(root, &["add", "."])?;
    family_repository::git(root, &["commit", "-m", "Repository fixture"])?;
    let commit = family_repository::git(root, &["rev-parse", "HEAD"])?;
    let url = url::Url::from_directory_path(root).unwrap();
    let selected = pages
        .iter()
        .chain(licenses)
        .map(|path| format!("\"{path}\""))
        .collect::<Vec<_>>()
        .join(", ");
    std::fs::write(
        configuration,
        format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n<{id}> a \
             ga:Showcase ; ga:gitRepository \"{url}\" ; ga:gitCommit \
             \"{commit}\" ; ga:materializedPath {selected} ; ga:licensePath \
             {} .\n",
            licenses
                .iter()
                .map(|path| format!("\"{path}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    )?;
    Ok(repository)
}
