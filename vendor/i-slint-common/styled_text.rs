// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0

#[derive(Clone, Debug, PartialEq)]
/// Styles that can be applied to text spans
#[allow(missing_docs, dead_code)]
pub enum Style {
    Emphasis,
    Strong,
    Strikethrough,
    Code,
    Link,
    Underline,
    // ARGB encoded
    Color(u32),
}

#[derive(Clone, Debug, PartialEq)]
/// A style and a text span
pub struct FormattedSpan {
    /// Span of text to style
    pub range: core::ops::Range<usize>,
    /// The style to apply
    pub style: Style,
}

/// A section of styled text, split up by a linebreak
#[derive(Clone, Debug, PartialEq)]
pub struct StyledTextParagraph {
    /// The raw paragraph text
    pub text: alloc::string::String,
    /// Formatting styles and spans
    pub formatting: alloc::vec::Vec<FormattedSpan>,
    /// Locations of clickable links within the paragraph
    pub links: alloc::vec::Vec<(core::ops::Range<usize>, alloc::string::String)>,
}

/// Slint's compiler and runtime share this diagnostic for the disabled builtin.
#[cfg(feature = "markdown")]
#[derive(Debug)]
pub struct StyledTextParseError;

#[cfg(feature = "markdown")]
impl StyledTextParseError {
    pub fn range(&self) -> Option<core::ops::Range<usize>> {
        None
    }
}

#[cfg(feature = "markdown")]
impl core::fmt::Display for StyledTextParseError {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        out.write_str("@markdown is disabled in this build of Slint")
    }
}

#[cfg(feature = "markdown")]
pub fn invalid_color_value(_: &StyledTextParseError) -> Option<&str> {
    None
}

#[cfg(feature = "markdown")]
pub fn paragraph_from_plain_text(text: alloc::string::String) -> StyledTextParagraph {
    StyledTextParagraph {
        text,
        formatting: Default::default(),
        links: Default::default(),
    }
}

#[cfg(feature = "markdown")]
/// This is the character for private use that is used to make interpolation possible in markdown.
pub const MARKDOWN_INTERPOLATION_PLACEHOLDER: char = '\u{e541}';

#[cfg(feature = "markdown")]
pub fn parse_interpolated<S: AsRef<[StyledTextParagraph]>>(
    _: &str,
    _: &[S],
) -> (
    alloc::vec::Vec<StyledTextParagraph>,
    alloc::vec::Vec<StyledTextParseError>,
) {
    (alloc::vec![], alloc::vec![StyledTextParseError])
}
