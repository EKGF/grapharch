use {
    super::{Checkouts, PinnedTree},
    crate::git::{RepositoryOrigin, documentation_source},
    anyhow::{Result, ensure},
    grapharch_core::{
        dataset::Dataset,
        file_identity::{FileIdentifier, FileScope, IdentifiedFile},
        repository::project::ProjectIri,
        source_file::SourceRoot,
        writer::GraphWriter,
    },
    oxrdf::NamedNode,
    std::path::{Path, PathBuf},
    tempfile::TempDir,
    tokio::{fs, process::Command},
};

const REMOTE: &str = "https://github.com/example/harbour";
const LIBRARY: &str = "https://github.com/example/quay";

/// A directory to check repositories out in.
struct Desk(TempDir);

impl Desk {
    fn new() -> Result<Self> { Ok(Self(tempfile::tempdir()?)) }

    fn at(&self, name: &str) -> PathBuf { self.0.path().join(name) }

    /// A repository in the directory `name`, with one committed file.
    async fn repository(
        &self,
        name: &str,
        remote: Option<&str>,
    ) -> Result<PathBuf> {
        let root = self.at(name);
        fs::create_dir_all(&root).await?;
        git(&root, &["init", "--quiet"]).await?;
        if let Some(remote) = remote {
            git(&root, &["remote", "add", "origin", remote]).await?;
        }
        put(&root, "model/berth.ttl").await?;
        commit(&root).await?;
        Ok(root)
    }
}

async fn git(root: &Path, arguments: &[&str]) -> Result<()> {
    let done = Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.org"])
        .args(["-c", "commit.gpgsign=false"])
        .args(arguments)
        .current_dir(root)
        .output()
        .await?;
    ensure!(
        done.status.success(),
        "git {arguments:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    Ok(())
}

async fn put(root: &Path, path: &str) -> Result<()> {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).await?;
    Ok(fs::write(file, path).await?)
}

async fn commit(root: &Path) -> Result<()> {
    git(root, &["add", "--all"]).await?;
    git(root, &[
        "commit",
        "--quiet",
        "--no-verify",
        "-m",
        "x",
    ])
    .await
}

fn declared() -> NamedNode {
    NamedNode::new_unchecked("https://example.org/harbour")
}

/// The file at `path` in a build of `project` from `root`.
async fn file(
    project: &NamedNode,
    root: &Path,
    path: &str,
) -> Result<IdentifiedFile> {
    Checkouts::of(project, root)
        .await?
        .identify(&root.join(path))
        .await
}

#[tokio::test]
async fn a_file_is_the_same_in_every_checkout_and_pinned() -> Result<()> {
    let desk = Desk::new()?;
    let pinned = documentation_source(
        &format!("{REMOTE}.git"),
        Path::new("model/berth.ttl"),
    )
    .await?;
    for (name, remote) in [
        ("one", REMOTE),
        ("two", "git@github.com:example/harbour.git"),
    ] {
        let root = desk.repository(name, Some(remote)).await?;
        for project in [declared(), ProjectIri::local().into()] {
            let found = file(&project, &root, "model/berth.ttl").await?;
            assert_eq!(found.iri.as_str(), pinned);
            assert_eq!(found.path, "model/berth.ttl");
        }
        // The path starts at the repository, not at the sources.
        let model = root.join("model");
        let found = file(&declared(), &model, "berth.ttl").await?;
        assert_eq!(found.iri.as_str(), pinned);
        assert_eq!(found.path, "model/berth.ttl");
    }
    Ok(())
}

#[tokio::test]
async fn a_file_of_a_submodule_belongs_to_the_submodule() -> Result<()> {
    let desk = Desk::new()?;
    let library = desk.repository("quay", None).await?;
    let root = desk.repository("harbour", Some(REMOTE)).await?;
    git(&root, &[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "--quiet",
        "add",
        library.to_str().unwrap(),
        "library/quay",
    ])
    .await?;
    let inside = "library/quay/model/berth.ttl";
    let own = file(&declared(), &root, "model/berth.ttl").await?;
    let local = file(&declared(), &root, inside).await?;
    assert_eq!(local.path, "model/berth.ttl");
    assert_ne!(local.iri, own.iri);
    git(&root.join("library/quay"), &[
        "remote", "set-url", "origin", LIBRARY,
    ])
    .await?;
    let public = file(&declared(), &root, inside).await?;
    assert_eq!(
        public.iri,
        RepositoryOrigin::of(LIBRARY)?.file("model/berth.ttl")
    );
    Ok(())
}

