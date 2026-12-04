use nercone_fonts::spec::format::Format;
use nercone_fonts::spec::style::{Slope, Style, Weight};

#[test]
fn test_formats_are_named_by_their_extension() {
    for format in Format::all() {
        assert_eq!(Format::parse(format.extension()), Some(format));
        assert_eq!(Format::parse(&format.extension().to_uppercase()), Some(format));
    }
    assert_eq!(Format::parse("eot"), None);
}

#[test]
fn test_desktop_and_web_formats_are_grouped_apart() {
    assert_eq!(Format::TTF.group(), "Desktop");
    assert_eq!(Format::OTF.group(), "Desktop");
    assert_eq!(Format::WOFF.group(), "Web");
    assert_eq!(Format::WOFF2.group(), "Web");
}

#[test]
fn test_variable_fonts_are_not_written_as_otf() {
    for slope in Slope::all() {
        let variable = Style { weight: None, slope };
        let fixed = Style { weight: Some(Weight::Bold), slope };
        for format in Format::all() {
            assert!(format.holds(&fixed), "{:?}", format);
            assert_eq!(format.holds(&variable), format != Format::OTF, "{:?}", format);
        }
    }
}

#[test]
fn test_bold_is_the_only_weight_with_the_ribbi_bold_style() {
    for weight in Weight::all() {
        for slope in Slope::all() {
            let style = Style { weight: Some(weight), slope };
            assert_eq!(style.bold(), weight == Weight::Bold, "{:?}", style);
        }
    }
}
