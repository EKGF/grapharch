//! Class and predicate counts of an RDF file, parsed as a stream.
use {
    super::TermCounts,
    anyhow::Result,
    grapharch_core::declared_terms::Vocabulary,
    oxrdf::{NamedNode, Term},
    oxrdfio::{RdfFormat, RdfParser},
    std::collections::HashMap,
    tokio::io::AsyncRead,
};

/// Most distinct classes or predicates tracked.
const MAX_TERMS: usize = 4096;
/// Most classes or predicates recorded, most used first.
pub(crate) const MAX_REPORTED: usize = 64;
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// Counts over every statement; memory is bounded by `MAX_TERMS` distinct
/// terms, and the result reports whether more existed.
pub(crate) async fn count(
    reader: impl AsyncRead + Unpin,
    format: RdfFormat,
    base: &str,
) -> Result<(TermCounts, bool)> {
    let vocabulary = Vocabulary::shipped().await?;
    let mut parser = RdfParser::from_format(format)
        .with_base_iri(base)?
        .for_tokio_async_reader(reader);
    let mut classes: HashMap<NamedNode, u64> = HashMap::new(); // bounded: MAX_TERMS.
    let mut predicates: HashMap<NamedNode, u64> = HashMap::new(); // bounded: MAX_TERMS.
    let mut statements = 0u64;
    let mut truncated = false;
    while let Some(quad) = parser.next().await {
        // The preview stops at a syntax error, which the RDF collector of the
        // same file reports as an invalid-rdf-file-skipped issue.
        let quad = match quad {
            Ok(quad) => quad,
            Err(oxrdfio::RdfParseError::Syntax(_)) => {
                truncated = true;
                break;
            },
            Err(error) => return Err(error.into()),
        };
        // A statement with an undeclared GraphArch term is left out of the
        // content, and reported, by the RDF collector of the same file.
        if vocabulary.unknown_in(&quad).is_some() {
            continue;
        }
        statements += 1;
        truncated |= !tally(&mut predicates, &quad.predicate);
        if quad.predicate.as_str() == RDF_TYPE &&
            let Term::NamedNode(class) = &quad.object
        {
            truncated |= !tally(&mut classes, class);
        }
    }
    let mut counts = TermCounts {
        statements,
        classes: ranked(classes),
        predicates: ranked(predicates),
    };
    truncated |= counts.classes.len() > MAX_REPORTED ||
        counts.predicates.len() > MAX_REPORTED;
    counts.classes.truncate(MAX_REPORTED);
    counts.predicates.truncate(MAX_REPORTED);
    Ok((counts, truncated))
}

/// Count one use; `false` when a new term no longer fits.
fn tally(counts: &mut HashMap<NamedNode, u64>, term: &NamedNode) -> bool {
    if let Some(count) = counts.get_mut(term) {
        *count += 1;
        return true;
    }
    if counts.len() == MAX_TERMS {
        return false;
    }
    counts.insert(term.clone(), 1);
    true
}

fn ranked(counts: HashMap<NamedNode, u64>) -> Vec<(NamedNode, u64)> {
    let mut ranked: Vec<_> = counts.into_iter().collect(); // bounded: MAX_TERMS.
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked
}
