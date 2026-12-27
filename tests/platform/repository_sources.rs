#[tokio::test]
async fn family_cli_supports_local_and_github_repository_sources()
-> anyhow::Result<()> {
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "build-family", "--help"])
        .output()
        .await?;
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout)?;
    assert!(
        help.contains("--local-repository"),
        "local repo must be a first-class source"
    );
    assert!(
        help.contains("--github"),
        "GitHub repo must be a first-class source"
    );
    assert!(
        help.contains("--git-ref"),
        "remote builds must select a revision"
    );
    Ok(())
}

fn git(path: &std::path::Path, args: &[&str]) -> anyhow::Result<String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(path)
        .args(args)
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "git fixture failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
fn repository() -> anyhow::Result<tempfile::TempDir> {
    let temp = tempfile::tempdir()?;
    git(temp.path(), &["init", "-b", "main"])?;
    git(temp.path(), &[
        "config",
        "user.name",
        "Fixture Committer",
    ])?;
    git(temp.path(), &[
        "config",
        "user.email",
        "committer@example.org",
    ])?;
    std::fs::write(
        temp.path().join("ontology.ttl"),
        "<urn:test:Class> a <http://www.w3.org/2002/07/owl#Class> .\n",
    )?;
    git(temp.path(), &["add", "ontology.ttl"])?;
    git(temp.path(), &[
        "commit",
        "--author",
        "Fixture Author <author@example.org>",
        "-m",
        "Initial ontology",
    ])?;
    Ok(temp)
}

#[tokio::test]
async fn bare_cache_fetches_updates_but_dispatched_collectors_remain_pinned()
-> anyhow::Result<()> {
    use {
        grapharch_collectors_git::git::remote_repository,
        grapharch_core::{
            dataset::Dataset,
            file_identity::testing::graph_writer,
        },
    };
    let origin = repository()?;
    let url = url::Url::from_directory_path(origin.path())
        .unwrap()
        .to_string();
    let cache = tempfile::tempdir()?;
    let first = remote_repository(
        &grapharch_core::network::Network::online(),
        &url,
        "main",
        cache.path(),
        "urn:test:project",
    )
    .await?;
    assert!(
        !first.root.join("ontology.ttl").exists(),
        "bare cache must not create a checkout"
    );
    assert!(gix::open(&first.root)?.is_bare());
    assert_eq!(first.files.len(), 1);
    std::fs::write(
        origin.path().join("ontology.ttl"),
        "<urn:test:Updated> a <http://www.w3.org/2002/07/owl#Class> .\n",
    )?;
    git(origin.path(), &[
        "commit",
        "-am",
        "Updated ontology",
    ])?;
    let second = remote_repository(
        &grapharch_core::network::Network::online(),
        &url,
        "main",
        cache.path(),
        "urn:test:project",
    )
    .await?;
    assert_eq!(
        first.root, second.root,
        "repeat runs must reuse the cache"
    );
    assert_ne!(first.commit, second.commit);
    assert!(
        remote_repository(
            &grapharch_core::network::Network::online(),
            &url,
            "refs/heads/does-not-exist",
            cache.path(),
            "urn:test:project"
        )
        .await
        .is_err(),
        "missing refs must not silently reuse a stale cached ref"
    );
    let historical = remote_repository(
        &grapharch_core::network::Network::online(),
        &url,
        &first.commit,
        cache.path(),
        "urn:test:project",
    )
    .await?;
    assert_eq!(
        historical.commit, first.commit,
        "explicit commit IDs must stay pinned"
    );
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 1024 * 1024)?;
    first.files[0].collect(&writer).await?;
    first.provenance.collect(&writer).await?;
    drop(writer);
    worker.await??;
    let mut original = dataset.select("SELECT ?g WHERE {GRAPH ?g {<urn:test:Class> a <http://www.w3.org/2002/07/owl#Class>}}".into()).await?;
    assert!(
        original.next().await?.is_some(),
        "first job must still read its pinned blob after a subsequent fetch"
    );
    let mut authors = dataset.select("SELECT ?role ?name WHERE {GRAPH ?g {?attribution <http://www.w3.org/ns/prov#hadRole> ?role ; <http://www.w3.org/ns/prov#agent> ?agent . ?agent <http://xmlns.com/foaf/0.1/name> ?name}}".into()).await?;
    let mut names = Vec::new();
    while let Some(row) = authors.next().await? {
        names.push(format!("{} {}", row["role"], row["name"]));
    }
    assert!(
        names
            .iter()
            .any(|s| s.contains("author") && s.contains("Fixture Author"))
    );
    assert!(names.iter().any(|s| {
        s.contains("committer") && s.contains("Fixture Committer")
    }));
    assert_eq!(
        git(origin.path(), &["status", "--porcelain"])?,
        ""
    );
    Ok(())
}

