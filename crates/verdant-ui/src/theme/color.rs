//! Straight 8-bit RGBA colour used by the scene and the theme.

/// Straight 8-bit RGBA colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rgba {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel.
    pub a: u8,
}

impl Rgba {
    /// Builds an opaque colour from a `0xRRGGBB` literal.
    pub const fn rgb(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
            a: 0xFF,
        }
    }

    /// Returns the same colour with a different alpha.
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Whether the colour is fully transparent.
    pub const fn is_transparent(self) -> bool {
        self.a == 0
    }
}

impl From<Rgba> for iced::Color {
    fn from(color: Rgba) -> Self {
        Self::from_rgba8(color.r, color.g, color.b, f32::from(color.a) / 255.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_unpacks_hex() {
        let color = Rgba::rgb(0x3F5240);
        assert_eq!(
            (color.r, color.g, color.b, color.a),
            (0x3F, 0x52, 0x40, 0xFF)
        );
    }

    #[test]
    fn alpha_replaces_only_alpha() {
        let color = Rgba::rgb(0xE8C98A).with_alpha(40);
        assert_eq!((color.r, color.g, color.b, color.a), (0xE8, 0xC9, 0x8A, 40));
    }
}
