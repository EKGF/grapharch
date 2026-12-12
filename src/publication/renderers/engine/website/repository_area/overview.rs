//! The Repository chapter's landing page: one row per repository topic.
use {
    super::{Area, Topic},
    crate::publication::renderers::engine::{
        markup::html_escape as esc,
        model::Plan,
        website::{
            catalog::Catalog,
            header::Header,
            project,
            shell,
            software::Software,
        },
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::path::Path,
};

impl Area {
    /// The route of the repository overview page.
    pub(in crate::publication::renderers::engine::website) const ROUTE:
        &'static str = "repository/";

    pub(super) fn overview_id(plan: &Plan) -> NamedNode {
        crate::publication::core::dataset::identity("repository-report", &[
            plan.target.as_str(),
            "overview",
        ])
    }

    pub(super) fn summary(&self, topic: Topic, software: &Software) -> String {
        match topic {
            Topic::Releases => {
                software.version.as_ref().map_or_else(
                    || "No single version".into(),
                    |v| format!("Version {v}"),
                )
            },
            Topic::Packages => {
                count(
                    software.packages.len().max(software.listings.len()),
                    "package",
                )
            },
            Topic::Licensing => count(software.licenses.len(), "license"),
            Topic::Authors => "Publication credits".into(),
            Topic::Contributors => "Contributor acknowledgments".into(),
            Topic::History => "Project milestones".into(),
            Topic::Overview => String::new(),
            Topic::Contributing => {
                if software.contributing.is_some() ||
                    self.bodies.contains_key(&topic)
                {
                    "Contribution guide".into()
                } else {
                    "Contribution facts".into()
                }
            },
        }
    }

    pub(super) async fn write_overview(
        &self,
        plan: &Plan,
        catalog: &Catalog,
        header: &Header,
        software: &Software,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        let prefix = "../";
        let mut rows = String::new();
        for topic in self.topics() {
            rows.push_str(&format!(
                "<tr><td><a href=\"{prefix}{}\">{}</a></td><td>{}</td></tr>",
                esc(&topic.route()),
                esc(topic.title()),
                esc(&self.summary(topic, software))
            ));
        }
        let overview =
            self.bodies.get(&Topic::Overview).map_or("", String::as_str);
        let body = format!(
            "{overview}<table \
             class=\"section-overview\"><thead><tr><th>Topic</th><th>Summary</\
             th></tr></thead><tbody>{rows}</tbody></table>"
        );
        let id = Self::overview_id(plan);
        let title = header.chapters.repository_label();
        let metadata = header
            .metadata
            .route_head(
                &header.title,
                title,
                Self::ROUTE,
                None,
                stage,
                files,
            )
            .await?;
        let navigation = catalog.report_navigation(&id, prefix);
        let html = shell::render(plan, header, shell::Page {
            report: true,
            home: false,
            hero_background: None,
            panels: &[],
            presentation: &project::Presentation::default(),
            extra_head: &metadata,
            title,
            id: id.as_str(),
            navigation_owner: None,
            fragment_count: 0,
            prefix,
            navigation: &navigation,
            breadcrumb_root: None,
            breadcrumbs: "",
            trail_label: None,
            heading: &format!("<h1>{}</h1>", esc(title)),
            body: &body,
            gallery: "",
            previous_next: "",
            outline: "",
            hidden: Default::default(),
        })?;
        let route = format!("{}index.html", Self::ROUTE);
        async_fs_io::ensure_dir(stage.join(Self::ROUTE)).await?;
        async_fs_io::write_bytes(stage.join(&route), (html).as_ref()).await?;
        files.push(route);
        Ok(())
    }
}

fn count(value: usize, noun: &str) -> String {
    match value {
        1 => format!("1 {noun}"),
        _ => format!("{value} {noun}s"),
    }
}
