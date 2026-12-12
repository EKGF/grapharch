//! Conventional logo and favicon files a zero-configuration build adopts:
//! the first collected image at a known path, unless an overlay declares its
//! own or sets `ga:discoverBrandAssets false`.
use {
    super::{
        discover::Inventory,
        overlay::BrandDiscovery,
        quads::{quad, title_quad},
    },
    crate::publication::core::{dataset::identity, namespace::term},
    oxrdf::{Literal, NamedNode, Quad},
    std::path::Path,
};

/// Logo candidates, most specific first.
const LOGOS: &[&str] = &[
    "docs/assets/logo.svg",
    "docs/assets/logo.png",
    "docs/images/logo.svg",
    "docs/images/logo.png",
    "docs/logo.svg",
    "docs/logo.png",
    "assets/logo.svg",
    "assets/logo.png",
    "logo.svg",
    "logo.png",
];

/// Favicon candidates, most specific first.
const FAVICONS: &[&str] = &[
    "docs/assets/favicon.svg",
    "docs/assets/favicon.png",
    "docs/favicon.svg",
    "docs/favicon.png",
    "assets/favicon.svg",
    "assets/favicon.png",
    "favicon.svg",
    "favicon.png",
];

/// The adopted brand files, as paths relative to the source root.
pub(super) struct BrandAssets {
    logo:    Option<&'static str>,
    favicon: Option<&'static str>,
}

impl BrandAssets {
    pub(super) fn discover(
        inventory: &Inventory,
        allowed: BrandDiscovery,
    ) -> Self {
        let found = |candidates: &'static [&'static str]| {
            candidates.iter().copied().find(|candidate| {
                inventory.files.iter().any(|path| {
                    path.strip_prefix(&inventory.root).ok() ==
                        Some(Path::new(candidate))
                })
            })
        };
        Self {
            logo:    allowed.logo.then(|| found(LOGOS)).flatten(),
            favicon: allowed.favicon.then(|| found(FAVICONS)).flatten(),
        }
    }

    /// The profile statements that select the adopted files.
    pub(super) fn quads(
        &self,
        project: &NamedNode,
        profile: &NamedNode,
        title: &str,
    ) -> Vec<Quad> {
        let mut quads = Vec::new(); // bounded: two brand files, five statements.
        if let Some(logo) = self.logo {
            let mark = identity("quick-brand-mark", &[project.as_str()]);
            quads.extend([
                quad(profile, "brandLogo", mark.clone()),
                quad(&mark, "type", term("BrandMark")),
                title_quad(&mark, title),
                quad(&mark, "url", Literal::new_simple_literal("./")),
                quad(&mark, "image", Literal::new_simple_literal(logo)),
            ]);
        }
        if let Some(favicon) = self.favicon {
            quads.push(quad(
                profile,
                "favicon",
                Literal::new_simple_literal(favicon),
            ));
        }
        quads
    }
}
