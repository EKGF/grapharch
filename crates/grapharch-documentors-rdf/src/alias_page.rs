//! Keep source navigation valid when a file repeats already-documented
//! subjects: its page lists the files that document them.
use {
    anyhow::Result,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        dataset::identity,
        writer::ContributionStream,
    },
    grapharch_documentors_things::FileList,
    oxrdf::NamedNode,
    std::collections::BTreeSet,
};

/// The page of a file whose subjects other files document.
pub struct AliasPage<'a> {
    pub project: &'a NamedNode,
    /// The path that a publication gives the file.
    pub path:    &'a str,
    pub title:   &'a str,
    pub route:   &'a str,
    /// The files that document the subjects.
    pub owners:  &'a BTreeSet<String>,
    /// The things that the file describes.
    pub things:  Option<&'a FileList>,
}

impl AliasPage<'_> {
    fn body(&self) -> String {
        let mut body = format!(
            "# {}\n\nThe resources in this source are documented in:\n\n",
            self.title
        );
        for owner in self.owners {
            body.push_str(&format!("- [{owner}](/{owner})\n"));
        }
        if let Some(things) = self.things {
            body.push_str("\n## Things in this source\n\n");
            body.extend(things.parts.iter().map(String::as_str));
        }
        body
    }

    /// Write the page to `stream`.
    pub async fn write(
        &self,
        stream: &mut ContributionStream,
        markdown: &dyn GeneratedMarkdown,
    ) -> Result<()> {
        let id = identity("quick-rdf-alias", &[
            self.project.as_str(),
            self.path,
        ]);
        markdown
            .page(
                self.project.as_str(),
                "urn:grapharch:quick-rdf-alias",
                GeneratedPage {
                    source:   self.path,
                    id:       &id,
                    path:     self.path,
                    title:    self.title,
                    route:    self.route,
                    body:     self.body(),
                    revision: "quick-alias-v3".into(),
                },
            )?
            .produce(stream)
            .await?;
        Ok(())
    }
}
