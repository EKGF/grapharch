//! Stating what is in each package.
use {
    super::{
        model::Package,
        part::PartStanding,
        set::Packages,
        terms::package,
    },
    crate::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    anyhow::Result,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

impl PartStanding {
    /// The property of a package that names a part with this standing.
    pub(super) fn property(self) -> NamedNode {
        match self {
            Self::Included => package("includedPart"),
            Self::Separate => term("separatePart"),
            Self::LeftOut => term("leftOutPart"),
        }
    }
}

impl Packages {
    /// State the packages of `project`, and how each use case is packaged.
    pub async fn write(
        &self,
        stream: &mut ContributionStream,
        project: &str,
    ) -> Result<()> {
        for (case, found) in self.use_cases() {
            let packaging = NamedNode::new_unchecked(found.packaging.iri());
            fact(
                stream,
                case,
                term("effectivePackaging"),
                packaging,
            )
            .await?;
            if let Some(refusal) = found.refusal {
                fact(
                    stream,
                    case,
                    term("packageRefusal"),
                    term(refusal.local()),
                )
                .await?;
            }
        }
        for package in self.iter() {
            package.write(stream, project).await?;
        }
        Ok(())
    }
}

impl Package {
    async fn write(
        &self,
        stream: &mut ContributionStream,
        project: &str,
    ) -> Result<()> {
        let iri = self.iri(project);
        let class = NamedNode::new_unchecked(RDF_TYPE);
        fact(stream, &iri, class.clone(), package("Package")).await?;
        fact(
            stream,
            &iri,
            package("artifactKind"),
            package("UseCaseKind"),
        )
        .await?;
        fact(
            stream,
            &iri,
            package("artifact"),
            self.use_case().node(),
        )
        .await?;
        for part in self.parts() {
            fact(
                stream,
                &iri,
                part.standing.property(),
                part.use_case.clone(),
            )
            .await?;
        }
        for file in self.files() {
            let member = identity("package-file", &[
                iri.as_str(),
                file.file.as_str(),
            ]);
            fact(stream, &iri, term("packageFile"), member.clone()).await?;
            fact(
                stream,
                &member,
                class.clone(),
                term("PackageFile"),
            )
            .await?;
            fact(
                stream,
                &member,
                term("packagedFile"),
                file.file.clone(),
            )
            .await?;
            fact(
                stream,
                &member,
                term("pathInPackage"),
                Literal::new_simple_literal(file.path.in_package()),
            )
            .await?;
            fact(
                stream,
                &member,
                term("fileRule"),
                term(file.rule.local()),
            )
            .await?;
        }
        Ok(())
    }
}

async fn fact(
    stream: &mut ContributionStream,
    subject: &NamedNode,
    predicate: NamedNode,
    object: impl Into<Term>,
) -> Result<()> {
    stream
        .write(Quad::new(
            subject.clone(),
            predicate,
            object,
            GraphName::DefaultGraph,
        ))
        .await
}
