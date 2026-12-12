//! Validation shared by image collection and rendering from restored graphs.
use {
    anyhow::{Result, bail, ensure},
    std::io::Cursor,
};
// Encoded-byte cap is shared by collectors and restored-KG validation.
// Decoded pixels/allocation and aggregate publication bytes have separate caps.
pub(crate) const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const IMAGE_CHUNK_BYTES: usize = 48 * 1024;
pub(crate) const MAX_IMAGE_CHUNKS: usize =
    MAX_IMAGE_BYTES.div_ceil(IMAGE_CHUNK_BYTES);
pub(crate) const MAX_PUBLICATION_IMAGE_BYTES: usize = 32 * 1024 * 1024;
/// Which SVG `<image>` elements referencing remote images an image check
/// accepts.
#[derive(Clone, Copy)]
pub(crate) enum SvgRemoteImages<'a> {
    /// None: an SVG must be self-contained.
    Forbidden,
    /// Any credential-free HTTPS image; collection accepts them because the
    /// allowlist applies where the SVG is published.
    Https,
    /// Only those the publishing profile's allowlist allows.
    Allowed(&'a crate::publication::core::remote_image::RemoteImagePolicy),
}

impl SvgRemoteImages<'_> {
    fn allows(self, value: &str) -> bool {
        let Ok(url) = url::Url::parse(value) else {
            return false;
        };
        let https = url.scheme() == "https" &&
            url.username().is_empty() &&
            url.password().is_none();
        match self {
            Self::Forbidden => false,
            Self::Https => https,
            Self::Allowed(policy) => https && policy.allows(&url),
        }
    }
}

pub(crate) fn validate(bytes: &[u8], mime: &str) -> Result<()> {
    validate_with(bytes, mime, SvgRemoteImages::Forbidden)
}

