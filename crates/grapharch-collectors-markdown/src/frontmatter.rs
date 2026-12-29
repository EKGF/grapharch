//! Reading the YAML before a page's text. A key that is there twice, such as
//! two titles, is a slip that must not cost the page: the first one counts,
//! and an issue names the line of the other.
use {
    anyhow::Result,
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        dataset::identity,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        quality_result::QualityResult,
    },
    oxrdf::Quad,
    serde::de::DeserializeOwned,
    std::collections::BTreeMap,
};

const CODE: &str = "frontmatter-key-repeated";

/// A key that the frontmatter has already.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RepeatedKey {
    key:   String,
    /// The lines of the file.
    first: u32,
    line:  u32,
}

/// The value of a page's frontmatter, and the keys that it repeats.
pub(crate) struct Frontmatter<T> {
    pub(crate) value:    T,
    // bounded: one page's frontmatter.
    pub(crate) repeated: Vec<RepeatedKey>,
}

impl<T: DeserializeOwned> Frontmatter<T> {
    /// Read `yaml`, whose first line is the second of its file.
    pub(crate) fn read(yaml: &str) -> Result<Self> {
        let (once, repeated) = RepeatedKey::remove(yaml);
        if !repeated.is_empty() &&
            let Ok(value) = grapharch_yaml::from_str(&once)
        {
            return Ok(Self { value, repeated });
        }
        Ok(Self {
            value:    grapharch_yaml::from_str(yaml)?,
            repeated: Vec::new(),
        })
    }
}

impl RepeatedKey {
    /// `yaml` with each of its own keys once, on the lines they were on.
    fn remove(yaml: &str) -> (String, Vec<Self>) {
        let mut seen = BTreeMap::<&str, u32>::new(); // bounded: the lines of `yaml`.
        let mut repeated = Vec::new(); // bounded: as above.
        let mut once = String::with_capacity(yaml.len());
        let mut skipping = false;
        for (line, text) in (2_u32..).zip(yaml.lines()) {
            if let Some(key) = Self::key(text) {
                let first = *seen.entry(key).or_insert(line);
                skipping = first != line;
                if skipping {
                    repeated.push(Self { key: key.to_owned(), first, line });
                }
            }
            if !skipping {
                once.push_str(text);
            }
            once.push('\n');
        }
        (once, repeated)
    }

    /// The key that `line` starts with, when it is one of the frontmatter
    /// itself and not of a value in it.
    fn key(line: &str) -> Option<&str> {
        let (key, value) = line.split_once(':')?;
        let plain = !key.is_empty() &&
            key.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
        (plain &&
            !key.starts_with('-') &&
            (value.is_empty() || value.starts_with([' ', '\t'])))
        .then_some(key)
    }

    /// The issue of this key in the frontmatter of `file`, which `input`
    /// reads.
    pub(crate) fn quads(
        &self,
        input: &FileInput,
        file: &str,
    ) -> Result<Vec<Quad>> {
        let Self { key, first, line } = self;
        let page = input.fragment_id();
        let issue = Diagnostic::new(
            Severity::Warning,
            CODE,
            format!(
                "The front matter has `{key}` on line {first} and again on \
                 line {line}. The page uses that of line {first}"
            ),
            page.as_str(),
        )
        .at(SourceLocation::line(file, *line))
        .suggest(format!("Remove one of the two `{key}` lines"));
        let id = identity("frontmatter-key-repeated", &[
            page.as_str(),
            &line.to_string(),
        ]);
        QualityResult::contributed(&page, id, &issue)
    }
}

#[cfg(test)]
mod tests {
    use {super::*, grapharch_yaml::Value};

    fn read(yaml: &str) -> Frontmatter<Value> {
        Frontmatter::read(yaml).unwrap()
    }

    #[test]
    fn the_first_of_two_titles_counts() {
        let read = read(
            "title: Quays\naliases:\n- /a/\ntitle: >\n  Berths\n  and \
             more\nparent: Harbour\n",
        );
        assert_eq!(read.repeated, [RepeatedKey {
            key:   "title".to_owned(),
            first: 2,
            line:  5,
        }]);
        let value = read.value.as_mapping().unwrap();
        let stated: Vec<_> = value
            .iter()
            .filter_map(|(key, value)| Some((key.as_str()?, value.as_str()?)))
            .collect();
        assert_eq!(stated, [
            ("title", "Quays"),
            ("parent", "Harbour")
        ]);
    }

    #[test]
    fn a_key_within_a_value_is_not_repeated() {
        for yaml in [
            "title: A\ngrapharch:\n  title: B\n",
            "title: A\nnote: |\n  title: B\n",
            "a:\n- title: B\n- title: C\n",
        ] {
            assert!(read(yaml).repeated.is_empty(), "{yaml}");
        }
    }

    #[test]
    fn another_mistake_stays_an_error() {
        assert!(
            Frontmatter::<Value>::read("title: A\ntitle: B\nx: [\n").is_err()
        );
    }
}
