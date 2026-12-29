//! Where a mistake in the project's configuration is.
use {
    super::RevisionView,
    crate::{
        dataset::{CONTROL, Dataset, Stage},
        diagnostics::SourceLocation,
        mistake::{Mistake, Named, Value},
        namespace::{AT_LOCATION, NAMESPACE, RDF_TYPE, is_made_up, term},
    },
    anyhow::{Error, Result, anyhow, bail},
    grapharch_rdf_io::rdf::WantedStatement,
    oxrdf::{NamedNode, Term},
};

/// Most statements that one message names the place of.
const LISTED: usize = 8;

/// A statement and the place that has it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    value: Term,
    at:    SourceLocation,
}

impl RevisionView {
    /// `error` with the file and line of the mistake that it is about, if it
    /// is about one.
    pub async fn placed(&self, error: Error) -> Error {
        match error.downcast::<Mistake>() {
            Ok(mistake) => {
                // On the heap: every check can end here, and few do, so its
                // state is no part of theirs.
                match Box::pin(self.explain(&mistake)).await {
                    Ok(message) => anyhow!(message),
                    Err(error) => error,
                }
            },
            Err(error) => error,
        }
    }

    /// Fail with `mistake`, its file and its line.
    pub async fn refuse<T>(&self, mistake: Mistake) -> Result<T> {
        Err(self.placed(mistake.into()).await)
    }

    async fn explain(&self, mistake: &Mistake) -> Result<String> {
        let subject = &mistake.subject;
        let mut places = Vec::new(); // bounded: LISTED for each stated value.
        for (predicate, value) in &mistake.stated {
            places
                .extend(self.places(subject, predicate, value.as_ref()).await?);
        }
        places.sort_by_cached_key(|place| {
            (
                place.at.file.clone(),
                place.at.line,
                place.value.to_string(),
            )
        });
        let at = match places.last() {
            Some(place) => Some(place.at.clone()),
            None => self.introduction(subject).await?,
        };
        let mut message = match at {
            Some(at) => format!("{at}: "),
            None => String::new(),
        };
        message.push_str(&self.called(subject).await?);
        message.push(' ');
        message.push_str(mistake.reason());
        if mistake.stated.len() > 1 {
            let listed: Vec<_> = places
                .iter()
                .take(LISTED)
                .map(|place| format!("{} in {}", Value(&place.value), place.at))
                .collect(); // bounded: LISTED.
            message.push_str(&format!(": {}", listed.join(", ")));
            if places.len() > LISTED {
                message
                    .push_str(&format!(" and {} more", places.len() - LISTED));
            }
        }
        message.push_str(&format!(". {}", mistake.remedy()));
        Ok(message)
    }