pub(crate) fn validate_with(
    bytes: &[u8],
    mime: &str,
    remote: SvgRemoteImages<'_>,
) -> Result<()> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= MAX_IMAGE_BYTES,
        "image exceeds 8 MiB budget or is empty"
    );
    match mime {
        "image/png" | "image/jpeg" => {
            let expected = if mime == "image/png" {
                image::ImageFormat::Png
            } else {
                image::ImageFormat::Jpeg
            };
            let reader = image::ImageReader::new(Cursor::new(bytes))
                .with_guessed_format()?;
            ensure!(
                reader.format() == Some(expected),
                "image MIME does not match payload"
            );
            let (width, height) = reader.into_dimensions()?;
            ensure!(
                width > 0 &&
                    height > 0 &&
                    width <= 8192 &&
                    height <= 8192 &&
                    u64::from(width) * u64::from(height) <= 16_777_216,
                "image exceeds dimension budget"
            );
            let mut reader =
                image::ImageReader::with_format(Cursor::new(bytes), expected);
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(8192);
            limits.max_image_height = Some(8192);
            limits.max_alloc = Some(64 * 1024 * 1024);
            reader.limits(limits);
            reader.decode()?;
        },
        "image/svg+xml" => {
            let source = std::str::from_utf8(bytes)?;
            // Tokenization checks empty DTDs too; roxmltree permits them
            // despite allow_dtd=false. Tokens borrow the original
            // input; source bytes are never rewritten.
            let mut standard_doctype = false;
            for token in xmlparser::Tokenizer::from(source) {
                let token = super::svg_preamble::SvgToken(token?);
                token.check()?;
                standard_doctype |= token.is_doctype();
            }
            let document = roxmltree::Document::parse_with_options(
                source,
                roxmltree::ParsingOptions {
                    // Only a checked W3C SVG doctype without an internal
                    // subset, so no entity can be declared or resolved.
                    allow_dtd:       standard_doctype,
                    nodes_limit:     8192,
                    entity_resolver: None,
                },
            )?;
            let root = document.root_element();
            ensure!(
                root.tag_name().name() == "svg" &&
                    root.tag_name().namespace() ==
                        Some("http://www.w3.org/2000/svg"),
                "image must have an SVG namespace root"
            );
            let mut count = 0;
            let mut svg_uses = super::svg_use::LocalUses::new(root);
            for element in document.descendants() {
                ensure!(
                    element.pi().is_none_or(|pi| {
                        super::svg_preamble::SvgToken::is_inert_instruction(
                            pi.target,
                        )
                    }),
                    "SVG processing instructions are unsupported"
                );
                if !element.is_element() {
                    continue;
                }
                count += 1;
                ensure!(count <= 4096, "SVG exceeds element budget");
                let tag = element.tag_name().name().to_ascii_lowercase();
                // An <image> of an allowed remote host is the one external
                // reference an SVG may make.
                let remote_image = tag == "image" &&
                    element.attributes().all(|attribute| {
                        let name = attribute.name().to_ascii_lowercase();
                        name != "href" || remote.allows(attribute.value())
                    }) &&
                    element.attributes().any(|attribute| {
                        attribute.name().eq_ignore_ascii_case("href")
                    });
                // Label content is checked against its own allowlist.
                if element.ancestors().skip(1).any(is_foreign_object) {
                    continue;
                }
                if is_foreign_object(element) {
                    super::svg_foreign_object::ForeignObject::validate(
                        element,
                    )?;
                    continue;
                }
                ensure!(
                    remote_image ||
                        !matches!(
                            tag.as_str(),
                            "script" |
                                "foreignobject" |
                                "iframe" |
                                "object" |
                                "embed" |
                                "image" |
                                "audio" |
                                "video" |
                                "animate" |
                                "animatetransform" |
                                "set"
                        ),
                    "unsupported active or external SVG element: {tag}"
                );
                if tag == "use" {
                    svg_uses.validate_use(element)?;
                }
                for attribute in element.attributes() {
                    ensure!(
                        attribute.namespace() !=
                            Some("http://www.w3.org/XML/1998/namespace") ||
                            attribute.name() != "base",
                        "SVG base URLs are unsupported"
                    );
                    let name = attribute.name().to_ascii_lowercase();
                    if remote_image && name == "href" {
                        continue; // checked against the allowlist above
                    }
                    if tag == "a" &&
                        name == "href" &&
                        https_link(attribute.value())
                    {
                        continue; // a passive hyperlink, never loaded
                    }
                    if name.starts_with("aria-") {
                        continue; // accessible text, never fetched
                    }
                    if name == "requiredfeatures" &&
                        super::svg_foreign_object::ForeignObject::feature_strings(
                            attribute.value(),
                        )
                    {
                        continue; // a feature test, never fetched
                    }

                    let value = attribute.value();
                    ensure!(
                        !value.contains('\\'),
                        "SVG escaped or external CSS URLs are unsupported"
                    );
                    let compact = super::svg_css::without_embedded(
                        &value
                            .to_ascii_lowercase()
                            .chars()
                            .filter(|c| !c.is_whitespace())
                            .collect::<String>(),
                    )?;
                    ensure!(
                        !name.starts_with("on"),
                        "SVG event handlers are unsupported"
                    );
                    if name == "href" {
                        ensure!(
                            value.starts_with('#') ||
                                (tag == "a" && !value.is_empty() &&
                                 !value.starts_with("//") &&
                                 !value.chars().any(char::is_whitespace) &&
                                 matches!(url::Url::parse(value), Err(url::ParseError::RelativeUrlWithoutBase))),
                            "SVG external references are unsupported"
                        );
                    }
                    ensure!(
                        ![
                            "javascript:",
                            "http:",
                            "https:",
                            "file:",
                            "data:",
                            "@import",
                            "expression("
                        ]
                        .iter()
                        .any(|v| compact.contains(v)),
                        "SVG external references or scripts are unsupported"
                    );
                }
                if tag == "style" {
                    let css = element
                        .descendants()
                        .filter(|node| node.is_text())
                        .filter_map(|node| node.text())
                        .collect::<String>()
                        .to_ascii_lowercase();
                    ensure!(
                        !css.contains('\\'),
                        "SVG escaped or external CSS URLs are unsupported"
                    );
                    // Embedded fonts and images are removed before the
                    // scheme checks, which then see only the rules.
                    let compact = super::svg_css::without_embedded(
                        &css.chars()
                            .filter(|c| !c.is_whitespace())
                            .collect::<String>(),
                    )?;
                    ensure!(
                        !compact.contains("@import") &&
                            !compact.contains("http") &&
                            !compact.contains("file:") &&
                            !compact.contains("data:"),
                        "SVG external styles are unsupported"
                    );
                }
            }
        },
        _ => bail!("unsupported collected image MIME {mime}"),
    }
    Ok(())
}

/// An absolute HTTPS hyperlink without credentials or whitespace, which a
/// reader may follow and the SVG never loads.
pub(crate) fn https_link(value: &str) -> bool {
    !value.chars().any(|c| c.is_whitespace() || c.is_control()) &&
        url::Url::parse(value).is_ok_and(|url| {
            url.scheme() == "https" &&
                url.username().is_empty() &&
                url.password().is_none() &&
                url.host_str().is_some()
        })
}

/// An SVG-namespace `<foreignObject>` element.
fn is_foreign_object(node: roxmltree::Node<'_, '_>) -> bool {
    node.is_element() &&
        node.tag_name().name().eq_ignore_ascii_case("foreignobject") &&
        node.tag_name().namespace() == Some("http://www.w3.org/2000/svg")
}

