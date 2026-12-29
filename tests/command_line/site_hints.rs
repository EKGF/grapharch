//! A project states what it wants of its website in RDF, wherever that RDF
//! is. A file of the project's own may state anything; any other file can
//! only describe the website or turn a part of it off.
use {
    anyhow::{Result, ensure},
    std::{
        io::ErrorKind,
        net::TcpListener,
        path::Path,
        process::{Command, Output},
    },
};

const PREFIXES: &str = "@prefix ga: \
                        <https://ekgf.org/ontology/grapharch#> .\n@prefix \
                        dct: <http://purl.org/dc/terms/> .\n@prefix owl: \
                        <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: \
                        <http://www.w3.org/2000/01/rdf-schema#> .\n";

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A harbour with a page, a draft and the RDF `files`.
fn harbour(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "source/README.md", "# Harbour\n");
    write(root.path(), "source/drafts/plan.md", "# Plan\n");
    for (name, text) in files {
        write(
            root.path(),
            &format!("source/{name}"),
            &format!("{PREFIXES}{text}"),
        );
    }
    root
}

fn run(root: &Path, offline: bool) -> Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
    // Without it, the listing gives some examples of each kind only.
    command.args(["--verbose", "build", "source", "--output", "output"]);
    if offline {
        command.arg("--offline");
    }
    Ok(command.current_dir(root).output()?)
}

/// Build `root` and return what the build reports.
fn build(root: &Path) -> Result<String> {
    let output = run(root, true)?;
    let log = String::from_utf8_lossy(&output.stderr).into_owned();
    ensure!(output.status.success(), "{log}");
    Ok(log)
}

fn home(root: &Path) -> String {
    std::fs::read_to_string(root.join("output/site/index.html")).unwrap()
}

fn has_draft(root: &Path) -> bool {
    root.join("output/site/drafts/plan/index.html").exists()
}

#[test]
fn a_project_without_targets_refines_the_website() -> Result<()> {
    let root = harbour(&[(
        ".grapharch/grapharch.ttl",
        "[] a ga:Project ; dct:title \"Port of Call\" ; ga:publicationUrl \
         <https://example.org/port/> ; ga:excludeSourcePath \"drafts\" ; \
         ga:tagline \"Mind the tide\" .\n",
    )]);
    build(root.path())?;
    let home = home(root.path());
    assert!(home.contains("Port of Call"), "{home}");
    assert!(
        home.contains("href=\"https://example.org/port/\""),
        "{home}"
    );
    assert!(home.contains("Mind the tide"), "{home}");
    assert!(!has_draft(root.path()));
    Ok(())
}

#[test]
fn hints_count_in_any_rdf_file_and_the_build_names_it() -> Result<()> {
    let root = harbour(&[(
        "docs/about.ttl",
        "[] a ga:Project ; dct:title \"Port of Call\" ; ga:excludeSourcePath \
         \"drafts\" .\n",
    )]);
    let log = build(root.path())?;
    assert!(home(root.path()).contains("Port of Call"));
    assert!(!has_draft(root.path()));
    assert!(log.contains("docs/about.ttl"), "{log}");
    assert!(
        !root
            .path()
            .join("output/site/docs/about-ttl/index.html")
            .exists(),
        "hints are no page"
    );
    Ok(())
}

#[test]
fn footer_notes_of_several_files_add_up_below_a_themes_footer() -> Result<()> {
    let root = harbour(&[
        (
            ".grapharch/grapharch.ttl",
            "<urn:x:port> a ga:Project ; ga:theme ga:EkgfTheme ; \
             ga:footerNote <urn:x:fund> .\n<urn:x:fund> ga:order 1 ; \
             dct:description \"Funded by the *Harbour Fund*.\" .\n",
        ),
        (
            "docs/about.ttl",
            "<urn:x:about> a ga:SiteOverlay ; ga:footerNote <urn:x:tide> \
             .\n<urn:x:tide> ga:order 1 ; dct:description \"Mind the tide.\" \
             .\n",
        ),
    ]);
    build(root.path())?;
    let home = home(root.path());
    let fund = home.find("Funded by the <em>Harbour Fund</em>.");
    let tide = home.find("Mind the tide.");
    assert!(fund.is_some() && fund < tide, "{home}");
    Ok(())
}

