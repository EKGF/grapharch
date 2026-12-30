//! The IRIs of the theme catalogue are an interface: a project names them in
//! its own definitions, in repositories that no test here can see.
use {
    crate::namespace::NAMESPACE,
    grapharch_rdf_io::rdf::RdfDocument,
    oxrdf::NamedOrBlankNode,
    std::collections::BTreeSet,
};

/// Every theme, umbrella, footer and brand, with their parts, by namespace.
// bounded: the fixed catalogue.
const OFFERED: &[(&str, &[&str])] = &[
    ("https://ekgf.org/ontology/grapharch#", &[
        "EkgfProjectTheme",
        "EkgfSiteTheme",
        "EkgfTheme",
        "OverviewTheme",
        "ReaderTheme",
        "RepositoryTheme",
        "SpecificationTheme",
        "defaultWebsiteTheme",
    ]),
    (
        "https://ekgf.org/ontology/grapharch/theme/ekgf#",
        &[
            "about",
            "brand",
            "cc-by-sa",
            "connect-github",
            "connect-linkedin",
            "connect-twitter",
            "contact",
            "doc-catalog",
            "doc-dprod",
            "doc-grapharch",
            "doc-maturity",
            "doc-method",
            "doc-principles",
            "doc-quadrants",
            "documentation-connect",
            "documentation-footer",
            "documentation-sites",
            "footer",
            "footer-about",
            "footer-connect",
            "footer-credits",
            "footer-documentation",
            "footer-initiative",
            "footer-resources",
            "membership",
            "omg",
            "quadrants",
            "res-about",
            "res-contact",
            "res-github",
            "res-membership",
            "res-resources",
            "res-team",
            "resources",
            "site-connect",
            "site-connect-github",
            "site-connect-linkedin",
            "site-connect-twitter",
            "site-copyright",
            "site-footer",
            "site-initiative",
            "site-resources",
            "umbrella",
        ],
    ),
    (
        "https://ekgf.org/ontology/grapharch/theme/overview#",
        &[
            "bar",
            "bar-gap",
            "foot",
            "publisher",
            "subtitle",
            "subtitle-gap",
            "summary",
            "summary-gap",
            "tagline",
            "title",
            "title-gap",
            "top",
        ],
    ),
    (
        "https://ekgf.org/ontology/grapharch/theme/reader#",
        &[
            "bar",
            "bar-gap",
            "publisher",
            "publisher-gap",
            "publisher-rule",
            "subtitle",
            "summary",
            "summary-gap",
            "title",
            "title-gap",
            "top",
        ],
    ),
    (
        "https://ekgf.org/ontology/grapharch/theme/specification#",
        &[
            "bar",
            "bar-gap",
            "publisher",
            "publisher-gap",
            "publisher-rule",
            "subtitle",
            "summary",
            "summary-gap",
            "title",
            "title-gap",
            "top",
        ],
    ),
];

#[tokio::test]
async fn an_iri_of_the_theme_catalogue_never_disappears_unnoticed()
-> anyhow::Result<()> {
    let mut statements = RdfDocument::turtle(
        include_str!("../../ontology/themes.ttl"),
        "https://ekgf.org/ontology/grapharch/catalogue/themes",
    )
    .reader()?;
    let mut present = BTreeSet::new(); // bounded: the fixed catalogue.
    while let Some(quad) = statements.next_quad().await? {
        if let NamedOrBlankNode::NamedNode(subject) = quad.subject &&
            (subject.as_str().starts_with(NAMESPACE) ||
                subject.as_str().contains("/grapharch/theme/"))
        {
            present.insert(subject.into_string());
        }
    }
    let offered: BTreeSet<String> = OFFERED
        .iter()
        .flat_map(|(namespace, names)| {
            names.iter().map(move |name| format!("{namespace}{name}"))
        })
        .collect();
    let removed: Vec<_> = offered.difference(&present).collect();
    assert!(
        removed.is_empty(),
        "themes.ttl no longer has {removed:#?}. Websites that name one of \
         these stop building. Search every repository that uses GraphArch for \
         the IRI itself, not only for the name of a theme that uses it, and \
         change those repositories first. Then remove it from OFFERED."
    );
    let added: Vec<_> = present.difference(&offered).collect();
    assert!(
        added.is_empty(),
        "themes.ttl offers {added:#?} to projects: add them to OFFERED, so \
         that they cannot disappear unnoticed."
    );
    Ok(())
}
