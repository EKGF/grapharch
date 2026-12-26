//! Every file of a finished build, read the way someone who downloads the
//! publication could: compressed PDF streams included.
use {
    anyhow::Result,
    flate2::read::ZlibDecoder,
    regex::bytes::Regex,
    std::{
        collections::{BTreeMap, BTreeSet},
        io::Read,
        path::{Path, PathBuf},
    },
};

/// The ways local files can be named in a published file.
pub struct LocalPaths(Regex);

impl LocalPaths {
    /// Any `file:` IRI, and each of `directories` in every notation.
    pub fn of(directories: &[&Path]) -> Result<Self> {
        let mut forms = BTreeSet::new();
        for directory in directories {
            for path in [directory.to_path_buf(), directory.canonicalize()?] {
                let native = path.display().to_string();
                let plain = native.trim_start_matches(r"\\?\").to_owned();
                forms.insert(plain.replace('\\', "/"));
                // A backslash doubles in JSON, N-Quads and quoted YAML.
                forms.insert(plain.replace('\\', r"\\"));
                forms.insert(plain);
                if let Ok(url) = url::Url::from_file_path(&path) {
                    forms.insert(url.path().to_owned());
                }
            }
        }
        let forms: Vec<_> =
            forms.iter().map(|form| regex::escape(form)).collect();
        // Base64 can hold the letters of a short path such as `/tmp`, so a
        // path never starts within a run of its characters.
        Ok(Self(Regex::new(&format!(
            "file:/|(?:^|(?-u:[^A-Za-z0-9+/]))(?:{})",
            forms.join("|")
        ))?))
    }

    /// The text around the first mention of a local file in `bytes`.
    pub fn mentioned_in(&self, bytes: &[u8]) -> Option<String> {
        let found = self.0.find(bytes)?;
        let end = (found.end() + 80).min(bytes.len());
        let start = found.start().saturating_sub(80);
        Some(String::from_utf8_lossy(&bytes[start..end]).into_owned())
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

    /// The bytes of `body` and of every compressed PDF stream in it.
    fn texts(name: &str, body: &[u8]) -> Vec<Vec<u8>> {
        const MARK: &[u8] = b"stream";
        let mut texts = vec![body.to_vec()];
        if !name.ends_with(".pdf") {
            return texts;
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
        texts
    }

    /// Every file that names a local file, with the text around it.
    pub fn naming(&self, paths: &LocalPaths) -> Vec<String> {
        self.0
            .iter()
            .flat_map(|(name, body)| {
                Self::texts(name, body).into_iter().filter_map(move |text| {
                    let found = paths.mentioned_in(&text)?;
                    Some(format!("{name}: {found}"))
                })
            })
            .collect()
    }
}
