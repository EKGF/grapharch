//! Where the terms that a website's specifications name are documented: in
//! another specification or on another page of the website itself, or else in
//! the official specification of a known vocabulary.
use {
    super::ontology_home::{OntologyHome, Readiness},
    anyhow::Result,
    grapharch_core::{
        ontology::DefinedTerms,
        reference::{NamespaceTargets, TermPage},
        stable_route::{IriSlug, namespace},
        view::RevisionView,
        website_address::WebsiteAddress,
    },
    grapharch_known_vocabularies::Registry,
    oxrdf::{NamedNode, Term},
    url::Url,
};

/// The ontologies of one website, whose pages document their terms.
pub(super) struct TermPages<'a> {
    /// The website's own statements.
    pub(super) view:       &'a RevisionView,
    pub(super) project:    &'a NamedNode,
    pub(super) ontologies: &'a [OntologyHome],
}

impl TermPages<'_> {
    pub(super) async fn targets(&self) -> Result<NamespaceTargets> {
        let mut targets = NamespaceTargets::default();
        // A specification says more about a term than another page does.
        for home in self.ontologies {
            let page = match &home.readiness {
                Readiness::Ready(_) => {
                    TermPage::SiblingSpecification(
                        home.slug.as_str().to_owned(),
                    )
                },
                Readiness::Configured(route) => {
                    TermPage::WebsitePage(format!("{route}/index.html"))
                },
                Readiness::Gap(_) => continue,
            };
            for view in home.views() {
                targets.add_terms(
                    page.clone(),
                    DefinedTerms::read(view, &home.ontology)
                        .await?
                        .iter()
                        .cloned(),
                );
            }
        }
        for home in self.ontologies {
            let page = TermPage::WebsitePage(
                IriSlug::new(home.ontology.as_str()).route(),
            );
            for view in home.views() {
                targets
                    .add_terms(page.clone(), Self::declared(view, home).await?);
            }
        }
        Registry::shipped().await?.add_term_targets(&mut targets)?;
        Ok(match self.address().await? {
            Some(address) => targets.with_website(address),
            None => targets,
        })
    }

    /// The classes, datatypes and properties of any kind that `view`
    /// declares in the namespace of `home`'s ontology.
    async fn declared(
        view: &RevisionView,
        home: &OntologyHome,
    ) -> Result<Vec<NamedNode>> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?subject WHERE {{ VALUES ?kind {{ \
                 <http://www.w3.org/2002/07/owl#Class> \
                 <http://www.w3.org/2002/07/owl#ObjectProperty> \
                 <http://www.w3.org/2002/07/owl#DatatypeProperty> \
                 <http://www.w3.org/2002/07/owl#AnnotationProperty> \
                 <http://www.w3.org/2000/01/rdf-schema#Class> \
                 <http://www.w3.org/2000/01/rdf-schema#Datatype> \
                 <http://www.w3.org/1999/02/22-rdf-syntax-ns#Property> }} {} \
                 FILTER(isIRI(?subject)) }} ORDER BY ?subject",
                view.pattern("?subject a ?kind", 0)
            ))
            .await?;
        let own = Self::bare(home.ontology.as_str());
        let mut terms = Vec::new(); // bounded: the terms of one file.
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(subject) = &row["subject"] &&
                Self::bare(namespace(subject.as_str())) == own
            {
                terms.push(subject.clone());
            }
        }
        Ok(terms)
    }

    fn bare(iri: &str) -> &str { iri.trim_end_matches(['#', '/']) }

    /// The public address of the website, when the build knows it.
    async fn address(&self) -> Result<Option<Url>> {
        let mut targets = self.view.objects(self.project, "target").await?;
        while let Some(row) = targets.next().await? {
            if let Term::NamedNode(target) = &row["value"] &&
                self.view.renderer(target).await?.as_str() == "website"
            {
                return WebsiteAddress::read(self.view, self.project, target)
                    .await?
                    .canonical()
                    .map(|address| {
                        Url::parse(NamedNode::from(address).as_str())
                    })
                    .transpose()
                    .map_err(Into::into);
            }
        }
        Ok(None)
    }
}
