//! Navigation over selected, typed code pages, independent of the site theme.
use {
    super::catalog::Page,
    crate::publication::{
        render::{markup::html_escape as esc, model::Plan},
        term,
    },
    anyhow::{Result, ensure},
    std::collections::{BTreeMap, BTreeSet},
};
#[derive(Default)]
pub(super) struct Navigation {
    // bounded: at most document::code::MAX_PAGES selected metadata records.
    pages:    BTreeMap<String, Entry>,
    children: BTreeMap<String, Vec<String>>,
}
struct Entry {
    title:  String,
    route:  String,
    parent: Option<String>,
    module: bool,
}
impl Navigation {
    pub(super) async fn read(
        plan: &Plan,
        pages: &BTreeMap<String, Page>,
    ) -> Result<Self> {
        let pattern = plan.source.pattern(
            &format!(
                "?page a {} . OPTIONAL {{ ?page a {} . BIND(true AS ?module) \
                 }}",
                term("CodeReferencePage"),
                term("CodeModulePage")
            ),
            0,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?page ?module WHERE {{ {pattern} }}"
            ))
            .await?;
        let mut nav = Self::default();
        while let Some(row) = rows.next().await? {
            let oxrdf::Term::NamedNode(id) = &row["page"] else {
                anyhow::bail!("code page must be an IRI")
            };
            let Some(page) = pages.get(id.as_str()) else {
                continue
            };
            ensure!(
                nav.pages.len() < crate::publication::document::code::MAX_PAGES,
                "code navigation page budget exceeded"
            );
            let parent = page.parent.as_ref().map(|p| p.as_str().to_owned());
            if row.get("module").is_some() &&
                let Some(parent) = &parent
            {
                nav.children
                    .entry(parent.clone())
                    .or_default()
                    .push(id.as_str().into());
            }
            nav.pages.insert(id.as_str().into(), Entry {
                title: page.title.clone(),
                route: page.route.clone(),
                parent,
                module: row.get("module").is_some(),
            });
        }
        for children in nav.children.values_mut() {
            children.sort_by(|a, b| {
                (&nav.pages[a].title, &nav.pages[a].route)
                    .cmp(&(&nav.pages[b].title, &nav.pages[b].route))
            });
        }
        Ok(nav)
    }

    pub(super) fn contains(&self, id: &str) -> bool {
        self.pages.contains_key(id)
    }

    pub(super) fn tab(&self, prefix: &str, active: &str) -> String {
        if self.pages.is_empty() {
            return String::new()
        }
        format!(
            "<a href=\"{prefix}code/modules/\"{}>Code</a>",
            if self.contains(active) {
                " aria-current=\"page\""
            } else {
                ""
            }
        )
    }

    pub(super) fn html(&self, active: &str, prefix: &str) -> Result<String> {
        let mut ancestors = BTreeSet::new(); // bounded by the module depth limit (64).
        let mut cursor = Some(active);
        while let Some(id) = cursor {
            ensure!(
                ancestors.len() <= 66 && ancestors.insert(id),
                "cycle or excessive code navigation depth"
            );
            cursor = self.pages.get(id).and_then(|p| p.parent.as_deref());
        }
        let root = self
            .pages
            .iter()
            .find(|(_, p)| p.parent.is_none() && p.module)
            .ok_or_else(|| {
                anyhow::anyhow!("code reference has no Modules root")
            })?;
        let mut entries = String::new();
        for child in self.children.get(root.0).into_iter().flatten() {
            entries
                .push_str(&self.entry(child, active, prefix, &ancestors, 0)?);
        }
        Ok(format!(
            "<nav class=\"code-navigation\" aria-label=\"Code \
             modules\"><ul>{}</ul></nav>",
            entries
        ))
    }

    fn entry(
        &self,
        id: &str,
        active: &str,
        prefix: &str,
        ancestors: &BTreeSet<&str>,
        depth: usize,
    ) -> Result<String> {
        ensure!(depth <= 64, "code navigation depth exceeded");
        let page = &self.pages[id];
        let link = format!(
            "<a href=\"{prefix}{}\"{}>{}</a>",
            esc(&page.route),
            if id == active {
                " aria-current=\"page\""
            } else {
                ""
            },
            esc(&page.title)
        );
        let Some(children) = self.children.get(id) else {
            return Ok(format!("<li>{link}</li>"))
        };
        let mut nested = String::new();
        for child in children {
            nested.push_str(&self.entry(
                child,
                active,
                prefix,
                ancestors,
                depth + 1,
            )?);
        }
        Ok(format!(
            "<li><details \
             data-id=\"{}\"{}><summary>{link}</summary><ul>{nested}</ul></\
             details></li>",
            esc(id),
            if ancestors.contains(id) { " open" } else { "" }
        ))
    }
}
