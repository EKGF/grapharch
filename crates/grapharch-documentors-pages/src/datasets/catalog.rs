//! The distributions of the repository catalogue, read from collected RDF.
use {
    super::route,
    anyhow::{Result, bail, ensure},
    grapharch_core::{
        dataset::identity,
        distribution_kind::DistributionKind,
        namespace::term,
        publication_inventory::model::DCAT,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Most distributions one website documents.
const MAX_DISTRIBUTIONS: usize = 1024;
const DCT: &str = "http://purl.org/dc/terms/";

/// One field of a schema preview.
pub(super) struct FieldRow {
    order:           u64,
    pub(super) name: String,
    pub(super) kind: Option<String>,
}

/// One distribution and its preview.
pub(super) struct Distribution {
    pub(super) iri:        NamedNode,
    pub(super) path:       String,
    pub(super) route:      String,
    pub(super) media_type: NamedNode,
    pub(super) format:     String,
    pub(super) kind:       DistributionKind,
    pub(super) bytes:      u64,
    pub(super) rows:       Option<u64>,
    pub(super) statements: Option<u64>,
    pub(super) truncated:  bool,
    /// The newest commit date of the file, from the Git pass.
    pub(super) modified:   Option<Term>,
    // bounded: the collector's preview budgets.
    pub(super) fields:     Vec<FieldRow>,
    pub(super) classes:    Vec<(NamedNode, u64)>,
    pub(super) predicates: Vec<(NamedNode, u64)>,
}

impl Distribution {
    /// Whether the file is in an RDF syntax, whose statements a site
    /// documents.
    pub(super) fn rdf(&self) -> bool {
        [
            "turtle",
            "n-triples",
            "n-quads",
            "trig",
            "ld+json",
            "rdf+xml",
        ]
        .iter()
        .any(|syntax| self.media_type.as_str().ends_with(syntax))
    }
}

/// Every distribution, by repository path.
pub(super) struct Catalog {
    // bounded: MAX_DISTRIBUTIONS, each with bounded previews.
    pub(super) distributions: BTreeMap<String, Distribution>,
}

impl Catalog {
    pub(super) async fn read(
        view: &RevisionView,
        project: &str,
    ) -> Result<Self> {
        // The use case dataset's files are listed on its own page.
        let catalog = identity("data-catalog", &[project]);
        let p = |pattern: &str, index| view.pattern(pattern, index);
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?d ?path ?media ?format ?size ?kind ?rows ?statements \
                 ?truncated ?modified WHERE {{ {} {} {} {} {} {} OPTIONAL {{ \
                 {} }} OPTIONAL {{ {} }} OPTIONAL {{ {} }} OPTIONAL {{ {} {} \
                 }} }} ORDER BY ?path",
                p(&format!("{catalog} <{DCAT}distribution> ?d"), 0),
                p(
                    &format!("?d {} ?path", term("distributionPath")),
                    2
                ),
                p(&format!("?d <{DCAT}mediaType> ?media"), 3),
                p(&format!("?d <{DCT}format> ?format"), 4),
                p(&format!("?d <{DCAT}byteSize> ?size"), 5),
                p(
                    &format!("?d {} ?kind", term("distributionKind")),
                    11
                ),
                p(&format!("?d {} ?rows", term("rowCount")), 6),
                p(
                    &format!("?d {} ?statements", term("statementCount")),
                    7
                ),
                p(
                    &format!("?d {} ?truncated", term("previewTruncated")),
                    8
                ),
                p(
                    &format!(
                        "?revision a {} ; {} ?path",
                        term("PageRevision"),
                        term("sourcePath")
                    ),
                    9
                ),
                p(
                    &format!("?revision <{DCT}modified> ?modified"),
                    10
                ),
            ))
            .await?;
        let mut distributions: BTreeMap<String, Distribution> = BTreeMap::new();
        while let Some(row) = rows.next().await? {
            let iri = named(&row["d"])?;
            let path = text(&row["path"])?;
            ensure!(
                !distributions.contains_key(&path) &&
                    !distributions.values().any(|known| known.iri == iri),
                "distribution {iri} has more than one path, media type, \
                 format, size, kind or date"
            );
            let kind = named(&row["kind"])?;
            let Some(kind) = DistributionKind::from_iri(&kind) else {
                bail!("distribution {iri} has the unknown kind {kind}")
            };
            ensure!(
                distributions.len() < MAX_DISTRIBUTIONS,
                "the repository has more than {MAX_DISTRIBUTIONS} data \
                 distributions"
            );
            distributions.insert(path.clone(), Distribution {
                route: route::of(&path)?,
                path,
                media_type: named(&row["media"])?,
                format: text(&row["format"])?,
                kind,
                bytes: number(&row["size"])?,
                rows: row.get("rows").map(number).transpose()?,
                statements: row.get("statements").map(number).transpose()?,
                truncated: row.get("truncated").is_some_and(
                    |t| matches!(t, Term::Literal(l) if l.value() == "true"),
                ),
                modified: row.get("modified").cloned(),
                fields: Vec::new(),
                classes: Vec::new(),
                predicates: Vec::new(),
                iri,
            });
        }
        let mut catalog = Self { distributions };
        catalog.read_previews(view).await?;
        Ok(catalog)
    }

    async fn read_previews(&mut self, view: &RevisionView) -> Result<()> {
        let p = |pattern: &str, index| view.pattern(pattern, index);
        // Each branch names the distribution itself: a pattern joined to the
        // union from outside is compared with every row of every branch.
        let distribution = p(&format!("?d a <{DCAT}Distribution>"), 10);
        let usage = |property: &str, kind: &str, base: u16| {
            format!(
                "{{ {distribution} {} {} {} BIND(\"{kind}\" AS ?kind) }}",
                p(&format!("?d {} ?node", term(property)), base),
                p(
                    &format!("?node {} ?term", term("usedTerm")),
                    base + 1
                ),
                p(
                    &format!("?node {} ?count", term("usageCount")),
                    base + 2
                ),
            )
        };
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?d ?kind ?name ?type ?order ?term ?count WHERE {{ {{ \
                 {distribution} {} {} {} OPTIONAL {{ {} }} BIND(\"field\" AS \
                 ?kind) }} UNION {} UNION {} }} ORDER BY ?d",
                p(&format!("?d {} ?node", term("schemaField")), 0),
                p(&format!("?node {} ?name", term("fieldName")), 1),
                p(&format!("?node {} ?order", term("fieldOrder")), 2),
                p(&format!("?node {} ?type", term("fieldType")), 3),
                usage("classUsage", "class", 4),
                usage("predicateUsage", "predicate", 7),
            ))
            .await?;
        // bounded: one entry per distribution.
        let paths: BTreeMap<NamedNode, String> = self
            .distributions
            .iter()
            .map(|(path, distribution)| {
                (distribution.iri.clone(), path.clone())
            })
            .collect();
        while let Some(row) = rows.next().await? {
            let iri = named(&row["d"])?;
            let Some(distribution) = paths
                .get(&iri)
                .and_then(|path| self.distributions.get_mut(path))
            else {
                bail!("preview of {iri} belongs to no distribution")
            };
            match text(&row["kind"])?.as_str() {
                "field" => {
                    distribution.fields.push(FieldRow {
                        order: number(&row["order"])?,
                        name:  text(&row["name"])?,
                        kind:  row.get("type").map(text).transpose()?,
                    })
                },
                "class" => {
                    distribution
                        .classes
                        .push((named(&row["term"])?, number(&row["count"])?))
                },
                _ => {
                    distribution
                        .predicates
                        .push((named(&row["term"])?, number(&row["count"])?))
                },
            }
        }
        for distribution in self.distributions.values_mut() {
            distribution.fields.sort_by_key(|field| field.order);
            for usages in
                [&mut distribution.classes, &mut distribution.predicates]
            {
                usages
                    .sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            }
        }
        Ok(())
    }
}

fn named(term: &Term) -> Result<NamedNode> {
    match term {
        Term::NamedNode(node) => Ok(node.clone()),
        other => bail!("distribution facts must name IRIs, not {other}"),
    }
}

fn text(term: &Term) -> Result<String> {
    match term {
        Term::Literal(literal) => Ok(literal.value().to_owned()),
        other => bail!("distribution facts must be literals, not {other}"),
    }
}

fn number(term: &Term) -> Result<u64> { Ok(text(term)?.parse()?) }
