//! Every file of a finished build, read the way someone who downloads the
//! publication could: encoded files and compressed PDF streams included.
use {
    anyhow::Result,
    base64::{Engine as _, engine::general_purpose::STANDARD},
    flate2::read::ZlibDecoder,
    regex::bytes::{Captures, Regex},
    std::{
        collections::{BTreeMap, BTreeSet},
        io::Read,
        path::{Path, PathBuf},
    },
};

/// The ways local files can be named in a published file.
pub struct LocalPaths(Regex);

impl LocalPaths {
    /// What can be after the name of a directory: not more of its name.
    const END: &str = r"(?:$|[^A-Za-z0-9+=_.~-]|\.(?:\s|$))";
    /// What can be before a path: not more of a path or of an encoded run,
    /// but an escaped character or the prefix of a Windows path.
    const START: &str =
        r"(?:^|[^A-Za-z0-9+/_.~%\\-]|%[0-9A-Fa-f]{2}|\\[nrt]|\?\\+)";

    /// Any `file:` IRI, and each of `directories` in every notation.
    pub fn of(directories: &[&Path]) -> Result<Self> {
        let mut paths = BTreeSet::new();
        for directory in directories {
            for path in [directory.to_path_buf(), directory.canonicalize()?] {
                paths.insert(path.display().to_string());
            }
        }
        Self::named(paths.iter().map(String::as_str))
    }

    /// Any `file:` IRI, and each of `paths` in every notation.
    fn named<'a>(paths: impl Iterator<Item = &'a str>) -> Result<Self> {
        let mut forms = vec![format!(
            "(?:^|[^A-Za-z0-9]|%[0-9A-Fa-f]{{2}}|\\\\[nrt]){}",
            Self::notations("file:/")
        )];
        for path in paths {
            let path = path
                .trim_start_matches(r"\\?\")
                .trim_end_matches(['/', '\\']);
            forms.push(format!(
                "{}{}{}",
                Self::START,
                Self::notations(path),
                Self::END
            ));
        }
        Ok(Self(Regex::new(&forms.join("|"))?))
    }

    /// `path` with either separator, plain, escaped as in JSON, N-Quads and
    /// YAML, or percent-encoded.
    fn notations(path: &str) -> String {
        path.chars()
            .map(|character| {
                if matches!(character, '/' | '\\') {
                    return r"(?:\\*/|\\+|%2[Ff]|%5[Cc])".to_owned();
                }
                let plain = regex::escape(&character.to_string());
                if character.is_ascii_alphanumeric() {
                    return plain;
                }
                let encoded: String = character
                    .to_string()
                    .bytes()
                    .map(|byte| format!("%{byte:02X}"))
                    .collect();
                format!("(?:{plain}|(?i:{encoded}))")
            })
            .collect()
    }

    /// The text around the first mention of a local file in `bytes`.
    pub fn mentioned_in(&self, bytes: &[u8]) -> Option<String> {
        let found = self.0.find(bytes)?;
        let end = (found.end() + 80).min(bytes.len());
        let start = found.start().saturating_sub(80);
        Some(String::from_utf8_lossy(&bytes[start..end]).into_owned())
    }
}

/// Text without the files encoded in it, and those files.
struct Decoded {
    text:  Vec<u8>,
    files: Vec<Vec<u8>>,
}

impl Decoded {
    /// The files that a graph retains in chunks, and those of `data:` URLs.
    fn from(body: &[u8]) -> Result<Self> {
        let owner = Regex::new("(?m)^<([^>]+)> <[^>]+#chunk> <([^>]+)>")?;
        let order = Regex::new("(?m)^<([^>]+)> <[^>]+#order> \"([0-9]+)\"")?;
        let owners: BTreeMap<_, _> = owner
            .captures_iter(body)
            .map(|found| (found[2].to_vec(), found[1].to_vec()))
            .collect();
        let mut orders = BTreeMap::new();
        for found in order.captures_iter(body) {
            let place: usize = std::str::from_utf8(&found[2])?.parse()?;
            orders.insert(found[1].to_vec(), place);
        }
        let encoded = Regex::new(
            "(?m)((?:^<([^>]+)> <[^>]+#base64> \
             \"|;base64,))([A-Za-z0-9+/]+={0,2})",
        )?;
        let mut files = Vec::new();
        let mut chunks = BTreeMap::new();
        let text = encoded.replace_all(body, |found: &Captures<'_>| {
            let Ok(content) = STANDARD.decode(&found[3]) else {
                // Not an encoded file after all, so it is read as text.
                return found[0].to_vec();
            };
            let owner = found.get(2).and_then(|chunk| {
                let chunk = chunk.as_bytes();
                Some((owners.get(chunk)?.clone(), *orders.get(chunk)?))
            });
            match owner {
                Some(place) => {
                    chunks.insert(place, content);
                },
                None => files.push(content),
            }
            found[1].to_vec()
        });
        let text = text.into_owned();
        // A path may be on the edge of two chunks.
        let mut joined = BTreeMap::<_, Vec<u8>>::new();
        for ((owner, _), content) in chunks {
            joined.entry(owner).or_default().extend(content);
        }
        files.extend(joined.into_values());
        Ok(Self { text, files })
    }
}

/// The files beneath one output directory.
pub struct PublishedFiles(pub BTreeMap<String, Vec<u8>>);

