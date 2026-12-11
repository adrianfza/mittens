//! Which fonts are used.

settings! {
    /// The fonts. How they are laid out (line height, spacing) is in
    /// `TypographySettings`.
    FontSettings {
        /// The main font. It must be monospaced.
        family: String, "font_family", "Cascadia Mono".to_string();
        /// Fonts tried, in order, for characters the main font doesn't have.
        fallback: Vec<String>, "fallback_fonts", Vec::new();
        /// Size in points.
        size: f32, "font_size", 12.0;
    }
}

impl FontSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !(4.0..=96.0).contains(&self.size) {
            return Err(format!("font_size {} is out of range (4 to 96)", self.size));
        }
        Ok(())
    }
}