#[tokio::test]
async fn a_submodule_without_an_address_is_a_source_of_its_project()
-> Result<()> {
    let desk = Desk::new()?;
    let root = desk.repository("harbour", None).await?;
    for place in ["quay", "berth"] {
        desk.repository(&format!("harbour/library/{place}/x"), None)
            .await?;
    }
    let project = declared();
    let quay = file(&project, &root, "library/quay/x/model/berth.ttl").await?;
    let berth =
        file(&project, &root, "library/berth/x/model/berth.ttl").await?;
    assert_ne!(quay.iri, berth.iri);
    Ok(())
}

#[tokio::test]
async fn a_commit_keeps_the_identifier_and_a_new_name_changes_it() -> Result<()>
{
    let desk = Desk::new()?;
    let root = desk.repository("harbour", Some(REMOTE)).await?;
    put(&root, "model/quay.ttl").await?;
    let new = file(&declared(), &root, "model/quay.ttl").await?;
    commit(&root).await?;
    assert_eq!(
        file(&declared(), &root, "model/quay.ttl").await?,
        new
    );
    git(&root, &[
        "mv",
        "model/quay.ttl",
        "model/wharf.ttl",
    ])
    .await?;
    let renamed = file(&declared(), &root, "model/wharf.ttl").await?;
    assert_ne!(renamed.iri, new.iri);
    Ok(())
}

