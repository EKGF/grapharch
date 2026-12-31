//! The use case dataset: one row of the Datasets index and one page that
//! lists its files.
use {
    super::{markdown, route::INDEX_ROUTE},
    anyhow::{Result, bail, ensure},
    grapharch_core::{
        FRAGMENT_BYTES,
        namespace::term,
        publication_inventory::model::DCAT,
        source_link::SourceLinks,
        use_cases::dataset_iri,
        view::RevisionView,
    },
    oxrdf::{Literal, NamedNode, Term},
    std::fmt::Write,
};

/// Most files the page lists; it counts the others.
const MAX_LISTED: usize = 2048;
/// Most files one repository's use cases hold: the discovery budget.
const MAX_FILES: usize = 65_536;
/// Room for the sentence that counts the files that are not listed.
const REMARK: usize = 256;
const DCT: &str = "http://purl.org/dc/terms/";

struct File {
    path:       String,
    format:     String,
    bytes:      u64,
    statements: Option<u64>,
}

/// The files of the use case dataset.
pub(super) struct UseCaseDataset {
    pub(super) iri: NamedNode,
    files:          Vec<File>, // bounded: MAX_LISTED.
    count:          usize,
    bytes:          u64,
    statements:     u64,
}

impl UseCaseDataset {
    pub(super) const PATH: &'static str = "use-cases/index.md";
    pub(super) const TITLE: &'static str = "Use cases";

    pub(super) fn route() -> String { format!("{INDEX_ROUTE}use-cases/") }

    /// The dataset of `project`, or nothing when it has no use cases.
    pub(super) async fn read(
        view: &RevisionView,
        project: &str,
    ) -> Result<Option<Self>> {
        let iri = dataset_iri(project);
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?path ?format ?size ?statements WHERE {{ {} \
                 OPTIONAL {{ {} }} }} ORDER BY ?path",
                view.pattern(
                    &format!(
                        "{iri} <{DCAT}distribution> ?d . ?d {} ?path ; \
                         <{DCT}format> ?format ; <{DCAT}byteSize> ?size",
                        term("distributionPath")
                    ),
                    0
                ),
                view.pattern(
                    &format!("?d {} ?statements", term("statementCount")),
                    1
                ),
            ))
            .await?;
        let mut found = Self {
            iri,
            files: Vec::new(),
            count: 0,
            bytes: 0,
            statements: 0,
        };
        while let Some(row) = rows.next().await? {
            let literal = |name: &str| -> Result<Option<&Literal>> {
                match row.get(name) {
                    Some(Term::Literal(value)) => Ok(Some(value)),
                    None => Ok(None),
                    Some(other) => bail!("{name} must be a literal: {other}"),
                }
            };
            let (Some(path), Some(format), Some(bytes)) = (
                literal("path")?,
                literal("format")?,
                literal("size")?,
            ) else {
                continue;
            };
            let file = File {
                path:       path.value().to_owned(),
                format:     format.value().to_owned(),
                bytes:      bytes.value().parse()?,
                statements: literal("statements")?
                    .map(|value| value.value().parse())
                    .transpose()?,
            };
            ensure!(
                found.count < MAX_FILES,
                "the use case dataset has more than {MAX_FILES} files"
            );
            found.count += 1;
            found.bytes += file.bytes;
            found.statements += file.statements.unwrap_or_default();
            if found.files.len() < MAX_LISTED {
                found.files.push(file);
            }
        }
        Ok((found.count > 0).then_some(found))
    }

    /// The dataset's row in the Datasets index.
    pub(super) fn row(&self) -> String {
        format!(
            "| [{}]({}) | {} files | {} | — | {} statements |\n",
            Self::TITLE,
            Self::PATH,
            self.count,
            markdown::size(self.bytes),
            self.statements
        )
    }

    /// The page body; it leads back to the Datasets index when there is
    /// one (`index`).
    pub(super) fn page(
        &self,
        links: Option<&SourceLinks>,
        index: bool,
    ) -> Result<String> {
        let mut body = format!(
            "{}The use cases of this repository are one dataset: {} files, \
             {}, {} RDF statements. Each file is one distribution.\n\n| File \
             | Format | Size | Statements |\n| --- | --- | ---: | ---: |\n",
            if index {
                "[Datasets](../index.md)\n\n"
            } else {
                ""
            },
            self.count,
            markdown::size(self.bytes),
            self.statements
        );
        let mut listed = 0;
        for file in &self.files {
            let name = markdown::cell(&file.path);
            let name = match links {
                Some(links) => {
                    format!("[{name}]({})", links.href("", &file.path)?)
                },
                None => name,
            };
            let row = format!(
                "| {name} | {} | {} | {} |\n",
                markdown::cell(&file.format),
                markdown::size(file.bytes),
                file.statements
                    .map_or_else(|| "—".to_owned(), |count| count.to_string())
            );
            if body.len() + row.len() + REMARK > FRAGMENT_BYTES {
                break;
            }
            body.push_str(&row);
            listed += 1;
        }
        if self.count > listed {
            writeln!(
                body,
                "\n{} more files are not listed.",
                self.count - listed
            )?;
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_lists_as_many_files_as_it_has_room_for() {
        let dataset = |length: usize| {
            UseCaseDataset {
                iri:        dataset_iri("https://harbour.example/"),
                files:      (0..MAX_LISTED)
                    .map(|index| {
                        File {
                            path:       format!(
                                "{}/{index}.ttl",
                                "q".repeat(length)
                            ),
                            format:     "Turtle".into(),
                            bytes:      10,
                            statements: Some(2),
                        }
                    })
                    .collect(),
                count:      MAX_LISTED,
                bytes:      10,
                statements: 2,
            }
        };
        let short = dataset(10).page(None, true).unwrap();
        assert!(!short.contains("not listed"));
        let long = dataset(400).page(None, true).unwrap();
        assert!(long.len() <= FRAGMENT_BYTES, "{}", long.len());
        let listed = long.matches(".ttl").count();
        assert!(listed > 500, "{listed}");
        assert!(long.ends_with(&format!(
            "\n{} more files are not listed.\n",
            MAX_LISTED - listed
        )));
    }
}
