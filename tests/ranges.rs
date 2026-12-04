//! OS/2 ulUnicodeRange and ulCodePageRange, OpenType 1.9.1, "OS/2 — OS/2 and Windows
//! Metrics Table".

use std::collections::BTreeSet;

use nercone_fonts::sfnt::ranges::{unicode_ranges, CJKCodepage, Codepages, Private};

fn bit(words: &[u32], bit: u32) -> bool {
    words[(bit / 32) as usize] & (1 << (bit % 32)) != 0
}

#[test]
fn test_east_asian_code_pages_take_the_bits_opentype_assigns() {
    assert_eq!(CJKCodepage::Japanese.bit(), 17);
    assert_eq!(CJKCodepage::SimplifiedChinese.bit(), 18);
    assert_eq!(CJKCodepage::Korean.bit(), 19);
    assert_eq!(CJKCodepage::TraditionalChinese.bit(), 20);
    assert_eq!(Codepages::johab, 21);
}

#[test]
fn test_code_pages_are_named_as_project_files_write_them() {
    for codepage in CJKCodepage::all() {
        assert_eq!(CJKCodepage::parse(codepage.name()), Some(codepage));
    }
    assert_eq!(CJKCodepage::parse("chinese"), None);
}

#[test]
fn test_restricting_keeps_only_the_primary_east_asian_code_page() {
    let all = [0xFFFF_FFFF, 0xFFFF_FFFF];
    for primary in CJKCodepage::all() {
        let restricted = Codepages::restrict(all, Some(primary));
        for cjk in Codepages::cjk {
            assert_eq!(bit(&restricted, cjk), cjk == primary.bit(), "{:?} bit {}", primary, cjk);
        }
        for other in (0..64).filter(|other| !Codepages::cjk.contains(other)) {
            assert!(bit(&restricted, other), "{:?} keeps bit {}", primary, other);
        }
    }
    assert_eq!(Codepages::restrict(all, None), all);
}

#[test]
fn test_restricting_never_claims_a_code_page_the_font_lacks() {
    let restricted = Codepages::restrict([0, 0], Some(CJKCodepage::Japanese));
    assert_eq!(restricted, [0, 0]);
}

#[test]
fn test_unicode_ranges_set_the_bits_of_the_blocks_present() {
    let codes: BTreeSet<u32> = [0x41, 0x3042, 0x30A2, 0x4E00, 0x20000].into_iter().collect();
    let words = unicode_ranges(&codes);
    assert!(bit(&words, 0), "Basic Latin");
    assert!(bit(&words, 49), "Hiragana");
    assert!(bit(&words, 50), "Katakana");
    assert!(bit(&words, 59), "CJK Unified Ideographs");
    assert!(bit(&words, 57), "Non-Plane 0");
    assert!(!bit(&words, 56), "Hangul Syllables");
}

#[test]
fn test_private_use_areas_are_the_three_unicode_defines() {
    for code in [0xE000, 0xF8FF, 0xF0000, 0xFFFFD, 0x100000, 0x10FFFD] {
        assert!(Private::holds(code), "U+{:04X}", code);
    }
    for code in [0xDFFF, 0xF900, 0xEFFFF, 0xFFFFE, 0x10FFFE] {
        assert!(!Private::holds(code), "U+{:04X}", code);
    }
}
