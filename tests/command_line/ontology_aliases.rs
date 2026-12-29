//! An earlier address of an ontology leads to its page in a specification.
use {
    crate::site_fixture,
    anyhow::{Context, Result},
    site_fixture::prepare,
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

/// A specification of two ontologies, with `statements` about them.
fn family(statements: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    let (root, source) = prepare("specs-family")?;
    let definitions = source.join("docs/publishing/family.ttl");
    let declared = std::fs::read_to_string(&definitions)?;
    std::fs::write(definitions, format!("{declared}\n{statements}\n"))?;
    Ok((root, source))
}

/// Build `source` for its public address: the site, or why there is none.
async fn build(root: &Path, source: &Path) -> Result<PathBuf> {
    let output = root.join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .args(["--site-url", "https://example.org/quay/"])
        .arg(source)
        .arg("--output")
        .arg(&output)
        .output()
        .await?;
    anyhow::ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(output.join("site"))
}

/// The page that the redirect at `file` leads to.
fn target(site: &Path, file: &str) -> Result<PathBuf> {
    let html = std::fs::read_to_string(site.join(file))
        .with_context(|| file.to_owned())?;
    let (_, rest) = html
        .split_once("<link rel=\"canonical\" href=\"")
        .with_context(|| format!("{file} has no canonical link: {html}"))?;
    let (href, _) = rest.split_once('"').context("a quoted link")?;
    // A reader keeps the term they came for, such as #Account.
    assert!(
        html.contains("target.hash=location.hash"),
        "{html}"
    );
    let folder = site.join(file).parent().context("a folder")?.join(href);
    Ok(folder.join("index.html").canonicalize()?)
}

#[tokio::test]
async fn earlier_addresses_of_an_ontology_lead_to_its_page() -> Result<()> {
    let (root, source) = family(
        "<https://example.org/finance/> ga:routeAlias \"/spec/old-finance/\", \
         \"money/\" .\n<https://example.org/trade/> ga:routeAlias \
         \"/trade-of-old/\" .",
    )?;
    std::fs::write(
        source.join("README.md"),
        "# Finance\n\n- [old](https://example.org/quay/spec/old-finance/)\n- \
         [gone](https://example.org/quay/spec/gone/)\n",
    )?;
    // The second build replaces the redirects of the first.
    for _ in 0..2 {
        let site = build(root.path(), &source).await?;
        for (alias, term) in [
            ("spec/old-finance", "account"),
            ("spec/finance/money", "account"),
            ("trade-of-old", "order"),
        ] {
            let page = target(&site, &format!("{alias}/index.html"))?;
            let html = std::fs::read_to_string(&page)?;
            assert!(
                html.contains(&format!("-h-{term}\"")),
                "{alias} leads to the page with {term}: {}",
                page.display()
            );
        }
        let report = std::fs::read_to_string(site.join("quality-issues.html"))?;
        assert!(
            report.contains("https://example.org/quay/spec/gone/, which"),
            "{report}"
        );
        assert!(
            !report
                .contains("https://example.org/quay/spec/old-finance/, which"),
            "{report}"
        );
        let sitemap = std::fs::read_to_string(site.join("sitemap.xml"))?;
        for alias in ["old-finance", "money", "trade-of-old"] {
            assert!(!sitemap.contains(alias), "{sitemap}");
        }
    }
    Ok(())
}

/// The redirects are written after the pages that link to them, and after the
/// header, footer and navigation of every page.
#[tokio::test]
async fn links_to_an_earlier_address_lead_somewhere() -> Result<()> {
    let (root, source) = family(
        r#"<https://example.org/finance/> ga:routeAlias "/spec/old-finance/", "money/" .
<https://example.org/trade/> ga:routeAlias "/trade-of-old/" .
<urn:test:overlay> a ga:SiteOverlay ;
    ga:headerLink <urn:test:head>, <urn:test:dead-head> ;
    ga:footerGroup <urn:test:more> ; ga:navigation <urn:test:nav> .
<urn:test:head> dct:title "Old" ; ga:order 1 ; ga:url "spec/old-finance/" .
<urn:test:dead-head> dct:title "Gone" ; ga:order 2 ; ga:url "gone-header/" .
<urn:test:more> dct:title "More" ; ga:order 1 ; ga:footerLink <urn:test:foot> .
<urn:test:foot> dct:title "Trade" ; ga:order 1 ;
    ga:url "https://example.org/quay/trade-of-old/" .
<urn:test:nav> a ga:Navigation ; dct:title "Footer" ;
    ga:navigationRegion "footer" ;
    ga:navigationEntry <urn:test:about>, <urn:test:entry>, <urn:test:dead> .
<urn:test:about> a ga:NavigationEntry ; dct:title "About" ; ga:order 1 .
<urn:test:entry> a ga:NavigationEntry ; dct:title "Money" ; ga:order 1 ;
    ga:parentEntry <urn:test:about> ; ga:url "spec/finance/money/" .
<urn:test:dead> a ga:NavigationEntry ; dct:title "Gone" ; ga:order 2 ;
    ga:parentEntry <urn:test:about> ; ga:url "gone-navigation/" ."#,
    )?;
    let links: String = [
        "spec/old-finance/",
        "spec/old-finance",
        "spec/old-finance/index.html",
        "spec/old-finance/#Account",
        "spec/finance/money/",
        "trade-of-old/",
        "spec/gone-page/",
    ]
    .iter()
    .map(|link| format!("- [to](https://example.org/quay/{link})\n"))
    .collect();
    std::fs::write(
        source.join("README.md"),
        format!("# Finance\n\n{links}"),
    )?;
    let site = build(root.path(), &source).await?;
    let report = std::fs::read_to_string(site.join("quality-issues.html"))?;
    for gone in ["spec/gone-page/", "gone-header/", "gone-navigation/"] {
        assert!(
            report.contains(&format!("quay/{gone}, which")),
            "{gone}: {report}"
        );
    }
    for address in ["spec/old-finance", "spec/finance/money", "trade-of-old"] {
        // The report has the header and navigation too, with relative links.
        let issue = format!("quay/{address}");
        assert!(!report.contains(&issue), "{address}: {report}");
    }
    Ok(())
}

#[tokio::test]
async fn an_alias_of_an_ontology_needs_its_own_page() -> Result<()> {
    for (statement, expected) in [
        (
            "<https://example.org/ledger/> ga:routeAlias \"/spec/ledger/\" .",
            "https://example.org/ledger/",
        ),
        (
            "<https://example.org/trade/> ga:routeAlias \"/spec/finance/\" .",
            "spec/finance/index.html",
        ),
        (
            "<https://example.org/trade/> ga:routeAlias \"/old/\" \
             .\n<https://example.org/finance/> ga:routeAlias \"/old/\" .",
            "old/index.html",
        ),
    ] {
        let (root, source) = family(statement)?;
        let error = build(root.path(), &source)
            .await
            .err()
            .with_context(|| format!("{statement} is refused"))?;
        let message = format!("{error:#}");
        assert!(
            message.contains("ga:routeAlias") && message.contains(expected),
            "{message}"
        );
    }
    Ok(())
}
