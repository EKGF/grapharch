//! The outputs that a build planned, read from its documentation graphs, and
//! the ones that it wrote, read from the output directory.
use {
    anyhow::Result,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::Path,
    },
};

const GA: &str = "https://ekgf.org/ontology/grapharch#";
const OUTPUT: &str = "urn:grapharch:output:";

/// One planned output: its statements by the local name of the predicate.
#[derive(Debug, Default)]
pub struct Planned(BTreeMap<String, BTreeSet<String>>);

impl Planned {
    fn values(&self, predicate: &str) -> Vec<&str> {
        self.0
            .get(predicate)
            .into_iter()
            .flatten()
            .map(|value| value.trim_start_matches(GA))
            .collect()
    }

    /// The kind that says what the output is.
    pub fn kind(&self) -> &str {
        let kinds: Vec<_> = self
            .values("outputKind")
            .into_iter()
            .filter(|kind| *kind != "InferredOutput")
            .collect();
        assert_eq!(kinds.len(), 1, "one kind of its own: {self:?}");
        kinds[0]
    }

    pub fn path(&self) -> &str {
        let paths = self.values("outputPath");
        assert_eq!(paths.len(), 1, "one path: {self:?}");
        paths[0]
    }

    /// Whether the output is inferred; either way it says why it exists.
    #[allow(dead_code, reason = "not every test that reads the plan")]
    pub fn inferred(&self) -> bool {
        let inferred = self.values("outputKind").contains(&"InferredOutput");
        assert_eq!(
            (
                self.values("outputEvidence").len(),
                self.values("outputTarget").len()
            ),
            if inferred { (1, 0) } else { (0, 1) },
            "evidence or a target: {self:?}"
        );
        inferred
    }

    /// The edition; none for the default one.
    #[allow(dead_code, reason = "not every test that reads the plan")]
    pub fn edition(&self) -> Option<&str> {
        let editions = self.values("edition");
        assert!(editions.len() < 2, "one edition: {self:?}");
        editions.first().copied()
    }

    #[allow(dead_code, reason = "not every test that reads the plan")]
    pub fn subject(&self) -> Option<&str> {
        self.values("outputSubject").first().copied()
    }
}

/// The planned outputs of every documentation graph in `output`, by IRI
/// without its prefix.
pub fn planned(output: &Path) -> Result<BTreeMap<String, Planned>> {
    let mut outputs: BTreeMap<String, Planned> = BTreeMap::new();
    for entry in std::fs::read_dir(output)? {
        let path = entry?.path();
        if path.extension().is_none_or(|extension| extension != "nq") {
            continue;
        }
        for line in std::fs::read_to_string(&path)?.lines() {
            let Some((iri, rest)) = line
                .strip_prefix('<')
                .and_then(|line| line.strip_prefix(OUTPUT))
                .and_then(|line| line.split_once("> <"))
            else {
                continue;
            };
            let (predicate, object) = rest.split_once("> ").expect("a quad");
            let object = object.trim_start_matches(['<', '"']);
            let end = object.find(['>', '"']).expect("an object");
            outputs
                .entry(iri.to_owned())
                .or_default()
                .0
                .entry(predicate.trim_start_matches(GA).to_owned())
                .or_default()
                .insert(object[..end].to_owned());
        }
    }
    Ok(outputs)
}

/// The websites, specifications and PDFs in `output`, found without the plan:
/// each PDF, each directory with a specification's pages, and each other
/// directory with a publication manifest.
pub fn written(output: &Path) -> Result<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    visit(output, output, false, &mut found)?;
    Ok(found)
}

fn visit(
    root: &Path,
    directory: &Path,
    within: bool,
    found: &mut BTreeSet<String>,
) -> Result<()> {
    let name = |path: &Path| {
        path.strip_prefix(root)
            .expect("beneath the root")
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    };
    let index = directory.join("index.html");
    let specification = index.is_file() &&
        std::fs::read_to_string(&index)?
            .contains("<body class=\"specification");
    // A page beneath a specification belongs to it.
    if (specification && !within) ||
        (!specification &&
            index.is_file() &&
            directory.join("manifest.yaml").is_file())
    {
        found.insert(format!("{}/", name(directory)));
    }
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            visit(root, &path, within || specification, found)?;
        } else if path.extension().is_some_and(|extension| extension == "pdf") {
            found.insert(name(&path));
        }
    }
    Ok(())
}