#[tokio::test]
async fn a_path_is_spelled_as_git_spells_it() -> Result<()> {
    let desk = Desk::new()?;
    let root = desk.repository("harbour", Some(REMOTE)).await?;
    // The same name with its letter in one part, and in two.
    let (composed, decomposed) =
        ("model/qua\u{ef}.ttl", "model/quai\u{308}.ttl");
    for recorded in [false, true] {
        fs::write(root.join(decomposed), "x").await?;
        if recorded {
            commit(&root).await?;
        }
        let found = file(&declared(), &root, decomposed).await?;
        if fs::try_exists(root.join(composed)).await? {
            assert_eq!(found.path, composed, "recorded: {recorded}");
            assert_eq!(file(&declared(), &root, composed).await?, found);
        } else {
            assert_eq!(found.path, decomposed);
        }
    }
    if fs::try_exists(root.join("MODEL/Berth.ttl")).await? {
        for path in ["MODEL/Berth.ttl", "model/BERTH.TTL"] {
            let found = file(&declared(), &root, path).await?;
            assert_eq!(found.path, "model/berth.ttl");
        }
        // Another directory entry, which Git still knows by its old case.
        fs::rename(root.join("model"), root.join("Model")).await?;
        put(&root, "Model/new.ttl").await?;
        for (path, spelled) in [
            ("Model/berth.ttl", "model/berth.ttl"),
            ("Model/new.ttl", "model/new.ttl"),
        ] {
            let found = file(&declared(), &root, path).await?;
            assert_eq!(found.path, spelled);
        }
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_to_a_file_is_a_file_and_a_link_to_a_directory_is_not()
-> Result<()> {
    let desk = Desk::new()?;
    let root = desk.repository("harbour", Some(REMOTE)).await?;
    fs::symlink("berth.ttl", root.join("model/link.ttl")).await?;
    fs::symlink("model", root.join("linked")).await?;
    let berth = file(&declared(), &root, "model/berth.ttl").await?;
    let link = file(&declared(), &root, "model/link.ttl").await?;
    assert_eq!(link.path, "model/link.ttl");
    assert_ne!(link.iri, berth.iri);
    assert_eq!(
        file(&declared(), &root, "linked/berth.ttl").await?,
        berth
    );
    // The checkout itself may be found through a link.
    let spelled = desk.at("spelled");
    fs::symlink(&root, &spelled).await?;
    assert_eq!(
        file(&declared(), &spelled, "model/berth.ttl").await?,
        berth
    );
    Ok(())
}

#[tokio::test]
async fn without_a_remote_only_a_declared_project_is_the_same_elsewhere()
-> Result<()> {
    let desk = Desk::new()?;
    let one = desk.repository("one", None).await?;
    let two = desk.repository("two", None).await?;
    let plain = desk.at("three");
    put(&plain, "model/berth.ttl").await?;
    let path = "model/berth.ttl";
    let known = file(&declared(), &one, path).await?;
    let other = NamedNode::new_unchecked("https://example.org/other");
    let local: NamedNode = ProjectIri::local().into();
    for root in [&two, &plain] {
        assert_eq!(file(&declared(), root, path).await?, known);
        assert_ne!(file(&other, root, path).await?, known);
        assert_ne!(
            file(&local, root, path).await?.iri,
            file(&local, &one, path).await?.iri
        );
    }
    // The known limit: the name of a directory is all there is.
    let copy = desk.repository("elsewhere/one", None).await?;
    assert_eq!(
        file(&local, &copy, path).await?,
        file(&local, &one, path).await?
    );
    Ok(())
}

#[tokio::test]
async fn a_file_outside_the_sources_is_known_by_the_way_to_it() -> Result<()> {
    let desk = Desk::new()?;
    let root = desk.repository("harbour", None).await?;
    let beside = desk.repository("quay", None).await?;
    put(&desk.at("loose"), "a.ttl").await?;
    let files = Checkouts::of(&declared(), &root).await?;
    for (path, source, relative) in [
        (
            beside.join("model/berth.ttl"),
            "../quay",
            "model/berth.ttl",
        ),
        (desk.at("loose/a.ttl"), "../loose", "a.ttl"),
    ] {
        let file = files.identify(&path).await?;
        let scope = FileScope::of_source(&declared(), source, "unused");
        assert_eq!(file.iri, scope.file(relative));
        assert_eq!(file.path, relative);
        // Another way to the same file, and one through a linked directory.
        let within = path.strip_prefix(desk.at(""))?;
        #[cfg(unix)]
        let linked = desk.at("linked");
        #[cfg(unix)]
        fs::symlink(desk.at(""), &linked).await?;
        #[cfg(not(unix))]
        let linked = desk.at("");
        for spelled in
            [root.join("model/../..").join(within), linked.join(within)]
        {
            assert_eq!(files.identify(&spelled).await?, file);
        }
        #[cfg(unix)]
        fs::remove_file(&linked).await?;
    }
    let error = files.identify(&root.join("absent.ttl")).await.unwrap_err();
    let told = format!("{error:#}");
    assert!(
        told.contains("cannot identify absent.ttl"),
        "{told}"
    );
    git(&beside, &["remote", "add", "origin", LIBRARY]).await?;
    let files = Checkouts::of(&declared(), &root).await?;
    assert_eq!(
        files.identify(&beside.join("model/berth.ttl")).await?.iri,
        RepositoryOrigin::of(LIBRARY)?.file("model/berth.ttl")
    );
    Ok(())
}

#[tokio::test]
async fn a_file_in_the_program_is_the_one_in_the_grapharch_repository()
-> Result<()> {
    let desk = Desk::new()?;
    let remote = "git@github.com:EKGF/grapharch.git";
    let root = desk.repository("grapharch", Some(remote)).await?;
    let own = file(&declared(), &root, "model/berth.ttl").await?;
    // It is written out in a directory that is in no repository.
    let written = desk.at("written");
    let (writer, worker) = GraphWriter::spawn(Dataset::memory()?, 1, 4096)?;
    let built_in = SourceRoot::at(&written)
        .built_in("model/berth.ttl", written.join("other/berth.ttl"));
    assert_eq!(writer.file(&built_in).await?, own);
    drop(writer);
    worker.await?
}

#[tokio::test]
async fn a_pinned_file_written_out_is_the_one_in_a_checkout() -> Result<()> {
    let desk = Desk::new()?;
    for (name, remote) in [("harbour", Some(REMOTE)), ("quay", None)] {
        let root = desk.repository(name, remote).await?;
        let own = file(&declared(), &root, "model/berth.ttl").await?;
        let origin = RepositoryOrigin::enclosing(&root).await?;
        let written = desk.at(&format!("written-{name}"));
        put(&written, "model/berth.ttl").await?;
        let tree = PinnedTree::of(&declared(), &origin, &written).await?;
        let found = tree.identify(&written.join("model/berth.ttl")).await?;
        assert_eq!(found, own);
        let other = tree.identify(&root.join("model/berth.ttl")).await;
        assert!(other.is_err(), "a file of another directory");
    }
    Ok(())
}
