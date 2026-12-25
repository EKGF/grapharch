//! One bounded metadata read per selected fragment, without retaining all
//! bodies.
use {
    anyhow::{Result, ensure},
    grapharch_core::family_limits::{
        LINK_INDEX_ENTRIES,
        REFERENCE_INDEX_BYTES,
    },
    grapharch_render_engine::model::Plan,
    oxrdf::{NamedNode, Term},
};
pub(super) struct Fragment {
    pub owner:    NamedNode,
    pub body:     String,
    pub subjects: Vec<Term>,
    pub paths:    Vec<Term>,
}
impl Fragment {
    pub async fn read(plan: &Plan, fragment: &NamedNode) -> Result<Self> {
        let text_asset = plan.source.has_type(fragment, "TextAsset").await?;
        let mut owner = None;
        let mut ambiguous_owner = false;
        let mut body = None;
        let mut subjects = Vec::new(); // bounded: selected metadata, at most LINK_INDEX_ENTRIES terms and REFERENCE_INDEX_BYTES bytes.
        let mut paths = Vec::new(); // bounded by the same shared per-fragment metadata budget.
        let mut count = 0;
        let mut bytes = 0;
        for property in
            ["partOf", "body", "subject", "omittedSubject", "sourcePath"]
        {
            let mut rows = plan.source.objects(fragment, property).await?;
            while let Some(row) = rows.next().await? {
                count += 1;
                let value = &row["value"];
                bytes += match value {
                    Term::Literal(value) => value.value().len(),
                    Term::NamedNode(value) => value.as_str().len(),
                    value => value.to_string().len(),
                };
                ensure!(
                    count <= LINK_INDEX_ENTRIES &&
                        bytes <= REFERENCE_INDEX_BYTES + 1024 * 1024,
                    "fragment metadata exceeds its bounded index: {fragment}"
                );
                match property {
                    "body" => {
                        ensure!(body.is_none(), "{fragment} conflicting body");
                        let Term::Literal(value) = value else {
                            anyhow::bail!(
                                "{fragment} missing or invalid body literal"
                            )
                        };
                        ensure!(
                            value.value().len() <= 1024 * 1024,
                            "website fragment exceeds 1 MiB page budget"
                        );
                        body = Some(value.value().to_owned());
                    },
                    "partOf" => {
                        ambiguous_owner |= owner.is_some();
                        owner = Some(value.clone());
                    },
                    "sourcePath" => paths.push(value.clone()),
                    _ => subjects.push(value.clone()),
                }
            }
        }
        let owner = if text_asset {
            fragment.clone()
        } else {
            ensure!(!ambiguous_owner, "{fragment} conflicting partOf");
            let Some(Term::NamedNode(owner)) = owner else {
                anyhow::bail!("{fragment} missing or invalid partOf IRI")
            };
            owner
        };
        Ok(Self {
            owner,
            body: body.ok_or_else(|| {
                anyhow::anyhow!("{fragment} missing or invalid body literal")
            })?,
            subjects,
            paths,
        })
    }
}
