//! What a website publishes besides its pages: its PDF, and the generated
//! specifications of its ontologies with theirs. Everything is read from the
//! facts that collection and documentation wrote.
use {
    super::{
        paired_pdf::PairedPdf,
        planned::{OutputOrigin, PlannedOutput},
    },
    anyhow::{Context, Result, bail},
    grapharch_core::{
        definitions::Renderer,
        disabled_renderers::DisabledRenderers,
        namespace::term,
        output::{OutputAddress, OutputKind},
        placed_address::PlacedAddress,
        stable_route::{PdfRoute, SPECIFICATIONS},
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::HashSet,
};

pub(super) struct WebsiteOutputs<'a> {
    pub(super) view:      &'a RevisionView,
    pub(super) project:   &'a NamedNode,
    pub(super) target:    &'a NamedNode,
    pub(super) directory: &'a OutputAddress,
}

/// PDFs that cover several ontologies.
#[derive(Default)]
struct Groups {
    // bounded: at most one per two ontologies.
    outputs: Vec<PlannedOutput>,
    /// The ontologies that have no PDF of their own.
    // bounded: the website's ontologies.
    members: HashSet<NamedNode>,
}

impl WebsiteOutputs<'_> {
    pub(super) async fn read(&self) -> Result<Vec<PlannedOutput>> {
        let mut outputs = Vec::new(); // bounded: two per ontology.
        if let Some(pdf) = self.pdf().await? {
            outputs.push(pdf);
            outputs.extend(self.stable_pdf().await?);
        }
        let groups = self.groups().await?;
        let profile = self.view.node(self.target, "profile").await?;
        let pdfs = !DisabledRenderers::read(self.view, &profile).await?.pdf();
        let mut rows = self
            .select(
                "?page ?ontology ?route",
                &format!(
                    "?page {} ?ontology ; {} ?route",
                    term("specificationReady"),
                    term("specificationRoute")
                ),
            )
            .await?;
        while let Some(row) = rows.next().await? {
            let (
                Term::NamedNode(page),
                Term::NamedNode(ontology),
                Term::Literal(route),
            ) = (&row["page"], &row["ontology"], &row["route"])
            else {
                bail!("a specification has a page, an ontology and a route")
            };
            let origin = OutputOrigin::Inferred { evidence: page.clone() };
            outputs.push(PlannedOutput::new(
                OutputKind::Specification,
                self.directory.within(route.value())?,
                Some(ontology.clone()),
                origin.clone(),
            ));
            if pdfs && !groups.members.contains(ontology) {
                let slug = route
                    .value()
                    .strip_prefix(SPECIFICATIONS)
                    .and_then(|slug| slug.strip_suffix('/'))
                    .with_context(|| {
                        format!(
                            "the specification of {ontology} is not beneath \
                             {SPECIFICATIONS}"
                        )
                    })?;
                outputs.push(PlannedOutput::new(
                    OutputKind::Pdf,
                    self.directory
                        .within(PdfRoute::new(slug, None).as_str())?,
                    Some(ontology.clone()),
                    origin,
                ));
            }
        }
        outputs.extend(groups.outputs);
        Ok(outputs)
    }

    /// The website's own PDF.
    async fn pdf(&self) -> Result<Option<PlannedOutput>> {
        if PairedPdf::read(self.view, self.target, Renderer::Website).await? ==
            PairedPdf::Omitted
        {
            return Ok(None);
        }
        let pdf = PlacedAddress::website_pdf(self.target);
        let route = self.view.text(&pdf, "route").await?;
        let output = PlannedOutput::new(
            OutputKind::Pdf,
            self.directory.within(&route)?,
            Some(self.project.clone()),
            OutputOrigin::Inferred { evidence: self.target.clone() },
        );
        Ok(Some(
            match self.view.optional(&pdf, "movedRoute").await? {
                Some(Term::Literal(moved)) => {
                    output.moved_to(self.directory.within(moved.value())?)
                },
                Some(_) => bail!("{pdf} ga:movedRoute must be a literal"),
                None => output,
            },
        ))
    }

    /// The copy of the website's own PDF whose name has no version.
    async fn stable_pdf(&self) -> Result<Option<PlannedOutput>> {
        let copy = PlacedAddress::stable_website_pdf(self.target);
        PlacedAddress::read(self.view, &copy)
            .await?
            .map(|address| {
                Ok(PlannedOutput::new(
                    OutputKind::Pdf,
                    self.directory.within(address.published())?,
                    Some(self.project.clone()),
                    OutputOrigin::Inferred { evidence: self.target.clone() },
                ))
            })
            .transpose()
    }

    async fn groups(&self) -> Result<Groups> {
        let mut groups = Groups::default();
        let mut rows = self
            .select(
                "?group ?route ?subject",
                &format!(
                    "?group a {} ; {} ?route ; {} ?subject",
                    term("PdfGroup"),
                    term("route"),
                    term("pdfGroupOf")
                ),
            )
            .await?;
        while let Some(row) = rows.next().await? {
            let (
                Term::NamedNode(group),
                Term::Literal(route),
                Term::NamedNode(subject),
            ) = (&row["group"], &row["route"], &row["subject"])
            else {
                bail!("a PDF group has an IRI, a route and a subject")
            };
            groups.outputs.push(PlannedOutput::new(
                OutputKind::Pdf,
                self.directory.within(route.value())?,
                Some(subject.clone()),
                OutputOrigin::Inferred { evidence: group.clone() },
            ));
            let mut members =
                self.view.objects(group, "pdfGroupMember").await?;
            while let Some(row) = members.next().await? {
                if let Term::NamedNode(member) = &row["value"] {
                    groups.members.insert(member.clone());
                }
            }
        }
        Ok(groups)
    }

    async fn select(
        &self,
        variables: &str,
        pattern: &str,
    ) -> Result<grapharch_core::dataset::Rows> {
        self.view
            .dataset()
            .select(format!(
                "SELECT DISTINCT {variables} WHERE {{ {} }} ORDER BY \
                 {variables}",
                self.view.pattern(pattern, 0)
            ))
            .await
    }
}
