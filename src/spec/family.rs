use std::path::PathBuf;

use crate::error::{Error, Result};
use crate::sfnt::ranges::CJKCodepage;
use crate::spec::source::Source;
use crate::spec::style::{Slope, Style, Weight};

/// The license every font of a family is released under; `path` is the license text that goes
/// into each archive.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct License {
    pub name: String,
    pub url: String,
    pub path: PathBuf,
}

impl License {
    pub fn filename(&self) -> String {
        self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "LICENSE".to_string())
    }
}

/// Who makes the fonts: `id` is the four-character OS/2 vendor ID, `name` the manufacturer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Vendor {
    pub id: String,
    pub name: String,
    pub url: Option<String>,
}

/// A font version: `MAJOR.MINOR`, or `MAJOR.MINOR.PATCH` as in a release tag.
///
/// The font revision (`head.fontRevision`) is `MAJOR.MINOR` read as a decimal number, as every
/// font tool reads it; the patch only appears in the version strings.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Version {
    pub major: u16,
    pub minor: String,
    pub patch: Option<u16>,
}

impl Version {
    pub fn parse(text: &str) -> Result<Version> {
        let invalid = || Error::new(format!("version {:?} is not MAJOR.MINOR or MAJOR.MINOR.PATCH", text));
        let parts: Vec<&str> = text.trim_start_matches('v').split('.').collect();
        if !(2..=3).contains(&parts.len()) || parts.iter().any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit())) {
            return Err(invalid());
        }
        let major: u16 = parts[0].parse().map_err(|_| invalid())?;
        let patch = match parts.get(2) {
            None => None,
            Some(part) => Some(part.parse().map_err(|_| invalid())?),
        };
        // head.fontRevision is a 16.16 fixed-point number.
        if major > i16::MAX as u16 {
            return Err(invalid());
        }
        Ok(Version { major, minor: parts[1].to_string(), patch })
    }

    pub fn revision(&self) -> f64 {
        format!("{}.{}", self.major, self.minor).parse().expect("digits form a number")
    }

    pub fn text(&self) -> String {
        match self.patch {
            None => format!("{}.{}", self.major, self.minor),
            Some(patch) => format!("{}.{}.{}", self.major, self.minor, patch),
        }
    }
}

/// One source typeface: its files, and optionally which OpenType features to keep from it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Typeface {
    pub name: String,
    pub sources: Vec<Source>,
    /// Feature tags to keep; `None` keeps what the role of the typeface in a family asks for
    /// (see `compose::component::Features`).
    pub features: Option<Vec<String>>,
}

impl Typeface {
    pub fn variable(&self) -> bool {
        self.sources.iter().all(|source| source.variable())
    }

    /// The file for a slope and weight: the variable font of the slope if there is one,
    /// otherwise the static file of the nearest weight. A typeface without the slope lends
    /// its upright files.
    pub fn source(&self, slope: Slope, weight: Weight) -> &Source {
        let mut candidates: Vec<&Source> = self.sources.iter().filter(|source| source.slope == slope).collect();
        if candidates.is_empty() {
            candidates = self.sources.iter().filter(|source| source.slope == Slope::Upright).collect();
        }

        if let Some(variable) = candidates.iter().find(|source| source.variable()) {
            return variable;
        }

        candidates
            .into_iter()
            .min_by_key(|source| (source.weight.expect("a static source has a weight").value() as i32 - weight.value() as i32).abs())
            .expect("a typeface has an upright source")
    }
}

/// A composite family: `base` provides the Latin letters and the metrics, `fallbacks` fill in
/// what the base lacks in their order, and `symbols` adds icons into the private use areas.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Family {
    pub name: String,
    pub filename: String,
    pub version: Version,
    pub vendor: Vendor,
    pub license: License,
    pub description: Option<String>,

    pub base: Typeface,
    pub fallbacks: Vec<Typeface>,
    pub symbols: Option<Typeface>,

    /// Every glyph is made a whole number of cells as wide as the base font's advance.
    pub monospace: bool,
    /// PANOSE serif style: cove (serif) instead of normal sans.
    pub serif: bool,
    /// The one East Asian code page the family claims; `None` claims every one its characters
    /// cover.
    pub codepage: Option<CJKCodepage>,
    /// The weights written as static fonts beside the variable one.
    pub weights: Vec<Weight>,
}

impl Family {
    pub fn typefaces(&self) -> Vec<&Typeface> {
        let mut typefaces = vec![&self.base];
        typefaces.extend(self.fallbacks.iter());
        typefaces.extend(self.symbols.iter());
        typefaces
    }

    pub fn sources(&self) -> Vec<&Source> {
        self.typefaces().into_iter().flat_map(|typeface| typeface.sources.iter()).collect()
    }

    pub fn styles(&self) -> Vec<Style> {
        let mut styles = Vec::new();
        for slope in Slope::all() {
            styles.push(Style { weight: None, slope });
            for weight in &self.weights {
                styles.push(Style { weight: Some(*weight), slope });
            }
        }
        styles
    }

    /// The names of the source typefaces; typefaces that differ only in their last word are
    /// written once ("Noto Sans JP/SC/TC/KR").
    pub fn credits(&self) -> Vec<String> {
        let mut names = vec![self.base.name.clone()];

        if self.fallbacks.len() > 1 {
            let mut prefix = self.fallbacks[0].name.clone();
            for typeface in &self.fallbacks[1..] {
                prefix = prefix.chars().zip(typeface.name.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a).collect();
            }
            prefix = match prefix.rfind(' ') {
                None => String::new(),
                Some(index) => prefix[..index + 1].to_string(),
            };
            let suffixes: Vec<&str> = self.fallbacks.iter().map(|typeface| &typeface.name[prefix.len()..]).collect();
            names.push(format!("{}{}", prefix, suffixes.join("/")));
        } else {
            names.extend(self.fallbacks.iter().map(|typeface| typeface.name.clone()));
        }

        if let Some(symbols) = &self.symbols {
            names.push(symbols.name.clone());
        }

        names
    }

    pub fn description(&self) -> String {
        if let Some(description) = &self.description {
            return description.clone();
        }
        let credits = self.credits();
        let joined = match credits.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {}", rest.join(", "), last),
            _ => credits.join(""),
        };
        format!("{} is a composite font created by {}, combining {}.", self.name, self.vendor.name, joined)
    }
}
