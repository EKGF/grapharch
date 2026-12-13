//! The ontology card shared by specification families and the Specs chapter.
use super::markup::html_escape;

pub(in crate::publication::renderers) fn html(
    index: usize,
    href: &str,
    title: &str,
    summary: &str,
    (classes, properties): (u64, u64),
) -> String {
    let title = html_escape(title);
    let href = html_escape(href);
    let description = if summary.is_empty() {
        String::new()
    } else {
        format!("<p>{}</p>", html_escape(summary))
    };
    format!(
        "<article class=\"ontology-card\" data-class-count=\"{classes}\" \
         data-property-count=\"{properties}\"><a class=\"ontology-card-link\" \
         href=\"{href}\" aria-labelledby=\"ontology-card-title-{index}\"><h2 \
         id=\"ontology-card-title-{index}\">{title}</h2>{description}<dl \
         class=\"ontology-metrics\"><div><dt>Classes</dt><dd>{classes}</dd></\
         div><div><dt>Properties</dt><dd>{properties}</dd></div></dl></a></\
         article>"
    )
}
