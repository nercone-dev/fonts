use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use read_fonts::FontRead;
use write_fonts::from_obj::ToOwnedTable;
use write_fonts::tables::gsub::{Gsub, SingleSubst, SingleSubstFormat2, SubstitutionLookup, SubstitutionLookupList};
use write_fonts::tables::layout::{
    ConditionFormat1, ConditionSet, CoverageTable, Feature, FeatureList, FeatureRecord, FeatureTableSubstitution, FeatureTableSubstitutionRecord,
    FeatureVariationRecord, FeatureVariations, LangSys, Lookup, Script, ScriptList, ScriptRecord,
};
use write_fonts::types::{F2Dot14, GlyphId16, Tag};

use crate::compose::component::{Component, Features, Role};
use crate::compose::merge::Merger;
use crate::compose::metrics::Metrics;
use crate::compose::naming::{Names, Notice};
use crate::compose::symbols::Cell;
use crate::sfnt::layout::Lists;
use crate::error::{Error, Result};
use crate::outline::convert::Outlines;
use crate::output::woff::{WOFF, WOFF2};
use crate::sfnt::font::{capacity, tags, Font};
use crate::sfnt::harfbuzz;
use crate::spec::family::{Family, Typeface};
use crate::spec::format::Format;
use crate::spec::style::{Slope, Style, Weight};
use crate::variation::instancer;
use crate::variation::space::{Axis, Space};

#[allow(non_upper_case_globals)]
pub const emphasis: f64 = 600.0;

/// Composes one family: for each slope, a variable font merged from the sources, and a static
/// font for each of the family's weights, written in every format asked for.
/// A composed variable font, before its names and tables are finished, and what finishing
/// it needs.
pub struct Composition {
    pub font: Font,
    pub metrics: Metrics,
    /// The advance of every glyph of a monospaced family.
    pub advance: Option<u16>,
    pub space: Space,
    /// The glyphs drawn instead, at bold weights, by a base without a weight axis.
    pub substitutions: BTreeMap<u16, u16>,
}

pub struct Builder {
    pub family: Family,
    pub formats: Vec<Format>,
    pub directory: PathBuf,
    pub axis: Axis,
    pub notice: String,
    pub quiet: bool,
}

impl Builder {
    pub fn new(family: Family, formats: Vec<Format>, directory: &Path) -> Builder {
        Builder {
            family,
            formats,
            directory: directory.to_path_buf(),
            axis: Axis::new(100.0, 400.0, 900.0),
            notice: String::new(),
            quiet: false,
        }
    }

    pub fn note(&self, message: &str) {
        if !self.quiet {
            println!("{}: {}", self.family.name, message);
        }
    }

    /// Reads every source, then composes both slopes at once. Returns the files written.
    pub fn build(&mut self) -> Result<Vec<PathBuf>> {
        std::fs::create_dir_all(&self.directory).map_err(|error| Error::new(format!("failed to create {}: {}", self.directory.display(), error)))?;

        let mut fonts = Vec::new();
        for source in self.family.sources() {
            fonts.push(Font::new(&source.read()?));
        }
        let references: Vec<&Font> = fonts.iter().collect();
        self.axis = Axis::of(&references, 400.0);
        self.notice = Notice::of(&references);
        drop(fonts);

        let written: Vec<Result<Vec<PathBuf>>> = Slope::all().into_par_iter().map(|slope| self.compile(slope)).collect();
        let mut paths = Vec::new();
        for result in written {
            paths.extend(result?);
        }
        Ok(paths)
    }

    pub fn compile(&self, slope: Slope) -> Result<Vec<PathBuf>> {
        self.note(&format!("composing {}", format!("{:?}", slope).to_lowercase()));
        let Composition { mut font, metrics, advance, space, substitutions } = self.compose(slope)?;

        let style = Style { weight: None, slope };
        self.finish(&mut font, &style, &metrics, advance, &space, &substitutions);
        font.finalize();
        let data = font.data();
        drop(font);

        let (variable, statics) = rayon::join(
            || self.write(&style, &data),
            || {
                self.family
                    .weights
                    .par_iter()
                    .map(|weight| {
                        let style = Style { weight: Some(*weight), slope };
                        self.note(&format!("instancing {}", style.name()));
                        let mut fixed = self.instance(&data, weight.value() as f64);
                        self.finish(&mut fixed, &style, &metrics, advance, &space, &substitutions);
                        fixed.finalize();
                        self.write(&style, &fixed.data())
                    })
                    .collect::<Vec<Result<Vec<PathBuf>>>>()
            },
        );

        let mut written = variable?;
        for result in statics {
            written.extend(result?);
        }
        Ok(written)
    }

