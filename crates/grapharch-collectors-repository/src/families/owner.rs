//! What an owner says about itself: its profile on the forge, and the umbrella
//! that it states in its families file.
use {
    super::{FamiliesRoot, Statements, menu::Entry},
    grapharch_core::{
        dataset::identity,
        namespace::NAMESPACE,
        repository::forge::ForgeRepository,
    },
    oxrdf::{GraphName, NamedNode, NamedOrBlankNode, Quad, Term},
    serde::{Deserialize, Serialize},
    url::Url,
};

/// The public profile of an owner.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Profile {
    /// The owner as the forge spells it.
    pub(super) login:   Option<String>,
    pub(super) name:    Option<String>,
    pub(super) website: Option<String>,
}

/// An owner as a header names it.
pub(super) struct Owner {
    /// Its page on the forge, in lower case: the one way to write it.
    pub(super) account: NamedNode,
    pub(super) name:    String,
    /// Its website, or its page on the forge.
    pub(super) url:     Url,
}

impl Owner {
    /// The owner of `repository`, or `None` when it has no address.
    pub(super) fn new(
        repository: &ForgeRepository,
        profile: &Profile,
    ) -> Option<Self> {
        let login = profile.login.as_deref().unwrap_or(repository.namespace());
        let page = |owner: &str| {
            Url::parse(&format!("https://{}/{owner}", repository.host())).ok()
        };
        Some(Self {
            account: NamedNode::new(page(&login.to_ascii_lowercase())?).ok()?,
            name:    profile.name.clone().unwrap_or_else(|| login.to_owned()),
            url:     profile
                .website
                .as_deref()
                .and_then(Self::website)
                .or_else(|| page(login))?,
        })
    }

    /// A website as a person writes it, often without `https://`.
    fn website(text: &str) -> Option<Url> {
        let whole = if text.contains("://") {
            text.to_owned()
        } else {
            format!("https://{text}")
        };
        Entry::web_address(&whole)
    }

    /// The umbrella that `file`, the families file of `root`, states for the
    /// root or else for this owner, as statements about `menu`. Its resources
    /// have IRIs of their own there, so that they do not mix with what the
    /// project itself says about the same resources.
    pub(super) fn umbrella(
        &self,
        file: &Statements,
        root: &FamiliesRoot,
        menu: &NamedNode,
    ) -> Vec<Quad> {
        let umbrella = Self::term("umbrella");
        // bounded: the statements of one file.
        let of_root = if root.named {
            file.spellings(&root.repository)
        } else {
            Vec::new()
        };
        let of_root = of_root
            .into_iter()
            .filter(|subject| {
                file.about(|about| about == subject)
                    .any(|quad| quad.predicate == umbrella)
            })
            .collect::<Vec<_>>(); // bounded: as above.
        let mut quads = Vec::new(); // bounded: the statements of one file.
        // bounded: as above.
        let mut described: Vec<NamedNode> = Vec::new();
        for value in file
            .about(|subject| {
                if of_root.is_empty() {
                    self.is_account(subject)
                } else {
                    of_root.contains(subject)
                }
            })
            .filter(|quad| quad.predicate == umbrella)
            .map(|quad| &quad.object)
        {
            if let Term::NamedNode(node) = value &&
                !described.contains(node)
            {
                described.push(node.clone());
                for part in ["brandLogo", "identityMark", "headerLink"] {
                    let part = format!("{NAMESPACE}{part}");
                    described.extend(file.nodes(node, &part).cloned());
                }
            }
            quads.push(Quad::new(
                menu.clone(),
                umbrella.clone(),
                value.clone(),
                GraphName::DefaultGraph,
            ));
        }
        described.retain(|node| {
            file.about(|subject| subject == node).next().is_some()
        });
        for node in &described {
            quads.extend(
                file.about(|subject| subject == node)
                    .filter(|quad| Self::is_usable(quad))
                    .cloned(),
            );
        }
        // One that the file does not describe is of GraphArch's own.
        let own = |node: &NamedNode| {
            if described.contains(node) {
                identity("owner-umbrella", &[menu.as_str(), node.as_str()])
            } else {
                node.clone()
            }
        };
        for quad in &mut quads {
            if let NamedOrBlankNode::NamedNode(node) = &mut quad.subject {
                *node = own(node);
            }
            if let Term::NamedNode(node) = &mut quad.object {
                *node = own(node);
            }
        }
        quads.sort_by_cached_key(Quad::to_string);
        quads.dedup();
        quads
    }

    fn term(local: &str) -> NamedNode { grapharch_core::namespace::term(local) }

    fn is_account(&self, subject: &NamedNode) -> bool {
        subject
            .as_str()
            .trim_end_matches('/')
            .eq_ignore_ascii_case(self.account.as_str())
    }

    /// A relative address would lead into the website that shows it.
    fn is_usable(quad: &Quad) -> bool {
        let address = ["url", "image"]
            .iter()
            .any(|local| quad.predicate == Self::term(local));
        match &quad.object {
            Term::Literal(text) => !address || Url::parse(text.value()).is_ok(),
            Term::NamedNode(_) => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FamiliesRoot, Owner, Profile, Statements};

    fn owner(profile: &Profile) -> Owner {
        Owner::new(&super::super::tests::forge("Org/tool"), profile).unwrap()
    }

    fn text(value: &str) -> Option<String> { Some(value.into()) }

    #[test]
    fn an_owner_has_a_name_and_an_address() {
        for (website, url) in [
            (
                text("https://harbour.example"),
                "https://harbour.example/",
            ),
            (
                text("harbour.example/quay"),
                "https://harbour.example/quay",
            ),
            (
                text("javascript:alert(1)"),
                "https://github.com/ORG",
            ),
            (
                text("https://me:secret@a.example"),
                "https://github.com/ORG",
            ),
            (None, "https://github.com/ORG"),
        ] {
            let owner = owner(&Profile {
                login: text("ORG"),
                name: text("The Harbour"),
                website,
            });
            assert_eq!(owner.name, "The Harbour");
            assert_eq!(owner.url.as_str(), url);
            assert_eq!(owner.account.as_str(), "https://github.com/org");
        }
        assert_eq!(owner(&Profile::default()).name, "Org");
    }

    #[tokio::test]
    async fn the_umbrella_of_the_owner_keeps_apart() {
        let file = Statements::parse(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> . \
             <https://github.com/ORG/> ga:umbrella <urn:u> . \
             <https://github.com/other> ga:umbrella <urn:other> . \
             <urn:u> a ga:Umbrella ; ga:brandLogo <urn:b> , <urn:none> . \
             <urn:b> ga:url \"https://a.example/\" ; ga:image \"logo.svg\" . \
             <urn:other> a ga:Umbrella . <urn:project> ga:tagline \"No\" .",
            "https://example.org/",
        )
        .await
        .unwrap();
        let menu = oxrdf::NamedNode::new_unchecked("urn:menu");
        let root = FamiliesRoot::of_owner(&super::super::tests::forge("Org/x"))
            .unwrap();
        let quads = owner(&Profile::default()).umbrella(&file, &root, &menu);
        let text: String =
            quads.iter().map(|quad| format!("{quad}\n")).collect();
        assert_eq!(quads.len(), 5, "{text}");
        assert!(text.contains("<urn:none>"), "{text}");
        for absent in ["<urn:u>", "<urn:b>", "other", "logo.svg", "tagline"] {
            assert!(!text.contains(absent), "{absent}: {text}");
        }
    }
}
