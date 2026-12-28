//! The variants of a Python function, shown on the page of the function.
use {
    super::{
        Index,
        MAX_BYTES,
        MODULES,
        OBSERVATIONS,
        read::{iri, text},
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

/// The Markdown list of the variants of each function that has them.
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
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?item ?variant ?kind ?signature ?line WHERE \
                 {{ {variants} }} ORDER BY ?item ?line LIMIT {}",
                OBSERVATIONS + 1
            ))
            .await?;
        let mut listings = BTreeMap::<String, String>::new();
        let mut count = 0;
        let mut bytes = 0;
        while let Some(row) = rows.next().await? {
            let entry = format!(
                "- {} {}, line {}\n",
                text(&row, "kind")?,
                code(text(&row, "signature")?),
                text(&row, "line")?
            );
            count += 1;
            bytes += entry.len();
            if count > OBSERVATIONS || bytes > MAX_BYTES {
                index.report(Diagnostic::new(
                    Severity::Error,
                    "code-reference-incomplete",
                    format!(
                        "The code reference is incomplete: it holds at most \
                         {OBSERVATIONS} variants of Python functions and {} \
                         MiB of their signatures",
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

    /// The list of the variants of `item`, empty when it has none.
    pub(super) fn take(&mut self, item: &NamedNode) -> String {
        self.0.remove(item.as_str()).unwrap_or_default()
    }
}
