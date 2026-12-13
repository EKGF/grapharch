//! One grouped PDF, rendered through the ontology family path: the members'
//! files are staged with the family membership and namespace declaration
//! the family build requires, publication definitions name the group as an
//! `artgov:Family`, and the rendered PDF is retained at the group's route.
use {
    super::plan::PdfGroup,
    crate::publication::{
        app::{
            ontology_family,
            quick_build::{
                ontology_home::{OntologyHome, SpecificationMetadata},
                ontology_specs::HostSite,
            },
        },
        collectors::asset::published_artifact::{
            MAX_ARTIFACT_BYTES,
            PublishedArtifactFile,
        },
        core::{
            Collector,
            collect_all,
            pdf_name::Edition,
            writer::GraphWriter,
        },
        renderers::registry::{PublishOutcome, Publisher},
    },
    anyhow::{Context, Result, bail},
    oxrdf::{BlankNode, Literal, NamedNode, NamedOrBlankNode, Term, Triple},
    oxrdfio::{RdfFormat, RdfParser, RdfSerializer},
    std::{path::Path, sync::Arc},
};

const SH: &str = "http://www.w3.org/ns/shacl#";
const GOVERNANCE: &str = "https://ekgf.org/ontology/artifact-governance#";
const PROJECT: &str = "urn:grapharch:pdf-group-project";
const TARGET: &str = "urn:grapharch:pdf-group-target";

/// One grouped PDF and the ontologies it covers.
pub(in crate::publication::app::quick_build) struct GroupEdition<'a> {
    pub(in crate::publication::app::quick_build) group: &'a PdfGroup,
    /// Each member with its specification metadata.
    pub(in crate::publication::app::quick_build) homes:
        Vec<(&'a OntologyHome, &'a SpecificationMetadata)>,
    pub(in crate::publication::app::quick_build) site:  HostSite<'a>,
}

impl GroupEdition<'_> {
    /// Render the group's PDF and retain it in the website `site`'s graph.
    pub(in crate::publication::app::quick_build) async fn publish(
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
        let built = Box::pin(ontology_family::collect(
            &source,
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
        let mut serializer = RdfSerializer::from_format(RdfFormat::NTriples)
            .for_writer(Vec::new());
        let mut declared = false;
        let paths = std::iter::once(&home.path).chain(
            home.members
                .iter()
                .filter(|member| !member.declares)
                .map(|member| &member.path),
        );
        for file in paths {
            let format = file
                .extension()
                .and_then(|extension| extension.to_str())
                .and_then(RdfFormat::from_extension)
                .with_context(|| {
                    format!("{} has no RDF format", file.display())
                })?;
            // bounded: one source file within the artifact budget.
            let bytes =
                async_fs_io::read_bounded(file, MAX_ARTIFACT_BYTES as usize)
                    .await?;
            let base = url::Url::from_file_path(
                async_fs_io::canonicalize(file).await?,
            )
            .map_err(|_| anyhow::anyhow!("invalid source file URL"))?;
            for quad in RdfParser::from_format(format)
                .with_base_iri(base.as_str())?
                .for_slice(&bytes)
            {
                let quad = quad.with_context(|| file.display().to_string())?;
                if quad.predicate.as_str() == format!("{SH}namespace") &&
                    matches!(&quad.object, Term::Literal(value) if value.value() == ontology.as_str())
                {
                    declared = true;
                }
                serializer.serialize_triple(&Triple::from(quad))?;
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
        for triple in &extra {
            serializer.serialize_triple(triple)?;
        }
        async_fs_io::write_bytes(path, &serializer.finish()?).await?;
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
        Ok(format!(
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
                crate::publication::core::pdf_name::Slug::from_text(self.site.title)?
                    .as_str()
            ),
        ))
    }
}
