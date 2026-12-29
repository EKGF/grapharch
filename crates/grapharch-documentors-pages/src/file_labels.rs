//! Readable sidebar labels for pages that document repository files: the
//! file name, or, where several files share it, their folder's README title
//! or humanised folder name. The full path stays available as a hint.
use {
    anyhow::Result,
    grapharch_core::{namespace::term, page::humanised, view::RevisionView},
    oxrdf::Term,
    std::collections::{BTreeMap, HashMap},
};

const DCT_TITLE: &str = "http://purl.org/dc/terms/title";

/// Labels by repository path.
pub struct FileLabels {
    // bounded: one entry per documented file.
    labels: BTreeMap<String, String>,
}

impl FileLabels {
    pub async fn read<'a>(
        view: &RevisionView,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self> {
        let paths: Vec<&str> = paths.into_iter().collect(); // bounded: the caller's files.
        let mut names: HashMap<&str, usize> = HashMap::new(); // bounded: same.
        for path in &paths {
            *names.entry(file_name(path)).or_default() += 1;
        }
        let readmes = Self::readme_titles(view).await?;
        let mut labels = BTreeMap::new();
        for path in &paths {
            let name = file_name(path);
            let label = if names[name] == 1 {
                name.to_owned()
            } else {
                let folder =
                    path.rsplit_once('/').map_or("", |(folder, _)| folder);
                readmes.get(folder).cloned().unwrap_or_else(|| {
                    humanised(folder.rsplit('/').next().unwrap_or(folder))
                })
            };
            labels.insert((*path).to_owned(), label);
        }
        // Where folder names still collide, the full path is the label.
        let mut counts: HashMap<String, usize> = HashMap::new();
        for label in labels.values() {
            *counts.entry(label.clone()).or_default() += 1;
        }
        for (path, label) in &mut labels {
            if counts[label.as_str()] > 1 || label.is_empty() {
                *label = path.clone();
            }
        }
        Ok(Self { labels })
    }

    /// The titles of README pages, by folder.
    async fn readme_titles(
        view: &RevisionView,
    ) -> Result<BTreeMap<String, String>> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?path ?title WHERE {{ {} FILTER(REGEX(?path, \
                 \"(^|/)readme\\\\.mdx?$\", \"i\")) }}",
                // One file states both.
                view.pattern(
                    &format!(
                        "?page {} ?path ; <{DCT_TITLE}> ?title",
                        term("sourcePath")
                    ),
                    0
                ),
            ))
            .await?;
        let mut titles = BTreeMap::new(); // bounded: one per README page.
        while let Some(row) = rows.next().await? {
            if let (Term::Literal(path), Term::Literal(title)) =
                (&row["path"], &row["title"])
            {
                let folder = path
                    .value()
                    .rsplit_once('/')
                    .map_or("", |(folder, _)| folder);
                if !title.value().eq_ignore_ascii_case("readme") {
                    titles.insert(folder.to_owned(), title.value().to_owned());
                }
            }
        }
        Ok(titles)
    }

    pub fn label<'a>(&'a self, path: &'a str) -> &'a str {
        self.labels.get(path).map_or(path, String::as_str)
    }
}

fn file_name(path: &str) -> &str { path.rsplit('/').next().unwrap_or(path) }