    /// A static instance: the weight axis at `weight` and every other axis at its default.
    /// Static fonts are for applications that cannot use variable fonts, so none of them keeps
    /// an axis; the variable fonts keep them all.
    pub fn instance(&self, data: &[u8], weight: f64) -> Font {
        let font = Font::new(data);
        let locations: Vec<(Tag, f64)> = match font.read::<read_fonts::tables::fvar::Fvar>() {
            None => return font,
            Some(fvar) => fvar
                .axes()
                .expect("failed to parse fvar axes")
                .iter()
                .map(|entry| (entry.axis_tag(), if entry.axis_tag() == Axis::tag() { weight } else { entry.default_value().to_f64() }))
                .collect(),
        };
        Font::new(&Builder::pinned(data, &locations))
    }

    pub fn pinned(data: &[u8], locations: &[(Tag, f64)]) -> Vec<u8> {
        let face = harfbuzz::Face::new(data);
        let input = harfbuzz::SubsetInput::new();
        input.all_glyphs();
        input.all_layout_features();
        input.all_layout_scripts();
        input.all_names();
        input.flags(harfbuzz::FLAGS_NOTDEF_OUTLINE | harfbuzz::FLAGS_GLYPH_NAMES | harfbuzz::FLAGS_NO_PRUNE_UNICODE_RANGES | harfbuzz::FLAGS_PASSTHROUGH_UNRECOGNIZED);
        for (tag, value) in locations {
            input.pin_axis(&face, *tag, *value as f32);
        }
        input.subset(&face).expect("failed to instance")
    }

    pub fn compose(&self, slope: Slope) -> Result<Composition> {
        let family = &self.family;

        let mut base = self.component(&family.base, Role::Base, slope, Weight::Regular)?;
        let upem = base.font.upem();

        let symbols = family.symbols.as_ref().map(|typeface| self.component(typeface, Role::Symbols, slope, Weight::Regular)).transpose()?;
        let reserved = symbols.as_ref().map(Component::private).unwrap_or_default();

        base.exclude(&reserved);
        base.subset();
        base.rebase(&self.axis, true);
        base.scale(upem, 1.0);

        let advance = if family.monospace { Some(base.font.advance()) } else { None };
        if let Some(advance) = advance {
            base.monospace(advance);
        }

        let mut claimed = base.codepoints.clone();
        let mut addons: Vec<Component> = Vec::new();
        let mut reference: Option<usize> = None;

        for typeface in &family.fallbacks {
            let mut component = self.component(typeface, Role::Fallback, slope, Weight::Regular)?;
            component.exclude(&claimed);
            component.exclude(&reserved);
            component.prepare(&self.axis, upem, 1.0, false);
            if let Some(advance) = advance {
                component.monospace(advance);
            }
            claimed.extend(component.codepoints.iter().copied());
            if reference.is_none() {
                reference = Some(addons.len());
            }
            addons.push(component);
        }

        if let Some(mut component) = symbols {
            component.exclude(&claimed);
            let cell = advance.map(|advance| Cell::of(&base.font, advance));
            let ratio = cell.map(|cell| cell.ratio(&Cell::of(&component.font, component.font.advance()))).unwrap_or(1.0);
            component.prepare(&self.axis, upem, ratio, false);
            if let Some(advance) = advance {
                component.monospace(advance);
            }
            if let Some(cell) = cell {
                component.fit(&cell);
            }
            claimed.extend(component.codepoints.iter().copied());
            addons.push(component);
        }

        let mut bold_cmaps: Option<(BTreeMap<u32, u16>, usize)> = None;
        // A base without a variable font has no weights between its static files: its bold
        // glyphs are added beside the regular ones and substituted from `emphasis` up.
        if !family.base.variable() {
            let mut bold = self.component(&family.base, Role::Base, slope, Weight::Bold)?;
            bold.exclude(&reserved);
            bold.prepare(&self.axis, upem, 1.0, false);
            if let Some(advance) = advance {
                bold.monospace(advance);
            }
            let offset = base.font.glyph_count() + addons.iter().map(|addon| addon.font.glyph_count() - 1).sum::<usize>();
            bold_cmaps = Some((bold.cmap(), offset));
            addons.push(bold);
        }

        let metrics = Metrics::of(&base, slope.italic());

        let substitutions = match &bold_cmaps {
            None => BTreeMap::new(),
            Some((heavy, offset)) => {
                let mut found = BTreeMap::new();
                for (code, glyph) in base.cmap() {
                    if let Some(target) = heavy.get(&code) {
                        if *target != 0 {
                            found.insert(glyph, target + *offset as u16 - 1);
                        }
                    }
                }
                found
            }
        };

        let space = self.space(reference.map(|index| &addons[index]).unwrap_or(&base));
        let mut components: Vec<&Component> = vec![&base];
        components.extend(addons.iter());
        let masters = self.masters(&components, &space);
        self.note(&format!(
            "{} masters at {}",
            masters.len(),
            masters.iter().map(|weight| (*weight as i64).to_string()).collect::<Vec<String>>().join(", ")
        ));
        drop(components);

        base.retarget(&space, &masters);
        for addon in &mut addons {
            addon.retarget(&space, &masters);
        }

        let total = base.font.glyph_count() + addons.iter().map(|addon| addon.font.glyph_count() - 1).sum::<usize>();
        if total > capacity {
            return Err(Error::new(format!("{} needs {} glyphs, more than the {} a font can hold", self.family.name, total, capacity)));
        }

        let merger = Merger::new(base, addons, Space::new(Axis::new(space.axis.minimum, space.axis.default, space.axis.maximum), Some(space.segments.clone())), true);
        let mut font = merger.build();

        if !substitutions.is_empty() {
            self.emphasise(&mut font, &space, &substitutions);
        }

        Ok(Composition { font, metrics, advance, space, substitutions })
    }

