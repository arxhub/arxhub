/// An sRGB color with an 8-bit alpha channel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Color(u32);

impl Color {
    /// Create a color from `0xRRGGBBAA`. An alpha of `0xff` is opaque.
    pub const fn from_rgba32(rgba: u32) -> Self {
        Self(rgba)
    }

    /// Return `0xRRGGBBAA`. An alpha of `0xff` is opaque.
    pub const fn rgba32(self) -> u32 {
        self.0
    }
}

/// Text decoration on a syntax span.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextDecoration {
    LineThrough,
    Underline,
}

/// Text properties on a syntax span. `None` and `false` are unset.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HighlightProperties {
    pub foreground: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub text_decoration: Option<TextDecoration>,
}

impl HighlightProperties {
    pub const EMPTY: Self = Self {
        foreground: None,
        bold: false,
        italic: false,
        text_decoration: None,
    };

    pub const fn color(foreground: Color) -> Self {
        Self {
            foreground: Some(foreground),
            ..Self::EMPTY
        }
    }

    /// Apply the set properties of a higher-precedence style.
    pub fn apply(&mut self, higher: Self) {
        self.foreground = higher.foreground.or(self.foreground);
        self.bold |= higher.bold;
        self.italic |= higher.italic;
        self.text_decoration = higher.text_decoration.or(self.text_decoration);
    }
}
