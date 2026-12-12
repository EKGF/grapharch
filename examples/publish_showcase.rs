//! Run the same showcase pipelines exercised by tests/showcases.rs.
mod support;

use {
    clap::Parser,
    grapharch::publication::renderers::registry::Publisher,
    std::path::{Path, PathBuf},
};

#[derive(Parser)]
struct Arguments {
    /// Collect Markdown, SPARQL, and OWL rather than the authored RDF
    /// showcase.
    #[arg(long, conflicts_with_all = ["specification", "w3c"])]
    mixed:         bool,
    /// Publish the standards-style specification showcase.
    #[arg(long, conflicts_with = "w3c")]
    specification: bool,
    /// Collect and render the pinned W3C RDF 1.2 N-Triples publication.
    #[arg(long)]
    w3c:           bool,
    /// Publish the native SKOS taxonomy showcase.
    #[arg(long, conflicts_with_all = ["mixed", "specification", "w3c", "use_cases"])]
    skos:          bool,
    /// Publish actual EKGF RDF use-case instances and their diagrams.
    #[arg(long, conflicts_with_all = ["mixed", "specification", "w3c"])]
    use_cases:     bool,
    /// Publish everything, then exit nonzero when an issue is at or above
    /// SEVERITY (error by default).
    #[arg(
        long,
        value_name = "SEVERITY",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "error",
        conflicts_with = "fail_fast"
    )]
    strict:        Option<grapharch::publication::core::diagnostics::Severity>,
    /// Stop at the first error instead of reporting it as a quality issue.
    #[arg(long, conflicts_with = "strict")]
    fail_fast:     bool,
    /// Artifact root; each target owns a separate subdirectory.
    output:        Option<PathBuf>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let arguments = Arguments::parse();
    let (dataset, plans) = if arguments.skos {
        support::skos(Path::new("examples/skos")).await?
    } else if arguments.use_cases {
        support::use_cases(Path::new("examples/use-cases")).await?
    } else if arguments.w3c {
        support::w3c(Path::new("examples/w3c-rdf12-n-triples")).await?
    } else if arguments.specification {
        support::specification(Path::new("examples/specification/project.ttl"))
            .await?
    } else if arguments.mixed {
        support::mixed(Path::new("examples/mixed-sources")).await?
    } else {
        support::authored(Path::new("examples/showcase/project.ttl")).await?
    };
    let policy =
        grapharch::publication::core::build_policy::BuildPolicy::from_flags(
            arguments.strict,
            arguments.fail_fast,
        );
    let root = arguments.output_root();
    let publisher = Publisher::new(dataset.clone())
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .with_policy(policy);
    let publications = support::publish(&publisher, &plans, &root).await?;
    dataset.export(root.join("documentation.nq")).await?;
    for publication in &publications {
        println!("{}", publication.directory.display());
        publication.conclude()?;
    }
    Ok(())
}

impl Arguments {
    fn output_root(self) -> PathBuf {
        self.output.unwrap_or_else(|| {
            PathBuf::from(
                if self.skos {
                    "output/pdf/grapharch-skos"
                } else if self.use_cases {
                    "output/pdf/grapharch-use-cases"
                } else if self.w3c {
                    "output/pdf/grapharch-w3c-rdf12-n-triples"
                } else if self.specification {
                    "output/pdf/grapharch-specification"
                } else if self.mixed {
                    "output/pdf/grapharch-mixed-sources"
                } else {
                    "output/pdf/grapharch-showcase"
                },
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn specification_and_authored_showcases_have_separate_default_roots() {
        let authored = Arguments::parse_from(["showcase"]).output_root();
        let specification =
            Arguments::parse_from(["showcase", "--specification"])
                .output_root();
        assert_ne!(authored, specification);
        assert_eq!(
            specification,
            PathBuf::from("output/pdf/grapharch-specification")
        );
    }
}
