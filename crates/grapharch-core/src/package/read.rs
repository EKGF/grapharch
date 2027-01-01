//! Reading what is in each package from a revision that states it.
use {
    super::{
        ekgid::Ekgid,
        file::{FileRule, PackageFile},
        model::Package,
        packaging::Packaging,
        part::{PackagePart, PartStanding},
        path::PackagePath,
        refusal::PackageRefusal,
        set::{Packages, UseCasePackaging},
        terms::{PROCESSOR, package},
    },
    crate::{
        dataset::{CONTROL, Dataset, Rows},
        namespace::{NAMESPACE, term},
        original_file::{OriginalFiles, Retained},
        view::RevisionView,
    },
    anyhow::{Context, Result, bail},
    oxigraph::sparql::QuerySolution,
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// The rows of `pattern` that the documentor of the packages states, and not
/// a file of the repository that describes a package itself.
async fn stated(
    view: &RevisionView,
    variables: &str,
    pattern: &str,
) -> Result<Rows> {
    view.dataset()
        .select(format!(
            "SELECT DISTINCT {variables} WHERE {{ {} GRAPH <{CONTROL}> {{ {} \
             ?_attempt0 {} <{PROCESSOR}> }} }} ORDER BY {variables}",
            view.pattern(pattern, 0),
            Dataset::logical_attempt(0),
            term("collector")
        ))
        .await
}

fn node<'a>(row: &'a QuerySolution, name: &str) -> Result<&'a NamedNode> {
    match row.get(name) {
        Some(Term::NamedNode(node)) => Ok(node),
        _ => bail!("what is in a package names ?{name} by an IRI"),
    }
}

/// What a package has before its parts and files are put in order.
#[derive(Default)]
struct Content {
    root:  Option<Ekgid>,
    // bounded: as the parts and files of `Package`.
    parts: Vec<PackagePart>,
    files: Vec<PackageFile>,
}

impl Packages {
    /// What is in each package, as `view` states it. The revision of `view`
    /// has what the documentors wrote.
    pub async fn read(view: &RevisionView) -> Result<Self> {
        let mut contents: BTreeMap<NamedNode, Content> = BTreeMap::new(); // bounded: the packages.
        let mut rows = stated(
            view,
            "?package ?root",
            &format!("?package {} ?root", package("artifact")),
        )
        .await?;
        while let Some(row) = rows.next().await? {
            let root = node(&row, "root")?;
            contents
                .entry(node(&row, "package")?.clone())
                .or_default()
                .root =
                Some(Ekgid::try_new(root.as_str()).with_context(|| {
                    format!("the packaged use case {root}")
                })?);
        }
        Self::read_parts(view, &mut contents).await?;
        Self::read_files(view, &mut contents).await?;
        let packages = contents
            .into_iter()
            .map(|(package, content)| {
                let root = content.root.with_context(|| {
                    format!("{package} names no packaged use case")
                })?;
                Ok(Package::new(root, content.parts, content.files))
            })
            .collect::<Result<Vec<_>>>()?; // bounded: the packages.
        Ok(Self::new(
            packages,
            Self::read_use_cases(view).await?,
        ))
    }

    async fn read_parts(
        view: &RevisionView,
        contents: &mut BTreeMap<NamedNode, Content>,
    ) -> Result<()> {
        let standings = [
            PartStanding::Included,
            PartStanding::Separate,
            PartStanding::LeftOut,
        ];
        let properties = standings
            .map(|standing| standing.property().to_string())
            .join(" ");
        let mut rows = stated(
            view,
            "?package ?property ?part",
            &format!(
                "VALUES ?property {{ {properties} }} ?package ?property ?part"
            ),
        )
        .await?;
        while let Some(row) = rows.next().await? {
            let property = node(&row, "property")?;
            let standing = standings
                .into_iter()
                .find(|standing| &standing.property() == property)
                .context("a part with an unknown standing")?;
            contents
                .entry(node(&row, "package")?.clone())
                .or_default()
                .parts
                .push(PackagePart {
                    use_case: node(&row, "part")?.clone(),
                    standing,
                });
        }
        Ok(())
    }

    async fn read_files(
        view: &RevisionView,
        contents: &mut BTreeMap<NamedNode, Content>,
    ) -> Result<()> {
        let mut kept: BTreeMap<NamedNode, Retained> = BTreeMap::new(); // bounded: the files that one build keeps.
        let mut originals = OriginalFiles::read(view).await?;
        while let Some(original) = originals.next().await? {
            kept.insert(original.file, original.retained);
        }
        let mut rows = stated(
            view,
            "?package ?path ?file ?rule",
            &format!(
                "?package {} ?member . ?member {} ?file ; {} ?path ; {} ?rule",
                term("packageFile"),
                term("packagedFile"),
                term("pathInPackage"),
                term("fileRule")
            ),
        )
        .await?;
        while let Some(row) = rows.next().await? {
            let file = node(&row, "file")?;
            let Some(Term::Literal(path)) = row.get("path") else {
                bail!("{file} has no path in its package")
            };
            let path = path
                .value()
                .strip_prefix(PackagePath::FILES)
                .and_then(|path| path.strip_prefix('/'))
                .with_context(|| {
                    format!("{file} is not below {}/", PackagePath::FILES)
                })?;
            let rule = node(&row, "rule")?
                .as_str()
                .strip_prefix(NAMESPACE)
                .and_then(FileRule::of_local)
                .with_context(|| {
                    format!("{file} is in its package by no rule")
                })?;
            contents
                .entry(node(&row, "package")?.clone())
                .or_default()
                .files
                .push(PackageFile {
                    file: file.clone(),
                    path: PackagePath::try_new(path)?,
                    rule,
                    content: kept.get(file).cloned().with_context(|| {
                        format!("the bytes of {file} were not collected")
                    })?,
                });
        }
        Ok(())
    }

    async fn read_use_cases(
        view: &RevisionView,
    ) -> Result<BTreeMap<NamedNode, UseCasePackaging>> {
        let mut use_cases = BTreeMap::new(); // bounded: the use cases.
        let mut rows = stated(
            view,
            "?case ?packaging",
            &format!("?case {} ?packaging", term("effectivePackaging")),
        )
        .await?;
        while let Some(row) = rows.next().await? {
            let case = node(&row, "case")?;
            let packaging =
                Packaging::of_iri(node(&row, "packaging")?.as_str())
                    .with_context(|| format!("the packaging of {case}"))?;
            use_cases.insert(case.clone(), UseCasePackaging {
                packaging,
                refusal: None,
            });
        }
        let mut rows = stated(
            view,
            "?case ?refusal",
            &format!("?case {} ?refusal", term("packageRefusal")),
        )
        .await?;
        while let Some(row) = rows.next().await? {
            let case = node(&row, "case")?;
            let refusal = node(&row, "refusal")?
                .as_str()
                .strip_prefix(NAMESPACE)
                .and_then(PackageRefusal::of_local)
                .with_context(|| format!("why {case} has no package"))?;
            use_cases
                .get_mut(case)
                .with_context(|| format!("{case} has no packaging"))?
                .refusal = Some(refusal);
        }
        Ok(use_cases)
    }
}
