use {
    super::{
        Deliverables,
        model::{DeliverableKind, SourceModule},
    },
    crate::manifest::Manifests,
    grapharch_core::repository::forge::ForgeRepository,
    std::path::Path,
};

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

async fn discover(root: &Path) -> Deliverables {
    let manifests = Manifests::read(root).await.unwrap();
    let forge = ForgeRepository::from_remote("https://github.com/Acme/tool")
        .unwrap()
        .unwrap();
    Deliverables::discover(root, &manifests, Some(&forge))
        .await
        .unwrap()
}

fn find(
    deliverables: &Deliverables,
    kind: DeliverableKind,
    name: &str,
) -> super::model::Deliverable {
    deliverables
        .iter()
        .find(|d| d.kind == kind && d.name.as_str() == name)
        .unwrap_or_else(|| {
            panic!(
                "{kind:?} {name} missing from {:#?}",
                deliverables.iter().map(|d| d.key()).collect::<Vec<_>>()
            )
        })
        .clone()
}

#[tokio::test]
async fn rust_crates_and_binaries_come_from_cargo_manifests() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "Cargo.toml",
        concat!(
            "[package]\nname='tool-kit'\nversion='1.2.3'\nlicense='MIT'\n\n",
            "[[bin]]\nname='tk'\npath='src/cli.rs'\n"
        ),
    );
    write(root.path(), "src/lib.rs", "");
    write(root.path(), "src/cli.rs", "fn main() {}");
    write(
        root.path(),
        ".github/workflows/release.yml",
        "on: push\njobs:\n  publish:\n    steps:\n      - name: Publish\n        \
         run: |\n          LOG=$(cargo publish --allow-dirty 2>&1) || rc=$?\n          \
         echo \"cargo publish is done\"\n",
    );
    let found = discover(root.path()).await;
    let krate = find(&found, DeliverableKind::Crate, "tool-kit");
    assert_eq!(
        krate.url.as_ref().unwrap().as_str(),
        "https://crates.io/crates/tool-kit"
    );
    assert_eq!(krate.version.as_ref().unwrap().as_str(), "1.2.3");
    assert_eq!(krate.license.as_ref().unwrap().as_str(), "MIT");
    assert_eq!(krate.sources, [SourceModule::Path(
        super::model::RepositoryPath::try_new("src/lib.rs").unwrap()
    )]);
    assert_eq!(krate.evidence.len(), 2, "{:?}", krate.evidence);
    assert!(
        krate.evidence[1]
            .detail
            .contains("cargo publish --allow-dirty")
    );
    let binary = find(&found, DeliverableKind::Binary, "tk");
    assert_eq!(binary.sources[0].label(), "src/cli.rs");
    // The conventional `src/main.rs` binary does not exist.
    assert!(!found.iter().any(|d| {
        d.kind == DeliverableKind::Binary && d.name.as_str() == "tool-kit"
    }));
}

#[tokio::test]
async fn npm_packages_published_from_a_subdirectory_are_found() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "package.json",
        r#"{"name":"workspace","private":true}"#,
    );
    write(
        root.path(),
        "node/package.json",
        r#"{"name":"@acme/tool","version":"0.7.1","license":"Apache-2.0",
            "bin":{"tool":"./bin/tool.js"}}"#,
    );
    write(
        root.path(),
        ".github/workflows/ci.yml",
        "jobs:\n  npm:\n    steps:\n      - name: Publish to npm\n        \
         working-directory: node\n        run: pnpm publish --access public\n",
    );
    let found = discover(root.path()).await;
    assert!(!found.iter().any(|d| d.name.as_str() == "workspace"));
    let package = find(&found, DeliverableKind::NpmPackage, "@acme/tool");
    assert_eq!(
        package.url.as_ref().unwrap().as_str(),
        "https://www.npmjs.com/package/@acme/tool"
    );
    assert_eq!(
        package.package.as_deref(),
        Some("node/package.json")
    );
    let binary = find(&found, DeliverableKind::Binary, "tool");
    assert_eq!(binary.sources[0].label(), "node/bin/tool.js");
}

#[tokio::test]
async fn python_distributions_and_console_scripts() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "pyproject.toml",
        "[project]\nname='ekg-lib'\nversion='2.0.0'\nlicense='MIT'\n[project.\
         scripts]\nekg = 'ekglib.cli.main:run'\n",
    );
    write(
        root.path(),
        ".github/workflows/publish.yml",
        "jobs:\n  pypi:\n    steps:\n      - uses: \
         pypa/gh-action-pypi-publish@release/v1\n",
    );
    let found = discover(root.path()).await;
    let distribution = find(
        &found,
        DeliverableKind::PythonDistribution,
        "ekg-lib",
    );
    assert_eq!(
        distribution.url.as_ref().unwrap().as_str(),
        "https://pypi.org/project/ekg-lib/"
    );
    assert!(
        distribution
            .evidence
            .iter()
            .any(|e| { e.path.as_str() == ".github/workflows/publish.yml" })
    );
    let script = find(&found, DeliverableKind::Binary, "ekg");
    assert_eq!(script.sources, [SourceModule::PythonModule(
        "ekglib.cli.main".into()
    )]);
}