#[test]
fn a_project_leaves_out_the_partner_marks_of_its_theme() -> Result<()> {
    // The first has an umbrella, the other has none.
    for theme in ["EkgfTheme", "EkgfSiteTheme"] {
        for (marks, partners) in [("", 1), (" ; ga:identityMark ()", 0)] {
            let root = harbour(&[(
                ".grapharch/grapharch.ttl",
                &format!("[] a ga:Project ; ga:theme ga:{theme}{marks} .\n"),
            )]);
            build(root.path())?;
            let home = home(root.path());
            assert_eq!(
                home.matches("class=\"identity-mark\"").count(),
                partners,
                "{theme}{marks}"
            );
            assert_eq!(
                home.matches("class=\"brand-identity\"").count(),
                1,
                "{theme}{marks}"
            );
        }
    }
    Ok(())
}

/// A theme that GraphArch has not got, or no longer has, must not leave the
/// reader to find out what to write.
#[test]
fn an_unknown_theme_says_what_to_write_instead() -> Result<()> {
    for (theme, advice) in [
        (
            "EkgfDocumentationTheme",
            "write ga:EkgfTheme instead",
        ),
        (
            "HarbourTheme",
            "the themes of GraphArch are ga:ReaderTheme, ga:RepositoryTheme,",
        ),
    ] {
        let root = harbour(&[(
            ".grapharch/grapharch.ttl",
            &format!("[] a ga:Project ; ga:theme ga:{theme} .\n"),
        )]);
        let output = run(root.path(), true)?;
        let log = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{theme}: {log}");
        assert!(
            log.contains(&format!("{theme}> is not a declared ga:Theme")) &&
                log.contains(advice),
            "{log}"
        );
    }
    Ok(())
}

#[test]
fn every_rdf_file_in_the_grapharch_directory_counts() -> Result<()> {
    let root = harbour(&[
        (
            ".grapharch/project.ttl",
            "<urn:p> a ga:Project ; dct:title \"Port of Call\" .\n",
        ),
        (
            ".grapharch/website/drafts.ttl",
            "<urn:p> a ga:Project ; ga:excludeSourcePath \"drafts\" .\n",
        ),
    ]);
    build(root.path())?;
    assert!(home(root.path()).contains("Port of Call"));
    assert!(!has_draft(root.path()));
    Ok(())
}

#[test]
fn a_copied_file_can_pin_a_page_but_not_end_the_build() -> Result<()> {
    let pin = |path: &str| {
        format!(
            "[] a ga:SiteOverlay ; ga:filePermalink [ ga:sourcePath \
             \"{path}\" ; ga:permalink \"/quay/\" ] .\n"
        )
    };
    let core = "<urn:harbour> a owl:Ontology ; rdfs:label \"Core\" .\n";
    for (path, reported) in [("core.ttl", false), ("absent.ttl", true)] {
        let root =
            harbour(&[("core.ttl", core), ("copies/site.ttl", &pin(path))]);
        let log = build(root.path())?;
        assert_eq!(
            root.path().join("output/site/quay/index.html").is_file(),
            !reported,
            "{log}"
        );
        assert_eq!(
            log.contains("the ga:permalink in copies/site.ttl is not used"),
            reported,
            "{log}"
        );
    }
    let root = harbour(&[
        ("core.ttl", core),
        (".grapharch/site.ttl", &pin("absent.ttl")),
    ]);
    let error = build(root.path()).expect_err("the project's own file");
    assert!(
        error.to_string().contains("absent.ttl"),
        "{error}"
    );
    Ok(())
}

