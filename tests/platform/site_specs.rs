//! The Spec chapter: a zero-configuration build reads publication
//! definitions found by content, renders their specifications from the
//! current sources in their own layout, and lists them in a Spec chapter
//! that skips any level with a single choice.
use {
    crate::{output_plan, site_fixture},
    anyhow::Result,
    output_plan::planned,
    site_fixture::{build, build_prepared, page, prepare, tabs, texts},
    std::path::Path,
    tokio::process::Command,
};

fn html(site: &Path, file: &str) -> String {
    std::fs::read_to_string(site.join(file))
        .unwrap_or_else(|error| panic!("{file}: {error}"))
}

#[tokio::test]
async fn a_single_specification_opens_from_the_specs_tab() -> Result<()> {
    let built = build("specs-single").await?;
    let site = built.site();
    let home = page(&site, "");
    // Spec follows Data and opens the one edition directly.
    assert_eq!(tabs(&home), [
        "Documentation",
        "Data",
        "Spec",
        "Repository",
        "Quality"
    ]);
    let header = html(&site, "index.html");
    assert!(
        header.contains("href=\"spec/finance/\">Spec</a>"),
        "the Spec tab opens the edition: {header}"
    );
    assert!(
        !site.join("spec/index.html").exists(),
        "a single edition has no Spec landing page"
    );
    // The edition's PDF is published at pdf/<slug>.pdf and linked there.
    assert!(site.join("pdf/finance.pdf").is_file());
    assert!(
        html(&site, "spec/finance/index.html")
            .contains("href=\"../../pdf/finance.pdf\""),
        "the edition links its PDF"
    );
    // The specification keeps its own layout, under a thin site bar.
    let specification = html(&site, "spec/finance/index.html");
    assert!(
        specification.contains("<body class=\"specification\""),
        "{specification}"
    );
    assert!(
        specification.contains("<nav class=\"site-bar\""),
        "{specification}"
    );
    assert!(
        specification
            .contains("class=\"site-bar-title\" href=\"../../index.html\">"),
        "the bar names the site and links its home: {specification}"
    );
    assert!(
        specification.contains("href=\"../../index.html\">← Spec</a>"),
        "without a Spec landing page the back link leads home: {specification}"
    );
    assert!(
        !specification.contains("class=\"site-bar-version\""),
        "one edition has no switcher"
    );
    // The definitions are configuration, not data; the ontology stays data.
    let data = html(&site, "data/index.html");
    assert!(!data.contains("publication.ttl"), "{data}");
    let ontology = std::fs::read_to_string(
        site.join("data/ontologies/finance/index.html"),
    )?;
    assert!(
        ontology.contains("Finance ontology"),
        "{ontology}"
    );
    assert!(
        ontology.contains("spec/finance/index.html"),
        "the Data page links the specification edition: {ontology}"
    );
    Ok(())
}

/// The knowledge graph names the edition's folder: a declared `ga:slug`
/// wins over the slug GraphArch would derive from the project's title.
#[tokio::test]
async fn a_declared_slug_names_the_edition_folder() -> Result<()> {
    let (root, source) = prepare("specs-single")?;
    let definitions = source.join("site-config/publication.ttl");
    let turtle = std::fs::read_to_string(&definitions)?
        .replace(
            "dct:title \"Finance\" ;",
            "dct:title \"Finance/Model\" ; ga:slug \"finance-model\" ;",
        )
        .replace("ga:slug \"finance\"", "ga:slug \"finance-model\"");
    std::fs::write(&definitions, turtle)?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    assert!(
        site.join("spec/finance-model/index.html").is_file(),
        "the edition is published at its declared slug"
    );
    assert!(
        !site.join("spec/financemodel").exists(),
        "no folder is derived from the title"
    );
    assert!(site.join("pdf/finance-model.pdf").is_file());
    Ok(())
}

/// An ontology that the definitions do not document, with the name of the
/// specification that they declare.
fn add_namesake(source: &Path) -> Result<()> {
    std::fs::write(
        source.join("model/earlier.ttl"),
        r#"@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix vann: <http://purl.org/vocab/vann/> .
<https://example.org/earlier/> a owl:Ontology ;
    vann:preferredNamespacePrefix "finance" ;
    vann:preferredNamespaceUri "https://example.org/earlier/" ;
    rdfs:label "Earlier finance ontology"@en ;
    <http://purl.org/dc/terms/issued> "2025-01-01" ;
    rdfs:comment "The ontology as it was."@en .
<https://example.org/earlier/Ledger> a owl:Class ;
    rdfs:isDefinedBy <https://example.org/earlier/> ;
    rdfs:label "Ledger"@en ; rdfs:comment "A book of accounts."@en .
"#,
    )?;
    Ok(())
}

