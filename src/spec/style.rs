#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Weight {
    Thin       = 100,
    ExtraLight = 200,
    Light      = 300,
    Regular    = 400,
    Medium     = 500,
    SemiBold   = 600,
    Bold       = 700,
    ExtraBold  = 800,
    Black      = 900,
}

impl Weight {
    pub fn value(self) -> u16 {
        self as u16
    }

    pub fn name(self) -> &'static str {
        match self {
            Weight::Thin       => "Thin",
            Weight::ExtraLight => "ExtraLight",
            Weight::Light      => "Light",
            Weight::Regular    => "Regular",
            Weight::Medium     => "Medium",
            Weight::SemiBold   => "SemiBold",
            Weight::Bold       => "Bold",
            Weight::ExtraBold  => "ExtraBold",
            Weight::Black      => "Black",
        }
    }

    pub fn all() -> [Weight; 9] {
        [Weight::Thin, Weight::ExtraLight, Weight::Light, Weight::Regular, Weight::Medium,
         Weight::SemiBold, Weight::Bold, Weight::ExtraBold, Weight::Black]
    }

    /// Accepts the name ("SemiBold", case and spaces ignored) or the value ("600").
    pub fn parse(text: &str) -> Option<Weight> {
        let wanted = text.replace([' ', '-', '_'], "").to_lowercase();
        Weight::all().into_iter().find(|weight| weight.name().to_lowercase() == wanted || weight.value().to_string() == wanted)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Slope {
    Upright,
    Italic,
}

impl Slope {
    pub fn italic(self) -> bool {
        self == Slope::Italic
    }

    pub fn suffix(self) -> &'static str {
        if self.italic() { "Italic" } else { "" }
    }

    pub fn all() -> [Slope; 2] {
        [Slope::Upright, Slope::Italic]
    }

    pub fn parse(text: &str) -> Option<Slope> {
        match text.to_lowercase().as_str() {
            "upright" => Some(Slope::Upright),
            "italic"  => Some(Slope::Italic),
            _         => None,
        }
    }
}

/// One font file of a family: the variable font when `weight` is `None`, otherwise a static instance.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Style {
    pub weight: Option<Weight>,
    pub slope: Slope,
}

impl Style {
    pub fn variable(self) -> bool {
        self.weight.is_none()
    }

    pub fn name(self) -> String {
        let weight = match self.weight {
            None => "Variable",
            Some(weight) => weight.name(),
        };
        format!("{}{}", weight, self.slope.suffix())
    }

    pub fn label(self) -> String {
        let weight = self.weight.unwrap_or(Weight::Regular);
        match (weight, self.italic()) {
            (Weight::Regular, true) => "Italic".to_string(),
            (weight, true) => format!("{} Italic", weight.name()),
            (weight, false) => weight.name().to_string(),
        }
    }

    pub fn ribbi(self) -> String {
        match (self.bold(), self.italic()) {
            (false, false) => "Regular".to_string(),
            (false, true) => "Italic".to_string(),
            (true, false) => "Bold".to_string(),
            (true, true) => "Bold Italic".to_string(),
        }
    }

    pub fn distinction(self) -> Option<&'static str> {
        match self.weight {
            None | Some(Weight::Regular) | Some(Weight::Bold) => None,
            Some(weight) => Some(weight.name()),
        }
    }

    pub fn italic(self) -> bool {
        self.slope.italic()
    }

    pub fn value(self) -> f64 {
        self.weight.unwrap_or(Weight::Regular).value() as f64
    }

    /// Whether the style is the Bold of a RIBBI family (name ID 2, fsSelection, macStyle).
    /// Every other weight (SemiBold, ExtraBold, ...) is the Regular of a family of its own,
    /// named after the weight, as distinction() gives.
    pub fn bold(self) -> bool {
        self.weight == Some(Weight::Bold)
    }
}