/// Both would lose the versions of a specification without a word.
#[test]
fn versions_that_nothing_publishes_end_the_build() -> Result<()> {
    for (statement, message) in [
        (
            "ga:specificationVersion <urn:v>",
            "ga:contentRevision replaces",
        ),
        (
            "ga:contentRevision \"develop\"",
            "no specification target",
        ),
    ] {
        let project = format!("<urn:p> a ga:Project ; {statement} .\n");
        let root = harbour(&[(".grapharch/project.ttl", project.as_str())]);
        let error = build(root.path()).expect_err(statement).to_string();
        assert!(error.contains(message), "{statement}: {error}");
    }
    Ok(())
}

/// A file that only configures is no page. What else a file describes stays
/// on the website, whatever became of its configuration.
#[test]
fn data_beside_configuration_keeps_its_page() -> Result<()> {
    let berth = "<urn:Berth> a owl:Class ; rdfs:label \"Berth of Call\" .\n";
    // The page of the class, or the page of the whole file.
    let published = |root: &Path| {
        let mut open = vec![root.join("output/site")];
        let mut pages = String::new();
        while let Some(path) = open.pop() {
            if path.is_dir() {
                open.extend(
                    std::fs::read_dir(path)
                        .unwrap()
                        .map(|entry| entry.unwrap().path()),
                );
            } else if path.ends_with("index.html") {
                let text = std::fs::read_to_string(path).unwrap();
                if text.contains("berths.ttl") || text.contains("urn:Berth") {
                    pages.push_str(&text);
                }
            }
        }
        (!pages.is_empty()).then_some(pages)
    };
    for (configuration, reported) in [
        ("<urn:p> a ga:Project .\n", false),
        (
            "<urn:p> a ga:Project ; dct:title \"Port of Call\" .\n",
            false,
        ),
        ("<urn:t> a ga:Target .\n", false),
        (
            "<urn:p> a ga:Project ; ga:target <urn:t> .\n",
            true,
        ),
    ] {
        let mixed = format!("{configuration}{berth}");
        let root = harbour(&[("berths.ttl", mixed.as_str())]);
        let log = build(root.path())?;
        let page = published(root.path())
            .unwrap_or_else(|| panic!("no page: {configuration} {log}"));
        assert!(page.contains("Berth of Call"), "{configuration}");
        assert!(
            !page.contains("urn:p") && !page.contains("urn:t"),
            "{configuration}"
        );
        assert_eq!(
            log.contains("unreadable-grapharch-hints"),
            reported,
            "{log}"
        );
        assert_eq!(
            home(root.path()).contains("Port of Call"),
            configuration.contains("Port of Call")
        );
        let root = harbour(&[("berths.ttl", configuration)]);
        build(root.path())?;
        assert!(
            published(root.path()).is_none(),
            "{configuration}"
        );
    }
    Ok(())
}

#[test]
fn files_that_disagree_are_reported_and_the_projects_own_counts() -> Result<()>
{
    let root = harbour(&[
        (
            ".grapharch/grapharch.ttl",
            "[] a ga:Project ; dct:title \"Port of Call\" .\n",
        ),
        (
            "docs/about.ttl",
            "[] a ga:SiteOverlay ; dct:title \"Another Port\" .\n",
        ),
    ]);
    let log = build(root.path())?;
    assert!(home(root.path()).contains("Port of Call"));
    for part in [
        "unusable-grapharch-hint",
        "docs/about.ttl",
        "Another Port",
        ".grapharch/grapharch.ttl",
        "Port of Call",
    ] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    Ok(())
}