    /// The first place that states `property` of `subject`.
    pub async fn place_of(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Result<Option<SourceLocation>> {
        Ok(
            Box::pin(self.places(subject, &term(property), None))
                .await?
                .into_iter()
                .next()
                .map(|place| place.at),
        )
    }

    /// The places that state `predicate` of `subject`, with this value or
    /// with any.
    async fn places(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
        value: Option<&Term>,
    ) -> Result<Vec<Place>> {
        let values = match value {
            Some(value) => format!("VALUES ?value {{ {value} }}"),
            None => String::new(),
        };
        let mut rows = self
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?value ?origin WHERE {{ {values} {} GRAPH \
                 <{CONTROL}> {{ {} ?_attempt0 {} ?origin ; {} \"{}\" }} }} \
                 ORDER BY ?origin ?value LIMIT {}",
                self.pattern(&format!("{subject} {predicate} ?value"), 0),
                Dataset::logical_attempt(0),
                term("source"),
                term("stage"),
                Stage::Collect.name(),
                LISTED + 1
            ))
            .await?;
        let mut found = Vec::new(); // bounded: LISTED.
        while let Some(row) = rows.next().await? {
            let Term::Literal(origin) = &row["origin"] else {
                bail!("a contribution without a source")
            };
            found.push((row["value"].clone(), origin.value().to_owned()));
        }
        drop(rows);
        let mut places = Vec::new(); // bounded: `found`.
        for (value, origin) in found {
            let at = self
                .location(&origin, WantedStatement {
                    subject:   subject.clone(),
                    predicate: predicate.clone(),
                    object:    value.clone(),
                })
                .await?;
            places.push(Place { value, at });
        }
        Ok(places)
    }

    async fn location(
        &self,
        origin: &str,
        statement: WantedStatement,
    ) -> Result<SourceLocation> {
        let file = self.address(origin).await?;
        // Without its line the message is still right, so a file that can
        // no longer be read does not replace it.
        let line = self
            .dataset()
            .lines_of(&file, &[statement])
            .await
            .ok()
            .and_then(|lines| lines.into_iter().next().flatten());
        Ok(SourceLocation { file, line })
    }

    /// As [`Self::location_of`], which can itself fail with a mistake.
    async fn address(&self, origin: &str) -> Result<String> {
        if is_made_up(origin) {
            let mut rows = self
                .objects_by(
                    &NamedNode::new(origin)?,
                    &NamedNode::new_unchecked(AT_LOCATION),
                )
                .await?;
            if let Some(row) = rows.next().await? &&
                let Term::NamedNode(location) = &row["value"]
            {
                return Ok(location.as_str().to_owned());
            }
        }
        Ok(origin.to_owned())
    }

    /// Where a file gives `subject` its class, or else names it.
    async fn introduction(
        &self,
        subject: &NamedNode,
    ) -> Result<Option<SourceLocation>> {
        let class = NamedNode::new_unchecked(RDF_TYPE);
        if let Some(place) =
            self.places(subject, &class, None).await?.into_iter().next()
        {
            return Ok(Some(place.at));
        }
        let mut rows = self
            .dataset()
            .select(format!(
                "SELECT ?by ?property ?origin WHERE {{ {} GRAPH <{CONTROL}> \
                 {{ {} ?_attempt0 {} ?origin ; {} \"{}\" }} \
                 FILTER(isIRI(?by)) }} ORDER BY ?origin ?by ?property LIMIT 1",
                self.pattern(&format!("?by ?property {subject}"), 0),
                Dataset::logical_attempt(0),
                term("source"),
                term("stage"),
                Stage::Collect.name()
            ))
            .await?;
        let Some(row) = rows.next().await? else {
            return Ok(None);
        };
        let (
            Term::NamedNode(by),
            Term::NamedNode(property),
            Term::Literal(origin),
        ) = (&row["by"], &row["property"], &row["origin"])
        else {
            return Ok(None);
        };
        let statement = WantedStatement {
            subject:   by.clone(),
            predicate: property.clone(),
            object:    Term::NamedNode(subject.clone()),
        };
        self.location(origin.value(), statement).await.map(Some)
    }

    /// What a message calls `subject`: its class, title and identifier.
    async fn called(&self, subject: &NamedNode) -> Result<String> {
        let mut kind = "the resource".to_owned();
        let mut classes = self
            .objects_by(subject, &NamedNode::new_unchecked(RDF_TYPE))
            .await?;
        while let Some(row) = classes.next().await? {
            if let Term::NamedNode(class) = &row["value"] &&
                class.as_str().starts_with(NAMESPACE)
            {
                kind = format!("the {}", Named(class));
                break;
            }
        }
        drop(classes);
        let mut title = None;
        for predicate in [Self::TITLE, Self::LABEL] {
            title = self
                .page_text(subject, &NamedNode::new_unchecked(predicate))
                .await?;
            if title.is_some() {
                break;
            }
        }
        Ok(match title {
            Some(title) => {
                format!("{kind} {} ({subject})", Value(&title.into()))
            },
            None => format!("{kind} {subject}"),
        })
    }
}
