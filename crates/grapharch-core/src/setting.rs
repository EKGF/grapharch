//! What the settings of a project's configuration are for, in the words of
//! the messages about them, and an example of each.

/// A property that a project's configuration sets.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Setting {
    name:    &'static str,
    /// What it says, to follow "which".
    says:    &'static str,
    /// What to write after its name.
    example: &'static str,
}

impl Setting {
    const ALL: [Self; 37] = [
        Self::new(
            "body",
            "is the text of the part",
            "\"Some text.\"",
        ),
        Self::new(
            "collector",
            "names a source to collect",
            "ex:guide",
        ),
        Self::new(
            "collectorType",
            "says how the source is read",
            "ga:RdfFileCollector",
        ),
        Self::new(
            "component",
            "names what is placed",
            "ex:introduction",
        ),
        Self::new(
            "compose",
            "names a scope to include",
            "ex:other-scope",
        ),
        Self::new(
            "contribution",
            "names the source that the part comes from",
            "ex:contribution",
        ),
        Self::new(
            "definedTermsOnly",
            "says whether to list only the terms that are defined here",
            "true",
        ),
        Self::new(
            "destination",
            "is the folder that it is published in",
            "\"specification\"",
        ),
        Self::new(
            "documentorType",
            "says what writes the pages",
            "ga:VocabularyReferenceDocumentor",
        ),
        Self::new(
            "documentType",
            "says what kind of document it is",
            "ga:SpecificationDocument",
        ),
        Self::new(
            "format",
            "is the format of the text",
            "\"text/markdown\"",
        ),
        Self::new(
            "fragment",
            "names a part of the text",
            "ex:first-part",
        ),
        Self::new(
            "gitCommit",
            "is the commit to use",
            "\"0123456789abcdef0123456789abcdef01234567\"",
        ),
        Self::new(
            "includedIn",
            "names a scope it belongs to",
            "ex:scope",
        ),
        Self::new(
            "maxDepth",
            "says how many steps ga:traverse follows",
            "2",
        ),
        Self::new(
            "metadataSource",
            "names the source with the publication's details",
            "ex:ontology",
        ),
        Self::new(
            "negotiatedHtml",
            "names the target that browsers are sent to",
            "ex:specification",
        ),
        Self::new(
            "negotiatedPath",
            "is the address that serves the page and the RDF files",
            "\"ontology\"",
        ),
        Self::new(
            "order",
            "says where it comes among the others",
            "10",
        ),
        Self::new(
            "parentPlacement",
            "names the placement that it is beneath",
            "ex:chapter",
        ),
        Self::new(
            "pdfStandard",
            "names a standard that the PDF meets",
            "ga:PdfUa1",
        ),
        Self::new(
            "placement",
            "names a place in the order",
            "ex:first",
        ),
        Self::new(
            "processor",
            "names what made the contribution",
            "ex:collector",
        ),
        Self::new(
            "profile",
            "says which parts are published, and in which order",
            "ex:profile",
        ),
        Self::new("project", "names the project", "ex:project"),
        Self::new(
            "publisher",
            "names who publishes it",
            "ex:harbour-authority",
        ),
        Self::new(
            "rdfFormat",
            "names a format to publish the RDF in",
            "ga:TurtleFormat",
        ),
        Self::new(
            "rdfSource",
            "names a source to publish as RDF",
            "ex:ontology",
        ),
        Self::new(
            "renderer",
            "says what kind of publication to make",
            "ga:WebsiteRenderer",
        ),
        Self::new(
            "revision",
            "is the version of the source",
            "\"1\"",
        ),
        Self::new(
            "scope",
            "says what the publication is about",
            "ex:scope",
        ),
        Self::new(
            "slug",
            "is its name in addresses and file names",
            "\"harbour\"",
        ),
        Self::new(
            "source",
            "is the file or address to read",
            "\"ontology.ttl\"",
        ),
        Self::new(
            "subject",
            "names what the part is about",
            "ex:Ship",
        ),
        Self::new(
            "target",
            "names a publication to make",
            "ex:website",
        ),
        Self::new(
            "termType",
            "names the kind of terms to list",
            "<http://www.w3.org/2002/07/owl#Class>",
        ),
        Self::new(
            "traverse",
            "names a property to follow",
            "ex:hasPart",
        ),
    ];

    const fn new(
        name: &'static str,
        says: &'static str,
        example: &'static str,
    ) -> Self {
        Self { name, says, example }
    }

    fn of(name: &str) -> Option<&'static Self> {
        // The commit of the definitions is like that of the content.
        let name = match name {
            "definitionsCommit" => "gitCommit",
            _ => name,
        };
        Self::ALL.iter().find(|setting| setting.name == name)
    }

    /// `ga:order, which says where it comes among the others`.
    pub(crate) fn introduced(name: &str) -> String {
        match Self::of(name) {
            Some(setting) => format!("ga:{name}, which {}", setting.says),
            None => format!("ga:{name}"),
        }
    }

    /// `, for example with "ga:order 10"`, or nothing without an example.
    pub(crate) fn example(name: &str) -> String {
        Self::of(name)
            .map(|setting| {
                format!(", for example `ga:{name} {}`", setting.example)
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use {super::*, crate::validation::rules};

    #[test]
    fn a_required_setting_has_words_and_an_example() {
        for (class, fields) in rules() {
            for field in fields.iter().filter(|field| field.required) {
                assert!(
                    Setting::of(field.name).is_some(),
                    "{class} {}",
                    field.name
                );
            }
        }
    }
}