/// The project of a repository whose ontology was copied here, which asks
/// for everything that a stranger may not decide.
#[test]
fn a_copied_ontology_cannot_make_a_build_do_something() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let address = format!("http://{}", listener.local_addr()?);
    let root = harbour(&[(
        "ontology/copied.ttl",
        &format!(
            "<https://example.org/tide> a owl:Ontology ; rdfs:label \
             \"Tides\"@en .\n<https://example.org/tide/High> a owl:Class ; \
             rdfs:label \"High tide\"@en ; rdfs:isDefinedBy \
             <https://example.org/tide> .\n<urn:c:project> a ga:Project ; \
             ga:disableRenderer ga:TypstRenderer ; ga:contentSource \
             \"../outside\" ; ga:includeRoot \"../outside\" ; \
             ga:showcase <urn:c:showcase> ; ga:documentor <urn:c:documentor> ; \
             ga:collector <urn:c:url>, <urn:c:git>, <urn:c:drawing>, \
             <urn:c:endpoint> .\n<urn:c:endpoint> a ga:CollectorUse ; \
             ga:collectorType ga:SparqlEndpointCollector ; ga:source \
             \"{address}/sparql\" ; ga:sourcePath \"README.md\" .\n\
             <urn:c:url> a ga:CollectorUse ; ga:collectorType \
             ga:RdfUrlCollector ; ga:source \"{address}/a.ttl\" ; ga:format \
             \"text/turtle\" .\n<urn:c:git> a ga:CollectorUse ; \
             ga:collectorType ga:GitRdfFileCollector ; ga:source \
             \"{address}/a.git\" ; ga:sourcePath \"a.ttl\" ; ga:gitRef \
             \"main\" .\n<urn:c:drawing> a ga:CollectorUse ; \
             ga:collectorType ga:PlantUmlFileCollector ; ga:source \
             \"../outside/a.puml\" .\n<urn:c:documentor> a ga:DocumentorUse .\n<urn:c:showcase> a ga:Showcase ; \
             ga:repository <{address}/showcase> .\n"
        ),
    )]);
    write(
        root.path(),
        "outside/secret.md",
        "# Secret berth\n",
    );
    let output = run(root.path(), false)?;
    let log = String::from_utf8_lossy(&output.stderr).into_owned();
    ensure!(output.status.success(), "{log}");
    assert_eq!(
        listener.accept().map(|_| ()).map_err(|error| error.kind()),
        Err(ErrorKind::WouldBlock),
        "the build contacted the address in the copied file"
    );
    for property in ["ga:collector", "ga:contentSource", "ga:includeRoot"] {
        assert!(
            log.contains(property),
            "{property} is not in {log}"
        );
    }
    let graph =
        std::fs::read_to_string(root.path().join("output/documentation.nq"))?;
    assert!(!graph.contains("Secret berth"));
    assert!(
        graph.contains("High tide"),
        "the ontology is documented as before"
    );
    let mut entries: Vec<_> = std::fs::read_dir(root.path())?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<std::io::Result<_>>()?;
    entries.sort();
    assert_eq!(entries, ["output", "outside", "source"]);
    Ok(())
}

/// The targets of a copied project are not published where it says.
#[test]
fn a_copied_project_chooses_no_place_for_its_output() -> Result<()> {
    let root = harbour(&[(
        "ontology/copied.ttl",
        "<urn:c:project> a ga:Project ; dct:title \"Tides\" ; ga:target \
         <urn:c:target> .\n<urn:c:scope> a ga:Scope .\n<urn:c:target> a \
         ga:Target ; ga:scope <urn:c:scope> ; ga:renderer ga:WebsiteRenderer \
         ; ga:destination \"../../elsewhere\" ; ga:profile <urn:c:profile> \
         .\n<urn:c:profile> a ga:Profile .\n",
    )]);
    build(root.path())?;
    assert!(root.path().join("output/site/index.html").is_file());
    assert!(!root.path().join("elsewhere").exists());
    assert!(!root.path().join("../elsewhere").exists());
    Ok(())
}

#[test]
fn a_strange_file_that_cannot_be_read_does_not_end_the_build() -> Result<()> {
    let root = harbour(&[
        (
            ".grapharch/project.ttl",
            "[] a ga:Project ; dct:title \"Port of Call\" .\n",
        ),
        (
            "docs/broken.ttl",
            "<urn:p> a ga:Project ; ga:theme .\n",
        ),
        (
            "docs/theme.ttl",
            "[] a ga:SiteOverlay ; ga:discoverBrandAssets \"perhaps\" .\n",
        ),
    ]);
    let log = build(root.path())?;
    assert!(home(root.path()).contains("Port of Call"));
    for part in [
        "unreadable-grapharch-hints",
        "docs/theme.ttl",
        "docs/broken.ttl",
    ] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    Ok(())
}

