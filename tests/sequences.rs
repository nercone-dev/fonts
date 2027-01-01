//! cmap format 14 (Unicode Variation Sequences), OpenType 1.9.1, "cmap — Character to Glyph
//! Index Mapping Table", "Format 14: Unicode Variation Sequences".

use std::collections::BTreeMap;

use read_fonts::tables::cmap::{Cmap, CmapSubtable, MapVariant};
use read_fonts::types::GlyphId;
use read_fonts::{FontData, FontRead};

use nercone_fonts::sfnt::font::{charmap, format14, Sequences};

fn mapping(codes: &[(u32, u16)]) -> BTreeMap<u32, u16> {
    codes.iter().copied().collect()
}

fn u32_at(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(data[offset..offset + 4].try_into().expect("four bytes"))
}

fn u24_at(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([0, data[offset], data[offset + 1], data[offset + 2]])
}

/// Every (selector, defaultUVSOffset, nonDefaultUVSOffset) record, read by hand.
fn records(data: &[u8]) -> Vec<(u32, u32, u32)> {
    let count = u32_at(data, 6) as usize;
    (0..count)
        .map(|index| {
            let at = 10 + 11 * index;
            (u24_at(data, at), u32_at(data, at + 3), u32_at(data, at + 7))
        })
        .collect()
}

fn lookup(table: &[u8], base: u32, selector: u32) -> Option<MapVariant> {
    let cmap = Cmap::read(FontData::new(table)).expect("cmap parses");
    let subtable = cmap.encoding_records().iter().find_map(|record| match record.subtable(cmap.offset_data()) {
        Ok(CmapSubtable::Format14(subtable)) => Some(subtable),
        _ => None,
    })?;
    subtable.map_variant(base, selector)
}

#[test]
fn test_no_sequences_write_no_subtable() {
    assert_eq!(format14(&Sequences::new(), &mapping(&[(0x8FBB, 1)])), None);

    let table = charmap(&mapping(&[(0x8FBB, 1)]), &Sequences::new());
    let cmap = Cmap::read(FontData::new(&table)).expect("cmap parses");
    assert!(cmap.encoding_records().iter().all(|record| (record.platform_id() as u16, record.encoding_id()) != (0, 5)));
}

#[test]
fn test_the_header_states_format_length_and_count() {
    let mut sequences = Sequences::new();
    sequences.insert((0x8FBB, 0xE0100), None);
    sequences.insert((0x8FBB, 0xE0101), Some(2));
    let data = format14(&sequences, &mapping(&[(0x8FBB, 1)])).expect("a subtable");

    assert_eq!(u16::from_be_bytes([data[0], data[1]]), 14);
    assert_eq!(u32_at(&data, 2) as usize, data.len());
    assert_eq!(u32_at(&data, 6), 2);
}

#[test]
fn test_selector_records_are_sorted_by_selector() {
    let mut sequences = Sequences::new();
    for selector in [0xE0102, 0xFE00, 0xE0100, 0xFE0F] {
        sequences.insert((0x845B, selector), None);
    }
    let data = format14(&sequences, &mapping(&[(0x845B, 1)])).expect("a subtable");
    let selectors: Vec<u32> = records(&data).iter().map(|record| record.0).collect();
    assert_eq!(selectors, vec![0xFE00, 0xFE0F, 0xE0100, 0xE0102]);
}

#[test]
fn test_offsets_are_zero_when_a_selector_has_no_such_mapping() {
    let mut sequences = Sequences::new();
    sequences.insert((0x845B, 0xE0100), None);
    sequences.insert((0x845B, 0xE0101), Some(2));
    let data = format14(&sequences, &mapping(&[(0x845B, 1)])).expect("a subtable");
    let found = records(&data);
    assert_eq!(found[0].0, 0xE0100);
    assert_ne!(found[0].1, 0);
    assert_eq!(found[0].2, 0);
    assert_eq!(found[1].0, 0xE0101);
    assert_eq!(found[1].1, 0);
    assert_ne!(found[1].2, 0);
}

#[test]
fn test_default_sequences_use_the_default_glyph_and_others_their_own() {
    let mut sequences = Sequences::new();
    sequences.insert((0x8FBB, 0xE0100), None);
    sequences.insert((0x8FBB, 0xE0101), Some(7));
    sequences.insert((0x845B, 0xE0100), Some(9));
    let table = charmap(&mapping(&[(0x8FBB, 1), (0x845B, 2)]), &sequences);

    assert!(matches!(lookup(&table, 0x8FBB, 0xE0100), Some(MapVariant::UseDefault)));
    assert!(matches!(lookup(&table, 0x8FBB, 0xE0101), Some(MapVariant::Variant(glyph)) if glyph == GlyphId::new(7)));
    assert!(matches!(lookup(&table, 0x845B, 0xE0100), Some(MapVariant::Variant(glyph)) if glyph == GlyphId::new(9)));
    assert!(lookup(&table, 0x845B, 0xE0101).is_none());
}

#[test]
fn test_sequences_of_characters_the_font_does_not_map_are_left_out() {
    let mut sequences = Sequences::new();
    sequences.insert((0x8FBB, 0xE0100), None);
    sequences.insert((0x845B, 0xE0100), Some(9));
    let table = charmap(&mapping(&[(0x8FBB, 1)]), &sequences);

    assert!(matches!(lookup(&table, 0x8FBB, 0xE0100), Some(MapVariant::UseDefault)));
    assert!(lookup(&table, 0x845B, 0xE0100).is_none());
}

#[test]
fn test_unicode_value_ranges_count_at_most_256_characters() {
    // additionalCount is a uint8, so a range holds at most 256 characters.
    let mut sequences = Sequences::new();
    let mut codes = Vec::new();
    for code in 0x4E00..0x4E00 + 600 {
        sequences.insert((code, 0xFE00), None);
        codes.push((code, 1));
    }
    let table = charmap(&mapping(&codes), &sequences);
    for code in 0x4E00..0x4E00 + 600 {
        assert!(matches!(lookup(&table, code, 0xFE00), Some(MapVariant::UseDefault)), "U+{:04X}", code);
    }
    assert!(lookup(&table, 0x4E00 + 600, 0xFE00).is_none());

    let data = format14(&sequences, &mapping(&codes)).expect("a subtable");
    let (_, offset, _) = records(&data)[0];
    let offset = offset as usize;
    let count = u32_at(&data, offset) as usize;
    assert_eq!(count, 3);
    let mut total = 0;
    for index in 0..count {
        let at = offset + 4 + 4 * index;
        total += data[at + 3] as usize + 1;
    }
    assert_eq!(total, 600);
}

#[test]
fn test_the_subtable_is_listed_under_unicode_variation_sequences() {
    let mut sequences = Sequences::new();
    sequences.insert((0x8FBB, 0xE0100), None);
    let table = charmap(&mapping(&[(0x8FBB, 1)]), &sequences);
    let cmap = Cmap::read(FontData::new(&table)).expect("cmap parses");

    let mut found = false;
    for record in cmap.encoding_records() {
        if (record.platform_id() as u16, record.encoding_id()) == (0, 5) {
            assert!(matches!(record.subtable(cmap.offset_data()), Ok(CmapSubtable::Format14(_))));
            found = true;
        }
    }
    assert!(found);

    let pairs: Vec<(u16, u16)> = cmap.encoding_records().iter().map(|record| (record.platform_id() as u16, record.encoding_id())).collect();
    let mut sorted = pairs.clone();
    sorted.sort();
    assert_eq!(pairs, sorted, "encoding records are sorted by platform and encoding");
}
