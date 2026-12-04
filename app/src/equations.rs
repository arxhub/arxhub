use latex_rust::{Dim, MathBox, MathFont, MathStyle, PngOptions, layout, parse, render_png};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

// Render three pixels per logical pixel at the editor's 16px body size.
const EM_PIXELS: u32 = 48;

pub(super) fn render(source: &str, display: bool, ink: slint::Color) -> Option<Image> {
    if source.trim().is_empty() || source.len() > 4096 {
        return None;
    }
    let font = MathFont::stix_two_math().ok()?;
    let style = if display {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    let tree = layout(&parse(source).ok()?, &font, style).ok()?;
    // A compact glyph such as “t” sits on the prose baseline, even without a descender.
    let tree = if display {
        tree
    } else {
        MathBox::hpack(vec![
            MathBox::rule(Dim::zero(), font.ascender(), font.descender()),
            tree,
        ])
    };
    let scale = Dim::from_i64(EM_PIXELS.into());
    let width = (&tree.width * &scale).ceil_to_u32().ok()?;
    let height = ((&tree.height + &tree.depth) * scale).ceil_to_u32().ok()?;
    // Imported TeX can request arbitrarily large rules and spacing.
    if width == 0 || height == 0 || width > 8192 || height > 4096 || width * height > 2_000_000 {
        return None;
    }
    let options = PngOptions {
        dpi: Dim::from_i64(288),
        color: latex_rust::Color::rgb(ink.red(), ink.green(), ink.blue()),
        ..Default::default()
    };
    let bytes = render_png(&tree, &font, &options).ok()?;
    let pixels = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    Some(Image::from_rgba8(
        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            pixels.as_raw(),
            pixels.width(),
            pixels.height(),
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typesets_fraction_and_preserves_a_source_fallback_for_bad_input() {
        let render =
            |source, display| render(source, display, slint::Color::from_rgb_u8(40, 40, 40));
        let single = render("x", false).unwrap();
        let frac = render(r"v=\frac{s}{t}", true).unwrap();
        assert!(frac.size().height > single.size().height);
        assert!(frac.size().width > single.size().width);
        let colored = render(r"a^2 + b^2 = \color{red}c^2", false)
            .unwrap()
            .to_rgba8()
            .unwrap();
        assert!(
            colored
                .as_slice()
                .iter()
                .any(|pixel| pixel.a > 128 && pixel.r > 240 && pixel.g < 16)
        );
        assert!(
            colored
                .as_slice()
                .iter()
                .any(|pixel| pixel.a > 128 && pixel.r == pixel.g)
        );
        assert!(render(r"\frac{", true).is_none());
        assert!(render(&"x".repeat(4097), true).is_none());
    }
}