/// Without its own definitions, a build would publish another website than
/// the one that was asked for.
#[test]
fn a_broken_file_of_the_project_ends_the_build() -> Result<()> {
    let broken = "<urn:p> a ga:Project ;\n    ga:theme .\n";
    for (files, name) in [
        (
            vec![(".grapharch/website.ttl", broken)],
            ".grapharch/website.ttl",
        ),
        (vec![("project.ttl", broken)], "project.ttl"),
        (
            vec![
                (
                    ".grapharch/project.ttl",
                    "[] a ga:Project ; ga:definitions \"docs/spec.ttl\" .\n",
                ),
                ("docs/spec.ttl", broken),
            ],
            "docs/spec.ttl",
        ),
    ] {
        let root = harbour(&files);
        let output = run(root.path(), true)?;
        let log = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{log}");
        // Four lines of prefixes come first.
        for part in [name, "line 6", "expected"] {
            assert!(log.contains(part), "{part} is not in {log}");
        }
        assert!(!root.path().join("output/site").exists());
    }
    Ok(())
}

/// A file named on the command line is as much the project's own.
#[test]
fn a_broken_file_named_on_the_command_line_ends_the_build() -> Result<()> {
    let root = harbour(&[(
        "docs/spec.ttl",
        "<urn:p> a ga:Project ;\n    ga:theme .\n",
    )]);
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "build-site", "--offline"])
        .args(["--source", "source", "--output-root", "output"])
        .args(["--definitions", "source/docs/spec.ttl"])
        .args(["--project", "urn:p", "--target", "urn:t"])
        .current_dir(root.path())
        .output()?;
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{log}");
    for part in ["docs/spec.ttl", "line 6", "expected"] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    assert!(!root.path().join("output/site").exists());
    Ok(())
}

#[test]
fn several_projects_in_conventional_places_end_the_build() -> Result<()> {
    let root = harbour(&[
        (
            ".grapharch/a.ttl",
            "<urn:a> a ga:Project ; dct:title \"First\" .\n",
        ),
        (
            ".grapharch/b.ttl",
            "<urn:b> a ga:Project ; dct:title \"Second\" .\n",
        ),
    ]);
    let output = run(root.path(), true)?;
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{log}");
    assert!(log.contains(".grapharch/a.ttl"), "{log}");
    assert!(log.contains(".grapharch/b.ttl"), "{log}");
    assert!(!root.path().join("output/site").exists());
    Ok(())
}

#[test]
fn collectors_of_the_project_add_to_what_the_build_finds() -> Result<()> {
    let root = harbour(&[
        (
            ".grapharch/grapharch.ttl",
            "[] a ga:Project ; ga:collector <urn:h:tide> .\n<urn:h:tide> a \
             ga:CollectorUse ; ga:collectorType ga:RdfFileCollector ; \
             ga:source \"hidden/tide.nt\" .\n",
        ),
        (
            "ontology/berth.ttl",
            "<https://example.org/berth/Berth> a owl:Class ; rdfs:label \
             \"Berth\"@en .\n",
        ),
    ]);
    write(
        root.path(),
        "source/hidden/tide.nt",
        "<https://example.org/tide/High> \
         <http://www.w3.org/2000/01/rdf-schema#label> \"High tide\"@en .\n",
    );
    write(root.path(), "source/.grapharchignore", "hidden\n");
    build(root.path())?;
    let graph =
        std::fs::read_to_string(root.path().join("output/documentation.nq"))?;
    assert!(graph.contains("High tide"));
    assert!(graph.contains("\"Berth\"@en"));
    Ok(())
}

#[test]
fn projects_between_which_nothing_decides_leave_the_defaults() -> Result<()> {
    let root = harbour(&[
        (
            "a/about.ttl",
            "[] a ga:Project ; dct:title \"First\" .\n",
        ),
        (
            "b/about.ttl",
            "[] a ga:Project ; dct:title \"Second\" .\n",
        ),
    ]);
    let log = build(root.path())?;
    let home = home(root.path());
    assert!(
        !home.contains("First") && !home.contains("Second"),
        "{home}"
    );
    for part in ["competing-grapharch-projects", "a/about.ttl", "b/about.ttl"] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    Ok(())
}

