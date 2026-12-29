//! One font file.

use harfrust::{Buffer, ShapeOptions, ShapePlan, ShaperFont};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{
    DrawSettings, Engine, GlyphStyles, HintingInstance, HintingOptions, OutlineGlyphCollection,
    SmoothMode, Target,
};
use skrifa::{FontRef, GlyphId, MetadataProvider, charmap::Charmap};

use super::FontWeight;
use super::outline::{Bitmap, Outline};

/// Heights as shares of the font size.
#[derive(Clone, Copy)]
pub struct Metrics {
    pub ascent: f32,
    /// From one line to the next.
    pub line: f32,
    /// Of a capital letter.
    pub capital: f32,
}

pub struct Face {
    pub family: String,
    pub weight: FontWeight,
    pub metrics: Metrics,
    pub units_per_em: f32,
    characters: Charmap<'static>,
    outlines: OutlineGlyphCollection<'static>,
    hinting: Option<HintingInstance>,
    shaper: harfrust::Font,
    /// One for each script and direction met so far.
    plans: Vec<ShapePlan>,
}

/// Fits heights to whole pixels and leaves widths alone, so that text keeps its
/// spacing at every size.
const HINTING: Target = Target::Smooth {
    mode: SmoothMode::Normal,
    symmetric_rendering: true,
    preserve_linear_metrics: true,
};

fn hinting(outlines: &OutlineGlyphCollection<'_>, size: Size) -> Option<HintingInstance> {
    let engine = if outlines.prefer_interpreter() {
        Engine::Interpreter
    } else {
        Engine::Auto(Some(GlyphStyles::new(outlines)))
    };
    let options = HintingOptions {
        engine,
        target: HINTING,
    };
    HintingInstance::new(outlines, size, LocationRef::default(), options).ok()
}

impl Face {
    pub fn new(
        family: &str,
        weight: FontWeight,
        data: &'static [u8],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let font = FontRef::from_index(data, 0)?;
        let blob = harfrust::font::Blob::from(data);
        let shaper = harfrust::Font::new(blob, 0).ok_or("the font cannot be used for text")?;
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        let units_per_em = f32::from(metrics.units_per_em).max(1.0);
        let share = |units: f32| units / units_per_em;
        Ok(Self {
            family: family.to_owned(),
            weight,
            metrics: Metrics {
                ascent: share(metrics.ascent),
                line: share(metrics.ascent - metrics.descent + metrics.leading),
                capital: share(metrics.cap_height.unwrap_or(metrics.ascent * 0.75)),
            },
            units_per_em,
            characters: font.charmap(),
            outlines: font.outline_glyphs(),
            hinting: None,
            shaper,
            plans: Vec::new(),
        })
    }

    pub fn has(&self, character: char) -> bool {
        self.characters.map(character).is_some()
    }

    /// Turns the characters in `buffer` into glyphs.
    pub fn shape(&mut self, buffer: &mut Buffer) {
        buffer.guess_segment_properties();
        let (script, direction) = (buffer.script(), buffer.direction());
        let known = |p: &ShapePlan| p.script() == script && p.direction() == direction;
        let plan = self.plans.iter().position(known).unwrap_or_else(|| {
            let plan = ShapePlan::new(&self.shaper, direction, script, buffer.language(), &[]);
            self.plans.push(plan);
            self.plans.len() - 1
        });
        let options = ShapeOptions::new().plan(Some(&self.plans[plan]));
        if let Err(e) = harfrust::shape(&ShaperFont::new(&self.shaper), buffer, options) {
            log::error!("cannot lay out text in {}: {e}", self.family);
            buffer.clear();
        }
    }

    /// Draws a glyph at `size` pixels, moved to the right by `shift`. `None`
    /// if there is nothing to see.
    pub fn draw(&mut self, glyph: u32, size: f32, shift: f32) -> Option<Bitmap> {
        let size = Size::new(size);
        if self.hinting.as_ref().is_none_or(|h| h.size() != size) {
            self.hinting = hinting(&self.outlines, size);
        }
        let settings = match &self.hinting {
            Some(hinting) => DrawSettings::hinted(hinting, false),
            None => DrawSettings::unhinted(size, LocationRef::default()),
        };
        let mut outline = Outline::new(shift);
        let glyph = self.outlines.get(GlyphId::new(glyph))?;
        glyph.draw(settings, &mut outline).ok()?;
        outline.fill()
    }
}
