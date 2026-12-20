//! How text is laid out in the grid.

settings! {
    TypographySettings {
        line_height: f32, "line_height", 1.0;
        letter_spacing: f32, "letter_spacing", 0.0;
    }
}

impl TypographySettings {
    pub fn validate(&self) -> Result<(), String> {
        if !(0.8..=2.5).contains(&self.line_height) {
            return Err(format!(
                "line_height {} is out of range (0.8 to 2.5)",
                self.line_height
            ));
        }
        if !(-4.0..=20.0).contains(&self.letter_spacing) {
            return Err(format!(
                "letter_spacing {} is out of range (-4 to 20 pixels)",
                self.letter_spacing
            ));
        }
        Ok(())
    }
}