/// The folders of `directory` that hold a page.
fn folders(directory: &Path) -> Result<Vec<String>> {
    let mut folders = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        if entry.path().join("index.html").is_file() {
            folders.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    folders.sort();
    Ok(folders)
}

/// The declared specification keeps its name; the one generated from an
/// ontology of that name gives way, and its Data page stays where it is.
#[tokio::test]
async fn a_declared_specification_keeps_its_name() -> Result<()> {
    let (root, source) = prepare("specs-single")?;
    add_namesake(&source)?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    assert!(
        html(&site, "spec/finance/index.html").contains("Finance reference"),
        "the declared specification is at its own address"
    );
    let published = folders(&site.join("spec"))?;
    let [declared, generated] = published.as_slice() else {
        panic!("two specifications: {published:?}")
    };
    assert_eq!(declared, "finance");
    assert!(generated.starts_with("finance-"), "{generated}");
    assert!(site.join("pdf/finance.pdf").is_file());
    assert!(site.join(format!("pdf/{generated}.pdf")).is_file());
    let mut data = String::new();
    for folder in folders(&site.join("data/ontologies"))? {
        data.push_str(&html(
            &site,
            &format!("data/ontologies/{folder}/index.html"),
        ));
    }
    assert!(
        data.contains(&format!("spec/{generated}/")),
        "{data}"
    );
    // One issue says so, about the generated specification only.
    let graph = std::fs::read_to_string(built.output.join("documentation.nq"))?;
    let issues: Vec<&str> = graph
        .lines()
        .filter(|line| line.contains("a declared specification is published"))
        .collect();
    assert!(!issues.is_empty());
    assert!(
        issues
            .iter()
            .all(|issue| issue.contains("https://example.org/earlier/")),
        "{issues:?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_family_lists_one_card_per_ontology() -> Result<()> {
    let built = build("specs-family").await?;
    let site = built.site();
    let landing = page(&site, "spec");
    assert_eq!(texts(&landing, "main h1"), ["Specs"]);
    assert_eq!(texts(&landing, "main .ontology-card h2"), [
        "Finance ontology",
        "Trade ontology"
    ]);
    let body = html(&site, "spec/index.html");
    assert!(
        body.contains("href=\"../spec/finance/fin/index.html\""),
        "a card opens its ontology's page of the edition: {body}"
    );
    let data = html(&site, "data/ontologies/finance/index.html");
    assert!(data.contains("spec/finance/fin/"), "{data}");
    assert!(
        !data.contains("A record of money held for a party"),
        "{data}"
    );
    assert!(!data.contains("RDF content"), "{data}");
    let header = html(&site, "index.html");
    assert!(
        header.contains("href=\"spec/\">Specs</a>"),
        "{header}"
    );
    let ontology = html(&site, "spec/finance/fin/index.html");
    assert!(
        ontology.contains("href=\"../../../spec/index.html\">← Specs</a>"),
        "the bar links back to the Spec landing page: {ontology}"
    );
    Ok(())
}

#[tokio::test]
async fn competing_definitions_are_reported_and_not_published() -> Result<()> {
    let (root, source) = prepare("specs-competing")?;
    let output = root.path().join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .arg(&source)
        .arg("--output")
        .arg(&output)
        .output()
        .await?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{stderr}");
    for part in [
        "competing-grapharch-projects",
        "one/publication.ttl",
        "two/publication.ttl",
        "ga:definitions",
    ] {
        assert!(stderr.contains(part), "{part} is not in {stderr}");
    }
    assert!(output.join("site/index.html").is_file());
    assert!(!output.join("site/spec/finance").exists());
    Ok(())
}

#[tokio::test]
async fn an_overlay_selects_one_of_competing_definitions() -> Result<()> {
    let (root, source) = prepare("specs-competing")?;
    std::fs::create_dir(source.join(".grapharch"))?;
    std::fs::write(
        source.join(".grapharch/project.ttl"),
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
         .\n<urn:test:overlay> a ga:SiteOverlay ; ga:definitions \
         \"two/publication.ttl\" .\n",
    )?;
    let built = site_fixture::build_prepared(root, source).await?;
    assert!(built.site().join("spec/finance/index.html").exists());
    Ok(())
}

#[tokio::test]
async fn a_repository_without_definitions_has_no_specs_tab() -> Result<()> {
    let built = build("code-and-data").await?;
    let home = page(&built.site(), "");
    assert!(
        !tabs(&home).contains(&"Spec".to_owned()),
        "{:?}",
        tabs(&home)
    );
    assert!(!built.site().join("spec").exists());
    Ok(())
}

/// Run `git` in `directory`, failing the test on error.
async fn git(directory: &Path, arguments: &[&str]) -> Result<()> {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
        ])
        .args(arguments)
        .current_dir(directory)
        .output()
        .await?;
    anyhow::ensure!(
        output.status.success(),
        "git {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[tokio::test]
async fn configured_versions_are_listed_as_version_cards() -> Result<()> {
    let (root, source) = prepare("specs-versions")?;
    git(&source, &["init", "-q", "-b", "main"]).await?;
    git(&source, &["add", "."]).await?;
    git(&source, &["commit", "-q", "-m", "release"]).await?;
    git(&source, &["tag", "v1"]).await?;
    std::fs::write(
        source.join("publication/abstract.md"),
        "The draft finance specification.\n",
    )?;
    git(&source, &["commit", "-q", "-am", "draft"]).await?;
    let built = site_fixture::build_prepared(root, source).await?;
    let site = built.site();
    // Each version's PDF is published at pdf/<slug>-<version>.pdf.
    for version in ["v1", "main"] {
        assert!(
            site.join(format!("pdf/finance-{version}.pdf")).is_file(),
            "{version}"
        );
        assert!(
            html(
                &site,
                &format!("spec/finance/{version}/index.html")
            )
            .contains(&format!(
                "href=\"../../../pdf/finance-{version}.pdf\""
            )),
            "{version} links its PDF"
        );
    }
    for file in ["spec/finance/v1/index.html", "spec/finance/main/index.html"] {
        assert!(this_version(&site, file), "{file}");
    }
    let landing = page(&site, "spec");
    assert_eq!(texts(&landing, "main h3"), ["1.0", "Draft"]);
    let body = html(&site, "spec/index.html");
    assert!(
        body.contains("href=\"../spec/finance/v1/index.html\""),
        "{body}"
    );
    assert!(
        body.contains("href=\"../spec/finance/main/index.html\""),
        "{body}"
    );
    assert!(
        body.contains("Frozen"),
        "the version's status is its badge: {body}"
    );
    let release = html(&site, "spec/finance/v1/index.html");
    let draft = html(&site, "spec/finance/main/index.html");
    assert!(
        !release.contains("draft finance"),
        "the release is built from its tag"
    );
    assert!(
        draft.contains("draft finance"),
        "the draft is built from main"
    );
    assert!(
        draft.contains(
            "<option value=\"../../../spec/finance/v1/index.html\">1.0</\
             option>"
        ),
        "{draft}"
    );
    assert_eq!(
        texts(
            &page(&site, "spec/finance/main"),
            ".site-bar-version option"
        ),
        ["1.0", "Draft"],
        "the switcher has the order of the version cards"
    );
    assert!(
        draft.contains("selected>Draft</option>"),
        "{draft}"
    );
    assert!(
        draft.contains("href=\"../../../spec/index.html\">← Specs</a>"),
        "{draft}"
    );
    Ok(())
}

#[tokio::test]
async fn an_image_that_is_collected_twice_is_one_file() -> Result<()> {
    let (root, source) = prepare("specs-versions")?;
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 \
               4\"><title>Harbour</title><path d=\"M0 0h4v4z\"/></svg>\n";
    std::fs::write(source.join("model/harbour.svg"), svg)?;
    // The definitions collect the image for the logo, and the abstract
    // collects the same file because it shows it.
    std::fs::write(
        source.join("publication/abstract.md"),
        "The draft.\n\n![The harbour](../model/harbour.svg)\n",
    )?;
    std::fs::write(
        source.join("publication/guide.md"),
        "# Guide\n\n![The harbour](../model/harbour.svg)\n",
    )?;
    let definitions = source.join("publication/draft.ttl");
    let declared = std::fs::read_to_string(&definitions)?;
    std::fs::write(
        &definitions,
        format!(
            r#"{declared}
<urn:test:spec> ga:collector <urn:test:harbour> .
<urn:test:harbour> a ga:CollectorUse ; ga:collectorType ga:ImageCollector ;
    ga:source "model/harbour.svg" ; ga:sourcePath "model/harbour.svg" ;
    ga:asset <urn:test:harbour:image> .
<urn:test:harbour:image> dct:title "Harbour" .
<urn:test:spec:specification> ga:productLogo <urn:test:harbour:image> .
<urn:test:spec> ga:target <urn:test:spec:guide> ;
    ga:collector <urn:test:spec:home> .
<urn:test:spec:guide> a ga:Target ; dct:title "Guide" ;
    ga:scope <urn:test:spec:guide-scope> ; ga:profile <urn:test:spec:guide-profile> ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "guide" .
<urn:test:spec:guide-scope> a ga:Scope .
<urn:test:spec:guide-profile> a ga:Profile .
<urn:test:spec:home> a ga:CollectorUse ; ga:collectorType ga:MarkdownPageCollector ;
    ga:source "publication/guide.md" ; ga:sourcePath "publication/guide.md" ;
    ga:fragment <urn:test:spec:home-fragment> ; dct:title "Guide" ;
    dct:identifier "home" ; ga:route "" ;
    ga:includedIn <urn:test:spec:guide-scope> .
"#
        ),
    )?;
    git(&source, &["init", "-q", "-b", "main"]).await?;
    git(&source, &["add", "."]).await?;
    git(&source, &["commit", "-q", "-m", "release"]).await?;
    git(&source, &["tag", "v1"]).await?;
    let built = site_fixture::build_prepared(root, source).await?;
    let folder = built.site().join("spec/finance/main");
    let images = std::fs::read_dir(folder.join("assets"))?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .filter(|name| name.starts_with("image-"))
        .collect::<Vec<_>>();
    let [image] = images.as_slice() else {
        anyhow::bail!("one image is published: {images:?}")
    };
    assert_eq!(
        std::fs::read_to_string(folder.join("assets").join(image))?,
        svg
    );
    let body = html(&folder, "index.html");
    assert_eq!(
        body.matches(&format!("src=\"assets/{image}\"")).count(),
        2,
        "the logo and the text show it: {body}"
    );
    let guide = folder.join("guide");
    assert!(
        html(&guide, "index.html").contains(&format!("src=\"assets/{image}\"")),
        "the guide shows it"
    );
    assert_eq!(
        std::fs::read_to_string(guide.join("assets").join(image))?,
        svg
    );
    Ok(())
}

/// Commit the specs-versions fixture, tagged `v1`, with the revisions of its
/// draft definitions replaced by `revisions`.
async fn revisions(
    revisions: &str,
) -> Result<(tempfile::TempDir, std::path::PathBuf)> {
    let (root, source) = prepare("specs-versions")?;
    let definitions = source.join("publication/draft.ttl");
    let declared = std::fs::read_to_string(&definitions)?;
    let (kept, _) = declared
        .split_once("<urn:test:spec> ga:contentRevision")
        .expect("the fixture declares its revisions");
    std::fs::write(&definitions, format!("{kept}{revisions}\n"))?;
    git(&source, &["init", "-q", "-b", "main"]).await?;
    git(&source, &["add", "."]).await?;
    git(&source, &["commit", "-q", "-m", "release"]).await?;
    git(&source, &["tag", "v1"]).await?;
    Ok((root, source))
}

/// The PDFs of a document target are named after the version's own branch,
/// and those of the default branch have no suffix.
#[tokio::test]
async fn the_pdfs_of_a_version_have_its_edition() -> Result<()> {
    let (root, source) = prepare("specs-versions")?;
    let definitions = source.join("publication/draft.ttl");
    let declared = std::fs::read_to_string(&definitions)?;
    let (kept, _) = declared
        .split_once("<urn:test:spec> ga:contentRevision")
        .expect("the fixture declares its revisions");
    std::fs::write(
        &definitions,
        format!(
            r#"{kept}<urn:test:spec> ga:contentRevision "main", "next" ;
    ga:target <urn:test:book> .
<urn:test:book> a ga:Target ; dct:title "Finance book" ; ga:slug "book" ;
    ga:scope <urn:test:spec:scope> ; ga:profile <urn:test:spec:profile> ;
    ga:publisher <urn:test:publisher> ;
    ga:documentType ga:SpecificationDocument ;
    ga:renderer ga:TypstRenderer ; ga:destination "book" .
"#
        ),
    )?;
    git(&source, &["init", "-q", "-b", "main"]).await?;
    git(&source, &["add", "."]).await?;
    git(&source, &["commit", "-q", "-m", "release"]).await?;
    git(&source, &[
        "update-ref",
        "refs/remotes/origin/main",
        "HEAD",
    ])
    .await?;
    git(&source, &[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ])
    .await?;
    // The branch that is built does not matter.
    git(&source, &["checkout", "-q", "-b", "next"]).await?;
    let built = build_prepared(root, source).await?;
    for (version, name) in [
        ("main", "example-spec-book.pdf"),
        ("next", "example-spec-book-next.pdf"),
    ] {
        let folder =
            built.site().join("spec/finance").join(version).join("book");
        let files = std::fs::read_dir(&folder)?
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .filter(|file| file.ends_with(".pdf"))
            .collect::<Vec<_>>();
        assert_eq!(files, [name], "{version}");
        let plan = planned(&built.output)?;
        let output = plan
            .values()
            .find(|output| output.path().ends_with(&format!("/book/{name}")))
            .unwrap_or_else(|| panic!("{name} is planned: {plan:?}"));
        assert_eq!(
            output.edition(),
            (version == "next").then_some("next")
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_plain_reference_is_a_version_with_its_name() -> Result<()> {
    let (root, source) =
        revisions("<urn:test:spec> ga:contentRevision \"v1\", \"main\" .")
            .await?;
    let built = site_fixture::build_prepared(root, source).await?;
    let site = built.site();
    assert_eq!(texts(&page(&site, "spec"), "main h3"), [
        "main", "v1"
    ]);
    for version in ["v1", "main"] {
        assert!(
            site.join(format!("spec/finance/{version}/index.html"))
                .is_file(),
            "{version}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_revisions_of_a_target_replace_those_of_its_project() -> Result<()>
{
    let (root, source) = revisions(
        "<urn:test:spec> ga:contentRevision \"main\" \
         .\n<urn:test:spec:specification> ga:contentRevision \"v1\" .",
    )
    .await?;
    let built = site_fixture::build_prepared(root, source).await?;
    let specification = built.site().join("spec/finance");
    assert!(specification.join("v1/index.html").is_file());
    assert!(!specification.join("main").exists());
    Ok(())
}

/// A website beside the specifications of a project is not the one they are
/// published in, so it does not hide the address of that one.
#[tokio::test]
async fn another_website_does_not_hide_the_address() -> Result<()> {
    let (root, source) = prepare("specs-versions")?;
    let definitions = source.join("publication/draft.ttl");
    let declared = std::fs::read_to_string(&definitions)?;
    let (kept, _) = declared
        .split_once("<urn:test:spec> ga:contentRevision")
        .expect("the fixture declares its revisions");
    std::fs::write(
        &definitions,
        format!(
            r#"{kept}<urn:test:spec> ga:target <urn:test:spec:guide> .
<urn:test:spec:guide> a ga:Target ; dct:title "Guide" ;
    ga:scope <urn:test:spec:guide-scope> ;
    ga:profile <urn:test:spec:guide-profile> ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "guide" .
<urn:test:spec:guide-scope> a ga:Scope .
<urn:test:spec:guide-profile> a ga:Profile .
<urn:test:spec:home> a ga:CollectorUse ;
    ga:collectorType ga:MarkdownPageCollector ;
    ga:source "publication/guide.md" ;
    ga:sourcePath "publication/guide.md" ;
    ga:fragment <urn:test:spec:home-fragment> ; dct:title "Guide" ;
    dct:identifier "home" ; ga:route "" ;
    ga:includedIn <urn:test:spec:guide-scope> .
<urn:test:spec> ga:collector <urn:test:spec:home> .
"#
        ),
    )?;
    std::fs::write(source.join("publication/guide.md"), "# Guide\n")?;
    git(&source, &["init", "-q", "-b", "main"]).await?;
    git(&source, &["add", "."]).await?;
    git(&source, &["commit", "-q", "-m", "release"]).await?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    let home = html(&site, "index.html");
    assert!(
        home.contains(
            "rel=\"canonical\" href=\"https://example.org/finance/\""
        ),
        "{home}"
    );
    assert!(
        html(&site, "sitemap.xml")
            .contains("<loc>https://example.org/finance/</loc>")
    );
    assert!(site.join("spec/finance/index.html").is_file());
    Ok(())
}

/// A website that contains its configured specification, in a repository.
/// `more` is added to the definitions.
async fn website_with_its_specification(
    more: &str,
) -> Result<(tempfile::TempDir, std::path::PathBuf)> {
    let (root, source) = prepare("specs-versions")?;
    std::fs::remove_file(source.join("site/site.ttl"))?;
    std::fs::write(
        source.join(".grapharch/project.ttl"),
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
         .\n<urn:test:overlay> a ga:SiteOverlay ; ga:definitions \
         \"publication/draft.ttl\" .\n",
    )?;
    let definitions = source.join("publication/draft.ttl");
    let declared = std::fs::read_to_string(&definitions)?;
    let (kept, _) = declared
        .split_once("<urn:test:spec> ga:contentRevision")
        .expect("the fixture declares its revisions");
    std::fs::write(
        &definitions,
        format!(
            r#"{kept}<urn:test:spec> ga:target <urn:test:spec:site> .
<urn:test:spec:site> a ga:Target ; ga:scope <urn:test:spec:site-scope> ;
    ga:profile <urn:test:spec:site-profile> ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "site" ;
    ga:containsTarget <urn:test:spec:specification> ;
    ga:publicationUrl <https://example.org/finance/> .
<urn:test:spec:site-scope> a ga:Scope .
<urn:test:spec:site-profile> a ga:Profile .
{more}
"#
        ),
    )?;
    git(&source, &["init", "-q", "-b", "main"]).await?;
    git(&source, &["add", "."]).await?;
    git(&source, &["commit", "-q", "-m", "release"]).await?;
    Ok((root, source))
}

/// The website target of a project that also defines a specification is the
/// website, whose graph lacks what only the specification collects.
#[tokio::test]
async fn a_website_can_contain_its_configured_specification() -> Result<()> {
    let (root, source) = website_with_its_specification("").await?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    let home = html(&site, "index.html");
    assert!(
        home.contains(
            "rel=\"canonical\" href=\"https://example.org/finance/\""
        ),
        "{home}"
    );
    assert!(
        html(&site, "spec/finance/index.html").contains("specification"),
        "the specification has its own content"
    );
    Ok(())
}

/// `ga:documentationGraphPath` holds for the targets of a website and for the
/// website itself, so their pages can link to the graph.
#[tokio::test]
async fn a_website_and_its_specification_publish_their_graphs() -> Result<()> {
    let (root, source) = website_with_its_specification(
        "<urn:test:spec:site> ga:documentationGraphPath \"documentation.nq\" \
         .\n<urn:test:spec:specification> ga:documentationGraphPath \
         \"graph/documentation.nq\" .",
    )
    .await?;
    std::fs::write(
        source.join("graphs.md"),
        "# Graphs\n\nThe [graph](https://example.org/finance/documentation.nq) \
         and [that of the \
         specification](https://example.org/finance/spec/finance/graph/documentation.nq).\n",
    )?;
    git(&source, &["add", "."]).await?;
    git(&source, &[
        "commit",
        "-q",
        "-m",
        "link to the graphs",
    ])
    .await?;
    let output = root.path().join("output");
    // The second build replaces the graphs of the first.
    for attempt in ["first", "second"] {
        let result = build_into(&source, &output).await?;
        let log = String::from_utf8_lossy(&result.stderr);
        assert!(result.status.success(), "{attempt} build: {log}");
        assert!(!log.contains("own-address-not-found"), "{log}");
        let site = output.join("site");
        assert_eq!(
            std::fs::read(site.join("documentation.nq"))?,
            std::fs::read(output.join("documentation.nq"))?,
        );
        let graph = html(&site, "spec/finance/graph/documentation.nq");
        assert!(
            graph.contains("<urn:test:spec:specification>"),
            "the graph of the specification"
        );
    }
    Ok(())
}

#[tokio::test]
async fn revisions_that_nothing_publishes_fail_the_build() -> Result<()> {
    for owner in ["site", "site:website"] {
        let (root, source) = prepare("specs-versions")?;
        let definitions = source.join("site/site.ttl");
        let declared = std::fs::read_to_string(&definitions)?;
        std::fs::write(
            &definitions,
            format!(
                "{declared}<urn:test:{owner}> ga:contentRevision \"v1\" .\n"
            ),
        )?;
        let error = site_fixture::build_prepared(root, source)
            .await
            .err()
            .expect("a website has one edition");
        let message = format!("{error:#}");
        assert!(
            message.contains("ga:contentRevision"),
            "{message}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_overlay_with_the_retired_term_names_the_new_one() -> Result<()> {
    let (root, source) = prepare("specs-versions")?;
    let overlay = source.join(".grapharch/project.ttl");
    let declared = std::fs::read_to_string(&overlay)?;
    std::fs::write(
        &overlay,
        format!(
            "{declared}<urn:test:overlay> ga:specificationVersion \
             <urn:test:release> .\n"
        ),
    )?;
    let error = site_fixture::build_prepared(root, source)
        .await
        .err()
        .expect("the versions would be lost");
    let message = format!("{error:#}");
    assert!(
        message.contains("ga:contentRevision replaces"),
        "{message}"
    );
    Ok(())
}

#[tokio::test]
async fn versions_that_share_an_address_fail_the_build() -> Result<()> {
    let (root, source) =
        revisions("<urn:test:spec> ga:contentRevision \"v1.0\", \"v10\" .")
            .await?;
    git(&source, &["branch", "v1.0"]).await?;
    git(&source, &["branch", "v10"]).await?;
    let error = site_fixture::build_prepared(root, source)
        .await
        .err()
        .expect("one version would replace the other");
    let message = format!("{error:#}");
    for part in ["v1.0", "v10", "spec/finance/v10/"] {
        assert!(message.contains(part), "{message}");
    }
    Ok(())
}

/// The "This version" address of the specification page `file`.
fn this_version(site: &Path, file: &str) -> bool {
    html(site, file).contains(&format!(
        "https://example.org/finance/{}",
        file.trim_end_matches("index.html")
    ))
}

#[tokio::test]
async fn versions_keep_the_address_that_one_of_them_states() -> Result<()> {
    let (root, source) = revisions(
        "<urn:test:spec> ga:contentRevision \"main\", <urn:test:v1> .\n\
         <urn:test:v1> a ga:ContentRevision ; ga:gitRef \"v1\" ;\n\
         ga:thisVersion <https://example.org/finance/spec/v1/> .",
    )
    .await?;
    let built = site_fixture::build_prepared(root, source).await?;
    let site = built.site();
    for file in ["spec/v1/index.html", "spec/main/index.html"] {
        assert!(this_version(&site, file), "{file}");
    }
    assert!(!site.join("spec/finance").exists());
    let cards = html(&site, "spec/index.html");
    for version in ["v1", "main"] {
        assert!(
            cards.contains(&format!("href=\"../spec/{version}/index.html\"")),
            "{cards}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_version_without_a_clear_place_fails_the_build() -> Result<()> {
    let (root, source) = revisions(
        "<urn:test:spec> ga:contentRevision \"main\", <urn:test:v1>, \
         <urn:test:v2> .\n<urn:test:v1> a ga:ContentRevision ; ga:gitRef \
         \"v1\" ;\nga:thisVersion <https://example.org/finance/spec/v1/> \
         .\n<urn:test:v2> a ga:ContentRevision ; ga:gitRef \"v2\" \
         ;\nga:thisVersion <https://example.org/finance/old/v2/> .",
    )
    .await?;
    let error = site_fixture::build_prepared(root, source)
        .await
        .err()
        .expect("main could be in either folder");
    let message = format!("{error:#}");
    for part in ["spec/", "old/", "place of main"] {
        assert!(message.contains(part), "{message}");
    }
    Ok(())
}

#[tokio::test]
async fn two_versions_cannot_state_one_address() -> Result<()> {
    let (root, source) = revisions(
        "<urn:test:spec> ga:contentRevision <urn:test:v1>, <urn:test:v2> \
         .\n<urn:test:v1> a ga:ContentRevision ; ga:gitRef \"v1\" \
         ;\nga:thisVersion <https://example.org/finance/spec/now/> \
         .\n<urn:test:v2> a ga:ContentRevision ; ga:gitRef \"main\" \
         ;\nga:thisVersion <https://example.org/finance/spec/now/> .",
    )
    .await?;
    let error = site_fixture::build_prepared(root, source)
        .await
        .err()
        .expect("one version would replace the other");
    let message = format!("{error:#}");
    for part in ["v1", "main", "spec/now/"] {
        assert!(message.contains(part), "{message}");
    }
    Ok(())
}

#[tokio::test]
async fn a_target_in_several_versions_has_no_single_address() -> Result<()> {
    let (root, source) = revisions(
        "<urn:test:spec> ga:contentRevision \"main\" \
         .\n<urn:test:spec:specification> ga:thisVersion \
         <https://example.org/finance/spec/main/> .",
    )
    .await?;
    let error = site_fixture::build_prepared(root, source)
        .await
        .err()
        .expect("every version would claim the address");
    let message = format!("{error:#}");
    assert!(
        message.contains("state it on the ga:ContentRevision"),
        "{message}"
    );
    Ok(())
}

#[tokio::test]
async fn a_specification_is_published_at_the_address_it_states() -> Result<()> {
    // An address elsewhere names no place in this website.
    for (stated, place) in [
        (
            "https://example.org/finance/spec/draft/",
            "spec/draft",
        ),
        (
            "https://standards.example/finance/",
            "spec/finance",
        ),
    ] {
        let (root, source) = revisions(&format!(
            "<urn:test:spec:specification> ga:thisVersion <{stated}> ."
        ))
        .await?;
        let built = site_fixture::build_prepared(root, source).await?;
        let site = built.site();
        assert!(
            html(&site, &format!("{place}/index.html")).contains(stated),
            "{place}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_project_site_keeps_its_theme_and_leads_the_header() -> Result<()> {
    let built = build("project-site").await?;
    let site = built.site();
    let home = html(&site, "index.html");
    assert!(
        home.contains(
            "content=\"https://ekgf.org/ontology/grapharch#EkgfProjectTheme\""
        ),
        "{home}"
    );
    assert_eq!(
        texts(&page(&site, ""), ".primary-navigation a"),
        ["Why Finance?", "Documentation", "Repository", "Quality"]
    );
    // The site title leads home, so the menu does not repeat that page.
    for (route, prefix) in [("", "./"), ("why/", "../")] {
        let page = page(&site, route);
        let home =
            scraper::Selector::parse("header a.site-title, header a.brand")
                .unwrap();
        assert!(
            page.select(&home)
                .any(|link| matches!(link.attr("href"), Some(href) if href == prefix || href.is_empty())),
            "{route}"
        );
    }
    // Project pages use the project layout; generated chapters the sidebar.
    for project in ["index.html", "why/index.html"] {
        let page = html(&site, project);
        assert!(page.contains("project-hero"), "{project}");
        assert!(
            !page.contains("<aside class=\"site-navigation\""),
            "{project}"
        );
    }
    for generated in ["readme/index.html", "docs/guide/index.html"] {
        assert!(
            html(&site, generated).contains("<aside class=\"site-navigation\""),
            "{generated}"
        );
    }
    assert!(
        home.contains("href=\"readme/\">Documentation</a>"),
        "{home}"
    );
    Ok(())
}

#[tokio::test]
async fn a_hidden_project_page_is_not_in_the_header() -> Result<()> {
    let (root, source) = prepare("project-site")?;
    std::fs::write(
        source.join("web/glossary.md"),
        "---\ntitle: Glossary\npermalink: /glossary/\nnav_exclude: \
         true\n---\n\n# Glossary\n\nWords.\n",
    )?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    assert_eq!(
        texts(&page(&site, ""), ".primary-navigation a"),
        ["Why Finance?", "Documentation", "Repository", "Quality"]
    );
    // It is still a page of the project, for who has its address.
    assert!(html(&site, "glossary/index.html").contains("project-hero"));
    Ok(())
}

/// Build `source` into `output`, which may hold an earlier build.
async fn build_into(
    source: &std::path::Path,
    output: &std::path::Path,
) -> Result<std::process::Output> {
    Ok(
        tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--output"])
            .arg(output)
            .arg(source)
            .output()
            .await?,
    )
}

#[tokio::test]
async fn a_website_with_specifications_can_be_built_again() -> Result<()> {
    let (root, source) = prepare("specs-single")?;
    let output = root.path().join("output");
    for attempt in ["first", "second"] {
        let result = build_into(&source, &output).await?;
        assert!(
            result.status.success(),
            "{attempt} build: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    // What GraphArch did not write is still protected.
    let notes = output.join("site/spec/notes.txt");
    std::fs::write(&notes, "mine")?;
    let result = build_into(&source, &output).await?;
    assert!(
        !result.status.success(),
        "the added file would be lost"
    );
    assert!(notes.is_file());
    Ok(())
}

#[tokio::test]
async fn a_removed_version_leaves_the_output() -> Result<()> {
    let (root, source) = prepare("specs-versions")?;
    let output = root.path().join("output");
    git(&source, &["init", "-q", "-b", "main"]).await?;
    git(&source, &["add", "."]).await?;
    git(&source, &["commit", "-q", "-m", "release"]).await?;
    git(&source, &["tag", "v1"]).await?;
    let removed = ["spec/finance/v1", "pdf/finance-v1.pdf"];
    let result = build_into(&source, &output).await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    for path in removed {
        assert!(output.join("site").join(path).exists(), "{path}");
    }
    let definitions = source.join("publication/draft.ttl");
    let declared = std::fs::read_to_string(&definitions)?;
    let without = declared.replace("<urn:test:release>, ", "");
    assert_ne!(declared, without);
    std::fs::write(&definitions, without)?;
    git(&source, &["commit", "-q", "-am", "one version"]).await?;
    let result = build_into(&source, &output).await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    for path in removed {
        assert!(!output.join("site").join(path).exists(), "{path}");
    }
    assert!(output.join("site/spec/finance/main/index.html").is_file());
    Ok(())
}
