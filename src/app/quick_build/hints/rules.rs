//! Which statements refine a website, and what each of them is about.
use {
    grapharch_core::{namespace::NAMESPACE, website_address::WebsiteAddress},
    oxrdf::NamedNode,
};

const DCT_TITLE: &str = "http://purl.org/dc/terms/title";
const DCT_DESCRIPTION: &str = "http://purl.org/dc/terms/description";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// Statements that define a publication, which an inferred website has of
/// its own.
const DEFINING: [&str; 18] = [
    "target",
    "scope",
    "profile",
    "renderer",
    "destination",
    "containsTarget",
    "ontologySource",
    "rdfSource",
    "rdfFormat",
    "negotiatedPath",
    "slug",
    "definitions",
    "contentRevision",
    "specificationVersion",
    "publicationUrl",
    "thisVersion",
    "latestVersion",
    "previousVersion",
];

/// Statements that only a project with a website target can make, because an
/// inferred website reads the whole directory.
const CONFIGURED_ONLY: [&str; 8] = [
    "contentSource",
    "documentor",
    "homeSourcePath",
    "includeRoot",
    "includeSourcePattern",
    "maxDiscoveredSources",
    "showcase",
    "showcasesSource",
];

/// Statements that a renderer reads from the project.
const OF_THE_PROJECT: [&str; 9] = [
    "abbreviationScheme",
    "collector",
    "listedRepository",
    "publishedSeparately",
    "repository",
    "publisher",
    "sourceLinkBase",
    "softwareProject",
    "unofficialCopyOf",
];

/// Statements that a renderer reads from the website target.
const OF_THE_TARGET: [&str; 17] = [
    "copyright",
    "credit",
    "documentationGraphPath",
    "footerText",
    "keyword",
    "license",
    "metadataRow",
    "notice",
    "pdfTocDepth",
    "pdfWorkers",
    "productLogo",
    "publicationDate",
    "publicationStatus",
    "publisher",
    "releaseVersion",
    "statusUrl",
    "subtitle",
];

/// Statements that add up when several files make them. Of any other
/// statement, one value counts.
const ADDITIVE: [&str; 20] = [
    "abbreviationScheme",
    "authoritativeFor",
    "collector",
    "credit",
    "disableRenderer",
    "excludeSourcePath",
    "excludeSourcePattern",
    "filePermalink",
    "footerGroup",
    "footerNote",
    "headerLink",
    "issueSeverity",
    "keyword",
    "listedRepository",
    "metadataRow",
    "notice",
    "omitChapter",
    "publishedSeparately",
    "upstreamSpec",
    "vendored",
];

/// Statements that count in a file outside the project's own definitions,
/// such as an ontology that was copied into the repository. They describe
/// the website or turn a part of it off. None makes a build contact an
/// address, read outside its source, run a tool or write elsewhere, and a
/// statement that is not in this list does not count there.
const DESCRIBING: [&str; 53] = [
    "authoritativeFor",
    "brandLogo",
    "breadcrumbs",
    "classDiagrams",
    "copyright",
    "coverageAppendix",
    "credit",
    "diagramNote",
    "disableRenderer",
    "discoverBrandAssets",
    "excludeSourcePath",
    "excludeSourcePattern",
    "favicon",
    "filePermalink",
    "footerGroup",
    "footerNote",
    "footerText",
    "headerLink",
    "headerSourceLink",
    "issueSeverity",
    "keyword",
    "layout",
    "license",
    "linkedContentTabs",
    "maxReferenceSubjects",
    "maxSourcePrefixes",
    "metadataRow",
    "navigation",
    "notice",
    "omitChapter",
    "outlineInSidebar",
    "pageNeighbors",
    "pdfGranularity",
    "pdfStandard",
    "pdfTermBound",
    "pdfTocDepth",
    "primaryNavigation",
    "publicationStatus",
    "publicationUrl",
    "relatedSitesTitle",
    "repository",
    "searchHighlight",
    "sidebarFollowsTab",
    "sidebarSections",
    "siteFooter",
    "siteRegistry",
    "siteSearch",
    "smartSymbols",
    "subtitle",
    "tagline",
    "termTable",
    "theme",
    "tocDepth",
];

