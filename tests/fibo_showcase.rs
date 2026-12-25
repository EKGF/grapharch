#[path = "support/showcase_rdf.rs"]
mod showcase_rdf;

use {
    anyhow::Result,
    grapharch::{app::showcases, registry::renderers::Publisher},
    grapharch_core::dataset::Dataset,
    std::path::Path,
};

const COMMIT: &str = "33a92cd34285d532c158da97bb42add089f135d3";

#[tokio::test]
async fn fibo_be_inventory_is_complete_pinned_and_does_not_collect_other_domains()
-> Result<()> {
    let documents =
        showcase_rdf::documents("examples/fibo-be/showcase.ttl").await?;
    assert_eq!(documents.len(), 48);
    let mut urls = std::collections::BTreeSet::new(); // bounded: the 48 explicitly registered source documents.
    for (url, format) in &documents {
        assert!(url.starts_with(&format!("https://raw.githubusercontent.com/edmcouncil/fibo/{COMMIT}/BE/")) && url.ends_with(".rdf"));
        assert!(urls.insert(url));
        assert_eq!(format, "application/rdf+xml");
    }
    for path in [
        "AllBE.rdf",
        "AllBE-Europe.rdf",
        "AllBE-NorthAmerica.rdf",
        "AllBE-ReferenceIndividuals.rdf",
        "Corporations/Corporations.rdf",
        "LegalEntities/LegalPersons.rdf",
        "GovernmentEntities/AsianJurisdiction/\
         EasternAsiaGovernmentEntitiesAndJurisdictions.rdf",
        "Trusts/Trusts.rdf",
    ] {
        assert!(
            urls.iter().any(|url| url.ends_with(path)),
            "missing {path}"
        );
    }
    // Every document is read from a verified copy: 48 requests per build
    // lost an ontology whenever the host refused one of them.
    let copies = showcases::verify_copied_sources(Path::new(
        "examples/fibo-be/showcase.ttl",
    ))
    .await?;
    let root = async_fs_io::canonicalize("examples/fibo-be/sources").await?;
    let copied = copies
        .iter()
        .map(|copy| {
            let relative = copy
                .strip_prefix(&root)?
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("copy path must be UTF-8"))?
                .replace('\\', "/");
            Ok(format!(
                "https://raw.githubusercontent.com/edmcouncil/fibo/{COMMIT}/BE/{relative}"
            ))
        })
        .collect::<Result<std::collections::BTreeSet<_>>>()?; // bounded: 48 copies.
    assert_eq!(
        copied.iter().collect::<std::collections::BTreeSet<_>>(),
        urls
    );
    // Not every document carries the notice the MIT license requires.
    let license = tokio::fs::read_to_string(root.join("LICENSE")).await?;
    assert!(license.contains("Enterprise Data Management Council"));
    assert!(license.contains("Permission is hereby granted"));
    let definitions =
        tokio::fs::read_to_string("examples/fibo-be/project.ttl").await?;
    assert_eq!(
        definitions.matches("gov:inFamily ex:family").count(),
        48
    );
    assert!(definitions.contains(COMMIT));
    let registry = tokio::fs::read_to_string("examples/showcases.ttl").await?;
    assert!(registry.contains("ga:source \"fibo-be/showcase.ttl\""));
    Ok(())
}

#[tokio::test]
#[ignore = "pinned FIBO BE acceptance; requires PlantUML"]
async fn fibo_be_renders_html_and_pdf_from_restored_graph() -> Result<()> {
    let started = std::time::Instant::now();
    let output = Path::new("output/fibo-be-review");
    async_fs_io::ensure_dir(output).await?;
    let config = tempfile::tempdir()?;
    for file in ["project.ttl", "showcase.ttl"] {
        async_fs_io::copy(
            Path::new("examples/fibo-be").join(file),
            config.path().join(file),
        )
        .await?;
    }
    let root = async_fs_io::canonicalize("examples/fibo-be").await?;
    for copy in
        showcases::verify_copied_sources(&root.join("showcase.ttl")).await?
    {
        let target = config.path().join(copy.strip_prefix(&root)?);
        async_fs_io::ensure_dir(target.parent().expect("a sources directory"))
            .await?;
        async_fs_io::copy(&copy, &target).await?;
    }
    let (dataset, plans) = showcases::family(
        &config.path().join("showcase.ttl"),
        Path::new("output/cache/git"),
    )
    .await?;
    assert_eq!(plans.len(), 2);
    let archive = output.join("documentation.nq");
    dataset.export(archive.clone()).await?;
    config.close()?;
    drop(dataset);
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let publications = showcases::publish(
        &Publisher::new(restored)
            .with_edition(grapharch_core::pdf_name::Edition::Default),
        &plans,
        output,
    )
    .await?;
    assert_eq!(publications.len(), 2);
    let html =
        tokio::fs::read_to_string(output.join("specification/index.html"))
            .await?;
    assert!(html.contains("48 ontologies"));
    assert!(html.contains("Business Entities"));
    assert!(
        tokio::fs::read(only_pdf(&output.join("pdf")))
            .await?
            .starts_with(b"%PDF-")
    );
    let typst = tokio::fs::read_to_string(output.join("pdf/main.typ")).await?;
    assert!(typst.contains("LegalPerson") && typst.contains("Corporation"));
    assert!(
        typst.contains("Permission is hereby granted"),
        "original MIT notice must remain"
    );
    eprintln!(
        "FIBO BE collection, restore and HTML/PDF: {:.2}s",
        started.elapsed().as_secs_f64()
    );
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
