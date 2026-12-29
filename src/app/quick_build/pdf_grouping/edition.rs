//! One grouped PDF, rendered through the ontology family path: the members'
//! files are staged with the family membership and namespace declaration
//! the family build requires, publication definitions name the group as an
//! `artgov:Family`, and the rendered PDF is retained at the group's route.
use {
    super::plan::PdfGroup,
    crate::{
        app::{
            ontology_family::{self, FamilySource},
            quick_build::{
                ontology_home::{OntologyHome, SpecificationMetadata},
                ontology_specs::HostSite,
            },
        },
        registry::renderers::{PublishOutcome, Publisher},
    },
    anyhow::{Context, Result, bail, ensure},
    grapharch_collectors_asset::published_artifact::{
        MAX_ARTIFACT_BYTES,
        PublishedArtifactFile,
    },
    grapharch_core::{
        Collector,
        collect_all,
        dataset::Dataset,
        pdf_name::Edition,
        writer::GraphWriter,
    },
    grapharch_rdf_io::{
        MAX_RDF_BYTES,
        rdf::{
            DatasetWriter,
            Head,
            Prefixes,
            RdfDocument,
            RdfSyntax,
            SourceSyntax,
        },
    },
    grapharch_render_engine::unofficial_copy::UnofficialCopy,
    oxrdf::{
        BlankNode,
        GraphName,
        Literal,
        NamedNode,
        NamedOrBlankNode,
        Term,
        Triple,
    },
    std::{
        fmt::{self, Write as _},
        path::Path,
        sync::Arc,
    },
};

const SH: &str = "http://www.w3.org/ns/shacl#";
const GOVERNANCE: &str = "https://ekgf.org/ontology/artifact-governance#";
const PROJECT: &str = "urn:grapharch:pdf-group-project";
const TARGET: &str = "urn:grapharch:pdf-group-target";

/// An ontology whose triples a grouped PDF cannot read.
#[derive(Debug)]
struct MemberTooLarge(NamedNode);

impl fmt::Display for MemberTooLarge {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} has more than {} MiB of N-Triples",
            self.0,
            MAX_RDF_BYTES / (1024 * 1024)
        )
    }
}

impl std::error::Error for MemberTooLarge {}

/// Why a grouped PDF is not published, for its quality issue. Another cause
/// may name temporary files, so only the build log has it.
pub(super) fn failure(error: &anyhow::Error) -> String {
    error.downcast_ref::<MemberTooLarge>().map_or_else(
        || "it could not be rendered; the build log has the cause".to_owned(),
        ToString::to_string,
    )
}

/// One grouped PDF and the ontologies it covers.
pub(in crate::app::quick_build) struct GroupEdition<'a> {
    pub(in crate::app::quick_build) group: &'a PdfGroup,
    /// Each member with its specification metadata.
    pub(in crate::app::quick_build) homes:
        Vec<(&'a OntologyHome, &'a SpecificationMetadata)>,
    pub(in crate::app::quick_build) site:  HostSite<'a>,
    /// The work that the website is an unofficial copy of.
    pub(in crate::app::quick_build) copy:  Option<&'a UnofficialCopy>,
}