    pub fn space(&self, reference: &Component) -> Space {
        let found = reference.space();
        Space::new(
            Axis::new(self.axis.minimum, self.axis.default, self.axis.maximum),
            found.map(|space| space.segments),
        )
    }

    pub fn masters(&self, components: &[&Component], space: &Space) -> Vec<f64> {
        let mut found: Vec<f64> = space.breakpoints();
        for component in components {
            found.extend(component.breakpoints(space));
        }

        let mut rounded: Vec<f64> = found
            .into_iter()
            .map(|weight| weight.round_ties_even())
            .filter(|weight| self.axis.minimum <= *weight && *weight <= self.axis.maximum)
            .collect();
        rounded.push(self.axis.default);
        rounded.sort_by(f64::total_cmp);
        rounded.dedup();
        rounded
    }

    pub fn component(&self, typeface: &Typeface, role: Role, slope: Slope, weight: Weight) -> Result<Component> {
        let source = typeface.source(slope, weight);
        let features = Features::of(role, typeface.features.as_deref(), self.family.monospace);
        Ok(Component::load(&source.read()?, &typeface.name, Some(features)))
    }

    pub fn emphasise(&self, font: &mut Font, space: &Space, substitutions: &BTreeMap<u16, u16>) {
        let mut table: Gsub = match font.get(tags::GSUB) {
            Some(data) => read_fonts::tables::gsub::Gsub::read(read_fonts::FontData::new(data)).expect("failed to parse GSUB").to_owned_table(),
            None => {
                let script = Script::new(Some(LangSys::new(Vec::new())), Vec::new());
                let scripts = ScriptList::new(vec![ScriptRecord::new(Tag::new(b"DFLT"), script)]);
                Gsub::new(scripts, FeatureList::new(Vec::new()), SubstitutionLookupList::new(Vec::new()))
            }
        };

        let coverage: CoverageTable = substitutions.keys().map(|glyph| GlyphId16::new(*glyph)).collect();
        let substitutes: Vec<GlyphId16> = substitutions.values().map(|glyph| GlyphId16::new(*glyph)).collect();
        let single = SingleSubst::Format2(SingleSubstFormat2::new(coverage, substitutes));
        table.lookup_list_mut().lookups.push(write_fonts::OffsetMarker::new(SubstitutionLookup::Single(Lookup::new(Default::default(), vec![single]))));
        let added = (table.lookup_list_mut().lookups.len() - 1) as u16;

        let mut indices: Vec<u16> = table
            .feature_list_mut()
            .feature_records
            .iter()
            .enumerate()
            .filter(|(_, record)| record.feature_tag == Tag::new(b"rvrn"))
            .map(|(index, _)| index as u16)
            .collect();

        if indices.is_empty() {
            table.feature_list_mut().feature_records.push(FeatureRecord::new(Tag::new(b"rvrn"), Feature::new(None, Vec::new())));

            let mut order: Vec<usize> = (0..table.feature_list_mut().feature_records.len()).collect();
            order.sort_by_key(|index| table.feature_list_mut().feature_records[*index].feature_tag);
            let mut mapping = vec![0u16; order.len()];
            for (new, old) in order.iter().enumerate() {
                mapping[*old] = new as u16;
            }
            let records = std::mem::take(&mut table.feature_list_mut().feature_records);
            let mut sorted: Vec<Option<FeatureRecord>> = records.into_iter().map(Some).collect();
            table.feature_list_mut().feature_records = order.iter().map(|old| sorted[*old].take().unwrap()).collect();
            crate::sfnt::layout::Visit::features(&mut table, &mut |index: &mut u16| *index = mapping[*index as usize]);

            let position = table
                .feature_list_mut()
                .feature_records
                .iter()
                .position(|record| record.feature_tag == Tag::new(b"rvrn"))
                .expect("rvrn feature missing") as u16;
            for record in table.script_list_mut().script_records.iter_mut() {
                if record.script.default_lang_sys.as_ref().is_none() {
                    record.script.default_lang_sys = Some(LangSys::new(Vec::new())).into();
                }
                if let Some(language) = record.script.default_lang_sys.as_mut() {
                    language.feature_indices.push(position);
                }
                for language in record.script.lang_sys_records.iter_mut() {
                    language.lang_sys.feature_indices.push(position);
                }
            }
            indices.push(position);
        }

        let axis = {
            let fvar = font.read::<read_fonts::tables::fvar::Fvar>().expect("missing fvar");
            fvar.axes()
                .expect("failed to parse fvar axes")
                .iter()
                .position(|entry| entry.axis_tag() == Axis::tag())
                .expect("missing weight axis") as u16
        };

        let condition = ConditionFormat1::new(axis, F2Dot14::from_f32(space.normalize(emphasis) as f32), F2Dot14::from_f32(1.0));
        let mut records = Vec::new();
        for index in &indices {
            let mut lookups = vec![added];
            lookups.extend(table.feature_list_mut().feature_records[*index as usize].feature.lookup_list_indices.iter().copied());
            records.push(FeatureTableSubstitutionRecord::new(*index, Feature::new(None, lookups)));
        }

        let variations = FeatureVariations::new(vec![FeatureVariationRecord::new(
            Some(ConditionSet::new(vec![condition.into()])),
            Some(FeatureTableSubstitution::new(records)),
        )]);
        table.feature_variations = Some(variations).into();

        font.put(tags::GSUB, &table);
    }

