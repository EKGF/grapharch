//! A configured website's own `ga:Chapter` and `ga:Section` declarations,
//! read leniently: every problem becomes a quality issue with a fallback.
use {
    crate::publication::core::{
        chapter::{ChapterCatalogue, ChapterRoute},
        namespace::{NAMESPACE, term},
        site_issue::SiteIssue,
        view::RevisionView,
    },
    anyhow::Result,
    oxrdf::{NamedNode, Term},
};

const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const DCT_TITLE: &str = "http://purl.org/dc/terms/title";
const DCT_DESCRIPTION: &str = "http://purl.org/dc/terms/description";
/// Most custom chapters a website may declare; the built-in chapters keep
/// the rest of the chapter budget.
pub(super) const MAX_CHAPTERS: usize = 8;
/// Most custom sections a website may declare.
pub(super) const MAX_SECTIONS: usize = 32;
/// Most source paths one section may name.
const MAX_PATHS: usize = 64;
/// The tab order of a custom chapter that declares none: after Data,
/// before Repository.
const DEFAULT_ORDER: i64 = 35;

/// One accepted custom chapter, with fallbacks applied.
pub(super) struct ChapterDeclaration {
    pub(super) iri:         NamedNode,
    pub(super) label:       String,
    pub(super) description: Option<String>,
    pub(super) route:       ChapterRoute,
    pub(super) order:       i64,
}

/// One accepted custom section, with fallbacks applied.
pub(super) struct SectionDeclaration {
    pub(super) iri:     NamedNode,
    pub(super) chapter: NamedNode,
    pub(super) label:   String,
    pub(super) order:   i64,
    /// Source paths, without a leading `./` or a trailing `/`.
    // bounded: MAX_PATHS.
    pub(super) paths: Vec<String>,
}

/// Reads and checks the declarations, recording each problem.
pub(super) struct Declarations<'a> {
    pub(super) view:   &'a RevisionView,
    pub(super) issues: &'a mut Vec<SiteIssue>,
}

