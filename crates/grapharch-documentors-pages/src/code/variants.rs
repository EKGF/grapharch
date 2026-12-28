//! The variants of a Python declaration, shown on its page.
use {
    super::{
        Index,
        MAX_BYTES,
        MODULES,
        OBSERVATIONS,
        read::{iri, optional, text},
        render::code,
    },
    anyhow::Result,
    grapharch_core::{
        diagnostics::{Diagnostic, Severity},
        namespace::term,
        view::RevisionView,
    },
    oxrdf::NamedNode,
    std::collections::BTreeMap,
};

/// The Markdown list of the variants of each declaration that has them.
pub(super) struct Variants(
    // bounded: OBSERVATIONS variants of MAX_BYTES.
    BTreeMap<String, String>,
);

impl Variants {
    /// The variants in `view`. What exceeds the limits is reported in
    /// `index`.
    pub(super) async fn read(
        view: &RevisionView,
        index: &mut Index,
    ) -> Result<Self> {
        let variants = view.pattern(
            &format!(
                "?item {} ?variant . ?variant {} ?kind ; {} ?signature ; {} \
                 ?line",
                term("declarationVariant"),
                term("declarationKind"),
                term("declarationSignature"),
                term("declarationLine")
            ),
            0,
        );
        let conditions = view.pattern(
            &format!(
                "?variant {} ?condition",
                term("declarationCondition")
            ),
            1,
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?item ?variant ?kind ?signature ?line \
                 ?condition WHERE {{ {variants} OPTIONAL {{ {conditions} }} \
                 }} ORDER BY ?item ?line LIMIT {}",
                OBSERVATIONS + 1
            ))
            .await?;
        let mut listings = BTreeMap::<String, String>::new();
        let mut count = 0;
        let mut bytes = 0;
        while let Some(row) = rows.next().await? {
            let entry = format!(
                "- {} {}, line {}{}\n",
                text(&row, "kind")?,
                code(text(&row, "signature")?),
                text(&row, "line")?,
                Self::under(&optional(&row, "condition")?)
            );
            count += 1;
            bytes += entry.len();
            if count > OBSERVATIONS || bytes > MAX_BYTES {
                index.report(Diagnostic::new(
                    Severity::Error,
                    "code-reference-incomplete",
                    format!(
                        "The code reference is incomplete: it holds at most \
                         {OBSERVATIONS} variants of Python declarations and \
                         {} MiB of their signatures",
                        MAX_BYTES / (1024 * 1024)
                    ),
                    MODULES,
                ));
                break;
            }
            listings
                .entry(iri(&row, "item")?.into_string())
                .or_insert_with(|| "**Variants**\n\n".to_owned())
                .push_str(&entry);
        }
        Ok(Self(listings))
    }

    /// What the page of `item` says about the branch that declares it and
    /// about its variants, empty when it has neither.
    pub(super) fn take(
        &mut self,
        item: &NamedNode,
        condition: &str,
        checkers: bool,
    ) -> String {
        let variants = self.0.remove(item.as_str()).unwrap_or_default();
        if condition.is_empty() {
            return variants;
        }
        let checkers = if checkers {
            ", for type checkers only"
        } else {
            ""
        };
        format!(
            "Declared{}{checkers}.\n\n{variants}",
            Self::under(condition)
        )
    }

    /// The branch with this `condition`, as the end of a phrase.
    fn under(condition: &str) -> String {
        if condition.is_empty() {
            String::new()
        } else {
            format!(" under {}", code(condition))
        }
    }
}
