use crate::spec::style::Style;

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Format {
    TTF,
    OTF,
    WOFF,
    WOFF2,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::TTF   => "ttf",
            Format::OTF   => "otf",
            Format::WOFF  => "woff",
            Format::WOFF2 => "woff2",
        }
    }

    pub fn directory(self) -> &'static str {
        match self {
            Format::TTF   => "TTF",
            Format::OTF   => "OTF",
            Format::WOFF  => "WOFF",
            Format::WOFF2 => "WOFF2",
        }
    }

    pub fn group(self) -> &'static str {
        match self {
            Format::TTF | Format::OTF => "Desktop",
            Format::WOFF | Format::WOFF2 => "Web",
        }
    }

    /// Whether a style is written in this format. OTF means CFF outlines, which this crate
    /// writes for static fonts only: a variable OTF would need CFF2, and a copy of the
    /// TrueType font under an .otf name would only install the same font twice.
    pub fn holds(self, style: &Style) -> bool {
        self != Format::OTF || !style.variable()
    }

    pub fn all() -> [Format; 4] {
        [Format::TTF, Format::OTF, Format::WOFF, Format::WOFF2]
    }

    pub fn parse(name: &str) -> Option<Format> {
        Format::all().into_iter().find(|format| format.extension() == name.to_lowercase())
    }
}
