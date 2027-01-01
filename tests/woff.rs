//! WOFF 1.0 (W3C Recommendation, 13 December 2012) and WOFF 2.0 (W3C Recommendation).

mod common;

use std::io::Read;

use write_fonts::types::Tag;

use nercone_fonts::output::woff::{WOFF, WOFF2};
use nercone_fonts::sfnt::font::Font;

use common::{build_font, Specimen};

fn u16_at(data: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([data[offset], data[offset + 1]])
}

fn u32_at(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(data[offset..offset + 4].try_into().expect("four bytes"))
}

fn sample() -> Vec<u8> {
    build_font(&[(0x41, "A"), (0x42, "B"), (0x56, "V")], &Specimen::new()).data()
}

struct Entry {
    tag: [u8; 4],
    offset: usize,
    stored: usize,
    original: usize,
    checksum: u32,
}

fn directory(woff: &[u8]) -> Vec<Entry> {
    let count = u16_at(woff, 12) as usize;
    (0..count)
        .map(|index| {
            let at = 44 + 20 * index;
            Entry {
                tag: woff[at..at + 4].try_into().expect("four bytes"),
                offset: u32_at(woff, at + 4) as usize,
                stored: u32_at(woff, at + 8) as usize,
                original: u32_at(woff, at + 12) as usize,
                checksum: u32_at(woff, at + 16),
            }
        })
        .collect()
}

fn table(woff: &[u8], entry: &Entry) -> Vec<u8> {
    let stored = &woff[entry.offset..entry.offset + entry.stored];
    if entry.stored == entry.original {
        return stored.to_vec();
    }
    let mut data = Vec::new();
    flate2::read::ZlibDecoder::new(stored).read_to_end(&mut data).expect("a zlib stream");
    data
}

#[test]
fn test_the_header_states_signature_flavor_length_and_tables() {
    let sfnt = sample();
    let woff = WOFF::encode(&sfnt);
    let font = Font::new(&sfnt);

    assert_eq!(&woff[0..4], b"wOFF");
    assert_eq!(u32_at(&woff, 4), u32_at(&sfnt, 0), "flavor is the sfnt version");
    assert_eq!(u32_at(&woff, 8) as usize, woff.len());
    assert_eq!(u16_at(&woff, 12) as usize, font.tables.len());
    assert_eq!(u16_at(&woff, 14), 0, "reserved");
    for offset in [24, 28, 32, 36, 40] {
        assert_eq!(u32_at(&woff, offset), 0, "no metadata or private data");
    }
}

#[test]
fn test_total_sfnt_size_is_the_size_of_the_decoded_font() {
    let sfnt = sample();
    let woff = WOFF::encode(&sfnt);
    let entries = directory(&woff);
    let padded: usize = entries.iter().map(|entry| (entry.original + 3) & !3).sum();
    let expected = 12 + 16 * entries.len() + padded;
    assert_eq!(u32_at(&woff, 16) as usize, expected);
    assert_eq!(expected % 4, 0);
}

#[test]
fn test_the_directory_is_sorted_by_tag() {
    let woff = WOFF::encode(&sample());
    let tags: Vec<[u8; 4]> = directory(&woff).iter().map(|entry| entry.tag).collect();
    let mut sorted = tags.clone();
    sorted.sort();
    assert_eq!(tags, sorted);
}

#[test]
fn test_tables_start_on_four_byte_boundaries_after_the_directory_and_do_not_overlap() {
    let woff = WOFF::encode(&sample());
    let entries = directory(&woff);
    let mut end = 44 + 20 * entries.len();
    let mut ordered: Vec<&Entry> = entries.iter().collect();
    ordered.sort_by_key(|entry| entry.offset);
    for entry in ordered {
        assert_eq!(entry.offset % 4, 0);
        assert!(entry.offset >= end);
        assert!(entry.stored <= entry.original, "a table is stored compressed only when that is smaller");
        end = entry.offset + entry.stored;
    }
    assert!(end <= woff.len());
}

#[test]
fn test_every_table_decodes_to_the_original() {
    let sfnt = sample();
    let font = Font::new(&sfnt);
    let woff = WOFF::encode(&sfnt);
    for entry in directory(&woff) {
        let tag = Tag::new(&entry.tag);
        let data = table(&woff, &entry);
        assert_eq!(data.len(), entry.original, "{}", tag);
        assert_eq!(Some(data.as_slice()), font.get(tag), "{}", tag);
    }
}