/// A property as a statement about a website.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rule<'a>(&'a str);

/// How a statement names the sources that it leaves out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExclusionForm {
    Path,
    Pattern,
}

/// The resources of the inferred publication that a statement is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::quick_build) struct Subjects {
    pub(in crate::app::quick_build) project: bool,
    pub(in crate::app::quick_build) target:  bool,
    pub(in crate::app::quick_build) profile: bool,
}

impl<'a> Rule<'a> {
    pub(super) fn of(property: &'a NamedNode) -> Self {
        Self(property.as_str())
    }

    /// The local name of a property of the GraphArch vocabulary.
    fn local(self) -> Option<&'a str> { self.0.strip_prefix(NAMESPACE) }

    fn is_in(self, names: &[&str]) -> bool {
        self.local().is_some_and(|name| names.contains(&name))
    }

    /// The property as a message names it.
    pub(super) fn name(self) -> String {
        match self.local() {
            Some(name) => format!("ga:{name}"),
            None if self.0 == DCT_TITLE => "dct:title".to_owned(),
            None => format!("<{}>", self.0),
        }
    }

    /// Whether the statement is about the resource that makes it, and not
    /// about the website.
    pub(super) fn is_own(self) -> bool { self.0 == RDF_TYPE }

    pub(super) fn is_title(self) -> bool { self.0 == DCT_TITLE }

    /// Whether the build takes the value itself, and does not repeat the
    /// statement about the inferred publication.
    pub(super) fn is_defining(self) -> bool { self.is_in(&DEFINING) }

    /// Whether the statement is the address of the website.
    pub(super) fn is_address(self) -> bool {
        self.is_in(&[WebsiteAddress::STATED])
    }

    /// How the statement leaves out sources, when it does.
    pub(super) fn exclusion(self) -> Option<ExclusionForm> {
        match self.local() {
            Some("excludeSourcePath") => Some(ExclusionForm::Path),
            Some("excludeSourcePattern") => Some(ExclusionForm::Pattern),
            _ => None,
        }
    }

    /// Whether the statement needs a project with a website target.
    pub(super) fn needs_a_target(self) -> bool { self.is_in(&CONFIGURED_ONLY) }

    pub(super) fn is_additive(self) -> bool { self.is_in(&ADDITIVE) }

    /// Whether the statement counts outside the project's own definitions.
    /// A property of another vocabulary configures nothing.
    pub(super) fn describes(self) -> bool {
        self.local().is_none() || self.is_in(&DESCRIBING)
    }

    pub(super) fn subjects(self) -> Subjects {
        if self.0 == DCT_DESCRIPTION {
            return Subjects { project: true, target: false, profile: true };
        }
        let project = self.is_in(&OF_THE_PROJECT);
        let target = self.is_in(&OF_THE_TARGET);
        Subjects { project, target, profile: !project && !target }
    }
}

#[cfg(test)]
mod tests {
    use {super::*, grapharch_core::namespace::term};

    #[test]
    fn a_copied_file_can_only_describe() {
        for refused in [
            "collector",
            "documentor",
            "target",
            "destination",
            "contentSource",
            "showcasesSource",
            "contentRevision",
            "includeRoot",
            "publishedSeparately",
            "listedRepository",
            "aPropertyOfALaterVersion",
        ] {
            assert!(!Rule::of(&term(refused)).describes(), "{refused}");
        }
        for accepted in
            ["theme", "disableRenderer", "footerNote", "publicationUrl"]
        {
            assert!(
                Rule::of(&term(accepted)).describes(),
                "{accepted}"
            );
        }
    }

    #[test]
    fn each_statement_is_about_what_its_renderer_reads() {
        assert!(Rule::of(&term("repository")).subjects().project);
        assert!(Rule::of(&term("footerText")).subjects().target);
        let maker = Rule::of(&term("publisher")).subjects();
        assert!(maker.project && maker.target && !maker.profile);
        assert!(Rule::of(&term("theme")).subjects().profile);
    }
}
