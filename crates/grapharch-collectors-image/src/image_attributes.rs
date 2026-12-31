//! The attribute list after an authored image, as `attr_list` of Python
//! Markdown writes it, becomes typed presentation hints.
use {
    anyhow::{Result, ensure},
    grapharch_core::{
        diagnostics::{Diagnostic, Severity},
        image_hints::{ColorScheme, CssLength, ImageHints},
        quality_result::QualityResult,
    },
    oxrdf::{NamedNode, Quad},
    pulldown_cmark::{Event, Parser, Tag},
    regex::Regex,
    std::sync::LazyLock,
};

/// One class, identifier or named value of an attribute list.
const ENTRY: &str =
    r#"[.#][\w-]+|[A-Za-z][\w-]*=(?:"[^"\n]*"|'[^'\n]*'|[^\s"'{}]+)"#;
/// An attribute list directly after an image.
static LIST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^[ \t]*\{{:?[ \t]*((?:(?:{ENTRY})[ \t]*)+)\}}"
    ))
    .expect("valid pattern")
});
static ENTRIES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(ENTRY).expect("valid pattern"));

/// An attribute of an image that has no GraphArch presentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoredAttribute {
    image: String,
    entry: String,
}
impl IgnoredAttribute {
    const CODE: &'static str = "image-attribute-ignored";

    pub fn message(&self) -> String {
        format!(
            "image {}: attribute `{}` is not reproduced",
            self.image, self.entry
        )
    }

    pub fn quads(&self, about: &NamedNode) -> Result<Vec<Quad>> {
        let message = self.message();
        let id =
            grapharch_core::dataset::identity("image-attribute-diagnostic", &[
                about.as_str(),
                &message,
            ]);
        let issue = Diagnostic::new(
            Severity::Warning,
            Self::CODE,
            message,
            about.as_str(),
        );
        QualityResult::contributed(about, id, &issue)
    }
}

/// A body whose images have their attributes as hints, and those that have no
/// presentation.
pub struct Normalized {
    pub body:     String,
    // bounded: entries of one capped Markdown source.
    pub warnings: Vec<IgnoredAttribute>,
}

/// Apply one entry to `hints`. Returns `false` for an entry that GraphArch
/// does not reproduce.
fn apply(entry: &str, hints: &mut ImageHints) -> Result<bool> {
    let scheme = match entry {
        ".only-light" => Some(ColorScheme::Light),
        ".only-dark" => Some(ColorScheme::Dark),
        _ => None,
    };
    if let Some(scheme) = scheme {
        ensure!(
            hints.color_scheme.is_none_or(|value| value == scheme),
            "conflicting authored image color schemes"
        );
        hints.color_scheme = Some(scheme);
        return Ok(true);
    }
    let Some((name, value)) = entry.split_once('=') else {
        return Ok(false);
    };
    let value = value.trim_matches(['"', '\'']);
    let length = match name {
        "width" => &mut hints.width,
        "height" => &mut hints.height,
        // When a browser fetches an image does not change what it shows.
        "loading" => return Ok(true),
        _ => return Ok(false),
    };
    let Ok(value) = CssLength::try_new(value) else {
        return Ok(false);
    };
    *length = Some(value);
    Ok(true)
}

pub fn normalize(body: &str) -> Result<Normalized> {
    ensure!(
        body.len() <= 1024 * 1024,
        "image attribute source exceeds 1 MiB"
    );
    let mut output = String::new();
    let mut warnings = Vec::new();
    let mut offset = 0;
    for (event, range) in
        Parser::new_ext(body, grapharch_core::markdown::options())
            .into_offset_iter()
    {
        let Event::Start(Tag::Image { dest_url, title, .. }) = event else {
            continue
        };
        let Some(list) = LIST.captures(&body[range.end..]) else {
            continue
        };
        ensure!(
            !dest_url.contains(['<', '>', '\n', '\r']),
            "image destination must be a bounded Markdown URL"
        );
        let mut hints = ImageHints::parse(&title)?;
        for entry in ENTRIES.find_iter(&list[1]) {
            if !apply(entry.as_str(), &mut hints)? {
                warnings.push(IgnoredAttribute {
                    image: dest_url.to_string(),
                    entry: entry.as_str().to_owned(),
                });
            }
        }
        let raw = &body[range.clone()];
        output.push_str(&body[offset..range.start]);
        output.push_str(&super::image_source::image(
            &raw[..super::image_source::alt_end(raw)?],
            &dest_url,
            &hints.encoded()?,
        ));
        offset = range.end + list.get(0).expect("the whole match").end();
    }
    output.push_str(&body[offset..]);
    Ok(Normalized { body: output, warnings })
}

#[cfg(test)]
mod tests {
    use {
        super::normalize,
        grapharch_core::image_hints::{ColorScheme, ImageHints},
        pulldown_cmark::{Event, Parser, Tag},
    };

    fn hints(markdown: &str) -> Vec<ImageHints> {
        Parser::new(markdown)
            .filter_map(|event| {
                match event {
                    Event::Start(Tag::Image { title, .. }) => {
                        Some(ImageHints::parse(&title).unwrap())
                    },
                    _ => None,
                }
            })
            .collect()
    }

    #[test]
    fn variants_preserve_alt_title_and_literal_examples() {
        let input = "![A **model**](model.svg \"Copyright \
                     title\"){.only-light}\n\n![Interactive](model-dark.svg \
                     \"grapharch:interactive-svg\"){.only-dark}";
        let normalized = normalize(input).unwrap().body;
        let hints = hints(&normalized);
        assert_eq!(hints.len(), 2);
        assert_eq!(hints[0].title.as_deref(), Some("Copyright title"));
        assert_eq!(hints[0].color_scheme, Some(ColorScheme::Light));
        assert!(hints[1].interactive_svg);
        assert_eq!(hints[1].color_scheme, Some(ColorScheme::Dark));
        assert!(normalized.contains("A **model**"));
        let literal = format!("```markdown\n{input}\n```");
        assert_eq!(normalize(&literal).unwrap().body, literal);
    }

    #[test]
    fn sizes_are_hints_and_what_has_no_presentation_is_reported() {
        for list in [
            "{ width=\"300\" }",
            "{ width=300 loading=lazy }",
            "{: width='300' }",
        ] {
            let output = normalize(&format!("![A](a.svg){list}")).unwrap();
            assert!(output.warnings.is_empty(), "{list}");
            assert!(!output.body.contains('}') || output.body.ends_with(')'));
            let width = hints(&output.body)[0].width.clone().unwrap();
            assert_eq!(width.css(), "300px", "{list}");
        }
        let output =
            normalize("![A](a.svg){ align=left .wide width=big }").unwrap();
        assert!(hints(&output.body)[0].width.is_none());
        assert_eq!(output.warnings.len(), 3);
        assert!(output.warnings[0].message().contains("`align=left`"));
        // Braces that hold no attributes are text.
        let text = "![A](a.svg) {see below}";
        assert_eq!(normalize(text).unwrap().body, text);
    }
}
