//! Which fonts are used.

settings! {
    FontSettings {
        family: String, "font_family", "Cascadia Mono".to_string();
        fallback: Vec<String>, "fallback_fonts", Vec::new();
        size: f32, "font_size", 12.0;
        color_emoji: bool, "color_emoji", true;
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
