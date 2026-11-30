//! What a preview records about a data file.
use oxrdf::NamedNode;

/// Most fields a preview records.
pub(crate) const MAX_FIELDS: usize = 256;

/// One column or top-level field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) name: String,
    /// The declared type, when the format declares one.
    pub(crate) kind: Option<String>,
}

/// How often classes and predicates occur in an RDF file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TermCounts {
    pub(crate) statements: u64,
    // bounded: MAX_TERMS entries each, most used first.
    pub(crate) classes:    Vec<(NamedNode, u64)>,
    pub(crate) predicates: Vec<(NamedNode, u64)>,
}

/// The bounded schema preview of one data file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Preview {
    // bounded: MAX_FIELDS.
    pub(crate) fields:    Vec<Field>,
    /// Rows the file declares in its own metadata.
    pub(crate) rows:      Option<u64>,
    pub(crate) terms:     Option<TermCounts>,
    /// More fields or terms exist than the preview records.
    pub(crate) truncated: bool,
}

impl Preview {
    /// A preview of untyped field names, truncated at `MAX_FIELDS`.
    pub(crate) fn of_names(names: impl IntoIterator<Item = String>) -> Self {
        let mut preview = Self::default();
        for name in names {
            if !preview.push(Field { name, kind: None }) {
                break;
            }
        }
        preview
    }

    /// Record a field; `false` once the budget is exhausted.
    pub(crate) fn push(&mut self, field: Field) -> bool {
        if self.fields.len() == MAX_FIELDS {
            self.truncated = true;
            return false;
        }
        self.fields.push(field);
        true
    }
}
