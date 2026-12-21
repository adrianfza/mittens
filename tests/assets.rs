//! The icon files: what `build.rs`, the installer, the README and the GitHub repository page expect.

use std::path::PathBuf;

fn asset(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join("icon")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("can't read {}: {e}", path.display()))
}

fn png_size(bytes: &[u8]) -> (u32, u32) {
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "not a PNG");
    assert_eq!(&bytes[12..16], b"IHDR");
    let at = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    (at(16), at(20))
}

#[test]
fn the_readme_logo_is_a_256_pixel_png() {
    assert_eq!(png_size(&asset("mittens.png")), (256, 256));
}

#[test]
fn the_social_preview_has_the_size_github_asks_for() {
    let bytes = asset("social-preview.png");
    assert_eq!(png_size(&bytes), (1280, 640));
    assert!(
        bytes.len() < 1_000_000,
        "GitHub takes images under 1 MB, this is {} bytes",
        bytes.len()
    );
}

#[test]
fn the_icon_files_stay_small() {
    for (name, limit) in [
        ("mittens.ico", 256 * 1024),
        ("mittens.png", 128 * 1024),
        ("social-preview.png", 512 * 1024),
    ] {
        let size = asset(name).len();
        assert!(
            size <= limit,
            "{name} is {size} bytes (limit {limit}): keep the 4096 pixel original out of the repository"
        );
    }
}

#[test]
fn the_readme_shows_the_logo() {
    let readme =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("README.md"))
            .unwrap();
    assert!(readme.contains("src=\"assets/icon/mittens.png\""));
}