#[test]
fn test_checksums_match_the_sfnt_table_directory() {
    let sfnt = sample();
    let woff = WOFF::encode(&sfnt);
    let count = u16_at(&sfnt, 4) as usize;
    for index in 0..count {
        let at = 12 + 16 * index;
        let tag: [u8; 4] = sfnt[at..at + 4].try_into().expect("four bytes");
        let checksum = u32_at(&sfnt, at + 4);
        let entry = directory(&woff).into_iter().find(|entry| entry.tag == tag).expect("every table is kept");
        assert_eq!(entry.checksum, checksum, "{}", Tag::new(&tag));
    }
}

#[test]
fn test_head_checksum_leaves_out_the_checksum_adjustment() {
    let mut head = vec![0u8; 54];
    head[8..12].copy_from_slice(&0x12345678u32.to_be_bytes());
    assert_eq!(WOFF::table_checksum(Tag::new(b"head"), &head), 0);
    assert_eq!(WOFF::table_checksum(Tag::new(b"name"), &head), 0x12345678);
}

#[test]
fn test_checksum_sums_big_endian_words_padded_with_zeros() {
    assert_eq!(WOFF::checksum(&[]), 0);
    assert_eq!(WOFF::checksum(&[0, 0, 0, 1, 0, 0, 0, 2]), 3);
    assert_eq!(WOFF::checksum(&[1]), 0x01000000);
    assert_eq!(WOFF::checksum(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 2]), 1, "the sum wraps");
}

#[test]
fn test_woff2_starts_with_its_signature_and_flavor() {
    let sfnt = sample();
    let woff2 = WOFF2::encode(&sfnt);
    assert_eq!(&woff2[0..4], b"wOF2");
    assert_eq!(u32_at(&woff2, 4), u32_at(&sfnt, 0));
    assert_eq!(u32_at(&woff2, 8) as usize, woff2.len());
}

#[test]
fn test_tables_are_stored_in_the_order_of_the_input_font() {
    let sfnt = sample();
    let woff = WOFF::encode(&sfnt);

    let count = u16_at(&sfnt, 4) as usize;
    let mut input: Vec<(u32, [u8; 4])> = (0..count)
        .map(|index| {
            let at = 12 + 16 * index;
            (u32_at(&sfnt, at + 8), sfnt[at..at + 4].try_into().expect("four bytes"))
        })
        .collect();
    input.sort();
    let input: Vec<[u8; 4]> = input.into_iter().map(|(_, tag)| tag).collect();

    let mut stored: Vec<(usize, [u8; 4])> = directory(&woff).iter().map(|entry| (entry.offset, entry.tag)).collect();
    stored.sort();
    let stored: Vec<[u8; 4]> = stored.into_iter().map(|(_, tag)| tag).collect();

    let mut by_tag = input.clone();
    by_tag.sort();
    assert_ne!(input, by_tag, "the sample font must store its tables out of tag order for this test to mean anything");
    assert_eq!(stored, input);
}

#[test]
fn test_decoding_gives_back_the_input_font_bit_for_bit() {
    // WOFF 1.0, section 5: decoding MUST give a font bitwise identical to the input. The sfnt
    // header and directory are rebuilt from the input's, the data from the WOFF file.
    let sfnt = sample();
    let woff = WOFF::encode(&sfnt);
    let entries = directory(&woff);
    let count = u16_at(&sfnt, 4) as usize;

    let mut decoded = sfnt[..12 + 16 * count].to_vec();
    let mut blocks: Vec<(usize, Vec<u8>)> = Vec::new();
    for index in 0..count {
        let at = 12 + 16 * index;
        let tag: [u8; 4] = sfnt[at..at + 4].try_into().expect("four bytes");
        let entry = entries.iter().find(|entry| entry.tag == tag).expect("every table is kept");
        assert_eq!(u32_at(&sfnt, at + 4), entry.checksum);
        assert_eq!(u32_at(&sfnt, at + 12) as usize, entry.original);
        blocks.push((u32_at(&sfnt, at + 8) as usize, table(&woff, entry)));
    }
    blocks.sort_by_key(|block| block.0);
    for (offset, data) in blocks {
        assert_eq!(decoded.len(), offset, "tables follow each other, padded to four bytes");
        decoded.extend_from_slice(&data);
        while !decoded.len().is_multiple_of(4) {
            decoded.push(0);
        }
    }
    assert_eq!(decoded, sfnt);
}
