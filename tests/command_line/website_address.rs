//! Where a website is published is stated with `ga:publicationUrl`, on its
//! target, its project or a site overlay. An address given with the build
//! takes precedence.
use {
    anyhow::{Result, ensure},
    std::{
        path::Path,
        process::{Command, Output},
    },
};

const PREFIXES: &str = "@prefix ga: \
                        <https://ekgf.org/ontology/grapharch#> .\n@prefix \
                        dct: <http://purl.org/dc/terms/> .\n";
const OLD: &str = "https://example.org/old/";
const STATED: &str = "https://example.org/stated/";
const GIVEN: &str = "https://example.org/given/";

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// An address that a build finds when nobody states one.
const FOUND: &str = "https://example.org/found/";

/// A website whose project and target make the statements `project` and
/// `target`.
fn website(project: &str, target: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "index.md",
        &format!("# Harbour\n\n[Berths]({STATED}berths/)\n"),
    );
    write(root.path(), "berths.md", "# Berths\n");
    write(
        root.path(),
        ".grapharch/project.ttl",
        &format!(
            "{PREFIXES}<urn:p> a ga:Project ; dct:title \"Harbour\" ; \
             ga:scope <urn:s> ; ga:target <urn:t> {project} .\n<urn:s> a \
             ga:Scope .\n<urn:f> a ga:Profile .\n<urn:t> a ga:Target ; \
             ga:scope <urn:s> ; ga:profile <urn:f> ; ga:renderer \
             ga:WebsiteRenderer ; ga:destination \"site\" {target} .\n"
        ),
    );
    root
}

fn build(root: &Path, arguments: &[&str]) -> Result<Output> {
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .args(arguments)
        .current_dir(root)
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(output)
}

fn home(root: &Path) -> String {
    std::fs::read_to_string(root.join(".grapharch/output/site/index.html"))
        .unwrap()
}

fn canonical(root: &Path) -> Option<String> {
    let html = home(root);
    let (_, rest) = html.split_once("rel=\"canonical\" href=\"")?;
    Some(rest.split('"').next()?.to_owned())
}

#[test]
fn a_target_or_its_project_states_the_address() -> Result<()> {
    let stated = format!("; ga:publicationUrl <{STATED}>");
    let old = format!("; ga:publicationUrl <{OLD}>");
    for (project, target) in [("", &*stated), (&*stated, ""), (&*old, &*stated)]
    {
        let root = website(project, target);
        build(root.path(), &[])?;
        assert_eq!(
            canonical(root.path()).as_deref(),
            Some(STATED),
            "project {project:?} target {target:?}"
        );
        assert!(home(root.path()).contains("href=\"berths/\""));
    }
    Ok(())
}

#[test]
fn the_address_given_with_the_build_wins() -> Result<()> {
    let root = website("", &format!("; ga:publicationUrl <{STATED}>"));
    build(root.path(), &["--site-url", GIVEN])?;
    assert_eq!(canonical(root.path()).as_deref(), Some(GIVEN));
    // A link to the stated address still points into this website.
    assert!(home(root.path()).contains("href=\"berths/\""));
    Ok(())
}

/// A website target without an address does not hide the one of the website
/// that has an address, whether it is in the same project or in another one,
/// and whichever comes first.
#[test]
fn another_website_does_not_hide_the_address() -> Result<()> {
    let target = |name: &str, statements: &str| {
        format!(
            "<urn:{name}> a ga:Target ; ga:scope <urn:s> ; ga:profile <urn:f> \
             ; ga:renderer ga:WebsiteRenderer ; ga:destination \"{name}\" \
             {statements} .\n"
        )
    };
    let project = |name: &str, targets: &str| {
        format!(
            "{PREFIXES}<urn:{name}> a ga:Project ; dct:title \"Harbour\" ; \
             ga:scope <urn:s> ; ga:target {targets} .\n<urn:s> a ga:Scope \
             .\n<urn:f> a ga:Profile .\n"
        )
    };
    let stated = format!("; ga:publicationUrl <{STATED}>");
    let same = project("p", "<urn:a>, <urn:b>") +
        &target("a", "") +
        &target("b", &stated);
    let first = project("p", "<urn:a>") + &target("a", "");
    let second = project("q", "<urn:b>") + &target("b", &stated);
    let empty = format!("{PREFIXES}<urn:i> a ga:SiteOverlay .\n");
    for (first, second) in [(&*same, &*empty), (&*first, &*second)] {
        let root = tempfile::tempdir()?;
        write(root.path(), "README.md", "# Harbour\n");
        write(
            root.path(),
            ".grapharch/project.ttl",
            &format!(
                "{PREFIXES}<urn:o> a ga:SiteOverlay ; ga:definitions \
                 \"sites/a.ttl\", \"sites/b.ttl\" .\n"
            ),
        );
        write(root.path(), "sites/a.ttl", first);
        write(root.path(), "sites/b.ttl", second);
        build(root.path(), &[])?;
        assert_eq!(
            canonical(root.path()).as_deref(),
            Some(STATED),
            "{second}"
        );
    }
    Ok(())
}

