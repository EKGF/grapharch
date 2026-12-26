//! The outputs of one build, each with an IRI of its own.
use {
    super::planned::PlannedOutput,
    grapharch_core::{output::OutputIri, pdf_name::Edition},
    std::collections::HashSet,
};

/// Every output of one build, in a fixed order.
///
/// The IRIs belong to the complete plan. A step that leaves outputs out must
/// do so after [`Self::new`] and never make a new plan from the outputs that
/// remain: when two outputs want one address, the second would then get the
/// IRI of the first, and a statement that omits the first would omit both.
#[derive(Clone, Debug)]
pub struct OutputPlan {
    /// The edition of every output that does not state another.
    edition: Edition,
    // bounded: the declared targets, and for a website two per ontology.
    outputs: Vec<(OutputIri, PlannedOutput)>,
}

impl OutputPlan {
    /// Give every output its IRI, made from the address it wants. Outputs may
    /// want the same address: the first in the order of
    /// [`PlannedOutput::precedence`] keeps that IRI, and any other gets one
    /// made from the address it is published at.
    pub fn new(edition: Edition, mut outputs: Vec<PlannedOutput>) -> Self {
        outputs.sort_by(|a, b| a.precedence().cmp(&b.precedence()));
        let mut taken = HashSet::new(); // bounded: one per output.
        let mut plan = Self { edition, outputs: Vec::new() };
        for output in outputs {
            let free = [&output.wanted, &output.published]
                .into_iter()
                .map(|address| address.iri())
                .find(|iri| !taken.contains(iri));
            let Some(iri) = free else {
                // Rendering reports the conflict itself.
                tracing::warn!(
                    code = "output-address-conflict",
                    address = output.published.as_str(),
                    "two outputs are planned at one address; the plan names \
                     only the first"
                );
                continue;
            };
            taken.insert(iri.clone());
            plan.outputs.push((iri, output));
        }
        plan
    }

    pub fn edition(&self) -> &Edition { &self.edition }

    pub fn outputs(
        &self,
    ) -> impl Iterator<Item = (&OutputIri, &PlannedOutput)> {
        self.outputs.iter().map(|(iri, output)| (iri, output))
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::outputs::OutputOrigin,
        anyhow::Result,
        grapharch_core::output::{OutputAddress, OutputKind},
        oxrdf::NamedNode,
    };

    fn node(iri: &str) -> NamedNode { NamedNode::new_unchecked(iri) }

    fn pdf(wanted: &str, subject: &str) -> Result<PlannedOutput> {
        Ok(PlannedOutput::new(
            OutputKind::Pdf,
            OutputAddress::file(wanted)?,
            Some(node(subject)),
            OutputOrigin::Inferred { evidence: node("urn:page") },
        ))
    }

    fn named(plan: &OutputPlan) -> Vec<(String, &str)> {
        plan.outputs()
            .map(|(iri, output)| {
                (
                    iri.as_named_node().as_str().to_owned(),
                    output.subject.as_ref().expect("subject").as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn an_output_that_moves_keeps_its_iri() -> Result<()> {
        let moved = pdf("site/guide.pdf", "urn:a")?
            .moved_to(OutputAddress::file("site/guide-2.pdf")?);
        let plan = OutputPlan::new(Edition::Default, vec![moved]);
        assert_eq!(named(&plan), [(
            "urn:grapharch:output:site/guide.pdf".to_owned(),
            "urn:a"
        )]);
        let (_, output) = plan.outputs().next().expect("one output");
        assert_eq!(output.published.as_str(), "site/guide-2.pdf");
        Ok(())
    }

    #[test]
    fn outputs_that_want_one_address_get_different_iris() -> Result<()> {
        let first = pdf("site/guide.pdf", "urn:a")?;
        let second = pdf("site/guide.pdf", "urn:b")?
            .moved_to(OutputAddress::file("site/guide-2.pdf")?);
        let expected = [
            (
                "urn:grapharch:output:site/guide.pdf".to_owned(),
                "urn:a",
            ),
            (
                "urn:grapharch:output:site/guide-2.pdf".to_owned(),
                "urn:b",
            ),
        ];
        for outputs in
            [vec![first.clone(), second.clone()], vec![second, first]]
        {
            assert_eq!(
                named(&OutputPlan::new(Edition::Default, outputs)),
                expected
            );
        }
        Ok(())
    }

    #[test]
    fn a_declared_output_keeps_the_iri_it_wants() -> Result<()> {
        let inferred = pdf("site/guide.pdf", "urn:a")?
            .moved_to(OutputAddress::file("site/guide-2.pdf")?);
        let mut declared = pdf("site/guide.pdf", "urn:b")?;
        declared.origin = OutputOrigin::Declared { target: node("urn:target") };
        let plan = OutputPlan::new(Edition::Default, vec![inferred, declared]);
        assert_eq!(named(&plan), [
            (
                "urn:grapharch:output:site/guide.pdf".to_owned(),
                "urn:b"
            ),
            (
                "urn:grapharch:output:site/guide-2.pdf".to_owned(),
                "urn:a"
            ),
        ]);
        Ok(())
    }
}
