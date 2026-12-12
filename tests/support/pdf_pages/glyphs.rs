//! A drawing device that records where each glyph is painted, with its text,
//! size and font, and discards everything else.
use {
    super::font::FontFamily,
    hayro::{
        hayro_interpret::{
            BlendMode,
            ClipPath,
            Device,
            DrawMode,
            DrawProps,
            Image,
            ImageDrawProps,
            SoftMask,
            font::{Glyph, GlyphRun},
            hayro_cmap::BfString,
        },
        kurbo::{Affine, BezPath, Point},
    },
};

/// A painted glyph, in page points with the origin at the top left.
#[derive(Clone, Debug)]
pub(super) struct PlacedGlyph {
    pub x:       f64,
    pub y:       f64,
    pub size:    f64,
    pub advance: f64,
    pub text:    String,
    pub font:    Option<FontFamily>,
}

/// The glyphs of one page, bounded by `limit`.
pub(super) struct GlyphRecorder {
    pub glyphs: Vec<PlacedGlyph>, // bounded: `limit` glyphs of one page.
    limit:      usize,
}

impl GlyphRecorder {
    pub fn new(limit: usize) -> Self { Self { glyphs: Vec::new(), limit } }
}

impl GlyphRecorder {
    /// Record one glyph painted with `placed`, the glyph-to-page transform.
    fn record(&mut self, glyph: &Glyph<'_>, placed: Affine) {
        if self.glyphs.len() >= self.limit {
            return;
        }
        let Some(text) = glyph.as_unicode().map(|text| {
            match text {
                BfString::Char(character) => character.to_string(),
                BfString::String(text) => text,
            }
        }) else {
            return;
        };
        // Outlines are in units of a 1000-unit em.
        let origin = placed * Point::ORIGIN;
        let [a, b, c, d, _, _] = placed.as_coeffs();
        let (font, advance) = match glyph {
            Glyph::Outline(outline) => {
                (
                    outline
                        .font_data()
                        .and_then(|data| data.postscript_name)
                        .map(|name| FontFamily::from_postscript(&name)),
                    outline.advance_width().map_or(0.0, f64::from),
                )
            },
            Glyph::Type3(_) => (None, 0.0),
        };
        self.glyphs.push(PlacedGlyph {
            x: origin.x,
            y: origin.y,
            size: c.hypot(d) * 1000.0,
            advance: advance * a.hypot(b),
            text,
            font,
        });
    }
}

impl<'a> Device<'a> for GlyphRecorder {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}

    fn push_clip_path(&mut self, _: &ClipPath) {}

    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }

    fn draw_glyph_run(
        &mut self,
        glyph_run: &GlyphRun<'_, 'a>,
        props: DrawProps<'a>,
        _: &DrawMode,
    ) {
        for glyph in glyph_run.glyphs() {
            self.record(glyph, props.transform * glyph.transform());
        }
    }

    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}
}
