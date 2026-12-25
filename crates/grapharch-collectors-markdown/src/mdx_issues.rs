//! What GraphArch does not show of an MDX page: a quality issue for each
//! place it cannot read, and a statement of each unknown component. A plan
//! reports each component once for all pages.
use {
    anyhow::Result,
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        dataset::identity,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        mdx::MdxPage,
        namespace::term,
        quality_result::QualityResult,
    },
    oxrdf::{Literal, Quad},
};

pub(super) fn quads(
    page: &MdxPage,
    input: &FileInput,
    file: &str,
) -> Result<Vec<Quad>> {
    let fragment = input.fragment_id();
    let mut quads = Vec::new(); // bounded: what one page reports.
    for (index, problem) in page.problems.iter().enumerate() {
        let id = identity("mdx-issue", &[
            fragment.as_str(),
            &index.to_string(),
            &problem.text,
        ]);
        let issue = Diagnostic::new(
            Severity::Warning,
            "mdx-shown-as-written",
            format!("In MDX, {}.", problem.text),
            fragment.as_str(),
        )
        .at(SourceLocation::line(
            file,
            u32::try_from(problem.line)?,
        ));
        quads.extend(QualityResult::contributed(&fragment, id, &issue)?);
    }
    for component in &page.components {
        let usage = identity("mdx-component", &[
            fragment.as_str(),
            &component.name,
        ]);
        quads.extend([
            input.quad(&fragment, "mdxComponentUse", usage.clone()),
            input.quad(&usage, "type", term("MdxComponentUse")),
            input.quad(
                &usage,
                "mdxComponentName",
                Literal::new_simple_literal(&component.name),
            ),
            input.quad(
                &usage,
                "mdxComponentCount",
                Literal::from(u64::try_from(component.uses)?),
            ),
        ]);
        quads.extend(component.hidden.iter().map(|name| {
            input.quad(
                &usage,
                "mdxHiddenAttribute",
                Literal::new_simple_literal(name),
            )
        }));
    }
    Ok(quads)
}
