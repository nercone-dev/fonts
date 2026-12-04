use rayon::prelude::*;
use write_fonts::types::Tag;

use crate::sfnt::font::Font;

/// WOFF 1.0 (W3C Recommendation, 13 December 2012): every table compressed with zlib (by
/// Zopfli, which writes smaller zlib streams), or stored as it is when that is not smaller.
pub struct WOFF;

impl WOFF {
    pub const HEADER: u32 = 44;
    pub const ENTRY: u32 = 20;

    /// The checksum of a table, as the sfnt table directory records it. For head, OpenType
    /// computes it with checksumAdjustment (bytes 8 to 11) taken as zero.
    pub fn table_checksum(tag: Tag, data: &[u8]) -> u32 {
        if tag != Tag::new(b"head") || data.len() < 12 {
            return WOFF::checksum(data);
        }
        let mut copy = data.to_vec();
        copy[8..12].fill(0);
        WOFF::checksum(&copy)
    }

    pub fn checksum(data: &[u8]) -> u32 {
        let mut total: u32 = 0;
        for chunk in data.chunks(4) {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            total = total.wrapping_add(u32::from_be_bytes(word));
        }
        total
    }

    pub fn compress(table: &[u8]) -> Vec<u8> {
        let mut compressed = Vec::new();
        zopfli::compress(zopfli::Options::default(), zopfli::Format::Zlib, table, &mut compressed).expect("compressing into memory cannot fail");
        if compressed.len() < table.len() {
            compressed
        } else {
            table.to_vec()
        }
    }

    /// The tags of a font's tables in the order their data is stored, which is not the order
    /// of the table directory (that is sorted by tag).
    pub fn order(data: &[u8]) -> Vec<Tag> {
        let reference = read_fonts::FontRef::new(data).expect("failed to parse font");
        let mut records: Vec<(u32, Tag)> = reference.table_directory().table_records().iter().map(|record| (record.offset(), record.tag())).collect();
        records.sort();
        records.into_iter().map(|(_, tag)| tag).collect()
    }

    pub fn encode(data: &[u8]) -> Vec<u8> {
        let font = Font::new(data);
        let count = font.tables.len() as u16;
        let start = WOFF::HEADER + WOFF::ENTRY * count as u32;

        // WOFF 1.0, section 6: the tables are stored in the order of the input font, so that
        // decoding gives back the same font, checksum adjustment included.
        let tables: Vec<(Tag, &Vec<u8>)> = WOFF::order(data).into_iter().filter_map(|tag| font.tables.get(&tag).map(|table| (tag, table))).collect();
        let compressed: Vec<Vec<u8>> = tables.par_iter().map(|(_, table)| WOFF::compress(table)).collect();

        let mut directory = Vec::new();
        let mut body = Vec::new();
        let mut sfnt_size = 12u32 + 16 * count as u32;

        for ((tag, table), stored) in tables.iter().zip(compressed) {
            directory.push((*tag, start + body.len() as u32, stored.len() as u32, table.len() as u32, WOFF::table_checksum(*tag, table)));
            body.extend_from_slice(&stored);
            while body.len() % 4 != 0 {
                body.push(0);
            }
            sfnt_size += (table.len() as u32 + 3) & !3;
        }

        let mut output = Vec::with_capacity(start as usize + body.len());
        output.extend_from_slice(b"wOFF");
        output.extend_from_slice(&0x00010000u32.to_be_bytes());
        output.extend_from_slice(&(start + body.len() as u32).to_be_bytes());
        output.extend_from_slice(&count.to_be_bytes());
        output.extend_from_slice(&0u16.to_be_bytes());
        output.extend_from_slice(&sfnt_size.to_be_bytes());
        // majorVersion, minorVersion, metaOffset, metaLength, metaOrigLength, privOffset, privLength
        output.extend_from_slice(&0u16.to_be_bytes());
        output.extend_from_slice(&0u16.to_be_bytes());
        output.extend_from_slice(&[0u8; 20]);

        // The directory, unlike the data, is sorted by tag (section 5).
        directory.sort_by_key(|entry| entry.0);
        for (tag, offset, stored, original, checksum) in &directory {
            output.extend_from_slice(&tag.to_be_bytes());
            output.extend_from_slice(&offset.to_be_bytes());
            output.extend_from_slice(&stored.to_be_bytes());
            output.extend_from_slice(&original.to_be_bytes());
            output.extend_from_slice(&checksum.to_be_bytes());
        }
        output.extend_from_slice(&body);
        output
    }
}

/// WOFF 2.0, with the glyf and loca transform, through Google's encoder.
pub struct WOFF2;

impl WOFF2 {
    pub fn encode(data: &[u8]) -> Vec<u8> {
        ttf2woff2::encode(data, ttf2woff2::BrotliQuality::from(11u8)).expect("failed to compress woff2")
    }
}
