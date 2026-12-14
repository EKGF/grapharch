//! The registry of the Render stage: which renderer suite writes a
//! publication of each renderer kind. Adding a renderer means adding its
//! module to a suite and one line here.
use grapharch_core::definitions::Renderer;

/// The renderer suite that writes a publication of one renderer kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RendererSuite {
    /// One file per declared RDF format, without a scope or profile.
    Rdf,
    /// A PDF file compiled from Typst, owning only its named files.
    PdfFile,
    /// A multipage documentation website.
    Website,
    /// Component-sized specification pages.
    SpecificationPages,
    /// Module books with separate websites and PDFs.
    Bookshelf,
    /// One document of shared content: HTML or a specification.
    Content,
}

impl RendererSuite {
    /// The suite that writes publications of `renderer`.
    pub fn of(renderer: Renderer) -> Self {
        match renderer {
            Renderer::Rdf => Self::Rdf,
            Renderer::Typst => Self::PdfFile,
            Renderer::Website => Self::Website,
            Renderer::SpecificationPages => Self::SpecificationPages,
            Renderer::Bookshelf => Self::Bookshelf,
            Renderer::Html | Renderer::Specification => Self::Content,
        }
    }
}
