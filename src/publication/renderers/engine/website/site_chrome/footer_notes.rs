//! A footer's notes and copyright line: the ordered `ga:footerNote`
//! resources of a footer or profile, each with a `dct:description` of inline
//! Markdown, and the profile's `dct:rights`.
use {
    super::{
        super::site_base::SiteBases,
        footer_group::{description, distinct, identified},
        footer_link::order,
        footer_markdown::FooterText,
    },
    crate::publication::renderers::engine::{
        markup::html_escape as esc,
        model::Plan,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

const RIGHTS: &str = "http://purl.org/dc/terms/rights";
const MAX_NOTES: usize = 4;

pub(in crate::publication::renderers::engine::website) struct FooterNotes {
    // bounded: at most MAX_NOTES notes.
    notes:  Vec<(u32, FooterText)>,
    rights: Option<String>,
}

impl FooterNotes {
    /// The notes declared on `subject`, with the profile's copyright line.
    pub async fn read(
        plan: &Plan,
        subject: &NamedNode,
        bases: &SiteBases,
    ) -> Result<Self> {
        let mut notes = Vec::new();
        let mut rows = plan.source.objects(subject, "footerNote").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                notes.len() < MAX_NOTES,
                "footer exceeds {MAX_NOTES} notes"
            );
            let note = identified(&row["value"], "footer note")?;
            let text = description(plan, &note).await?.ok_or_else(|| {
                anyhow::anyhow!("footer note {note} requires dct:description")
            })?;
            notes.push((
                order(plan, &note, "footer note").await?,
                FooterText::try_new(text, bases)?,
            ));
        }
        notes.sort_by_key(|(order, _)| *order);
        distinct(
            notes.iter().map(|(order, _)| *order),
            "footer notes",
        )?;
        let rights = match plan
            .source
            .optional_by(&plan.profile, &NamedNode::new_unchecked(RIGHTS))
            .await?
        {
            None => None,
            Some(Term::Literal(text)) => Some(text.value().to_owned()),
            Some(_) => bail!("profile dct:rights must be a literal"),
        };
        Ok(Self { notes, rights })
    }

    pub fn html(&self, prefix: &str) -> Result<String> {
        let mut html = String::new();
        if let Some(rights) = &self.rights {
            html.push_str(&format!(
                "<p class=\"site-footer-rights\">{}</p>",
                esc(rights)
            ));
        }
        for (_, note) in &self.notes {
            html.push_str(&format!(
                "<p class=\"site-footer-note\">{}</p>",
                note.html(prefix)?
            ));
        }
        Ok(html)
    }
}
