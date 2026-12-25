//! One issue for each MDX component that GraphArch does not know, however many
//! pages use it.
use {
    super::{Finding, QualityReview, selection_pattern},
    anyhow::{Context as _, Result},
    grapharch_core::{
        dataset::identity,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        issue_budget::IssueShortlist,
        namespace::term,
    },
    oxrdf::Term,
    std::collections::{BTreeMap, BTreeSet},
};

const CODE: &str = "mdx-component-unknown";
/// Most components that are reported one by one.
const COMPONENTS: usize = 1024;
/// Most attributes that one issue names.
const ATTRIBUTES: usize = 32;

/// How the pages of a plan use one component.
#[derive(Default)]
struct Uses {
    pages:      BTreeSet<String>, // bounded: the pages of a site.
    count:      u64,
    attributes: BTreeSet<String>, // bounded: ATTRIBUTES.
}

impl Uses {
    fn issue(&self, name: &str, project: &str) -> Diagnostic {
        let counted = |count: u64, one: &str| {
            format!(
                "{count} {one}{}",
                if count == 1 { "" } else { "s" }
            )
        };
        let mut message = format!(
            "GraphArch does not know the MDX component <{name}>. It shows the \
             content of the component and the text it gives readers, but not \
             the component itself: {} on {}.",
            counted(self.count, "use"),
            counted(self.pages.len() as u64, "page"),
        );
        if !self.attributes.is_empty() {
            let names: Vec<_> =
                self.attributes.iter().map(String::as_str).collect(); // bounded: ATTRIBUTES.
            message.push_str(&format!(
                " Attributes that are not shown: {}.",
                names.join(", ")
            ));
        }
        let mut issue =
            Diagnostic::new(Severity::Warning, CODE, message, project);
        issue.location = self.pages.first().map(SourceLocation::file);
        issue
    }
}

impl QualityReview<'_> {
    pub(super) async fn offer_mdx_components(
        &self,
        shortlist: &mut IssueShortlist<Finding>,
    ) -> Result<()> {
        let uses = self.view.pattern(
            &format!(
                "?fragment {} ?subject ; {} ?use . ?use {} ?name ; {} ?count",
                term("subject"),
                term("mdxComponentUse"),
                term("mdxComponentName"),
                term("mdxComponentCount"),
            ),
            0,
        );
        let path = self.view.pattern(
            &format!("?fragment {} ?path", term("sourcePath")),
            1,
        );
        let hidden = self.view.pattern(
            &format!("?use {} ?hidden", term("mdxHiddenAttribute")),
            2,
        );
        let selection =
            selection_pattern(self.dataset, self.selected, "?subject");
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT DISTINCT ?fragment ?name ?count ?path ?hidden WHERE \
                 {{ {uses} {selection} OPTIONAL {{ {path} }} OPTIONAL {{ \
                 {hidden} }} }}"
            ))
            .await?;
        let mut components: BTreeMap<String, Uses> = BTreeMap::new(); // bounded: COMPONENTS.
        while let Some(row) = rows.next().await? {
            let text = |name: &str| {
                match row.get(name) {
                    Some(Term::Literal(value)) => Some(value.value()),
                    Some(Term::NamedNode(value)) => Some(value.as_str()),
                    _ => None,
                }
            };
            let name = text("name").context("an MDX component has a name")?;
            if !components.contains_key(name) && components.len() >= COMPONENTS
            {
                continue;
            }
            let uses = components.entry(name.to_owned()).or_default();
            let page = text("path").or(text("fragment"));
            // A page has a row for each of its hidden attributes.
            if uses.pages.insert(page.unwrap_or_default().to_owned()) {
                uses.count += text("count")
                    .context("an MDX component has a count")?
                    .parse::<u64>()?;
            }
            if let Some(attribute) = text("hidden") &&
                uses.attributes.len() < ATTRIBUTES
            {
                uses.attributes.insert(attribute.to_owned());
            }
        }
        for (name, uses) in components {
            let issue = self
                .severities
                .apply(uses.issue(&name, self.project.as_str()));
            let job = identity("mdx-component-issue", &[
                self.revision.as_str(),
                self.plan.as_str(),
                &name,
            ])
            .into_string();
            shortlist.offer(issue.severity, Finding::Known {
                issue: Box::new(issue),
                about: self.project.clone(),
                source: self.project.as_str().into(),
                job,
            });
        }
        Ok(())
    }
}