#[tokio::test]
async fn uv_virtual_project_is_not_a_python_distribution() {
    let root = tempfile::tempdir().unwrap();
    async_fs_io::write_bytes(
        root.path().join("pyproject.toml"),
        b"[project]\nname='documentation'\nversion='1.0.0'\n\
          dependencies=['mkdocs']\n[tool.uv]\npackage=false\n",
    )
    .await
    .unwrap();
    let manifests = Manifests::read(root.path()).await.unwrap();
    let project = manifests.primary().expect("project metadata");
    assert_eq!(project.name.as_str(), "documentation");
    assert!(project.registry_page().is_none());
    let found = Deliverables::discover(root.path(), &manifests, None)
        .await
        .unwrap();
    assert!(
        found
            .iter()
            .all(|item| item.kind != DeliverableKind::PythonDistribution)
    );
}

#[tokio::test]
async fn nested_python_projects_are_found_through_their_publish_step() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "python/pyproject.toml",
        "[project]\nname='dotenvage'\nversion='0.7.1'\n",
    );
    write(
        root.path(),
        ".github/workflows/ci.yml",
        "jobs:\n  all:\n    steps:\n      - name: Publish to PyPI\n        \
         uses: pypa/gh-action-pypi-publish@release/v1\n        with:\n          \
         packages-dir: wheels/\n",
    );
    let found = discover(root.path()).await;
    let distribution = find(
        &found,
        DeliverableKind::PythonDistribution,
        "dotenvage",
    );
    assert_eq!(
        distribution.package.as_deref(),
        Some("python/pyproject.toml")
    );
}