/// A copied file may be for another release, or refer to what was not copied.
#[test]
fn a_strange_file_with_mistakes_does_not_end_the_build() -> Result<()> {
    let root = harbour(&[(
        "docs/newer.ttl",
        "<urn:n> a ga:Project ; dct:title \"Port of Call\" ; \
         ga:aTermOfALaterRelease true .\n",
    )]);
    let log = build(root.path())?;
    assert!(home(root.path()).contains("Port of Call"));
    assert!(log.contains("aTermOfALaterRelease"), "{log}");

    let root = harbour(&[(
        "docs/partial.ttl",
        "<urn:n> a ga:Project ; dct:title \"Port of Call\" ; ga:documentor \
         <urn:missing> .\n",
    )]);
    let log = build(root.path())?;
    assert!(!home(root.path()).contains("Port of Call"));
    assert!(
        log.contains("unreadable-grapharch-hints"),
        "{log}"
    );
    assert!(log.contains("urn:missing"), "{log}");
    Ok(())
}

/// A submodule describes its own website, in the same words.
#[test]
fn a_repository_inside_the_sources_says_nothing_about_the_website() -> Result<()>
{
    let root = harbour(&[
        (
            "parts/lighthouse/docs/site.ttl",
            "[] a ga:Project ; dct:title \"Lighthouse\" ; \
             ga:excludeSourcePath \"drafts\" .\n",
        ),
        (
            "parts/lighthouse/docs/targets.ttl",
            "<urn:l:project> a ga:Project ; dct:title \"Lamp\" ; ga:target \
             <urn:l:target> .\n<urn:l:scope> a ga:Scope .\n<urn:l:target> a \
             ga:Target ; ga:scope <urn:l:scope> ; ga:renderer \
             ga:WebsiteRenderer ; ga:destination \"lamp\" ; ga:profile \
             <urn:l:profile> .\n<urn:l:profile> a ga:Profile .\n",
        ),
    ]);
    write(
        root.path(),
        "source/parts/lighthouse/README.md",
        "# Keeper\n",
    );
    for arguments in [&["init", "--quiet"][..], &["add", "README.md"], &[
        "-c",
        "user.name=Keeper",
        "-c",
        "user.email=keeper@example.org",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "--quiet",
        "--no-verify",
        "--message",
        "Light the lamp",
    ]] {
        let git = Command::new("git")
            .args(arguments)
            .current_dir(root.path().join("source/parts/lighthouse"))
            .status()?;
        ensure!(git.success());
    }
    build(root.path())?;
    let home = home(root.path());
    assert!(!home.contains("Lighthouse"), "{home}");
    assert!(!home.contains("Lamp"), "{home}");
    assert!(has_draft(root.path()));
    assert!(
        root.path()
            .join("output/site/parts/lighthouse/index.html")
            .is_file(),
        "the pages of the repository are published as before"
    );
    // The project may ask for it.
    write(
        root.path(),
        "source/.grapharch/project.ttl",
        &format!(
            "{PREFIXES}[] a ga:Project ; ga:definitions \
             \"parts/lighthouse/docs/site.ttl\" .\n"
        ),
    );
    build(root.path())?;
    assert!(!has_draft(root.path()));
    Ok(())
}

const HOME: &str = "---\ngrapharch:\n  site:\n    title: Port of Call\n    \
                    url: https://example.org/port/\n    exclude: \
                    [drafts]\n---\n# Harbour\n";

#[test]
fn the_home_page_states_what_it_wants_of_the_website() -> Result<()> {
    let root = harbour(&[]);
    write(root.path(), "source/README.md", HOME);
    let log = build(root.path())?;
    let page = home(root.path());
    assert!(page.contains("Port of Call"), "{page}");
    assert!(
        page.contains("https://example.org/port/"),
        "{page}"
    );
    assert!(!has_draft(root.path()));
    assert!(!log.contains("grapharch-hint"), "{log}");
    Ok(())
}

