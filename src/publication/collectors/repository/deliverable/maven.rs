//! Maven artefacts declared by `pom.xml`, read as XML and never built.
use {
    super::model::{
        Deliverable,
        DeliverableKind,
        DeliverableName,
        Evidence,
        Registry,
        RepositoryPath,
        SourceModule,
    },
    crate::publication::core::repository::package::{
        PackageVersion,
        SpdxExpression,
        web_url,
    },
    anyhow::{Context, Result},
};

/// Most `<modules>` followed from one POM.
pub(super) const MAX_MODULES: usize = 256;

/// The artefact one POM declares and the module directories it lists.
pub(super) struct Pom {
    pub(super) artifact: Option<Deliverable>,
    pub(super) modules:  Vec<String>, // bounded: MAX_MODULES.
}

pub(super) fn parse(path: &RepositoryPath, text: &str) -> Result<Pom> {
    let document = roxmltree::Document::parse(text)
        .with_context(|| format!("parse {}", path.as_str()))?;
    let project = document.root_element();
    fn child<'a, 'input>(
        node: roxmltree::Node<'a, 'input>,
        name: &str,
    ) -> Option<roxmltree::Node<'a, 'input>> {
        node.children()
            .find(|c| c.is_element() && c.tag_name().name() == name)
    }
    fn value(
        node: Option<roxmltree::Node<'_, '_>>,
        name: &str,
    ) -> Option<String> {
        node.and_then(|n| child(n, name))
            .and_then(|n| n.text())
            .map(str::trim)
            .filter(|v| !v.is_empty() && !v.contains("${"))
            .map(str::to_owned)
    }
    let parent = child(project, "parent");
    let group =
        value(Some(project), "groupId").or_else(|| value(parent, "groupId"));
    let modules = child(project, "modules")
        .into_iter()
        .flat_map(|m| m.children())
        .filter(|m| m.is_element() && m.tag_name().name() == "module")
        .filter_map(|m| m.text().map(|t| t.trim().to_owned()))
        .take(MAX_MODULES)
        .collect();
    let packaging = value(Some(project), "packaging");
    let (Some(group), Some(artifact)) =
        (group, value(Some(project), "artifactId"))
    else {
        return Ok(Pom { artifact: None, modules });
    };
    if packaging.as_deref() == Some("pom") {
        return Ok(Pom { artifact: None, modules });
    }
    let mut deliverable = Deliverable::new(
        DeliverableKind::MavenArtifact,
        DeliverableName::try_new(&format!("{group}:{artifact}"))?,
        Evidence::new(path.clone(), "pom.xml declares the artefact"),
    );
    deliverable.registry = Some(Registry::Maven);
    deliverable.version = value(Some(project), "version")
        .or_else(|| value(parent, "version"))
        .and_then(|v| PackageVersion::try_new(&v).ok());
    deliverable.license = child(project, "licenses")
        .and_then(|l| child(l, "license"))
        .and_then(|l| value(Some(l), "name"))
        .and_then(|l| SpdxExpression::try_new(&l).ok());
    deliverable.url = child(project, "distributionManagement")
        .and_then(|d| child(d, "repository"))
        .and_then(|r| value(Some(r), "url"))
        .and_then(|u| web_url(Some(&u)));
    deliverable.package = Some(path.as_str().to_owned());
    let directory = path.as_str().rsplit_once('/').map(|(d, _)| d);
    let source = RepositoryPath::join(
        directory
            .and_then(|d| RepositoryPath::try_new(d).ok())
            .as_ref(),
        "src/main",
    )?;
    deliverable.add_source(SourceModule::Path(source));
    Ok(Pom { artifact: Some(deliverable), modules })
}
