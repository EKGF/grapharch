//! Every network request of a build goes through its one `Network`.
use {
    anyhow::Result,
    std::path::{Path, PathBuf},
};

/// Code that sends without it: the transport itself, the clients of a SPARQL
/// store that holds the documentation graph, which no offline build opens,
/// and the maintainers' refresh of vendored vocabularies.
const SENDERS: &[&str] = &[
    "crates/grapharch-core/src/network.rs",
    "crates/grapharch-core/src/dataset/backend/remote/",
    "crates/grapharch-known-vocabularies/src/refresh.rs",
    // A preview server that connects to its own address.
    "crates/grapharch-preview/src/session.rs",
    // Asks the build's `Network` for permission before it connects.
    "crates/grapharch-collectors-git/src/git/fetched.rs",
];

fn sources(directory: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            sources(&path, found)?;
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            found.push(path);
        }
    }
    Ok(())
}

#[test]
fn only_the_shared_network_sends_requests() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new(); // bounded: the sources of this repository.
    for directory in ["src", "crates"] {
        sources(&root.join(directory), &mut files)?;
    }
    let mut offenders = Vec::new(); // bounded: as above.
    for file in files {
        let name = file
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        let test = name.contains("tests") || name.contains("/target/");
        if test || SENDERS.iter().any(|allowed| name.starts_with(allowed)) {
            continue;
        }
        let text = std::fs::read(&file)?;
        let code: String = String::from_utf8_lossy(&text)
            .chars()
            .filter(|letter| !letter.is_whitespace())
            .collect();
        for request in [
            ".send()",
            "reqwest::get(",
            ".execute(request",
            ".connect(gix::",
            "TcpStream::connect",
        ] {
            if code.contains(request) {
                offenders.push(format!("{name}: {request}"));
            }
        }
    }
    assert_eq!(
        offenders,
        Vec::<String>::new(),
        "send requests through ContributionStream::network()"
    );
    Ok(())
}