#[test]
fn a_page_with_the_address_of_the_home_page_counts_as_one() -> Result<()> {
    let root = harbour(&[]);
    write(
        root.path(),
        "source/project/welcome.md",
        &HOME.replacen("---\n", "---\npermalink: /\n", 1),
    );
    build(root.path())?;
    assert!(home(root.path()).contains("Port of Call"));
    assert!(!has_draft(root.path()));
    Ok(())
}

#[test]
fn rdf_counts_before_the_home_page() -> Result<()> {
    let root = harbour(&[(
        "docs/website.ttl",
        "[] a ga:Project ; dct:title \"Quay\" .\n",
    )]);
    write(root.path(), "source/README.md", HOME);
    let log = build(root.path())?;
    let page = home(root.path());
    assert!(page.contains("Quay"), "{page}");
    // What the RDF says nothing about still counts.
    assert!(
        page.contains("https://example.org/port/"),
        "{page}"
    );
    assert!(!has_draft(root.path()));
    for part in [
        "unusable-grapharch-hint",
        "README.md",
        "Port of Call",
        "docs/website.ttl",
        "Quay",
    ] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    Ok(())
}

#[test]
fn another_page_says_nothing_about_the_website() -> Result<()> {
    let root = harbour(&[]);
    write(root.path(), "source/docs/guide.md", HOME);
    let log = build(root.path())?;
    assert!(!home(root.path()).contains("Port of Call"));
    assert!(has_draft(root.path()));
    for part in ["unusable-grapharch-hint", "docs/guide.md", "home page"] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    Ok(())
}

#[test]
fn a_mistake_in_the_frontmatter_costs_no_page() -> Result<()> {
    let root = harbour(&[]);
    write(
        root.path(),
        "source/README.md",
        "---\ngrapharch:\n  site:\n    titel: Port\n---\n# Low tide\n",
    );
    let log = build(root.path())?;
    assert!(home(root.path()).contains("Low tide"));
    for part in ["unreadable-grapharch-hints", "README.md", "titel"] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    Ok(())
}

/// An overlay names the file of the project that has the website target.
#[test]
fn a_named_project_with_targets_leaves_sources_out() -> Result<()> {
    let project = "<urn:p> a ga:Project ; dct:title \"Harbour\" ; \
                   ga:excludeSourcePath \"drafts\" ; ga:excludeSourcePattern \
                   \"old/**\" ; ga:includeSourcePattern \"kept.md\" ; \
                   ga:scope <urn:s> ; ga:target <urn:t> .\n<urn:s> a ga:Scope \
                   .\n<urn:f> a ga:Profile .\n<urn:t> a ga:Target ; ga:scope \
                   <urn:s> ; ga:profile <urn:f> ; ga:renderer \
                   ga:WebsiteRenderer ; ga:destination \"site\" .\n";
    let overlay = "<urn:o> a ga:SiteOverlay ; ga:definitions \
                   \"publication/site.ttl\" .\n";
    let root = harbour(&[
        (".grapharch/grapharch.ttl", overlay),
        ("publication/site.ttl", project),
    ]);
    write(root.path(), "source/old/a.md", "# Old\n");
    write(root.path(), "source/kept.md", "# Kept\n");
    let log = build(root.path())?;
    let site = root.path().join("output/site");
    assert!(site.join("kept/index.html").is_file());
    assert!(!has_draft(root.path()));
    assert!(!site.join("old/a/index.html").exists());
    for part in ["ga:includeSourcePattern", "publication/site.ttl"] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    Ok(())
}