impl GroupEdition<'_> {
    /// Render the group's PDF and retain it in the website `site`'s graph.
    pub(in crate::app::quick_build) async fn publish(
        &self,
        site: &str,
        writer: &GraphWriter,
    ) -> Result<()> {
        let stage = tempfile::tempdir()?;
        let source = stage.path().join("source");
        async_fs_io::ensure_dir(&source).await?;
        for (index, (home, _)) in self.homes.iter().enumerate() {
            self.stage_member(home, &source.join(format!("member-{index}.nt")))
                .await?;
        }
        let definitions = stage.path().join("definitions.ttl");
        async_fs_io::write_bytes(&definitions, self.definitions()?.as_bytes())
            .await?;
        let built = Box::pin(ontology_family::collect_from(
            Dataset::memory()?.with_network(writer.network().clone()),
            FamilySource::Directory(&source),
            &definitions,
            PROJECT,
            TARGET,
            2,
        ))
        .await?;
        let output = stage.path().join("output");
        async_fs_io::ensure_dir(&output).await?;
        let output = async_fs_io::canonicalize(&output).await?;
        let PublishOutcome::Published(publication) = Box::pin(
            Publisher::new(built.dataset)
                .with_edition(Edition::Default)
                .with_pdfs(self.site.pdfs)
                .render(&built.plan, &output),
        )
        .await?
        else {
            bail!(
                "the grouped PDF {} was superseded",
                self.group.slug.as_str()
            )
        };
        let pdf = publication
            .pdf()
            .context("the grouped edition rendered no PDF")?;
        let work: Vec<Arc<dyn Collector>> =
            vec![Arc::new(PublishedArtifactFile::new(
                site,
                pdf,
                self.group.route().as_str().to_owned(),
            )?)];
        collect_all(work, writer, 1).await
    }

    /// Stage the files of `home` as one N-Triples file, adding its family
    /// membership and, unless it declares one, the `sh:declare` binding of
    /// its own namespace.
    async fn stage_member(
        &self,
        home: &OntologyHome,
        path: &Path,
    ) -> Result<()> {
        let ontology = &home.ontology;
        // bounded: the member's files, each within the artifact budget.
        let mut writer = DatasetWriter::new(
            Vec::new(),
            RdfSyntax::NTriples,
            &Prefixes::default(),
        )
        .await?;
        let mut declared = false;
        let files = std::iter::once(&home.file).chain(
            home.members
                .iter()
                .filter(|member| !member.declares)
                .map(|member| &member.file),
        );
        for source in files {
            let file = source.path();
            // bounded: one source file within the artifact budget.
            let bytes =
                async_fs_io::read_bounded(file, MAX_ARTIFACT_BYTES as usize)
                    .await?;
            let Some(SourceSyntax::Rdf(syntax)) =
                SourceSyntax::detect(file, &Head::from_bytes(&bytes))
            else {
                bail!("{} has no RDF format", file.display())
            };
            let base = source.base()?;
            let mut statements =
                RdfDocument::new(&bytes, syntax, base.as_str()).reader()?;
            while let Some(mut quad) = statements
                .next_quad()
                .await
                .with_context(|| file.display().to_string())?
            {
                if quad.predicate.as_str() == format!("{SH}namespace") &&
                    matches!(&quad.object, Term::Literal(value) if value.value() == ontology.as_str())
                {
                    declared = true;
                }
                quad.graph_name = GraphName::DefaultGraph;
                writer.write(&quad).await?;
            }
        }
        let mut extra = vec![Triple::new(
            ontology.clone(),
            NamedNode::new(format!("{GOVERNANCE}inFamily"))?,
            self.group.node.clone(),
        )];
        if !declared {
            let declaration = BlankNode::new(format!(
                "pdfgroupdeclaration{}",
                home.slug.as_str().replace('-', "")
            ))?;
            extra.extend([
                Triple::new(
                    ontology.clone(),
                    NamedNode::new(format!("{SH}declare"))?,
                    declaration.clone(),
                ),
                Triple::new(
                    NamedOrBlankNode::from(declaration.clone()),
                    NamedNode::new(format!("{SH}prefix"))?,
                    Literal::new_simple_literal(home.slug.as_str()),
                ),
                Triple::new(
                    declaration,
                    NamedNode::new(format!("{SH}namespace"))?,
                    Literal::new_simple_literal(ontology.as_str()),
                ),
            ]);
        }
        for triple in extra {
            writer
                .write(&triple.in_graph(GraphName::DefaultGraph))
                .await?;
        }
        let staged = writer.finish().await?;
        // N-Triples repeats every IRI: a source within the limit may exceed
        // it here, and the family build would leave the ontology out.
        ensure!(
            staged.len() as u64 <= MAX_RDF_BYTES,
            MemberTooLarge(ontology.clone())
        );
        async_fs_io::write_bytes(path, &staged).await?;
        Ok(())
    }

    /// The publication definitions of the grouped PDF: one Typst target
    /// whose profile publishes the group as a family.
    fn definitions(&self) -> Result<String> {
        let (_, first) = self.homes.first().context("an empty PDF group")?;
        let date = self
            .homes
            .iter()
            .map(|(_, metadata)| metadata.date.as_str())
            .max()
            .unwrap_or(first.date.as_str());
        // One licence only when every member states the same one.
        let license = first.license.as_ref().filter(|license| {
            self.homes.iter().all(|(_, metadata)| {
                metadata.license.as_ref() == Some(*license)
            })
        });
        let text = |value: &str| Literal::new_simple_literal(value).to_string();
        let english = |value: &str| {
            Literal::new_language_tagged_literal_unchecked(value, "en")
                .to_string()
        };
        let group = &self.group.node;
        let mut definitions = format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n\
             @prefix pub: <https://ekgf.org/ontology/artifact-publication#> .\n\
             @prefix gov: <{GOVERNANCE}> .\n\
             @prefix dct: <http://purl.org/dc/terms/> .\n\
             @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
             <{PROJECT}> a ga:Project ; ga:target <{TARGET}> .\n\
             <urn:grapharch:pdf-group-scope> a ga:Scope .\n\
             <urn:grapharch:pdf-group-profile> a ga:Profile, \
             pub:PublicationProfile ; pub:publishesFamily {group} ; ga:theme \
             ga:SpecificationTheme .\n\
             {group} a gov:Family ; rdfs:label {title} .\n\
             <{TARGET}> a ga:Target ; dct:title {title} ;\n\
             \x20 dct:description {description} ; rdfs:comment {comment} ;\n\
             \x20 ga:scope <urn:grapharch:pdf-group-scope> ; ga:profile \
             <urn:grapharch:pdf-group-profile> ;\n\
             \x20 ga:renderer ga:TypstRenderer ; ga:documentType \
             ga:SpecificationDocument ;\n\
             \x20 ga:slug {slug} ; ga:destination \"pdf\" ;\n\
             \x20 ga:thisVersion {group} ; ga:latestVersion {group} ;\n\
             \x20 {license}ga:publicationStatus {status} ;\n\
             \x20 ga:publicationDate \"{date}\"^^<http://www.w3.org/2001/XMLSchema#date> ;\n\
             \x20 ga:publisher <urn:grapharch:pdf-group-authority> .\n\
             <urn:grapharch:pdf-group-authority> a gov:Authority ; \
             rdfs:label {publisher} ; ga:shortName {publisher_text} ; \
             ga:slug {publisher_slug} .\n",
            title = english(&self.group.title),
            description = text(&format!(
                "The {} ontologies the {} website publishes, in one PDF.",
                self.group.title, self.site.title
            )),
            comment = text(
                "GraphArch generated this PDF from the ontologies' own \
                 annotations; nobody has reviewed or approved it."
            ),
            slug = text(self.group.slug.as_str()),
            license = license
                .map(|license| format!("ga:license {license} ;\n  "))
                .unwrap_or_default(),
            status = text(super::super::ontology_home::PUBLICATION_STATUS),
            publisher = english(self.site.title),
            publisher_text = text(self.site.title),
            publisher_slug = text(
                grapharch_core::pdf_name::Slug::from_text(self.site.title)?
                    .as_str()
            ),
        );
        if let Some(copy) = self.copy {
            for statement in copy.statements(&NamedNode::new(PROJECT)?) {
                writeln!(definitions, "{statement} .")?;
            }
        }
        Ok(definitions)
    }
}
