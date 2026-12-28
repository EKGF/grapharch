//! Which statements refine a website, and what each of them is about.
use {
    grapharch_core::{
        namespace::NAMESPACE,
        ontology,
        website_address::WebsiteAddress,
    },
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
const CONFIGURED_ONLY: [&str; 9] = [
    "contentSource",
    "documentor",
    "homeSourcePath",
    "includeRoot",
    "includeSourcePattern",
    "maxDiscoveredSources",
    "showcase",
    "showcaseArtifactsUrl",
    "showcasesSource",
];

/// Statements that only the renderers of a specification read.
const OF_A_SPECIFICATION: [&str; 5] = [
    "conformanceLanguage",
    "documentType",
    "metadataDisclosure",
    "negotiatedHtml",
    "tocFrontMatter",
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
const OF_THE_TARGET: [&str; 27] = [
    "author",
    "contributor",
    "copyright",
    "credit",
    "documentNumber",
    "documentationGraphPath",
    "editor",
    "editorDraft",
    "footerText",
    "formerEditor",
    "implementationReport",
    "keyword",
    "latestRecommendation",
    "license",
    "metadataRow",
    "notice",
    "pairedPdf",
    "pdfTocDepth",
    "pdfWorkers",
    "productLogo",
    "publicationDate",
    "publicationStatus",
    "publisher",
    "releaseVersion",
    "statusUrl",
    "subtitle",
    "testSuite",
];

/// Statements that add up when several files make them. Of any other
/// statement, one value counts.
const ADDITIVE: [&str; 24] = [
    "abbreviationScheme",
    "author",
    "authoritativeFor",
    "collector",
    "contributor",
    "credit",
    "disableRenderer",
    "editor",
    "excludeSourcePath",
    "excludeSourcePattern",
    "filePermalink",
    "footerGroup",
    "footerNote",
    "formerEditor",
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

    /// Whether only a specification uses the statement.
    pub(super) fn is_of_a_specification(self) -> bool {
        self.is_in(&OF_A_SPECIFICATION)
    }

    /// Whether the statement can also be about the specifications of the
    /// project, although an inferred website does not use it.
    pub(super) fn is_shared(self) -> bool {
        !self.needs_a_target() || self.is_in(&["documentor"])
    }

    /// Whether the GraphArch vocabulary has the property. A retired one that
    /// defined a publication counts, since the build names its replacement.
    pub(super) fn is_known(self) -> bool {
        self.is_defining() ||
            self.local().is_none_or(|name| {
                let declaration = format!("\nga:{name} a ");
                ontology::FILES
                    .iter()
                    .any(|file| file.text().contains(&declaration))
            })
    }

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
    fn only_the_vocabulary_has_settings() {
        for known in [
            "theme",
            "contentSource",
            "editor",
            "vendored",
            "specificationVersion",
        ] {
            assert!(Rule::of(&term(known)).is_known(), "{known}");
        }
        for unknown in ["tagLine", "theme a", "tag"] {
            let property =
                NamedNode::new_unchecked(format!("{NAMESPACE}{unknown}"));
            assert!(!Rule::of(&property).is_known(), "{unknown}");
        }
        let title = NamedNode::new_unchecked(DCT_TITLE);
        assert!(Rule::of(&title).is_known());
    }

    /// A property that the vocabulary gives to a target only is no setting
    /// of a profile, so it must be in one of the lists.
    #[test]
    fn every_property_of_a_target_has_a_place() {
        // Set by GraphArch itself, or read from another target by its IRI.
        let others = ["givenPublicationUrl", "pdfChapterPath"];
        let mut found = 0;
        for block in ontology::FILES
            .iter()
            .flat_map(|file| file.text().split("\nga:"))
        {
            let Some((name, rest)) = block.split_once(" a ") else {
                continue
            };
            if !rest.contains("rdfs:domain ga:Target ") ||
                others.contains(&name)
            {
                continue;
            }
            found += 1;
            let property = term(name);
            let rule = Rule::of(&property);
            assert!(
                rule.is_defining() ||
                    rule.is_of_a_specification() ||
                    rule.subjects().target ||
                    rule.needs_a_target(),
                "{name}"
            );
        }
        assert!(found > 20, "only {found} properties");
    }

    #[test]
    fn each_statement_is_about_what_its_renderer_reads() {
        assert!(Rule::of(&term("repository")).subjects().project);
        assert!(Rule::of(&term("footerText")).subjects().target);
        let maker = Rule::of(&term("publisher")).subjects();
        assert!(maker.project && maker.target && !maker.profile);
        assert!(Rule::of(&term("editor")).subjects().target);
        assert!(Rule::of(&term("theme")).subjects().profile);
    }
}
