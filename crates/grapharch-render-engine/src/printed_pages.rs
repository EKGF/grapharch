//! What a website's companion PDF prints in place of a page's own content.
use {
    super::model::Plan,
    anyhow::{Result, bail, ensure},
    grapharch_core::namespace::term,
    oxrdf::{NamedNode, Term},
    std::collections::HashMap,
};

const MAX_PAGES: usize = 64;
const MAX_BYTES: usize = 4 * 1024 * 1024;

/// The pages that state a `ga:printedBody`.
#[derive(Default)]
pub struct PrintedPages {
    // bounded: MAX_PAGES bodies of MAX_BYTES together.
    bodies: HashMap<NamedNode, String>,
}

impl PrintedPages {
    pub async fn read(plan: &Plan) -> Result<Self> {
        let pattern = plan
            .source
            .pattern(&format!("?page {} ?body", term("printedBody")), 0);
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?page ?body WHERE {{ {pattern} }}"
            ))
            .await?;
        let mut bodies = HashMap::new();
        let mut bytes = 0;
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(page), Term::Literal(body)) =
                (&row["page"], &row["body"])
            else {
                bail!("printedBody must give a page a text")
            };
            bytes += body.value().len();
            ensure!(
                bodies.len() < MAX_PAGES && bytes <= MAX_BYTES,
                "the PDF prints at most {MAX_PAGES} pages differently, with \
                 {MAX_BYTES} bytes together"
            );
            ensure!(
                bodies
                    .insert(page.clone(), body.value().to_owned())
                    .is_none(),
                "page {page} has several printed bodies"
            );
        }
        Ok(Self { bodies })
    }

    /// The Markdown printed for `page` in place of its content.
    pub fn body(&self, page: &NamedNode) -> Option<&str> {
        self.bodies.get(page).map(String::as_str)
    }
}