#[tokio::test]
async fn container_images_and_release_assets_come_from_workflows() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "docker/Dockerfile", "FROM scratch\n");
    write(
        root.path(),
        "tools/Dockerfile.dev",
        "FROM scratch\n",
    );
    write(
        root.path(),
        ".github/workflows/release.yml",
        r#"
env:
  IMAGE: ghcr.io/${{ github.repository }}
jobs:
  image:
    steps:
      - id: meta
        uses: docker/metadata-action@v5
        with:
          images: |
            ${{ env.IMAGE }}
            acme/tool
      - uses: docker/build-push-action@v6
        with:
          context: docker
          push: ${{ github.event_name != 'pull_request' }}
          tags: ${{ steps.meta.outputs.tags }}
      - uses: docker/build-push-action@v6
        with:
          push: true
          tags: ${{ secrets.REGISTRY }}/hidden:latest
      - name: Release
        uses: softprops/action-gh-release@v2
        with:
          files: |
            dist/*.zip
            dist/*.sha256
      - run: gh release upload v1 --clobber out/tool.tar.gz
"#,
    );
    let found = discover(root.path()).await;
    let image = find(
        &found,
        DeliverableKind::ContainerImage,
        "ghcr.io/acme/tool",
    );
    assert_eq!(
        image.url.as_ref().unwrap().as_str(),
        "https://github.com/Acme/tool/pkgs/container/tool"
    );
    assert_eq!(image.sources[0].label(), "docker/Dockerfile");
    let hub = find(
        &found,
        DeliverableKind::ContainerImage,
        "docker.io/acme/tool",
    );
    assert_eq!(
        hub.url.as_ref().unwrap().as_str(),
        "https://hub.docker.com/r/acme/tool"
    );
    assert!(!found.iter().any(|d| d.name.as_str().contains("hidden")));
    // A Dockerfile no workflow pushes is still a deliverable, without registry.
    let local = find(
        &found,
        DeliverableKind::ContainerImage,
        "tools/Dockerfile.dev",
    );
    assert!(local.registry.is_none());
    assert!(!found.iter().any(|d| d.name.as_str() == "docker/Dockerfile"));
    for pattern in ["dist/*.zip", "dist/*.sha256", "out/tool.tar.gz"] {
        let asset = find(&found, DeliverableKind::ReleaseAsset, pattern);
        assert_eq!(
            asset.url.as_ref().unwrap().as_str(),
            "https://github.com/Acme/tool/releases"
        );
    }
}

#[tokio::test]
async fn maven_artifacts_come_from_poms_and_their_modules() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "pom.xml",
        "<project><groupId>org.acme</groupId><artifactId>parent</\
         artifactId><version>3.1.0</version><packaging>pom</\
         packaging><modules><module>core</module></modules></project>",
    );
    write(
        root.path(),
        "core/pom.xml",
        "<project><parent><groupId>org.acme</groupId><version>3.1.0</\
         version></parent><artifactId>core</\
         artifactId><licenses><license><name>Apache-2.0</name></license></\
         licenses></project>",
    );
    write(
        root.path(),
        ".github/workflows/deploy.yml",
        "jobs:\n  deploy:\n    steps:\n      - run: mvn -B deploy\n",
    );
    let found = discover(root.path()).await;
    assert!(!found.iter().any(|d| d.name.as_str() == "org.acme:parent"));
    let core = find(
        &found,
        DeliverableKind::MavenArtifact,
        "org.acme:core",
    );
    assert_eq!(core.version.as_ref().unwrap().as_str(), "3.1.0");
    assert_eq!(
        core.license.as_ref().unwrap().as_str(),
        "Apache-2.0"
    );
    assert_eq!(core.sources[0].label(), "core/src/main");
    assert_eq!(core.evidence.len(), 2);
}

#[tokio::test]
async fn an_invalid_workflow_is_a_problem_not_a_failure() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        ".github/workflows/bad.yml",
        "jobs: [\n",
    );
    let found = discover(root.path()).await;
    assert_eq!(found.iter().count(), 0);
    assert_eq!(found.problems.len(), 1);
    assert!(found.problems[0].contains("bad.yml"));
}

#[tokio::test]
async fn a_tooling_only_package_json_is_not_a_deliverable() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "package.json",
        r#"{"name":"ekg-lib","version":"1.0.0","devDependencies":{"x":"1"}}"#,
    );
    let found = discover(root.path()).await;
    assert_eq!(found.iter().count(), 0);
}

#[tokio::test]
async fn same_named_commands_of_different_runtimes_stay_distinct() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "Cargo.toml",
        "[package]\nname='dotenvage'\nversion='0.7.1'\n",
    );
    write(root.path(), "src/main.rs", "fn main() {}");
    write(
        root.path(),
        "npm/package.json",
        r#"{"name":"@dotenvage/node","bin":{"dotenvage":"./bin/cli.js"}}"#,
    );
    write(
        root.path(),
        ".github/workflows/ci.yml",
        "jobs:\n  npm:\n    steps:\n      - run: cd npm && pnpm publish\n",
    );
    let found = discover(root.path()).await;
    let runtimes: Vec<_> = found
        .iter()
        .filter(|d| {
            d.kind == DeliverableKind::Binary && d.name.as_str() == "dotenvage"
        })
        .map(|d| d.runtime.unwrap().label())
        .collect();
    assert_eq!(runtimes, ["Native", "Node.js"]);
}

#[tokio::test]
async fn a_crate_without_sources_is_not_a_deliverable() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "Cargo.toml",
        "[package]\nname='harbour'\nversion='1.2.0'\n",
    );
    let found = discover(root.path()).await;
    assert_eq!(found.iter().count(), 0);
}

#[tokio::test]
async fn a_called_release_workflow_publishes_the_crate() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "Cargo.toml",
        "[package]\nname='profiles'\nversion='0.1.0'\n",
    );
    write(root.path(), "src/lib.rs", "");
    write(
        root.path(),
        ".github/workflows/release.yml",
        "on: push\njobs:\n  release:\n    uses: \
         Acme/.github/.github/workflows/release.yml@main\n    with:\n      \
         version-file: cargo\n      publish-crates: true\n",
    );
    let found = discover(root.path()).await;
    let krate = find(&found, DeliverableKind::Crate, "profiles");
    assert_eq!(
        krate.published_listing().map(url::Url::as_str),
        Some("https://crates.io/crates/profiles")
    );
    assert!(
        krate.evidence.iter().any(|evidence| {
            evidence.detail ==
                "job release: calls \
                 Acme/.github/.github/workflows/release.yml with \
                 publish-crates: true"
        }),
        "{:?}",
        krate.evidence
    );
}

#[tokio::test]
async fn a_called_workflow_that_gets_an_upload_token_publishes() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "pyproject.toml",
        "[project]\nname='pets'\nversion='1.0.0'\n",
    );
    write(
        root.path(),
        ".github/workflows/release.yml",
        "on: push\njobs:\n  release:\n    uses: \
         Acme/ci/.github/workflows/py.yml@v1\n    secrets:\n      \
         UV_PUBLISH_TOKEN: ${{ secrets.PYPI }}\n",
    );
    let found = discover(root.path()).await;
    let package = find(
        &found,
        DeliverableKind::PythonDistribution,
        "pets",
    );
    assert!(package.published_listing().is_some());
}

#[tokio::test]
async fn a_called_workflow_that_does_not_publish_proves_nothing() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "Cargo.toml",
        "[package]\nname='profiles'\nversion='0.1.0'\n",
    );
    write(root.path(), "src/lib.rs", "");
    write(
        root.path(),
        ".github/workflows/release.yml",
        "on: push\njobs:\n  a:\n    uses: \
         Acme/ci/.github/workflows/release.yml@main\n    with:\n      \
         publish-crates: false\n      crates: true\n  b:\n    uses: \
         Acme/ci/.github/workflows/release.yml@main\n    secrets: inherit\n    \
         with:\n      publish-crates: ${{ inputs.publish }}\n",
    );
    let found = discover(root.path()).await;
    let krate = find(&found, DeliverableKind::Crate, "profiles");
    assert!(krate.published_listing().is_none());
}
