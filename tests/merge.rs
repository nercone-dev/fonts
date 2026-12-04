mod common;

use std::collections::BTreeSet;

use read_fonts::FontRead;
use write_fonts::from_obj::ToOwnedTable;
use write_fonts::tables::base::{Axis as BaseAxis, Base, BaseCoord, BaseScript, BaseScriptList, BaseScriptRecord, BaseTagList, BaseValues};
use write_fonts::tables::gpos::{Gpos, PairPos, PairSet, PairValueRecord, PositionLookup, PositionLookupList, ValueRecord};
use write_fonts::tables::layout::{CoverageTable, Feature, FeatureList, FeatureRecord, LangSys, Lookup, LookupFlag, Script, ScriptList, ScriptRecord};
use write_fonts::types::{GlyphId16, Tag};

use nercone_fonts::variation::space::{Axis, Space};
use nercone_fonts::sfnt::font::{tags, Font};
use nercone_fonts::compose::merge::Merger;
use nercone_fonts::compose::component::Component;

use common::{build_font, Specimen};

pub fn positioning(first: u16, second: u16, advance: i16, script: &[u8; 4]) -> Gpos {
    let coverage: CoverageTable = [GlyphId16::new(first)].into_iter().collect();
    let pairs = PairSet::new(vec![PairValueRecord::new(GlyphId16::new(second), ValueRecord::new().with_x_advance(advance), ValueRecord::new())]);
    let lookup = PositionLookup::Pair(Lookup::new(LookupFlag::empty(), vec![PairPos::format_1(coverage, vec![pairs])]));
    let record = FeatureRecord::new(Tag::new(b"kern"), Feature::new(None, vec![0]));
    let entry = Script::new(Some(LangSys::new(vec![0])), Vec::new());
    Gpos::new(
        ScriptList::new(vec![ScriptRecord::new(Tag::new(script), entry)]),
        FeatureList::new(vec![record]),
        PositionLookupList::new(vec![lookup]),
    )
}

pub fn baselines(ideographic: i16, reference: u16) -> Base {
    let tags = BaseTagList::new(vec![Tag::new(b"ideo"), Tag::new(b"romn")]);
    let values = BaseValues::new(0, vec![BaseCoord::format_2(ideographic, reference, 0), BaseCoord::format_1(0)]);
    let script = BaseScript::new(Some(values), None, Vec::new());
    let list = BaseScriptList::new(vec![BaseScriptRecord::new(Tag::new(b"DFLT"), script)]);
    Base::new(Some(BaseAxis::new(Some(tags), list)), None)
}

pub fn coordinates(font: &Font) -> Vec<BaseCoord> {
    let data = font.get(tags::BASE).expect("missing BASE");
    let table: Base = read_fonts::tables::base::Base::read(read_fonts::FontData::new(data)).expect("failed to parse BASE").to_owned_table();
    let axis = table.horiz_axis.as_ref().expect("missing horizontal axis");
    let record = &axis.base_script_list.base_script_records[0];
    let values = record.base_script.base_values.as_ref().expect("missing baseline values");
    values.base_coords.iter().map(|coordinate| (**coordinate).clone()).collect()
}

pub fn merged_with_baselines() -> Font {
    let base = Component::new(build_font(&[(0x41, "A"), (0x56, "V")], &Specimen::new()), "Base", None, None);

    let mut font = build_font(&[(0x3042, "B"), (0x3044, "C")], &Specimen::new());
    font.put(tags::BASE, &baselines(-120, 2));
    let addon = Component::new(font, "Addon", None, None);

    Merger::new(base, vec![addon], Space::new(Axis::new(400.0, 400.0, 400.0), None), false).build()
}

pub fn merged() -> Font {
    let mut font = build_font(&[(0x41, "A"), (0x56, "V")], &Specimen::new());
    font.put(tags::GPOS, &positioning(1, 2, -40, b"DFLT"));
    let base = Component::new(font, "Base", None, None);

    let mut font = build_font(&[(0x3042, "B"), (0x3044, "C")], &Specimen::new());
    font.put(tags::GPOS, &positioning(1, 2, -30, b"latn"));
    let addon = Component::new(font, "Addon", None, None);

    Merger::new(base, vec![addon], Space::new(Axis::new(400.0, 400.0, 400.0), None), false).build()
}

pub fn table(font: &Font) -> Gpos {
    let data = font.get(tags::GPOS).expect("missing GPOS");
    read_fonts::tables::gpos::Gpos::read(read_fonts::FontData::new(data)).expect("failed to parse GPOS").to_owned_table()
}

pub fn kerning(table: &Gpos, script: Tag) -> Vec<u16> {
    for record in &table.script_list.as_ref().expect("missing script list").script_records {
        if record.script_tag != script {
            continue;
        }
        let mut found = Vec::new();
        if let Some(default) = record.script.default_lang_sys.as_ref() {
            for index in &default.feature_indices {
                let feature = &table.feature_list.as_ref().expect("missing feature list").feature_records[*index as usize];
                if feature.feature_tag == Tag::new(b"kern") {
                    found.extend(feature.feature.lookup_list_indices.iter().copied());
                }
            }
        }
        return found;
    }
    Vec::new()
}

