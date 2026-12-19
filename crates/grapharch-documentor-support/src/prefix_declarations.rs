//! The distinct prefix bindings of a website's RDF source files, each
//! counted once however many files repeat it.
use {
    crate::prefix_limit::PrefixLimit,
    std::{cmp::Reverse, collections::BTreeMap, fmt},
};

/// The files that declare one binding: the first by name, the others by
/// count, so a binding costs the same however many files repeat it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Declarers {
    first:  String,
    others: usize,
}

impl Declarers {
    /// The first file that declares the binding.
    pub(crate) fn first(&self) -> &str { &self.first }
}

impl fmt::Display for Declarers {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.first)?;
        match self.others {
            0 => Ok(()),
            1 => formatter.write_str(" and 1 other file"),
            others => write!(formatter, " and {others} other files"),
        }
    }
}

/// Prefix to each namespace it is bound to, and the files that do so.
#[derive(Debug, Default)]
pub(crate) struct Declarations {
    // bounded: PrefixLimit::MAX bindings; see `is_full`.
    prefixes: BTreeMap<String, BTreeMap<String, Declarers>>,
    /// The distinct (prefix, namespace) pairs.
    count:    usize,
}

impl Declarations {
    /// Record that `file` binds `prefix` to `namespace`.
    pub(crate) fn declare(
        &mut self,
        prefix: &str,
        namespace: &str,
        file: &str,
    ) {
        let namespaces = self.prefixes.entry(prefix.to_owned()).or_default();
        if let Some(declarers) = namespaces.get_mut(namespace) {
            declarers.others += 1;
        } else {
            namespaces.insert(namespace.to_owned(), Declarers {
                first:  file.to_owned(),
                others: 0,
            });
            self.count += 1;
        }
    }

    /// Whether the bindings exceed every limit a website may set, so that
    /// reading further files cannot change the outcome.
    pub(crate) fn is_full(&self) -> bool { self.count > PrefixLimit::MAX }

    /// Fail when the bindings exceed `limit`.
    pub(crate) fn within(
        self,
        limit: PrefixLimit,
    ) -> Result<Self, PrefixLimitExceeded> {
        if self.count <= limit.get() {
            Ok(self)
        } else {
            Err(PrefixLimitExceeded { limit, declarations: self })
        }
    }

    /// Each prefix with its namespaces and their declarers.
    pub(crate) fn into_prefixes(
        self,
    ) -> impl Iterator<Item = (String, BTreeMap<String, Declarers>)> {
        self.prefixes.into_iter()
    }

    /// The files that first declare bindings, most bindings first.
    fn contributors(&self) -> Vec<(&str, Vec<(&str, &str)>)> {
        // bounded: the retained bindings.
        let mut files: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
        for (prefix, namespaces) in &self.prefixes {
            for (namespace, declarers) in namespaces {
                files
                    .entry(declarers.first())
                    .or_default()
                    .push((prefix, namespace));
            }
        }
        let mut files: Vec<_> = files.into_iter().collect();
        files.sort_by_key(|(_, bindings)| Reverse(bindings.len()));
        files
    }
}

/// A website whose RDF source files declare more distinct prefix bindings
/// than its limit.
#[derive(Debug)]
pub(crate) struct PrefixLimitExceeded {
    limit:        PrefixLimit,
    declarations: Declarations,
}

impl PrefixLimitExceeded {
    /// How many bindings to name for each file.
    const BINDINGS: usize = 3;
    /// How many files to name.
    const FILES: usize = 10;
}

impl fmt::Display for PrefixLimitExceeded {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let least = if self.declarations.is_full() {
            "at least "
        } else {
            ""
        };
        write!(
            formatter,
            "the RDF source files declare {least}{} distinct prefix bindings, \
             over the limit of {}. Raise the limit with --max-prefixes or \
             ga:{}, or exclude files with ga:excludeSourcePath. The files \
             that add the most:",
            self.declarations.count,
            self.limit,
            PrefixLimit::SETTING
        )?;
        let files = self.declarations.contributors();
        for (file, bindings) in files.iter().take(Self::FILES) {
            write!(formatter, "\n  {file} adds {}: ", bindings.len())?;
            for (index, (prefix, namespace)) in
                bindings.iter().take(Self::BINDINGS).enumerate()
            {
                let separator = if index == 0 { "" } else { ", " };
                write!(formatter, "{separator}{prefix}: <{namespace}>")?;
            }
            if let Some(more) = bindings
                .len()
                .checked_sub(Self::BINDINGS)
                .filter(|more| *more > 0)
            {
                write!(formatter, " and {more} more")?;
            }
        }
        if let Some(more) = files
            .len()
            .checked_sub(Self::FILES)
            .filter(|more| *more > 0)
        {
            write!(formatter, "\n  and {more} more files")?;
        }
        Ok(())
    }
}

impl std::error::Error for PrefixLimitExceeded {}

#[cfg(test)]
mod tests {
    use super::{Declarations, PrefixLimit};

    /// `files` files that repeat ten prefixes and add `own` of their own.
    fn declarations(files: usize, own: usize) -> Declarations {
        let mut declarations = Declarations::default();
        for file in 0..files {
            let name = format!("part{file:02}.ttl");
            for shared in 0..10 {
                declarations.declare(
                    &format!("s{shared}"),
                    &format!("https://example.org/shared/{shared}#"),
                    &name,
                );
            }
            for own in 0..own {
                declarations.declare(
                    &format!("o{file}x{own}"),
                    &format!("https://example.org/own/{file}/{own}#"),
                    &name,
                );
            }
        }
        declarations
    }

    #[test]
    fn sixty_files_repeating_ten_prefixes_count_ten() {
        assert_eq!(declarations(60, 0).count, 10);
    }

    #[test]
    fn exceeding_the_limit_names_the_count_and_the_ten_largest_files() {
        let limit = PrefixLimit::try_new(57).unwrap();
        assert!(declarations(12, 4).within(limit).is_err());
        let error = declarations(12, 4).within(limit).unwrap_err().to_string();
        assert!(error.contains("declare 58 distinct"), "{error}");
        assert!(error.contains("limit of 57"), "{error}");
        assert!(error.contains("part00.ttl adds 14: "), "{error}");
        assert!(
            error.contains(
                "part01.ttl adds 4: o1x0: <https://example.org/own/1/0#>"
            ),
            "{error}"
        );
        assert!(error.contains("and 1 more\n"), "{error}");
        assert!(!error.contains("part10.ttl"), "{error}");
        assert!(error.ends_with("and 2 more files"), "{error}");
        assert!(
            declarations(12, 4)
                .within(PrefixLimit::try_new(58).unwrap())
                .is_ok()
        );
    }

    #[test]
    fn a_limit_is_a_positive_integer_up_to_the_maximum() {
        for invalid in ["0", "-1", "many", "16385"] {
            assert!(
                invalid.parse::<PrefixLimit>().is_err(),
                "{invalid}"
            );
        }
        assert!("16384".parse::<PrefixLimit>().is_ok());
    }
}