impl PublishedFiles {
    pub fn read(output: &Path) -> Result<Self> {
        let mut files = BTreeMap::new();
        let mut pending: Vec<PathBuf> = vec![output.to_owned()];
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(directory)? {
                let path = entry?.path();
                if path.is_dir() {
                    pending.push(path);
                    continue;
                }
                let name = path
                    .strip_prefix(output)?
                    .to_str()
                    .expect("a UTF-8 path")
                    .replace('\\', "/");
                files.insert(name, std::fs::read(&path)?);
            }
        }
        Ok(Self(files))
    }

    /// The bytes of `body`, of every file encoded in it, and of every
    /// compressed PDF stream.
    fn texts(body: &[u8]) -> Result<Vec<Vec<u8>>> {
        const MARK: &[u8] = b"stream";
        let mut texts = Vec::new();
        let mut pending = vec![body.to_vec()];
        while let Some(body) = pending.pop() {
            let Decoded { text, files } = Decoded::from(&body)?;
            pending.extend(files);
            texts.push(text);
            if !body.starts_with(b"%PDF-") {
                continue;
            }
            for (at, _) in body
                .windows(MARK.len())
                .enumerate()
                .filter(|(_, window)| *window == MARK)
            {
                let mut start = at + MARK.len();
                while matches!(body.get(start), Some(b'\r' | b'\n')) {
                    start += 1;
                }
                let mut text = Vec::new();
                // Images and `endstream` are not compressed text.
                if ZlibDecoder::new(&body[start..])
                    .read_to_end(&mut text)
                    .is_ok()
                {
                    texts.push(text);
                }
            }
        }
        Ok(texts)
    }

    /// Every file that names a local file, with the text around it.
    pub fn naming(&self, paths: &LocalPaths) -> Result<Vec<String>> {
        let mut named = Vec::new();
        for (name, body) in &self.0 {
            for text in Self::texts(body)? {
                if let Some(found) = paths.mentioned_in(&text) {
                    named.push(format!("{name}: {found}"));
                }
            }
        }
        Ok(named)
    }
}

/// `text` published as one file names a local file, where the temporary
/// directory is `/tmp`, or `C:\Temp` on Windows.
fn is_named_in(text: impl AsRef<[u8]>) -> Result<bool> {
    let paths = LocalPaths::named(["/tmp", r"C:\Temp"].into_iter())?;
    let files = PublishedFiles(BTreeMap::from([(
        "documentation.nq".to_owned(),
        text.as_ref().to_vec(),
    )]));
    Ok(!files.naming(&paths)?.is_empty())
}

#[test]
fn a_short_directory_is_not_found_in_other_text() -> Result<()> {
    for text in [
        // The Base64 text of a compressed asset.
        "+d/vHu5/Wn375Mnzj6/P/tmpbtP/0ebHoW/35v3VG9m9+demSRink1W6k8",
        "+d/vHu5/Wn375Mnzj6/P/tmp/btP",
        "/tmpbtP",
        "/tmp-old/a",
        "/tmp.old",
        "https://example.org/tmp/page",
        "../tmp/page",
        "docs/tmp",
        "profile:/a",
    ] {
        assert!(!is_named_in(text)?, "{text}");
    }
    Ok(())
}

#[test]
fn every_notation_of_a_directory_is_found() -> Result<()> {
    for text in [
        "/tmp",
        "/tmp/a/b.ttl",
        "read \"/tmp/a\"",
        "read '/tmp'",
        "</tmp>",
        "written to /tmp.",
        "(/tmp/a)",
        "source=/tmp/a",
        "a line\\n/tmp/a",
        "file:///tmp/a",
        "file:/tmp",
        "<file:///elsewhere/a>",
        "file:\\/\\/\\/elsewhere",
        "file%3A%2F%2F%2Felsewhere",
        "path=%2Ftmp%2Fa",
        "%22/tmp%22",
        "\\/tmp\\/a",
        r"C:\Temp\a",
        r"\\?\C:\Temp\a",
        r#"{"path":"C:\\Temp\\a"}"#,
        "C:/Temp/a",
        "file:///C:/Temp/a",
        "C%3A%5CTemp%5Ca",
    ] {
        assert!(is_named_in(text)?, "{text}");
    }
    Ok(())
}

#[test]
fn a_directory_with_unusual_characters_is_found_encoded() -> Result<()> {
    let paths = LocalPaths::named(["/a b/é"].into_iter())?;
    for text in ["/a b/é/x", "/a%20b/%C3%A9/x", "/a%20b/%c3%a9"] {
        assert!(
            paths.mentioned_in(text.as_bytes()).is_some(),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn encoded_files_are_searched() -> Result<()> {
    let page = STANDARD.encode("<p>/tmp/harbour</p>");
    assert!(is_named_in(format!(
        "url(data:text/html;base64,{page})"
    ))?);
    let clean = STANDARD.encode("<p>harbour</p>");
    assert!(!is_named_in(format!(
        "url(data:text/html;base64,{clean})"
    ))?);
    // Neither chunk names the directory, but the file does.
    let chunks = |chunks: [&str; 2]| {
        let mut graph = String::new();
        for (order, chunk) in chunks.iter().enumerate() {
            graph.push_str(&format!(
                "<urn:c:{order}> <urn:ga#base64> \"{}\" <urn:g> .\n<urn:a> \
                 <urn:ga#chunk> <urn:c:{order}> <urn:g> .\n<urn:c:{order}> \
                 <urn:ga#order> \"{order}\"^^<urn:integer> <urn:g> .\n",
                STANDARD.encode(chunk)
            ));
        }
        graph
    };
    assert!(is_named_in(chunks(["in \"/t", "mp/a\""]))?);
    assert!(!is_named_in(chunks(["in \"/t", "ap/a\""]))?);
    Ok(())
}