pub fn covered(table: &Gpos, indices: &[u16]) -> BTreeSet<u16> {
    let mut glyphs = BTreeSet::new();
    for index in indices {
        let Some(lookup) = table.lookup_list.as_ref().expect("missing lookup list").lookups.get(*index as usize) else {
            continue;
        };
        if let PositionLookup::Pair(found) = &**lookup {
            for subtable in &found.subtables {
                match &**subtable {
                    PairPos::Format1(pair) => glyphs.extend(pair.coverage.iter().map(|glyph| u16::try_from(glyph.to_u32()).expect("16-bit glyph ID"))),
                    PairPos::Format2(pair) => glyphs.extend(pair.coverage.iter().map(|glyph| u16::try_from(glyph.to_u32()).expect("16-bit glyph ID"))),
                    PairPos::Format3(_) | PairPos::Format4(_) => panic!("unexpected GPOS 1.2 pair positioning"),
                }
            }
        }
    }
    glyphs
}

#[test]
fn test_baselines_reach_the_merged_font_when_only_an_addon_declares_them() {
    let font = merged_with_baselines();
    let found = coordinates(&font);

    assert_eq!(found.len(), 2);
    assert!(matches!(&found[0], BaseCoord::Format1(entry) if entry.coordinate == -120));
    assert!(matches!(&found[1], BaseCoord::Format1(entry) if entry.coordinate == 0));
}

#[test]
fn test_baselines_never_point_at_a_glyph_the_merge_renumbers() {
    let font = merged_with_baselines();

    for coordinate in coordinates(&font) {
        assert!(
            !matches!(coordinate, BaseCoord::Format2(_)),
            "a baseline anchored to a glyph outline cannot survive the merge, which renumbers every addon glyph"
        );
    }
}

#[test]
fn test_default_script_kerning_reaches_scripts_added_by_addons() {
    let font = merged();
    let table = table(&font);

    let glyphs = covered(&table, &kerning(&table, Tag::new(b"latn")));
    assert!(glyphs.contains(&1) && glyphs.contains(&3), "{:?}", glyphs);
}

#[test]
fn test_default_script_keeps_kerning_from_every_component() {
    let font = merged();
    let table = table(&font);

    let glyphs = covered(&table, &kerning(&table, Tag::new(b"DFLT")));
    assert!(glyphs.contains(&1), "{:?}", glyphs);
}

/// The lookups each feature of a language system reaches, by feature tag.
fn reached(features: &[FeatureRecord], language: &LangSys) -> std::collections::BTreeMap<Tag, BTreeSet<u16>> {
    let mut found = std::collections::BTreeMap::new();
    for index in &language.feature_indices {
        let record = &features[*index as usize];
        found.entry(record.feature_tag).or_insert_with(BTreeSet::new).extend(record.feature.lookup_list_indices.iter().copied());
    }
    found
}

#[test]
fn test_a_language_one_source_lacks_takes_that_sources_default_language_system() {
    // OpenType (ScriptList): when a font does not list a language system for a language, the
    // default language system of the script applies. The base lists only the default of latn;
    // the addon also lists JAN. Shaping Japanese text must therefore still reach the base's
    // kerning in the merged font.
    let kern = |lookups: Vec<u16>| FeatureRecord::new(Tag::new(b"kern"), Feature::new(None, lookups));
    let base = vec![kern(vec![0])];
    let extra = vec![kern(vec![1]), FeatureRecord::new(Tag::new(b"palt"), Feature::new(None, vec![2]))];

    let mut scripts = ScriptList::new(vec![ScriptRecord::new(Tag::new(b"latn"), Script::new(Some(LangSys::new(vec![0])), Vec::new()))]);
    let addon = Script::new(
        Some(LangSys::new(vec![1, 2])),
        vec![write_fonts::tables::layout::LangSysRecord::new(Tag::new(b"JAN "), LangSys::new(vec![1, 2]))],
    );
    let others = ScriptList::new(vec![ScriptRecord::new(Tag::new(b"latn"), addon)]);

    let features = Merger::records(base, extra, &mut scripts, others);
    let latn = &scripts.script_records.iter().find(|record| record.script_tag == Tag::new(b"latn")).expect("latn is kept").script;

    let expected: std::collections::BTreeMap<Tag, BTreeSet<u16>> = [(Tag::new(b"kern"), BTreeSet::from([0, 1])), (Tag::new(b"palt"), BTreeSet::from([2]))].into_iter().collect();
    let default = latn.default_lang_sys.as_ref().expect("a default language system");
    assert_eq!(reached(&features, default), expected);

    let japanese = latn.lang_sys_records.iter().find(|record| record.lang_sys_tag == Tag::new(b"JAN ")).expect("JAN is kept");
    assert_eq!(reached(&features, &japanese.lang_sys), expected);
}
