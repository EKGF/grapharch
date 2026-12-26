//! The overview of a use case: its description, its place among the use
//! cases and what belongs to it.
use {
    super::{
        body::CaseBody,
        contents::{ElementUse, Stated, contribution, requirement},
        issues::Issues,
        kind::{Kind, Part},
        relations::{Note, Relations},
        tables::{description, embed, undescribed},
        tree::Neighborhood,
        vocabulary::FILE_PATH,
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::fmt::Write,
};

/// Stories named beneath one thing of a row.
const FEW: usize = 3;

impl CaseBody<'_> {
    pub(super) fn overview(
        &self,
        body: &mut String,
        route: &str,
        issues: &mut Issues,
    ) -> Result<()> {
        let source = self
            .contents
            .defined_in
            .first()
            .and_then(|file| self.site.facts.text(file, FILE_PATH));
        description(
            self.site,
            &self.case.object,
            body,
            source,
            route,
            issues,
        )?;
        undescribed(self.site, &self.case.object, body)?;
        let tree = Neighborhood::new(self.site.model, self.case);
        let rows = self.relations()?;
        if !tree.is_empty() {
            body.push_str("### Place among the use cases\n\n");
            body.push_str(&tree.markdown(self.site.apart(Kind::UseCase))?);
        }
        if self.case.parent.is_none() {
            writeln!(
                body,
                "A use case at the top of the tree. See [all use cases]({}).\n",
                super::routes::relative(
                    route,
                    &format!("{}index.md", self.site.root)
                )
            )?;
        }
        if !tree.is_empty() && !rows.is_empty() {
            body.push_str("### What belongs to it\n\n");
        }
        rows.write(body)?;
        for (path, text) in self.notes {
            embed(
                self.site,
                body,
                &self.case.object.iri,
                text,
                Some(path),
                route,
                issues,
            )?;
        }
        Ok(())
    }

    /// What the use case has to do with others.
    fn relations(&self) -> Result<Relations<'_>> {
        let (site, contents) = (self.site, self.contents);
        let iri = &self.case.object.iri;
        let mut rows = Relations::new(site, &self.case.object);
        let plain = |_: &NamedNode| Note::default();
        rows.row(
            (
                "Part of",
                "The larger use case that this one belongs to.",
            ),
            &self.case.parent,
            None,
            plain,
        )?;
        rows.row(
            (
                "Also part of",
                "Other use cases that it says it belongs to.",
            ),
            &self.case.also_in,
            None,
            plain,
        )?;
        rows.row(
            (
                "Consists of",
                "The smaller use cases that make it up.",
            ),
            self.case.consists_of(),
            Some(Part::Ownership),
            plain,
        )?;
        rows.row(
            ("Aims for", "The outcomes it is meant to achieve."),
            contents.outcomes.keys(),
            Some(Part::Outcomes),
            |outcome| {
                Note::why(
                    contribution(site.facts, outcome, iri)
                        .map(super::text::summary)
                        .or_else(|| self.through(&contents.outcomes[outcome])),
                )
            },
        )?;
        rows.row(
            (
                "Involves",
                "The personas it is for, or who take part in it.",
            ),
            contents.personas.keys(),
            Some(Part::Personas),
            |persona| Note::why(self.through(&contents.personas[persona])),
        )?;
        rows.row(
            ("Has stories", "What those personas can do in it."),
            &self.case.stories,
            Some(Part::Stories),
            plain,
        )?;
        rows.row(
            (
                "Works with",
                "The data its stories take or return.",
            ),
            contents.elements.keys(),
            Some(Part::DataElements),
            |element| {
                Note::why(self.used_by(element, &contents.elements[element]))
            },
        )?;
        self.profile_rows(&mut rows)?;
        rows.row(
            ("Uses", "Other use cases that it relies on."),
            &contents.uses,
            Some(Part::Dependencies),
            plain,
        )?;
        rows.row(
            ("Used by", "Other use cases that rely on it."),
            &contents.used_by,
            Some(Part::Dependencies),
            plain,
        )?;
        Ok(rows)
    }

    /// The stories through which the use case has a thing.
    fn through(&self, stated: &Stated) -> Option<String> {
        (!stated.stories.is_empty()).then(|| {
            format!(
                "Through {}",
                self.site.first_names(
                    stated.stories.iter().map(|story| (story, None)),
                    FEW,
                    &self.case.object.route
                )
            )
        })
    }

    /// The stories that take a data element, and that return it.
    fn used_by(
        &self,
        element: &NamedNode,
        uses: &ElementUse,
    ) -> Option<String> {
        let (site, route) = (self.site, &self.case.object.route);
        let inputs = uses
            .inputs
            .iter()
            .map(|story| (story, requirement(site.facts, story, element)));
        let outputs = uses.outputs.iter().map(|story| (story, None));
        let said: Vec<String> = [
            (!uses.inputs.is_empty()).then(|| {
                format!(
                    "Input of {}",
                    site.first_names(inputs, FEW, route)
                )
            }),
            (!uses.outputs.is_empty()).then(|| {
                format!(
                    "Output of {}",
                    site.first_names(outputs, FEW, route)
                )
            }),
        ]
        .into_iter()
        .flatten()
        .collect(); // bounded: two texts.
        (!said.is_empty()).then(|| said.join(" · "))
    }
}
