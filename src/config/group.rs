//! The `settings!` macro: one place that says what a group of settings holds.
//!
//! kitty keeps its options in groups (fonts, cursor, mouse, window, ...) in
//! `kitty/options/definition.py`. This is the same idea: every group is a
//! struct with its own defaults and its own list of `config.toml` keys, and
//! `Config` is just the groups side by side.

/// Declares a group of settings.
///
/// ```ignore
/// settings! {
///     /// Which font to use.
///     FontSettings {
///         /// Name of the font family.
///         family: String, "font_family", "Cascadia Mono".to_string();
///     }
/// }
/// ```
///
/// Each line is `field: Type, "key in config.toml", default value;`. The macro
/// writes the struct, its `Default` and `KEYS`, the keys the group owns.
macro_rules! settings {
    (
        $(#[$meta:meta])*
        $name:ident {
            $(
                $(#[$fmeta:meta])*
                $field:ident : $ty:ty, $key:literal, $default:expr;
            )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, serde::Deserialize)]
        #[serde(default)]
        pub struct $name {
            $(
                $(#[$fmeta])*
                #[serde(rename = $key)]
                pub $field: $ty,
            )*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $( $field: $default ),* }
            }
        }

        impl $name {
            /// The keys of `config.toml` that belong to this group.
            pub const KEYS: &'static [&'static str] = &[ $( $key ),* ];
        }
    };
}