#[cfg(test)]
mod tests {
    #[test]
    fn svg_glyph_reuse_is_local_and_non_recursive() {
        let svg = |definition: &str, usage: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><defs>{definition}</defs>{usage}</svg>"#
            )
        };
        let glyph = r#"<symbol id="glyph" overflow="visible"><path d="M0 0h10v10Z"/></symbol>"#;
        let usage = r##"<g><use xlink:href="#glyph" x="5" y="7"/></g>"##;
        let valid = svg(glyph, usage);
        assert!(super::validate(valid.as_bytes(), "image/svg+xml").is_ok());
        let group = svg(
            r##"<path id="outline" d="M0 0h10v10Z"/><g id="group"><use href="#outline"/></g>"##,
            r##"<use href="#group"/>"##,
        );
        assert!(super::validate(group.as_bytes(), "image/svg+xml").is_ok());
        for invalid in [
            svg(
                glyph,
                r#"<use href="https://example.org/diagram.svg#glyph"/>"#,
            ),
            svg(
                glyph,
                r##"<g xml:base="/elsewhere"><use href="#glyph"/></g>"##,
            ),
            svg(
                glyph,
                r##"<use href="#glyph" xlink:href="#glyph"/>"##,
            ),
            svg(&format!("{glyph}{glyph}"), usage),
            svg(
                r##"<symbol id="glyph"><use href="#glyph"/></symbol>"##,
                usage,
            ),
            svg(
                r#"<symbol id="glyph"><image href="https://example.org/image.png"/></symbol>"#,
                usage,
            ),
        ] {
            assert!(
                super::validate(invalid.as_bytes(), "image/svg+xml").is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn svg_image_elements_need_an_allowed_host() {
        use crate::publication::core::remote_image::{
            Delivery,
            RemoteImagePolicy,
            RemoteImageSource,
        };
        let svg = |href: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="{href}" width="10" height="10"/></svg>"#
            )
        };
        let allowed = svg("https://images.example.org/a.png?w=10");
        let other = svg("https://elsewhere.example/a.png");
        let policy = RemoteImagePolicy::with_sources(
            vec![
                RemoteImageSource::try_new("images.example.org", None).unwrap(),
            ],
            Delivery::Link,
        );
        let allows = super::SvgRemoteImages::Allowed(&policy);
        assert!(
            super::validate_with(allowed.as_bytes(), "image/svg+xml", allows)
                .is_ok()
        );
        assert!(
            super::validate_with(other.as_bytes(), "image/svg+xml", allows)
                .is_err()
        );
        assert!(super::validate(allowed.as_bytes(), "image/svg+xml").is_err());
        assert!(
            super::validate_with(
                svg("http://images.example.org/a.png").as_bytes(),
                "image/svg+xml",
                allows
            )
            .is_err()
        );
        assert!(
            super::validate_with(
                svg("data:image/png;base64,AA").as_bytes(),
                "image/svg+xml",
                super::SvgRemoteImages::Https
            )
            .is_err()
        );
    }

    #[test]
    fn svg_navigation_links_are_local_anchors_without_external_fetches() {
        let local = r#"<svg xmlns="http://www.w3.org/2000/svg"><a href="/concept/example/#definition"><text>Example</text></a></svg>"#;
        super::validate(local.as_bytes(), "image/svg+xml").unwrap();
        // A passive HTTPS hyperlink, such as draw.io's help link, is a
        // link a reader may follow, not a resource the SVG loads.
        for link in [
            r#"<a href="https://www.diagrams.net/doc/faq/svg-export-text-problems" target="_blank"><text>Help</text></a>"#,
            r#"<a xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="https://example.org/a"><text>x</text></a>"#,
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg">{link}</svg>"#
            );
            super::validate(svg.as_bytes(), "image/svg+xml").unwrap();
        }
        for path in [
            "//example.org/a",
            "http://example.org/a",
            "javascript:alert(1)",
            "https://user:secret@example.org/a",
            "https://example.org/a b",
            "/\t/example.org/a",
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg"><a href="{path}">x</a></svg>"#
            );
            assert!(super::validate(svg.as_bytes(), "image/svg+xml").is_err());
        }
    }

    use super::validate;
    /// Accessible names are text: a class diagram's label may quote the
    /// IRI of the term it shows, which is never fetched.
    #[test]
    fn svg_accessible_text_may_quote_an_iri() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" role="img" aria-label="UML class diagram of Facility [https://example.org/Facility]"><rect width="1" height="1"/></svg>"##;
        validate(svg, "image/svg+xml").unwrap();
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" aria-label="x"><rect fill="url(https://example.org/p)"/></svg>"##;
        assert!(validate(svg, "image/svg+xml").is_err());
    }
    #[test]
    fn svg_namespace_is_not_an_external_resource() {
        assert!(validate(br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#fff"/></svg>"##,"image/svg+xml").is_ok());
    }
    #[test]
    fn svg_xml_declarations_and_namespace_prefixes_preserve_original_bytes() {
        let source=br##"<?xml version="1.0" encoding="UTF-8"?><!-- A comment can mention <?xml-stylesheet?> or <!DOCTYPE svg> without enabling either. --><s:svg xmlns:s="http://www.w3.org/2000/svg" width="20" height="10"><s:title>One &amp; two</s:title><s:rect width="20" height="10" fill="#fff"/></s:svg>"##;
        let before = source.to_vec();
        validate(source, "image/svg+xml").unwrap();
        assert_eq!(source.as_slice(), before);
    }
    /// Illustrator, draw.io and PlantUML exports: the standard W3C SVG public
    /// document type without an internal subset, and PlantUML's inert source
    /// annotation. Bytes are published unchanged; nothing is fetched.
    #[test]
    fn standard_svg_doctypes_and_plantuml_annotations_are_accepted() {
        for source in [
            r#"<?xml version="1.0" standalone="no"?><!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd"><svg xmlns="http://www.w3.org/2000/svg"/>"#,
            "<?xml version=\"1.0\"?>\n<!-- Generator: Adobe Illustrator -->\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.0//EN\" \"http://www.w3.org/TR/2001/REC-SVG-20010904/DTD/svg10.dtd\">\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            "<svg xmlns='http://www.w3.org/2000/svg'><g><?plantuml 1.2025.0?></g></svg>",
        ] {
            assert!(validate(source.as_bytes(), "image/svg+xml").is_ok(), "{source}");
        }
        for source in [
            "<!DOCTYPE svg PUBLIC '-//W3C//DTD SVG 1.1//EN' 'https://example.org/evil.dtd'><svg xmlns='http://www.w3.org/2000/svg'/>",
            "<!DOCTYPE svg PUBLIC '-//W3C//DTD SVG 1.1//EN' 'http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd' [<!ENTITY a 'b'>]><svg xmlns='http://www.w3.org/2000/svg'/>",
            "<svg xmlns='http://www.w3.org/2000/svg'><?xml-stylesheet href='a.css'?></svg>",
        ] {
            assert!(validate(source.as_bytes(), "image/svg+xml").is_err(), "{source}");
        }
    }
    #[test]
    fn svg_xml_parser_and_element_counts_are_bounded() {
        for children in
            ["<rect/>".repeat(4096), "<!-- comment -->".repeat(8192)]
        {
            let source = format!(
                "<svg xmlns='http://www.w3.org/2000/svg'>{children}</svg>"
            );
            assert!(validate(source.as_bytes(), "image/svg+xml").is_err());
        }
    }
    #[test]
    fn svg_requires_well_formed_xml_and_the_svg_root_namespace() {
        for source in ["<svg xmlns='http://www.w3.org/2000/svg'><rect></svg>","<svg xmlns='urn:not-svg'/>","<svg/>","<div/><svg xmlns='http://www.w3.org/2000/svg'/>","<svg xmlns='http://www.w3.org/2000/svg'>&undefined;</svg>","<?xml-stylesheet href='https://example.org/a.css'?><svg xmlns='http://www.w3.org/2000/svg'/>","<!DOCTYPE svg [<!ENTITY local 'test'>]><svg xmlns='http://www.w3.org/2000/svg'>&local;</svg>","<!DOCTYPE svg SYSTEM 'https://example.org/svg.dtd'><svg xmlns='http://www.w3.org/2000/svg'/>"] {
            assert!(validate(source.as_bytes(),"image/svg+xml").is_err(),"{source}");
        }
    }
    #[test]
    fn svg_active_content_and_external_resources_are_rejected() {
        for source in [
            "<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>",
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:s='http://www.w3.org/2000/svg'><s:script>alert(1)</s:script></svg>",
            "<svg xmlns='http://www.w3.org/2000/svg' onload='a()'/>",
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:s='urn:custom' s:onload='a()'/>",
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'><a xlink:href='http://example.org/a'>x</a></svg>",
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'><use xlink:href='https://example.org/a#b'/></svg>",
            "<svg xmlns='http://www.w3.org/2000/svg'><image href='https://example.org/a.png'/></svg>",
            "<!DOCTYPE svg><svg/>",
            "<!DOCTYPE svg><svg xmlns='http://www.w3.org/2000/svg'/>",
            "<svg xmlns='http://www.w3.org/2000/svg'><style>@import 'https://example.org/a.css';</style></svg>",
            "<svg xmlns='http://www.w3.org/2000/svg'><style>rect{fill:url(//example.org/a.svg)}</style></svg>",
            r"<svg xmlns='http://www.w3.org/2000/svg' style='fill:u\72l(//example.org/a.svg)'/>",
        ] {
            assert!(
                validate(source.as_bytes(), "image/svg+xml").is_err(),
                "{source}"
            );
        }
    }
}
