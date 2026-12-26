//! What the code reference does not document, and why. One file never costs
//! the others, and a limit never costs what was read before it.
use {
    super::*,
    grapharch_core::{
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
    },
};

impl Scan<'_> {
    /// Room for the names of the crate, module and file of one item.
    const IDENTITY_BYTES: usize = 16 * 1024;

    async fn report(
        &mut self,
        about: &NamedNode,
        issue: Diagnostic,
    ) -> Result<()> {
        Observer {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    self.source,
        }
        .contribute(self.stream, about, issue)
        .await
    }

    /// Report that `file`, the source of `about`, cannot be read.
    pub(super) async fn left_out(
        &mut self,
        about: &NamedNode,
        file: &str,
        cause: &anyhow::Error,
    ) -> Result<()> {
        // The checkout's own location is no part of what is published.
        let root = format!(
            "{}{}",
            self.root.display(),
            std::path::MAIN_SEPARATOR
        );
        let file = file.replace(&root, "");
        let cause = format!("{cause:#}").replace(&root, "");
        self.hash.update(file.as_bytes());
        self.report(
            about,
            Diagnostic::new(
                Severity::Error,
                "code-source-unreadable",
                format!("{file} is not in the code reference: {cause}"),
                about.as_str(),
            )
            .at(SourceLocation::file(file.as_str())),
        )
        .await
    }

    /// Report that the owner of an implementation in `file` is not one
    /// observed type, so its methods have no place in the reference.
    pub(super) async fn unowned(
        &mut self,
        file: &NamedNode,
        location: SourceLocation,
        cause: &anyhow::Error,
    ) -> Result<()> {
        self.report(
            file,
            Diagnostic::new(
                Severity::Warning,
                "code-reference-ambiguous",
                format!(
                    "The methods of this implementation are not documented: \
                     {cause:#}"
                ),
                file.as_str(),
            )
            .at(location),
        )
        .await
    }

    /// Whether `item` still fits. The first that does not is reported, and
    /// ends the scan.
    pub(super) async fn admits(
        &mut self,
        file: &str,
        item: &ItemFact,
    ) -> Result<bool> {
        if self.items < MAX_ITEMS &&
            self.names.fits(1, item.bytes() + Self::IDENTITY_BYTES)
        {
            self.items += 1;
            return Ok(true)
        }
        self.stop(
            file,
            format!(
                "{MAX_ITEMS} declarations and imports, or {} MiB of them",
                Symbols::BYTES / (1024 * 1024)
            ),
        )
        .await?;
        Ok(false)
    }

    /// Report that there are more names of private items than are kept.
    pub(super) async fn names_left_out(&mut self) -> Result<()> {
        let project = self.project.clone();
        self.report(
            &project,
            Diagnostic::new(
                Severity::Warning,
                "code-names-incomplete",
                format!(
                    "Links in Rust documentation are not all checked: at most \
                     {} names of items without documentation are kept",
                    Symbols::UNDOCUMENTED
                ),
                project.as_str(),
            ),
        )
        .await
    }

    /// End the scan at `file`, because of a limit.
    pub(super) async fn stop(
        &mut self,
        file: &str,
        limit: String,
    ) -> Result<()> {
        if std::mem::replace(&mut self.full, true) {
            return Ok(())
        }
        let project = self.project.clone();
        self.report(
            &project,
            Diagnostic::new(
                Severity::Error,
                "code-reference-incomplete",
                format!(
                    "The code reference is incomplete: it is made from at \
                     most {limit}. {file} and the files after it are not \
                     documented completely."
                ),
                project.as_str(),
            )
            .at(SourceLocation::file(file)),
        )
        .await
    }
}