impl Declarations<'_> {
    fn problem(&mut self, declaration: &NamedNode, problem: String) {
        self.issues.push(SiteIssue::InvalidChapterDeclaration {
            declaration: declaration.clone(),
            problem,
        });
    }

    /// The website's own resources of `class`, in IRI order.
    async fn declared(&mut self, class: &str) -> Result<Vec<NamedNode>> {
        let mut rows = self
            .view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?s WHERE {{ {} FILTER(!STRSTARTS(STR(?s), \
                 \"{NAMESPACE}\")) }} ORDER BY ?s LIMIT {}",
                self.view.pattern(&format!("?s a {}", term(class)), 0),
                MAX_SECTIONS + 1
            ))
            .await?;
        let mut found = Vec::new(); // bounded: MAX_SECTIONS + 1 rows.
        while let Some(row) = rows.next().await? {
            match &row["s"] {
                Term::NamedNode(node) => found.push(node.clone()),
                other => {
                    let anonymous = NamedNode::new_unchecked(format!(
                        "urn:grapharch:anonymous-{class}"
                    ));
                    self.problem(
                        &anonymous,
                        format!(
                            "a ga:{class} must be named by an IRI, not \
                             {other}; it is ignored"
                        ),
                    );
                },
            }
        }
        Ok(found)
    }

    /// The literal values of `predicate`, in value order.
    async fn literals(
        &self,
        subject: &NamedNode,
        predicate: &str,
    ) -> Result<Vec<String>> {
        let mut rows = self
            .view
            .objects_by(subject, &NamedNode::new_unchecked(predicate))
            .await?;
        let mut values = Vec::new(); // bounded: MAX_PATHS values are read.
        while let Some(row) = rows.next().await? {
            if values.len() > MAX_PATHS {
                break;
            }
            if let Term::Literal(value) = &row["value"] &&
                !value.value().trim().is_empty()
            {
                values.push(value.value().trim().to_owned());
            }
        }
        values.sort();
        Ok(values)
    }

    async fn label(&mut self, subject: &NamedNode) -> Result<String> {
        let mut labels = self.literals(subject, RDFS_LABEL).await?;
        if labels.is_empty() {
            labels = self.literals(subject, DCT_TITLE).await?;
        }
        match labels.as_slice() {
            [label] => Ok(label.clone()),
            [first, ..] => {
                let first = first.clone();
                self.problem(
                    subject,
                    format!(
                        "it declares {} labels; \"{first}\" is used",
                        labels.len()
                    ),
                );
                Ok(first)
            },
            [] => {
                let fallback = Self::local_name(subject);
                self.problem(
                    subject,
                    format!(
                        "it declares no rdfs:label or dct:title; \
                         \"{fallback}\" is used"
                    ),
                );
                Ok(fallback)
            },
        }
    }

    async fn order(
        &mut self,
        subject: &NamedNode,
        fallback: i64,
    ) -> Result<i64> {
        let values = self
            .literals(subject, &format!("{NAMESPACE}sectionOrder"))
            .await?;
        let parsed: Vec<i64> = values
            .iter()
            .filter_map(|value| value.parse().ok())
            .collect();
        Ok(match parsed.iter().min() {
            Some(order)
                if parsed.len() == values.len() && values.len() == 1 =>
            {
                *order
            },
            Some(order) => {
                self.problem(
                    subject,
                    format!(
                        "it declares {} ga:sectionOrder values, not one \
                         integer; {order} is used",
                        values.len()
                    ),
                );
                *order
            },
            None if values.is_empty() => fallback,
            None => {
                self.problem(
                    subject,
                    format!(
                        "its ga:sectionOrder is not an integer; {fallback} is \
                         used"
                    ),
                );
                fallback
            },
        })
    }

    /// Every accepted custom chapter, in IRI order.
    pub(super) async fn chapters(
        &mut self,
        catalogue: &ChapterCatalogue,
    ) -> Result<Vec<ChapterDeclaration>> {
        let mut routes: Vec<String> = catalogue
            .chapters()
            .iter()
            .map(|chapter| chapter.route.as_str().to_owned())
            .collect(); // bounded: the chapter budget.
        let mut chapters = Vec::new(); // bounded: MAX_CHAPTERS.
        for iri in self.declared("Chapter").await? {
            if chapters.len() == MAX_CHAPTERS {
                self.problem(
                    &iri,
                    format!(
                        "a website may declare at most {MAX_CHAPTERS} \
                         chapters; this one is omitted"
                    ),
                );
                continue;
            }
            let label = self.label(&iri).await?;
            let description = self
                .literals(&iri, DCT_DESCRIPTION)
                .await?
                .into_iter()
                .next();
            let order = self.order(&iri, DEFAULT_ORDER).await?;
            let route = self.route(&iri, &label, &routes).await?;
            routes.push(route.as_str().to_owned());
            chapters.push(ChapterDeclaration {
                iri,
                label,
                description,
                route,
                order,
            });
        }
        Ok(chapters)
    }

    /// The declared route, else one derived from the label; a route
    /// another chapter already has is numbered.
    async fn route(
        &mut self,
        iri: &NamedNode,
        label: &str,
        chapters: &[String],
    ) -> Result<ChapterRoute> {
        let declared = self
            .literals(iri, &format!("{NAMESPACE}chapterRoute"))
            .await?;
        let derived = format!(
            "{}/",
            crate::publication::core::page::slug(label).trim_matches('-')
        );
        let mut candidate = match declared.as_slice() {
            [route]
                if ChapterRoute::try_new(route).is_ok() &&
                    !route.is_empty() =>
            {
                route.clone()
            },
            [] => {
                self.problem(
                    iri,
                    format!(
                        "it declares no ga:chapterRoute; \"{derived}\" is used"
                    ),
                );
                derived.clone()
            },
            _ => {
                self.problem(
                    iri,
                    format!(
                        "its ga:chapterRoute must be one nonempty relative \
                         route ending in /, such as \"handbook/\"; \
                         \"{derived}\" is used"
                    ),
                );
                derived.clone()
            },
        };
        if ChapterRoute::try_new(&candidate).is_err() || candidate == "/" {
            candidate = "chapter/".to_owned();
        }
        let (route, renumbered) = Self::free(&candidate, chapters, &[]);
        if renumbered {
            self.problem(
                iri,
                format!(
                    "its route {candidate} is already the route of another \
                     chapter; \"{route}\" is used"
                ),
            );
        }
        ChapterRoute::try_new(&route)
    }

    /// `route`, else the first route numbered `-2`, `-3`, … beside it that
    /// no chapter or page has, compared without case; and whether it was
    /// numbered.
    pub(super) fn free(
        route: &str,
        chapters: &[String],
        pages: &[String],
    ) -> (String, bool) {
        let claimed = |route: &str| {
            let folded = route.to_lowercase();
            chapters
                .iter()
                .chain(pages)
                .any(|taken| taken.to_lowercase() == folded)
        };
        let base = route.trim_end_matches('/');
        let mut candidate = route.to_owned();
        let mut number = 1;
        while claimed(&candidate) {
            number += 1;
            candidate = format!("{base}-{number}/");
        }
        (candidate, number > 1)
    }

    /// Every accepted custom section of an accepted chapter.
    pub(super) async fn sections(
        &mut self,
        chapters: &[ChapterDeclaration],
    ) -> Result<Vec<SectionDeclaration>> {
        let mut sections = Vec::new(); // bounded: MAX_SECTIONS.
        for iri in self.declared("Section").await? {
            let mut owners = Vec::new(); // bounded: MAX_PATHS values.
            let mut rows = self.view.objects(&iri, "sectionOf").await?;
            while let Some(row) = rows.next().await? {
                if let Term::NamedNode(owner) = &row["value"] &&
                    owners.len() <= MAX_PATHS
                {
                    owners.push(owner.clone());
                }
            }
            owners.sort();
            let accepted: Vec<&NamedNode> = owners
                .iter()
                .filter(|owner| chapters.iter().any(|c| &c.iri == *owner))
                .collect();
            let Some(chapter) = accepted.first().map(|c| (*c).clone()) else {
                self.problem(
                    &iri,
                    "its ga:sectionOf names no chapter the website declares; \
                     the section is omitted"
                        .to_owned(),
                );
                continue;
            };
            if owners.len() > 1 {
                self.problem(
                    &iri,
                    format!(
                        "it names {} chapters with ga:sectionOf; it belongs \
                         to {chapter}",
                        owners.len()
                    ),
                );
            }
            if sections.len() == MAX_SECTIONS {
                self.problem(
                    &iri,
                    format!(
                        "a website may declare at most {MAX_SECTIONS} \
                         sections; this one is omitted"
                    ),
                );
                continue;
            }
            let label = self.label(&iri).await?;
            let position = sections
                .iter()
                .filter(|s: &&SectionDeclaration| s.chapter == chapter)
                .count() as i64;
            let order = self.order(&iri, (position + 1) * 10).await?;
            let paths = self.paths(&iri).await?;
            sections.push(SectionDeclaration {
                iri,
                chapter,
                label,
                order,
                paths,
            });
        }
        sections.sort_by(|a, b| (a.order, &a.iri).cmp(&(b.order, &b.iri)));
        Ok(sections)
    }

    async fn paths(&mut self, iri: &NamedNode) -> Result<Vec<String>> {
        let mut paths = Vec::new(); // bounded: MAX_PATHS.
        for value in self
            .literals(iri, &format!("{NAMESPACE}sectionPath"))
            .await?
            .into_iter()
            .take(MAX_PATHS)
        {
            let path = value
                .trim_start_matches("./")
                .trim_end_matches('/')
                .to_owned();
            if path.is_empty() ||
                path.starts_with('/') ||
                path.split('/').any(|part| part == ".." || part.is_empty())
            {
                self.problem(
                    iri,
                    format!(
                        "its ga:sectionPath \"{value}\" is not a relative \
                         path beneath the content root; it is ignored"
                    ),
                );
            } else {
                paths.push(path);
            }
        }
        if paths.is_empty() {
            self.problem(
                iri,
                "it names no ga:sectionPath, so it has no pages".to_owned(),
            );
        }
        Ok(paths)
    }

    /// The last segment of an IRI, humanised.
    fn local_name(iri: &NamedNode) -> String {
        let local = iri
            .as_str()
            .rsplit(['#', '/', ':'])
            .find(|part| !part.is_empty())
            .unwrap_or("Chapter");
        let words = local.replace(['-', '_'], " ");
        let mut characters = words.chars();
        match characters.next() {
            Some(first) => {
                first.to_uppercase().chain(characters).collect::<String>()
            },
            None => "Chapter".to_owned(),
        }
    }
}
