//! What an HTTP `Content-Type` says about an RDF document.
use {
    super::{QuadReader, RdfCodecError, RdfSyntax, ReadBounds},
    rdf_xml_codec::CharacterEncoding,
    std::fmt,
    tokio::io::AsyncRead,
};

/// The syntax of a document, and the character encoding when the syntax
/// leaves that open.
#[derive(Clone, Copy, Debug)]
pub struct ContentType {
    syntax:   RdfSyntax,
    encoding: Option<CharacterEncoding>,
}

impl ContentType {
    /// The meaning of a `Content-Type` value; `None` when it names no RDF
    /// syntax. Only RDF/XML has a `charset`. The specifications of the other
    /// syntaxes fix UTF-8, and servers that add another one by default are
    /// wrong about it.
    pub fn parse(value: &str) -> Result<Option<Self>, RdfCodecError> {
        let Some(syntax) = RdfSyntax::from_media_type(value) else {
            return Ok(None);
        };
        let encoding = if syntax == RdfSyntax::RdfXml {
            Self::charset(value)
                .map(str::parse)
                .transpose()
                .map_err(|error| RdfCodecError::invalid(syntax, error))?
        } else {
            None
        };
        Ok(Some(Self { syntax, encoding }))
    }

    /// The value of the `charset` parameter, without its quotes.
    fn charset(value: &str) -> Option<&str> {
        value.split(';').skip(1).find_map(|parameter| {
            let (name, value) = parameter.split_once('=')?;
            name.trim()
                .eq_ignore_ascii_case("charset")
                .then(|| value.trim().trim_matches('"'))
        })
    }

    /// Read `input` as this type of document, like [`QuadReader::new`].
    pub fn reader<R: AsyncRead + Unpin>(
        self,
        input: R,
        base: &str,
        bounds: ReadBounds,
    ) -> Result<QuadReader<R>, RdfCodecError> {
        QuadReader::encoded(input, self.syntax, self.encoding, base, bounds)
    }
}

/// The syntax, with the encoding when the header decides it.
impl fmt::Display for ContentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.syntax)?;
        match self.encoding {
            Some(encoding) => write!(f, " in {encoding}"),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(value: &str) -> Option<String> {
        ContentType::parse(value)
            .unwrap()
            .map(|content_type| content_type.to_string())
    }

    #[test]
    fn rdf_xml_has_the_charset_of_the_header() {
        for value in [
            "application/rdf+xml; charset=ISO-8859-1",
            "application/rdf+xml;charset=\"iso-8859-1\"",
            "Application/RDF+XML; version=1.1; Charset = iso-8859-1",
        ] {
            let shown = shown(value).unwrap();
            assert!(
                shown.starts_with("RdfXml in "),
                "{value}: {shown}"
            );
        }
        assert_eq!(
            shown("application/rdf+xml").as_deref(),
            Some("RdfXml")
        );
    }

    #[test]
    fn an_unknown_charset_is_refused_by_name() {
        let error =
            ContentType::parse("application/rdf+xml; charset=klingon-8")
                .unwrap_err()
                .to_string();
        assert!(error.contains("klingon-8"), "{error}");
    }

    #[test]
    fn the_other_syntaxes_are_utf_8_whatever_the_header_says() {
        assert_eq!(
            shown("text/turtle; charset=ISO-8859-1").as_deref(),
            Some("Turtle")
        );
        assert_eq!(shown("text/csv; charset=utf-8"), None);
    }
}
