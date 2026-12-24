//! Family sources without an ontology that recorded why they could not be
//! read, so that a missing member names its cause.
use {
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::Dataset,
        diagnostics::Severity,
        namespace::shacl,
        view::RevisionView,
    },
    oxrdf::Term,
    std::fmt,
};

/// The errors that sources without an ontology recorded while they were
/// collected.
#[derive(Default)]
pub(super) struct UnreadSources {
    // bounded: MAX_STATED messages; the rest is only counted.
    messages: Vec<String>,
    omitted:  usize,
}

impl UnreadSources {
    /// Most messages one failure repeats.
    const MAX_STATED: usize = 8;

    /// Take note of the errors `source`, which declares no ontology, recorded.
    pub(super) async fn observe(
        &mut self,
        dataset: &Dataset,
        source: &RevisionView,
    ) -> Result<()> {
        let severity = source.pattern(
            &format!(
                "?issue {} {}",
                shacl("resultSeverity"),
                Severity::Error.shacl()
            ),
            0,
        );
        let message = source.pattern(
            &format!("?issue {} ?message", shacl("resultMessage")),
            1,
        );
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?message WHERE {{ {severity} {message} }} \
                 ORDER BY ?message"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(message) = &row["message"] else {
                bail!("a quality issue requires a text message")
            };
            if self.messages.len() < Self::MAX_STATED {
                self.messages.push(message.value().to_owned());
            } else {
                self.omitted += 1;
            }
        }
        Ok(())
    }
}

impl fmt::Display for UnreadSources {
    /// The causes as the end of a sentence about a missing member; nothing
    /// when every source was read.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.messages.is_empty() {
            return Ok(());
        }
        write!(
            f,
            "; sources that could not be read: {}",
            self.messages.join("; ")
        )?;
        if self.omitted > 0 {
            write!(f, "; and {} more", self.omitted)?;
        }
        Ok(())
    }
}
