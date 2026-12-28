//! A footer's notes and copyright line: the ordered `ga:footerNote`
//! resources of an authored footer and then those of the profile, each with a
//! `dct:description` of inline Markdown, and the profile's `dct:rights`.
use {
    super::{
        super::site_base::SiteBases,
        footer_group::{description, identified},
        footer_link::order,
        footer_markdown::FooterText,
    },
    anyhow::{Result, bail, ensure},
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::{NamedNode, Term},
};

const RIGHTS: &str = "http://purl.org/dc/terms/rights";
const MAX_NOTES: usize = 4;

pub(crate) struct FooterNotes {
    // bounded: at most MAX_NOTES notes of the footer and of the profile.
    notes:  Vec<FooterNote>,
    rights: Option<String>,
}

struct FooterNote {
    order: u32,
    iri:   NamedNode,
    text:  FooterText,
}

impl FooterNotes {
    /// The notes of an authored `footer`, when there is one, then those of the
    /// profile, with the profile's copyright line.
    pub async fn read(
        plan: &Plan,
        footer: Option<&NamedNode>,
        bases: &SiteBases,
    ) -> Result<Self> {
        let mut notes = Vec::new();
        for subject in footer.into_iter().chain([&plan.profile]) {
            for note in Self::of(plan, subject, bases).await? {
                if !notes.iter().any(|known: &FooterNote| known.iri == note.iri)
                {
                    notes.push(note);
                }
            }
        }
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

    /// The notes declared on `subject`, in order. Files that each add a note
    /// may give theirs the same order, so the IRI decides between equals.
    async fn of(
        plan: &Plan,
        subject: &NamedNode,
        bases: &SiteBases,
    ) -> Result<Vec<FooterNote>> {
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
            notes.push(FooterNote {
                order: order(plan, &note, "footer note").await?,
                text:  FooterText::try_new(text, bases)?,
                iri:   note,
            });
        }
        notes.sort_by(|a, b| {
            (a.order, a.iri.as_str()).cmp(&(b.order, b.iri.as_str()))
        });
        Ok(notes)
    }

    /// The copyright line and the notes.
    pub fn html(&self, prefix: &str) -> Result<String> {
        let mut html = String::new();
        if let Some(rights) = &self.rights {
            html.push_str(&format!(
                "<p class=\"site-footer-rights\">{}</p>",
                esc(rights)
            ));
        }
        html.push_str(&self.notes_html(prefix)?);
        Ok(html)
    }

    /// The notes without the copyright line.
    pub fn notes_html(&self, prefix: &str) -> Result<String> {
        let mut html = String::new();
        for note in &self.notes {
            html.push_str(&format!(
                "<p class=\"site-footer-note\">{}</p>",
                note.text.html(prefix)?
            ));
        }
        Ok(html)
    }
}
