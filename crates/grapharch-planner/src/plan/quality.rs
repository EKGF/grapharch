//! Review competing source annotations without imposing RDF cardinalities.
use {
    anyhow::{Result, ensure},
    grapharch_core::{
        dataset::{CONTROL, Dataset, identity},
        diagnostic_graph::{
            Context,
            {self},
        },
        diagnostics::{Diagnostic, Severity, SourceLocation},
        issue_budget::IssueBudget,
        namespace::term,
        view::RevisionView,
        writer::ContributionStream,
    },
    oxrdf::{NamedNode, Quad, Term},
};

pub(super) async fn append(
    dataset: &Dataset,
    view: &RevisionView,
    revision: &NamedNode,
    project: &NamedNode,
    plan: &NamedNode,
    selected: Option<(&NamedNode, &NamedNode)>,
    stream: &mut ContributionStream,
) -> Result<()> {
    let pattern = view.pattern("?subject ?predicate ?value", 0);
    let selection = selection_pattern(dataset, selected, "?subject");
    let fields = [
        "http://www.w3.org/2000/01/rdf-schema#label",
        "http://www.w3.org/2004/02/skos/core#prefLabel",
        "http://purl.org/dc/terms/title",
        "http://purl.org/dc/elements/1.1/title",
        "http://www.w3.org/ns/shacl#name",
        "http://www.w3.org/ns/shacl#description",
        "http://purl.org/dc/elements/1.1/description",
        "http://www.w3.org/ns/prov#definition",
        "http://purl.org/dc/terms/description",
        "http://www.w3.org/2004/02/skos/core#definition",
        "https://ekgf.org/ontology/annotation#markdownDescription",
    ]
    .map(|iri| format!("<{iri}>"))
    .join(" ");
    let source = format!(
        "GRAPH <{CONTROL}> {{ {} ?_attempt0 {} \"collect\" }}",
        Dataset::logical_attempt(0),
        term("stage")
    );
    let mut groups = dataset
        .select(format!(
            "SELECT ?subject ?predicate ?language ?datatype WHERE {{ \
             {pattern} {source} {selection} VALUES ?predicate {{ {fields} }} \
             FILTER(isIRI(?subject) && isLiteral(?value)) \
             BIND(LCASE(LANG(?value)) AS ?language) BIND(DATATYPE(?value) AS \
             ?datatype) }} GROUP BY ?subject ?predicate ?language ?datatype \
             HAVING(COUNT(DISTINCT ?value) > 1) ORDER BY ?subject ?predicate \
             ?language"
        ))
        .await?;
    let mut budget = IssueBudget::default();
    // The sources' own issues come first, errors before review findings.
    retain_source_issues(
        dataset,
        revision,
        project,
        plan,
        selected,
        stream,
        &mut budget,
    )
    .await?;
    while let Some(row) = groups.next().await? {
        if !budget.admit(Severity::Info) {
            continue;
        }
        let Term::NamedNode(subject) = &row["subject"] else {
            anyhow::bail!("quality subject must be an IRI")
        };
        let predicate = &row["predicate"];
        let language = &row["language"];
        let datatype = &row["datatype"];
        let values = view.pattern(&format!("{subject} {predicate} ?value"), 0);
        let location = view.pattern(
            "?artifact <http://www.w3.org/ns/prov#atLocation> ?location",
            1,
        );
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?value ?origin ?location WHERE {{ {values} \
                 GRAPH <{CONTROL}> {{ {} ?_attempt0 {} \"collect\" ; {} \
                 ?origin }} FILTER(isLiteral(?value) && LCASE(LANG(?value)) = \
                 {language} && DATATYPE(?value) = {datatype}) \
                 BIND(IRI(STR(?origin)) AS ?artifact) OPTIONAL {{ {location} \
                 }} }} ORDER BY ?value ?origin ?location LIMIT 129",
                Dataset::logical_attempt(0),
                term("stage"),
                term("source")
            ))
            .await?;
        let mut message = format!(
            "Competing source annotations for {subject} {predicate} \
             ({language}). All values are retained for review; multiple \
             values are not automatically an RDF error."
        );
        let mut provenance = Vec::new(); // bounded: 128 value/source records per issue.
        while let Some(row) = rows.next().await? {
            let origin = row.get("location").unwrap_or(&row["origin"]).clone();
            let listed = format!("\n{} — source: {origin}", row["value"]);
            if provenance.len() == 128 ||
                message.len() + listed.len() > 255 * 1024
            {
                message.push_str("\nFurther values are not listed here.");
                break;
            }
            message.push_str(&listed);
            provenance.push((row["value"].clone(), origin));
        }
        let job = identity("quality-issue", &[
            revision.as_str(),
            subject.as_str(),
            &predicate.to_string(),
            &language.to_string(),
        ])
        .into_string();
        let context = Context {
            graph:     plan.clone(),
            id:        plan.clone(),
            project:   project.clone(),
            about:     subject.clone(),
            revision:  revision.clone(),
            processor: NamedNode::new_unchecked(
                "urn:grapharch:quality-inspector",
            ),
            source:    subject.as_str().into(),
        };
        let diagnostic = Diagnostic::new(
            Severity::Info,
            "competing-source-annotations",
            message,
            subject.as_str(),
        );
        for quad in diagnostic_graph::quads(&context, &job, &[diagnostic])?
            .into_iter()
            .filter(|q| q.predicate != term("diagnosticCount"))
        {
            stream.write(quad).await?;
        }
        let id = NamedNode::new(format!("urn:grapharch:diagnostic:{job}:0"))?;
        for (value, origin) in provenance {
            let statement = identity("quality-statement", &[
                revision.as_str(),
                subject.as_str(),
                &predicate.to_string(),
                &value.to_string(),
                &origin.to_string(),
            ]);
            for (predicate, object) in [
                (
                    "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
                    Term::NamedNode(NamedNode::new_unchecked(
                        "http://www.w3.org/1999/02/22-rdf-syntax-ns#Statement",
                    )),
                ),
                (
                    "http://www.w3.org/1999/02/22-rdf-syntax-ns#subject",
                    Term::NamedNode(subject.clone()),
                ),
                (
                    "http://www.w3.org/1999/02/22-rdf-syntax-ns#predicate",
                    predicate.clone(),
                ),
                (
                    "http://www.w3.org/1999/02/22-rdf-syntax-ns#object",
                    value,
                ),
                ("http://purl.org/dc/terms/source", origin.clone()),
            ] {
                stream
                    .write(Quad::new(
                        statement.clone(),
                        NamedNode::new_unchecked(predicate),
                        object,
                        plan.clone(),
                    ))
                    .await?;
            }
            stream
                .write(Quad::new(
                    id.clone(),
                    NamedNode::new_unchecked(
                        "http://www.w3.org/ns/prov#wasDerivedFrom",
                    ),
                    statement,
                    plan.clone(),
                ))
                .await?;
            stream
                .write(Quad::new(
                    id.clone(),
                    NamedNode::new_unchecked("http://purl.org/dc/terms/source"),
                    origin,
                    plan.clone(),
                ))
                .await?;
        }
    }
    markdown_issues(
        dataset,
        view,
        revision,
        project,
        plan,
        selected,
        stream,
        &mut budget,
    )
    .await?;
    match budget.summary(project.as_str()) {
        None => Ok(()),
        Some(summary) => {
            let job = identity("quality-issues-not-listed", &[
                revision.as_str(),
                plan.as_str(),
            ])
            .into_string();
            let context = Context {
                graph:     plan.clone(),
                id:        plan.clone(),
                project:   project.clone(),
                about:     project.clone(),
                revision:  revision.clone(),
                processor: NamedNode::new_unchecked(
                    "urn:grapharch:quality-inspector",
                ),
                source:    project.as_str().into(),
            };
            for quad in diagnostic_graph::quads(&context, &job, &[summary])?
                .into_iter()
                .filter(|q| q.predicate != term("diagnosticCount"))
            {
                stream.write(quad).await?;
            }
            Ok(())
        },
    }
}

/// Report Markdown the outline-based outputs cannot represent as authored:
/// skipped heading levels and raw HTML. Rendering applies the fallbacks.
#[expect(
    clippy::too_many_arguments,
    reason = "the shared quality stage inputs"
)]
async fn markdown_issues(
    dataset: &Dataset,
    view: &RevisionView,
    revision: &NamedNode,
    project: &NamedNode,
    plan: &NamedNode,
    selected: Option<(&NamedNode, &NamedNode)>,
    stream: &mut ContributionStream,
    budget: &mut IssueBudget,
) -> Result<()> {
    let fragments = view.pattern(
        &format!(
            "?fragment {} \"text/markdown\" ; {} ?body ; {} ?subject",
            term("format"),
            term("body"),
            term("subject")
        ),
        0,
    );
    let path = view.pattern(
        &format!("?fragment {} ?path", term("sourcePath")),
        1,
    );
    let selection = selection_pattern(dataset, selected, "?subject");
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?fragment ?subject ?body ?path WHERE {{ \
             {fragments} {selection} OPTIONAL {{ {path} }} \
             FILTER(isIRI(?subject) && (CONTAINS(?body, \"#\") || \
             CONTAINS(?body, \"<\"))) }}"
        ))
        .await?;
    // Each fragment is inspected as it streams; issue identities derive from
    // the fragment, so the order the store returns them in does not matter.
    while let Some(row) = rows.next().await? {
        let (
            Term::NamedNode(fragment),
            Term::NamedNode(subject),
            Term::Literal(body),
        ) = (&row["fragment"], &row["subject"], &row["body"])
        else {
            anyhow::bail!("Markdown fragment, subject and body must be typed")
        };
        let location = match row.get("path") {
            Some(Term::Literal(path)) => {
                Some(SourceLocation::file(path.value()))
            },
            _ => None,
        };
        for (index, mut issue) in
            grapharch_core::markdown_outline::MarkdownFindings::inspect(
                body.value(),
                subject.as_str(),
            )?
            .into_issues()
            .into_iter()
            .enumerate()
        {
            if !budget.admit(issue.severity) {
                continue;
            }
            issue.source_fragment = Some(fragment.as_str().into());
            issue.location = location.clone();
            let job = identity("markdown-quality-issue", &[
                revision.as_str(),
                fragment.as_str(),
                &issue.code,
                &index.to_string(),
            ])
            .into_string();
            let context = Context {
                graph:     plan.clone(),
                id:        plan.clone(),
                project:   project.clone(),
                about:     subject.clone(),
                revision:  revision.clone(),
                processor: NamedNode::new_unchecked(
                    "urn:grapharch:quality-inspector",
                ),
                source:    fragment.as_str().into(),
            };
            for quad in diagnostic_graph::quads(&context, &job, &[issue])?
                .into_iter()
                .filter(|q| q.predicate != term("diagnosticCount"))
            {
                stream.write(quad).await?;
            }
        }
    }
    Ok(())
}

async fn retain_source_issues(
    dataset: &Dataset,
    revision: &NamedNode,
    project: &NamedNode,
    plan: &NamedNode,
    selected: Option<(&NamedNode, &NamedNode)>,
    stream: &mut ContributionStream,
    budget: &mut IssueBudget,
) -> Result<()> {
    let ga = "https://ekgf.org/ontology/grapharch#";
    let view = RevisionView::new(dataset.clone(), revision.clone());
    let findings = view.pattern(
        &format!(
            "?issue a <{ga}Diagnostic> ; <{ga}severity> ?severity ; \
             <{ga}code> ?code ; <{ga}message> ?message ; \
             <{ga}unresolvedReference> ?reference"
        ),
        0,
    );
    let optional = |field: &str, variable: &str, index: u16| {
        format!(
            "OPTIONAL {{ {} }}",
            view.pattern(
                &format!("?issue <{ga}{field}> ?{variable}"),
                index
            )
        )
    };
    let fragment = optional("sourceFragment", "fragment", 1);
    let file = optional("sourceFile", "file", 2);
    let line = optional("sourceLine", "line", 3);
    let fix = optional("suggestedFix", "fix", 4);
    let selection = selection_pattern(dataset, selected, "?selectedSubject");
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?severity ?code ?message ?reference ?fragment \
             ?file ?line ?fix WHERE {{ {findings} BIND(IRI(?reference) AS \
             ?selectedSubject) {selection} {fragment} {file} {line} {fix} }} \
             ORDER BY IF(?severity = \"error\", 0, IF(?severity = \
             \"warning\", 1, 2)) ?reference ?code ?message"
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        let text = |name: &str| -> Result<String> {
            match &row[name] {
                Term::Literal(v) => Ok(v.value().into()),
                _ => anyhow::bail!("diagnostic {name} must be a literal"),
            }
        };
        let severity: Severity = text("severity")?.parse()?;
        if !budget.admit(severity) {
            continue;
        }
        let reference = text("reference")?;
        let code = text("code")?;
        let message = text("message")?;
        let about =
            NamedNode::new(&reference).unwrap_or_else(|_| project.clone());
        let job = identity("retained-quality-issue", &[
            revision.as_str(),
            &reference,
            &code,
            &message,
        ])
        .into_string();
        let context = Context {
            graph: plan.clone(),
            id: plan.clone(),
            project: project.clone(),
            about,
            revision: revision.clone(),
            processor: NamedNode::new_unchecked(
                "urn:grapharch:quality-inspector",
            ),
            source: reference.clone(),
        };
        let source_fragment = match row.get("fragment") {
            Some(Term::NamedNode(v)) => Some(v.as_str().into()),
            None => None,
            _ => anyhow::bail!("source fragment must be an IRI"),
        };
        let optional_text = |name: &str| -> Result<Option<String>> {
            match row.get(name) {
                None => Ok(None),
                Some(Term::Literal(v)) => Ok(Some(v.value().into())),
                Some(_) => anyhow::bail!("diagnostic {name} must be a literal"),
            }
        };
        let mut diagnostic =
            Diagnostic::new(severity, code, message, reference);
        diagnostic.source_fragment = source_fragment;
        diagnostic.location =
            match (optional_text("file")?, optional_text("line")?) {
                (Some(file), Some(line)) => {
                    Some(SourceLocation::line(file, line.parse()?))
                },
                (Some(file), None) => Some(SourceLocation::file(file)),
                (None, _) => None,
            };
        diagnostic.suggestion = optional_text("fix")?;
        for quad in diagnostic_graph::quads(&context, &job, &[diagnostic])?
            .into_iter()
            .filter(|q| q.predicate != term("diagnosticCount"))
        {
            stream.write(quad).await?;
        }
    }
    Ok(())
}

fn selection_pattern(
    dataset: &Dataset,
    selected: Option<(&NamedNode, &NamedNode)>,
    subject: &str,
) -> String {
    match selected {
        Some((snapshot, scope)) => {
            let view = RevisionView::new(dataset.clone(), snapshot.clone());
            format!(
                "FILTER EXISTS {{ {} }}",
                view.pattern(
                    &format!("{scope} {} {subject}", term("member")),
                    90
                )
            )
        },
        None => String::new(),
    }
}