    pub fn finish(&self, font: &mut Font, style: &Style, metrics: &Metrics, advance: Option<u16>, space: &Space, substitutions: &BTreeMap<u16, u16>) {
        if !style.variable() {
            self.flatten(font, style, space, substitutions);
        }

        metrics.apply(font, &self.family, style, advance);
        Names::new(&self.family, style, &self.axis, &self.notice).apply(font);

        if font.contains(tags::FVAR) && font.contains(tags::GVAR) {
            instancer::hvar(font);
        }
    }

    pub fn flatten(&self, font: &mut Font, style: &Style, space: &Space, substitutions: &BTreeMap<u16, u16>) {
        if substitutions.is_empty() {
            return;
        }
        if space.normalize(style.value()) < space.normalize(emphasis) {
            return;
        }

        let assignments: BTreeMap<u32, u16> = font
            .cmap()
            .into_iter()
            .map(|(code, glyph)| (code, substitutions.get(&glyph).copied().unwrap_or(glyph)))
            .collect();

        // Sequences that show a regular glyph show its bold substitute too.
        let sequences = font
            .sequences()
            .into_iter()
            .map(|(key, glyph)| (key, glyph.map(|glyph| substitutions.get(&glyph).copied().unwrap_or(glyph))))
            .collect();
        font.set(tags::CMAP, crate::sfnt::font::charmap(&assignments, &sequences));
    }

    pub fn path(&self, style: &Style, format: Format) -> PathBuf {
        self.directory.join(format!("{}-{}.{}", self.family.filename, style.name(), format.extension()))
    }

    /// Writes one style in every format that holds it.
    pub fn write(&self, style: &Style, data: &[u8]) -> Result<Vec<PathBuf>> {
        let formats: Vec<Format> = self.formats.iter().copied().filter(|format| format.holds(style)).collect();
        formats
            .par_iter()
            .map(|format| {
                let path = self.path(style, *format);
                let encoded = match format {
                    Format::TTF => data.to_vec(),
                    Format::OTF => self.compact(data, style),
                    Format::WOFF => WOFF::encode(data),
                    Format::WOFF2 => WOFF2::encode(data),
                };
                std::fs::write(&path, encoded).map_err(|error| Error::new(format!("failed to write {}: {}", path.display(), error)))?;
                self.note(&format!("wrote {} {}", style.name(), format.directory()));
                Ok(path)
            })
            .collect()
    }

    /// The static font with CFF outlines instead of TrueType ones.
    pub fn compact(&self, data: &[u8], style: &Style) -> Vec<u8> {
        let mut font = Font::new(data);
        assert!(!font.contains(tags::FVAR), "only static fonts are written with CFF outlines");
        Outlines::compact(&mut font, &self.family, style);
        font.data()
    }
}
