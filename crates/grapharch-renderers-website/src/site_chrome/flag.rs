//! An optional profile switch, which must be an `xsd:boolean` literal.
use {
    anyhow::{Result, bail},
    grapharch_render_engine::model::Plan,
    oxrdf::{NamedNode, Term},
};

const XSD_BOOLEAN: &str = "http://www.w3.org/2001/XMLSchema#boolean";

pub(super) struct Flag<'a> {
    property: &'a str,
    default:  bool,
}

impl<'a> Flag<'a> {
    pub const fn new(property: &'a str, default: bool) -> Self {
        Self { property, default }
    }

    pub async fn read(&self, plan: &Plan, subject: &NamedNode) -> Result<bool> {
        Ok(Self::stated(self.property, plan, subject)
            .await?
            .unwrap_or(self.default))
    }

    /// What `subject` states, for a flag whose default depends on the page.
    pub async fn stated(
        property: &str,
        plan: &Plan,
        subject: &NamedNode,
    ) -> Result<Option<bool>> {
        match plan.source.optional(subject, property).await? {
            None => Ok(None),
            Some(Term::Literal(value))
                if value.datatype().as_str() == XSD_BOOLEAN =>
            {
                match value.value() {
                    "true" | "1" => Ok(Some(true)),
                    "false" | "0" => Ok(Some(false)),
                    other => {
                        bail!("{subject} invalid {} {other}", property)
                    },
                }
            },
            Some(_) => {
                bail!(
                    "{subject} {} requires an xsd:boolean literal",
                    property
                )
            },
        }
    }
}