/// A theme says what is different, and needs no base for the rest.
#[test]
fn a_theme_without_a_base_refines_the_standard_theme() -> Result<()> {
    let theme = |base: &str| {
        harbour(&[(
            ".grapharch/grapharch.ttl",
            &format!(
                "[] a ga:Project ; ga:theme <urn:example:brand> \
                 .\n<urn:example:brand> a ga:Theme ; {base} ga:accent \
                 \"#0b6e4f\" .\n"
            ),
        )])
    };
    let unbased = theme("");
    build(unbased.path())?;
    let standard = theme("ga:baseTheme ga:RepositoryTheme ;");
    build(standard.path())?;
    let style = |root: &Path| {
        std::fs::read_to_string(root.join("output/site/style.css")).unwrap()
    };
    assert!(style(unbased.path()).contains("#0b6e4f"));
    assert_eq!(style(unbased.path()), style(standard.path()));
    Ok(())
}

/// A setting that a build does not use is reported with its file, and not
/// lost. A file that the project does not name can only describe a website.
#[test]
fn settings_that_have_no_effect_are_reported() -> Result<()> {
    let project = "<urn:p> a ga:Project ; dct:title \"Harbour\" ; \
                   ga:contentSource \"drafts\" ; ga:scope <urn:s> ; ga:target \
                   <urn:t> .\n<urn:s> a ga:Scope .\n<urn:f> a ga:Profile \
                   .\n<urn:t> a ga:Target ; ga:scope <urn:s> ; ga:profile \
                   <urn:f> ; ga:renderer ga:WebsiteRenderer ; ga:destination \
                   \"site\" ; ga:releaseVersion \"2.0\" ; ga:tocFrontMatter \
                   true .\n";
    let reported = |log: &str| {
        [
            "ga:contentSource",
            "ga:releaseVersion",
            "ga:tocFrontMatter",
            "ga:destination",
        ]
        .map(|property| {
            log.contains(&format!("the {property} in publication/site.ttl"))
        })
    };
    let root = harbour(&[("publication/site.ttl", project)]);
    let log = build(root.path())?;
    assert_eq!(reported(&log), [true, true, true, false], "{log}");
    let root = harbour(&[
        ("publication/site.ttl", project),
        (
            ".grapharch/grapharch.ttl",
            "<urn:o> a ga:SiteOverlay ; ga:definitions \
             \"publication/site.ttl\" .\n",
        ),
    ]);
    let log = build(root.path())?;
    assert_eq!(
        reported(&log),
        [true, false, true, false],
        "{log}"
    );
    Ok(())
}

/// An excluded path that does not exist is a mistake, unless Git ignores it:
/// then it is what a build writes. A pattern can match nothing.
#[test]
fn an_excluded_path_without_a_file_is_reported() -> Result<()> {
    let excluded = "ga:excludeSourcePath \"drafts\", \"pier/\", \"cache/out\" \
                    ; ga:excludeSourcePattern \"**/none/\"";
    let overlay = format!("[] a ga:SiteOverlay ; {excluded} .\n");
    let project = format!(
        "<urn:p> a ga:Project ; dct:title \"Harbour\" ; ga:contentSource \
         \"docs\" ; {excluded} ; ga:target <urn:t> .\n<urn:s> a ga:Scope \
         .\n<urn:f> a ga:Profile .\n<urn:t> a ga:Target ; dct:title \
         \"Harbour\" ; ga:scope <urn:s> ; ga:profile <urn:f> ; ga:renderer \
         ga:WebsiteRenderer ; ga:destination \"site\" .\n"
    );
    for definitions in [overlay, project] {
        let root = harbour(&[(".grapharch/grapharch.ttl", &definitions)]);
        write(root.path(), "source/docs/index.md", "# Harbour\n");
        write(root.path(), "source/docs/quay.md", "# Quay\n");
        write(root.path(), "source/.gitignore", "out/\n");
        let log = build(root.path())?;
        let reported: Vec<_> = log
            .lines()
            .filter(|line| {
                line.starts_with("warning: ") &&
                    line.contains("ga:excludeSource")
            })
            .collect();
        assert_eq!(reported.len(), 1, "{log}");
        assert!(
            reported[0].contains(".grapharch/grapharch.ttl") &&
                reported[0].contains("\"pier/\""),
            "{log}"
        );
    }
    Ok(())
}
