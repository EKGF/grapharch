//! The section and the rows of a use case about its application profiles and
//! the standards it conforms to.
use {
    super::{
        body::CaseBody,
        issues::{Issues, Problem},
        kind::Part,
        profiles::Applied,
        relations::{Note, Relations},
        site::{MAX_NAMED, Site},
        table::{Column, Room, Table, stated},
        text::cell,
        vocabulary::PROFILE_OF,
    },
    anyhow::Result,
    grapharch_core::content_blocks::Boundary,
    oxrdf::NamedNode,
    std::{collections::BTreeMap, fmt::Write},
};

impl CaseBody<'_> {
    /// Its profiles, and beneath them its standards.
    pub(super) fn profiles(
        &self,
        body: &mut String,
        route: &str,
        issues: &mut Issues,
    ) -> Result<()> {
        let (site, iri) = (self.site, &self.case.object.iri);
        let listed = site.profiles.listed(iri);
        if listed.is_empty() {
            body.push_str(
                "No application profile applies to this use case.\n\n",
            );
        } else {
            let based = listed.iter().any(|one| {
                site.facts.nodes(one.profile, PROFILE_OF).next().is_some()
            });
            body.push_str(
                &Boundary::Listing { filters: Vec::new() }.markdown()?,
            );
            let rows = Table(vec![
                // With its description, so that a phone shows every column.
                Some(Column::Text("Profile")),
                Some(Column::Text("Stated by")),
                based.then_some(Column::Text("Profile of")),
            ])
            .fill(body, &listed, Room::Own, |one| {
                Ok([
                    format!(
                        "{} **{}**",
                        site.reference(one.profile),
                        Some(site.summary(one.profile))
                            .filter(|text| text != "—")
                            .unwrap_or_else(|| "No description".to_owned())
                    ),
                    self.stated_by(one, route),
                    stated(self.based_on(one.profile)),
                ])
            })?;
            body.push_str(&Boundary::End.markdown()?);
            let more = site.profiles.count(iri) - rows;
            if more > 0 {
                writeln!(
                    body,
                    "Not listed here: {more}. Each use case above lists its \
                     own.\n"
                )?;
            }
            if listed.get(rows).is_some_and(|one| one.own) {
                issues.add(
                    Problem::PageTooLong,
                    iri,
                    format!("{route} is longer than a page can be"),
                );
            }
        }
        self.standards(body)
    }

    /// The standards that the use case itself conforms to.
    fn standards(&self, body: &mut String) -> Result<()> {
        let standards = self.site.by_title(&self.contents.standards);
        if standards.is_empty() {
            return Ok(());
        }
        body.push_str(
            "### Conforms to\n\nStandards that this use case itself conforms \
             to. The use cases beneath it do not inherit them.\n\n",
        );
        for standard in standards {
            write!(body, "- {}", self.site.reference(standard))?;
            match self.site.summary(standard) {
                none if none == "—" => body.push('\n'),
                text => writeln!(body, ": {text}")?,
            }
        }
        Ok(())
    }

    /// What `profile` is a profile of.
    fn based_on(&self, profile: &NamedNode) -> String {
        let based = self
            .site
            .by_title(self.site.facts.nodes(profile, PROFILE_OF));
        let mut names: Vec<String> = based
            .iter()
            .take(MAX_NAMED)
            .map(|iri| self.site.reference(iri))
            .collect(); // bounded: MAX_NAMED.
        if names.is_empty() {
            names.push("—".to_owned());
        }
        let mut names = names.join(", ");
        if based.len() > MAX_NAMED {
            names.push_str(&format!(" and {} more", based.len() - MAX_NAMED));
        }
        names
    }

    fn stated_by(&self, one: &Applied<'_>, route: &str) -> String {
        let inherited = (!one.from.is_empty()).then(|| {
            format!(
                "Inherited from {}",
                self.site.names(one.from.iter().copied(), route)
            )
        });
        one.own
            .then(|| "Stated here".to_owned())
            .into_iter()
            .chain(inherited)
            .collect::<Vec<_>>() // bounded: two texts.
            .join(" · ")
    }

    /// The rows of the overview.
    pub(super) fn profile_rows(&self, rows: &mut Relations<'_>) -> Result<()> {
        let applied = self.site.profiles.of(&self.case.object.iri);
        let applied: BTreeMap<&NamedNode, &Applied<'_>> =
            applied.iter().map(|one| (one.profile, one)).collect(); // bounded: the profiles above one use case.
        rows.references(
            (
                "Follows",
                "The application profiles that its data is held to, also \
                 those of the use cases above.",
            ),
            applied.keys().copied(),
            Some(Part::Profiles),
            |profile| {
                Note::why(
                    applied.get(profile).map(|one| {
                        self.stated_by(one, &self.case.object.route)
                    }),
                )
            },
        )?;
        rows.references(
            (
                "Conforms to",
                "The standards that the use case itself meets.",
            ),
            &self.contents.standards,
            Some(Part::Profiles),
            |_| Note::default(),
        )
    }
}

impl Site<'_> {
    /// The name of `iri`, which is no use case or part of one, linked to its
    /// address when it has one.
    pub(super) fn reference(&self, iri: &NamedNode) -> String {
        let title = cell(&self.facts.title(iri));
        let address = iri.as_str();
        if address.starts_with("https://") || address.starts_with("http://") {
            format!("[{title}](<{address}>)")
        } else {
            title
        }
    }
}