#[test]
fn an_overlay_states_the_address_of_the_inferred_website() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(root.path(), "README.md", "# Harbour\n");
    write(
        root.path(),
        ".grapharch/project.ttl",
        &format!(
            "{PREFIXES}<urn:o> a ga:SiteOverlay ; ga:publicationUrl \
             <{STATED}> .\n"
        ),
    );
    build(root.path(), &[])?;
    assert_eq!(canonical(root.path()).as_deref(), Some(STATED));
    build(root.path(), &["--site-url", GIVEN])?;
    assert_eq!(canonical(root.path()).as_deref(), Some(GIVEN));
    Ok(())
}

#[test]
fn a_specification_property_on_a_website_names_the_right_one() -> Result<()> {
    for property in ["thisVersion", "latestVersion"] {
        let root = website("", &format!("; ga:{property} <{OLD}>"));
        let output = build(root.path(), &[])?;
        let log = String::from_utf8_lossy(&output.stderr);
        for part in [
            "misplaced-website-address",
            &format!("ga:{property} <{OLD}>"),
            "ga:publicationUrl",
        ] {
            assert!(log.contains(part), "{part} is not in {log}");
        }
        assert_eq!(
            log.matches("states its address with").count(),
            1,
            "{log}"
        );
        assert_eq!(canonical(root.path()), None);
    }
    Ok(())
}

#[test]
fn a_website_of_another_tool_reports_it_as_well() -> Result<()> {
    let root = website("", &format!("; ga:thisVersion <{OLD}>"));
    write(root.path(), "mkdocs.yml", "site_name: Harbour\n");
    write(root.path(), "docs/index.md", "# Harbour\n");
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .env("GRAPHARCH_SITE_URL", FOUND)
        .current_dir(root.path())
        .output()?;
    let log = String::from_utf8_lossy(&output.stderr);
    ensure!(output.status.success(), "{log}");
    assert_eq!(
        log.matches("states its address with").count(),
        1,
        "{log}"
    );
    assert_eq!(canonical(root.path()), None);
    Ok(())
}

/// Another address than the one that the author means would be worse than none.
#[test]
fn a_build_looks_for_no_address_when_one_is_stated_in_the_wrong_place()
-> Result<()> {
    let correct = website("", "");
    let old = website("", &format!("; ga:thisVersion <{OLD}>"));
    let elsewhere = website("", &format!("; ga:thisVersion <{OLD}>"));
    std::fs::create_dir_all(elsewhere.path().join("docs"))?;
    std::fs::rename(
        elsewhere.path().join(".grapharch/project.ttl"),
        elsewhere.path().join("docs/site.ttl"),
    )?;
    for (root, address) in
        [(&correct, Some(FOUND)), (&old, None), (&elsewhere, None)]
    {
        let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .env("GRAPHARCH_SITE_URL", FOUND)
            .current_dir(root.path())
            .output()?;
        let log = String::from_utf8_lossy(&output.stderr);
        ensure!(output.status.success(), "{log}");
        assert_eq!(canonical(root.path()).as_deref(), address);
        assert_eq!(
            log.contains("misplaced-website-address"),
            address.is_none(),
            "{log}"
        );
        assert!(!log.contains("site-address-unknown"), "{log}");
    }
    Ok(())
}
