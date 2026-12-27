//! Where an output is published, relative to the output directory.
use {
    super::iri::OutputIri,
    anyhow::{Result, ensure},
    std::{
        fmt,
        path::{Component, Path},
    },
};

/// The path of an output beneath the output directory. The path of a
/// directory ends in `/`; any other path is a file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OutputAddress(String);

impl OutputAddress {
    /// The directory at `path`, with or without a trailing `/`.
    pub fn directory(path: &str) -> Result<Self> {
        Ok(Self(format!("{}/", Self::segments(path)?)))
    }

    /// The file at `path`.
    pub fn file(path: &str) -> Result<Self> {
        ensure!(
            !path.ends_with('/'),
            "output file {path:?} names a directory"
        );
        Ok(Self(Self::segments(path)?))
    }

    /// The path in this directory that a site route names: a directory when
    /// `route` ends in `/`, else a file.
    pub fn within(&self, route: &str) -> Result<Self> {
        ensure!(self.is_directory(), "{self} is a file");
        let path = format!("{}{route}", self.0);
        if route.ends_with('/') {
            Self::directory(&path)
        } else {
            Self::file(&path)
        }
    }

    /// The address in the directory `to` that this one has in `from`; none
    /// when it is not in `from`.
    pub fn moved(&self, from: &Self, to: &Self) -> Option<Result<Self>> {
        self.0
            .strip_prefix(from.as_str())
            .filter(|_| from.is_directory())
            .map(|rest| {
                if rest.is_empty() {
                    Ok(to.clone())
                } else {
                    to.within(rest)
                }
            })
    }

    fn segments(path: &str) -> Result<String> {
        let mut segments = Vec::new(); // bounded: the segments of one path.
        for component in Path::new(path).components() {
            let Component::Normal(segment) = component else {
                anyhow::bail!(
                    "output path {path:?} must be relative, without `.` or \
                     `..`"
                )
            };
            segments.push(segment.to_string_lossy());
        }
        ensure!(
            !segments.is_empty(),
            "an output path is not empty"
        );
        Ok(segments.join("/"))
    }

    pub fn is_directory(&self) -> bool { self.0.ends_with('/') }

    pub fn as_str(&self) -> &str { &self.0 }

    /// The IRI of the output that wants this address.
    pub fn iri(&self) -> OutputIri { OutputIri::of(self) }
}

impl fmt::Display for OutputAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_ends_in_a_slash_and_a_file_does_not() -> Result<()> {
        let site = OutputAddress::directory("site")?;
        assert_eq!(site.as_str(), "site/");
        assert_eq!(OutputAddress::directory("site/")?, site);
        assert_eq!(
            site.within("spec/core/")?.as_str(),
            "site/spec/core/"
        );
        let pdf = site.within("pdf/core.pdf")?;
        assert_eq!(pdf.as_str(), "site/pdf/core.pdf");
        assert!(site.is_directory() && !pdf.is_directory());
        assert!(pdf.within("page/").is_err());
        Ok(())
    }

    #[test]
    fn a_further_address_is_the_same_place_in_another_directory() -> Result<()>
    {
        let main = OutputAddress::directory("site/spec/main")?;
        let site = OutputAddress::directory("site")?;
        for (path, moved) in [
            ("site/spec/main/", Some("site/")),
            ("site/spec/main/rdf/", Some("site/rdf/")),
            ("site/spec/main/a.ttl", Some("site/a.ttl")),
            ("site/pdf/main.pdf", None),
        ] {
            let address = if path.ends_with('/') {
                OutputAddress::directory(path)?
            } else {
                OutputAddress::file(path)?
            };
            let found = address.moved(&main, &site).transpose()?;
            assert_eq!(
                found.as_ref().map(OutputAddress::as_str),
                moved,
                "{path}"
            );
        }
        Ok(())
    }

    #[test]
    fn an_address_stays_beneath_the_output_directory() {
        for path in ["", "/", "/site", "../site", "site/../../x", "."] {
            assert!(OutputAddress::directory(path).is_err(), "{path}");
        }
        assert!(OutputAddress::file("site/").is_err());
    }
}
