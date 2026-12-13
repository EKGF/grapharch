//! One image retained in the graph as a chunked binary asset, written by
//! collectors and documentors alike.
use {
    crate::publication::core::{
        dataset::identity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        image_assets,
        namespace::{RDF_TYPE, term},
        writer::ContributionStream,
    },
    anyhow::Result,
    base64::{Engine, engine::general_purpose::STANDARD},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
};

/// Who retains an image and under which identity.
pub(crate) struct ImageAsset<'a> {
    pub project:   &'a str,
    pub processor: &'a str,
    pub source:    &'a str,
    pub id:        &'a NamedNode,
}
/// Stable diagnostic code of an image that failed validation and was skipped.
pub(crate) const INVALID_IMAGE: &str = "invalid-image-skipped";

impl ImageAsset<'_> {
    /// Who reports this image's quality issues.
    pub(crate) fn observer(&self) -> Observer<'_> {
        Observer {
            project:   self.project,
            processor: self.processor,
            source:    self.source,
        }
    }

    /// Retain the image, or, when it fails validation, skip it with an
    /// `invalid-image-skipped` issue: its references then show their
    /// alternative text.
    pub async fn write_checked(
        &self,
        bytes: &[u8],
        mime: &str,
        stream: &mut ContributionStream,
    ) -> Result<String> {
        if let Err(error) = image_assets::validate_with(
            bytes,
            mime,
            image_assets::SvgRemoteImages::Https,
        ) {
            self.observer()
                .contribute(
                    stream,
                    self.id,
                    Diagnostic::new(
                        Severity::Error,
                        INVALID_IMAGE,
                        format!(
                            "{error:#}; the image is not published and its \
                             references show their alternative text"
                        ),
                        self.id.as_str(),
                    )
                    .at(SourceLocation::file(self.source))
                    .suggest(
                        "Re-export the image as a self-contained SVG, PNG or \
                         JPEG without scripts or external resources",
                    ),
                )
                .await?;
            return Ok(format!("skipped-image-v1:{}", self.source));
        }
        self.write(bytes, mime, stream).await
    }

    fn quad(
        &self,
        subject: &NamedNode,
        field: &str,
        value: impl Into<Term>,
    ) -> Quad {
        Quad::new(
            subject.clone(),
            if field == "type" {
                NamedNode::new_unchecked(RDF_TYPE)
            } else {
                term(field)
            },
            value,
            GraphName::DefaultGraph,
        )
    }

    pub async fn write(
        &self,
        bytes: &[u8],
        mime: &str,
        stream: &mut ContributionStream,
    ) -> Result<String> {
        // The allowlist applies where the image is published.
        image_assets::validate_with(
            bytes,
            mime,
            image_assets::SvgRemoteImages::Https,
        )?;
        let digest = hex::encode(Sha256::digest(bytes));
        let extension = match mime {
            "image/svg+xml" => "svg",
            "image/png" => "png",
            "image/jpeg" => "jpg",
            _ => unreachable!(),
        };
        let route = format!(
            "assets/image-{}.{}",
            hex::encode(Sha256::digest(self.source.as_bytes())),
            extension
        );
        let contribution = identity("contribution", &[
            self.project,
            self.processor,
            self.source,
        ]);
        for quad in [
            self.quad(self.id, "type", term("BinaryAsset")),
            self.quad(
                self.id,
                "route",
                Literal::new_simple_literal(route),
            ),
            self.quad(
                self.id,
                "format",
                Literal::new_simple_literal(mime),
            ),
            self.quad(
                self.id,
                "sourcePath",
                Literal::new_simple_literal(self.source),
            ),
            self.quad(
                self.id,
                "contentDigest",
                Literal::new_simple_literal(&digest),
            ),
            self.quad(
                self.id,
                "contentSize",
                Literal::from(bytes.len() as i64),
            ),
            self.quad(self.id, "contribution", contribution),
        ] {
            stream.write(quad).await?;
        }
        for (index, bytes) in
            bytes.chunks(image_assets::IMAGE_CHUNK_BYTES).enumerate()
        {
            let chunk = identity("image-chunk", &[
                self.id.as_str(),
                &index.to_string(),
            ]);
            for quad in [
                self.quad(self.id, "chunk", chunk.clone()),
                self.quad(&chunk, "order", Literal::from(index as u32)),
                self.quad(
                    &chunk,
                    "base64",
                    Literal::new_simple_literal(STANDARD.encode(bytes)),
                ),
            ] {
                stream.write(quad).await?;
            }
        }
        Ok(format!("retained-image-v1:{digest}"))
    }
}