#[tokio::test]
async fn local_clone_scan_observes_head_without_mutating_uncommitted_files()
-> anyhow::Result<()> {
    let origin = repository()?;
    std::fs::write(
        origin.path().join("ontology.ttl"),
        "uncommitted edit",
    )?;
    let scan = grapharch_collectors_git::git::local_repository(
        origin.path(),
        "urn:test:project",
    )
    .await?;
    assert_eq!(scan.root, origin.path().canonicalize()?);
    assert_eq!(
        scan.commit,
        git(origin.path(), &["rev-parse", "HEAD"])?
    );
    assert_eq!(
        std::fs::read_to_string(origin.path().join("ontology.ttl"))?,
        "uncommitted edit"
    );
    Ok(())
}

#[tokio::test]
async fn local_working_tree_and_cached_remote_feed_the_same_family_pipeline()
-> anyhow::Result<()> {
    use grapharch::{
        app::ontology_family,
        registry::renderers::{PublishOutcome, Publisher},
    };
    let origin = repository()?;
    let ontology = r#"@prefix owl:<http://www.w3.org/2002/07/owl#> . @prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> . @prefix sh:<http://www.w3.org/ns/shacl#> . @prefix gov:<https://ekgf.org/ontology/artifact-governance#> .
<urn:family> a gov:Family; rdfs:label "Example family"@en .
<https://example.org/vocab#> a owl:Ontology; gov:inFamily <urn:family>; rdfs:label "Example ontology"@en; sh:declare [sh:prefix "ex";sh:namespace "https://example.org/vocab#"] .
<https://example.org/vocab#Class> a owl:Class;rdfs:label "Example class"@en;rdfs:comment "The source class."@en ."#;
    std::fs::write(origin.path().join("ontology.ttl"), ontology)?;
    git(origin.path(), &["commit", "-am", "Define family"])?;
    let definitions = tempfile::tempdir()?;
    let config = definitions.path().join("project.ttl");
    std::fs::write(
        &config,
        r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> . @prefix pub:<https://ekgf.org/ontology/artifact-publication#> . @prefix dct:<http://purl.org/dc/terms/> .
<urn:project> a ga:Project;ga:target <urn:target> . <urn:scope> a ga:Scope . <urn:profile> a ga:Profile;pub:publishesFamily <urn:family> .
<urn:target> a ga:Target;dct:title "Example reference";dct:description "A repository-backed reference.";<http://www.w3.org/2000/01/rdf-schema#comment> "A test documentation preview.";ga:scope <urn:scope>;ga:profile <urn:profile>;ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "target";ga:destination "specification";ga:thisVersion <https://example.org/reference/>;ga:latestVersion <https://example.org/reference/>;ga:license <https://creativecommons.org/publicdomain/zero/1.0/>;ga:publicationStatus "Draft";ga:publicationDate "2026-10-25"^^<http://www.w3.org/2001/XMLSchema#date>;ga:publisher <urn:authority> .
<urn:authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <https://ekgf.org/ontology/grapharch#slug> "example";<http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en;ga:shortName "Example" ."#,
    )?;
    std::fs::write(origin.path().join("ontology.ttl"),format!("{ontology}\n<https://example.org/vocab#Draft> a owl:NamedIndividual,<https://example.org/vocab#Class>;rdfs:label \"Draft example\"@en;rdfs:comment \"An uncommitted individual.\"@en ."))?;
    let local = ontology_family::collect_repository(
        origin.path(),
        &config,
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    assert_eq!(
        local.term_count, 2,
        "local mode must include working-tree edits"
    );
    let cache = tempfile::tempdir()?;
    let url = url::Url::from_directory_path(origin.path())
        .unwrap()
        .to_string();
    let remote = ontology_family::collect_remote(
        &grapharch_core::network::Network::online(),
        &url,
        "main",
        cache.path(),
        &config,
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    assert_eq!(
        remote.term_count, 1,
        "remote mode must use the committed tree"
    );
    std::fs::remove_dir_all(origin.path())?;
    std::fs::remove_dir_all(cache.path())?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(local.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&local.plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    assert!(html.contains("Named Individuals"));
    assert!(html.contains("Draft example"));
    assert!(html.contains("Example ontology"));
    Ok(())
}

#[tokio::test]
async fn pinned_git_markdown_reads_develop_and_never_falls_back_to_main()
-> anyhow::Result<()> {
    use {
        grapharch_collectors_git::git::{GitMarkdownFile, remote_repository},
        grapharch_core::{
            Collector,
            dataset::Dataset,
            file_identity::testing::graph_writer,
            view::RevisionView,
        },
        oxrdf::NamedNode,
    };
    let source = repository()?;
    std::fs::write(
        source.path().join("README.md"),
        "---\ntitle: Main trap\npermalink: /\n---\n# MAIN MUST NOT BE \
         COLLECTED\n",
    )?;
    std::fs::write(
        source.path().join("main-only.md"),
        "Never fall back here",
    )?;
    git(source.path(), &[
        "add",
        "README.md",
        "main-only.md",
    ])?;
    git(source.path(), &[
        "commit",
        "-m",
        "Main-only content",
    ])?;
    git(source.path(), &["checkout", "-b", "develop"])?;
    std::fs::remove_file(source.path().join("main-only.md"))?;
    std::fs::write(
        source.path().join("README.md"),
        "---\ntitle: Develop guide\npermalink: /\n---\n# Develop revision \
         one\n",
    )?;
    std::fs::write(
        source.path().join("plain.md"),
        "# Native Markdown body\n",
    )?;
    git(source.path(), &["add", "-A"])?;
    git(source.path(), &["commit", "-m", "Develop guide"])?;
    let remote = tempfile::tempdir()?;
    git(source.path(), &[
        "clone",
        "--bare",
        ".",
        remote.path().to_str().unwrap(),
    ])?;
    let url = url::Url::from_directory_path(remote.path())
        .unwrap()
        .to_string();
    let cache = tempfile::tempdir()?;
    let first = remote_repository(
        &grapharch_core::network::Network::online(),
        &url,
        "develop",
        cache.path(),
        "urn:test:project",
    )
    .await?;
    let blob = first.blob(std::path::Path::new("README.md")).await?;
    assert!(
        remote_repository(
            &grapharch_core::network::Network::online(),
            &url,
            "missing-branch",
            cache.path(),
            "urn:test:project"
        )
        .await
        .is_err()
    );
    assert!(!first.root.join("README.md").exists());
    assert!(
        first
            .blob(std::path::Path::new("main-only.md"))
            .await
            .is_err()
    );
    assert!(
        first
            .blob(std::path::Path::new("../README.md"))
            .await
            .is_err()
    );
    assert!(blob.bytes(1).await.is_err());
    std::fs::write(
        source.path().join("README.md"),
        "---\ntitle: Develop guide\npermalink: /\n---\n# Develop revision \
         two\n",
    )?;
    git(source.path(), &[
        "commit",
        "-am",
        "Update develop",
    ])?;
    git(source.path(), &[
        "push",
        remote.path().to_str().unwrap(),
        "develop",
    ])?;
    let second = remote_repository(
        &grapharch_core::network::Network::online(),
        &url,
        "develop",
        cache.path(),
        "urn:test:project",
    )
    .await?;
    assert_eq!(first.root, second.root);
    assert_ne!(first.commit, second.commit);
    assert!(
        String::from_utf8(blob.bytes(65536).await?)?.contains("revision one")
    );
    assert!(
        String::from_utf8(
            second
                .blob(std::path::Path::new("README.md"))
                .await?
                .bytes(65536)
                .await?
        )?
        .contains("revision two")
    );
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 4, 4 * 1024 * 1024)?;
    first.provenance.collect(&writer).await?;
    GitMarkdownFile::new(
        blob.clone(),
        "urn:markdown",
        NamedNode::new("urn:guide")?,
        true,
    )?
    .collect(&writer)
    .await?;
    let plain = first.blob(std::path::Path::new("plain.md")).await?;
    GitMarkdownFile::new(
        plain.clone(),
        "urn:plain-markdown",
        NamedNode::new("urn:plain-guide")?,
        true,
    )?
    .with_page_hints("Source-owned page title".into(), "guide/".into())?
    .collect(&writer)
    .await?;
    let snapshot = dataset.snapshot_for("urn:test:project").await?;
    let view = RevisionView::new(dataset, snapshot);
    assert!(
        view.text(&NamedNode::new("urn:guide")?, "body")
            .await?
            .contains("revision one")
    );
    let mut provenance = view
        .objects_by(
            &NamedNode::new(blob.source())?,
            &NamedNode::new("http://www.w3.org/ns/prov#wasDerivedFrom")?,
        )
        .await?;
    assert!(provenance.next().await?.is_some());
    assert!(blob.location().contains(&first.commit));
    assert_eq!(
        view.text(&NamedNode::new("urn:plain-guide")?, "route")
            .await?,
        "guide/"
    );
    assert!(
        view.text(&NamedNode::new("urn:plain-guide")?, "body")
            .await?
            .contains("Native Markdown body")
    );
    let mut revisions = Vec::new();
    for route in ["guide/", "other/"] {
        let collector = GitMarkdownFile::new(
            plain.clone(),
            "urn:plain-markdown",
            NamedNode::new("urn:plain-guide")?,
            true,
        )?
        .with_page_hints("Source-owned page title".into(), route.into())?;
        let mut stream = writer
            .begin_pending(
                "urn:test:project",
                "urn:plain-markdown",
                plain.source(),
            )
            .await?;
        revisions.push(collector.produce(&mut stream).await?);
        stream.abort().await?;
    }
    assert_ne!(
        revisions[0], revisions[1],
        "source-owned page hints must participate in revision identity"
    );
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn git_blob_collectors_preserve_and_normalize_native_module_hints()
-> anyhow::Result<()> {
    use {
        grapharch_collectors_git::git::remote_repository,
        grapharch_core::{
            collect_all,
            dataset::Dataset,
            file_identity::testing::graph_writer,
        },
    };
    let repo = repository()?;
    std::fs::write(repo.path().join("modules.ttl"),"<urn:module> a <https://spec.edmcouncil.org/fibo/ontology/FND/Utilities/AnnotationVocabulary/Module>; <http://purl.org/dc/terms/hasPart> <urn:ontology> .")?;
    git(repo.path(), &["add", "modules.ttl"])?;
    git(repo.path(), &["commit", "-m", "Declare a module"])?;
    let cache = tempfile::tempdir()?;
    let url = url::Url::from_directory_path(repo.path())
        .unwrap()
        .to_string();
    let scan = remote_repository(
        &grapharch_core::network::Network::online(),
        &url,
        "main",
        cache.path(),
        "urn:module:project",
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 2, 1024 * 1024)?;
    collect_all(scan.files, &writer, 2).await?;
    let snapshot = dataset.snapshot().await?;
    assert!(
        dataset
            .contains(
                &snapshot,
                oxrdf::Quad::new(
                    oxrdf::NamedNode::new("urn:module")?,
                    grapharch_core::namespace::term("moduleMember"),
                    oxrdf::NamedNode::new("urn:ontology")?,
                    oxrdf::GraphName::DefaultGraph
                )
            )
            .await?
    );
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn provenance_keeps_five_recent_commits_and_only_current_exact_tags()
-> anyhow::Result<()> {
    use {
        grapharch_collectors_git::git::{local_repository, remote_repository},
        grapharch_core::{
            dataset::Dataset,
            file_identity::testing::graph_writer,
        },
    };
    let origin = repository()?;
    for i in 1..7 {
        git(origin.path(), &[
            "-c",
            &format!("user.name=Committer {i}"),
            "commit",
            "--allow-empty",
            "-m",
            &format!("Change {i}"),
        ])?;
    }
    git(origin.path(), &[
        "tag",
        "-a",
        "preview",
        "-m",
        "Annotated preview",
    ])?;
    git(origin.path(), &["tag", "lightweight"])?;
    git(origin.path(), &["tag", "older", "HEAD~1"])?;
    let cache = tempfile::tempdir()?;
    let url = url::Url::from_directory_path(origin.path())
        .unwrap()
        .to_string();
    let first = remote_repository(
        &grapharch_core::network::Network::online(),
        &url,
        "main",
        cache.path(),
        "urn:test:project",
    )
    .await?;
    let read = async |collector: &std::sync::Arc<
        dyn grapharch_core::Collector,
    >|
           -> anyhow::Result<(usize, Vec<String>)> {
        let dataset = Dataset::memory()?;
        let (writer, worker) = graph_writer(dataset.clone(), 8, 1024 * 1024)?;
        collector.collect(&writer).await?;
        drop(writer);
        worker.await??;
        let mut rows = dataset.select("SELECT DISTINCT ?commit WHERE {GRAPH ?g {?commit <http://www.w3.org/ns/prov#generatedAtTime> ?time}}".into()).await?;
        let mut count = 0;
        while rows.next().await?.is_some() {
            count += 1;
        }
        let mut rows = dataset.select("SELECT DISTINCT ?tag WHERE {GRAPH ?g {?commit <https://schema.org/version> ?tag}} ORDER BY ?tag".into()).await?;
        let mut tags = Vec::new();
        while let Some(row) = rows.next().await? {
            tags.push(row["tag"].to_string());
        }
        Ok((count, tags))
    };
    let (count, tags) = read(&first.provenance).await?;
    assert_eq!(count, 5);
    assert_eq!(tags, ["\"lightweight\"", "\"preview\""]);
    git(origin.path(), &[
        "tag",
        "-f",
        "lightweight",
        "HEAD~1",
    ])?;
    git(origin.path(), &["tag", "-d", "preview"])?;
    let second = remote_repository(
        &grapharch_core::network::Network::online(),
        &url,
        "main",
        cache.path(),
        "urn:test:project",
    )
    .await?;
    assert_eq!(first.commit, second.commit);
    assert!(
        read(&second.provenance).await?.1.is_empty(),
        "moving/deleted tags must not persist in cached provenance"
    );
    assert_eq!(
        read(&first.provenance).await?.1,
        tags,
        "dispatched metadata stays pinned"
    );
    git(origin.path(), &[
        "remote",
        "add",
        "origin",
        "https://secret:password@github.com/example/ontology.git",
    ])?;
    let local = local_repository(origin.path(), "urn:test:project").await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 1024 * 1024)?;
    local.provenance.collect(&writer).await?;
    drop(writer);
    worker.await??;
    let mut rows = dataset.select("SELECT ?url WHERE {GRAPH ?g {?repo <https://schema.org/codeRepository> ?url}}".into()).await?;
    assert_eq!(
        rows.next().await?.unwrap()["url"].to_string(),
        "<https://github.com/example/ontology>"
    );
    Ok(())
}

#[tokio::test]
async fn shallow_local_provenance_stops_at_the_recorded_shallow_boundary()
-> anyhow::Result<()> {
    use {
        grapharch_collectors_git::git::local_repository,
        grapharch_core::{
            dataset::Dataset,
            file_identity::testing::graph_writer,
        },
    };
    let origin = repository()?;
    git(origin.path(), &[
        "commit",
        "--allow-empty",
        "-m",
        "Second commit",
    ])?;
    let checkout = tempfile::tempdir()?;
    let url = url::Url::from_directory_path(origin.path())
        .unwrap()
        .to_string();
    git(checkout.path(), &[
        "clone",
        "--depth=1",
        &url,
        "checkout",
    ])?;
    let scan = local_repository(
        &checkout.path().join("checkout"),
        "urn:test:project",
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 1024 * 1024)?;
    scan.provenance.collect(&writer).await?;
    drop(writer);
    worker.await??;
    let mut rows = dataset.select("SELECT DISTINCT ?commit WHERE {GRAPH ?g {?commit <http://www.w3.org/ns/prov#generatedAtTime> ?time}}".into()).await?;
    assert!(rows.next().await?.is_some());
    assert!(rows.next().await?.is_none());
    Ok(())
}

#[tokio::test]
async fn local_origin_paths_are_resolved_from_the_checkout_not_the_process_directory()
-> anyhow::Result<()> {
    let checkout = repository()?;
    let upstream = repository()?;
    let relative = format!(
        "../{}",
        upstream.path().file_name().unwrap().to_str().unwrap()
    );
    git(checkout.path(), &[
        "remote", "add", "origin", &relative,
    ])?;
    let scan = grapharch_collectors_git::git::local_repository(
        checkout.path(),
        "urn:test:project",
    )
    .await?;
    // A repository on this machine is published by its name only.
    let expected = upstream.path().file_name().unwrap().to_str().unwrap();
    assert_eq!(scan.origin().as_str(), expected);
    let dataset = grapharch_core::dataset::Dataset::memory()?;
    let (writer, worker) =
        grapharch_core::file_identity::testing::graph_writer(
            dataset.clone(),
            8,
            1024 * 1024,
        )?;
    scan.provenance.collect(&writer).await?;
    drop(writer);
    worker.await??;
    let mut rows = dataset.select("SELECT ?name WHERE {GRAPH ?g {?repo a <https://schema.org/SoftwareSourceCode> ; <http://purl.org/dc/terms/identifier> ?name FILTER NOT EXISTS {?repo <https://schema.org/codeRepository> ?url}}}".into()).await?;
    assert_eq!(
        rows.next().await?.unwrap()["name"].to_string(),
        format!("\"{expected}\"")
    );
    Ok(())
}
