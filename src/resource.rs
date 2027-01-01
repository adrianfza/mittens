//! The program icon and manifest as Windows resources: reads an `.ico` file and writes the COFF
//! object that `build.rs` hands to the linker. Plain `std`, so the build script and the tests share
//! it.

/// The id of the icon group; Explorer shows the lowest id as the program's icon.
pub const ICON_ID: u16 = 1;

/// Asks for the current look of buttons and lists (in the Settings window) and says mittens was
/// made for Windows 10 and newer.
pub const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>
"#;

const LANGUAGE_EN_US: u32 = 0x0409;
const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_MANIFEST: u32 = 24;
/// The id Windows reads a program's own manifest from.
const PROGRAM_MANIFEST_ID: u32 = 1;
const MAX_IMAGES: usize = 255;
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
const BITMAP_INFO_HEADER_SIZE: u32 = 40;
const BLOB_ALIGNMENT: usize = 8;

const DIRECTORY_HEADER: usize = 16;
const DIRECTORY_ENTRY: usize = 8;
const DATA_ENTRY: usize = 16;
const SUBDIRECTORY_FLAG: u32 = 0x8000_0000;

const SECTION_FLAGS: u32 = 0x4000_0040;
const SYMBOL_STATIC: u8 = 3;
const SYMBOL_ABSOLUTE: i16 = -1;
const FEAT_00_VALUE: u32 = 0x11;
const FILE_32BIT_MACHINE: u16 = 0x0100;

/// One picture inside an `.ico` file, as the directory describes it. A width or height of 0
/// means 256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u8,
    pub height: u8,
    pub colors: u8,
    pub planes: u16,
    pub bits: u16,
    pub data: Vec<u8>,
}

/// The processors a resource object can be made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86,
    X64,
    Arm64,
}

impl Arch {
    /// The architecture named by Cargo's `CARGO_CFG_TARGET_ARCH`, if the linker can take one.
    pub fn from_cargo(name: &str) -> Option<Arch> {
        match name {
            "x86" => Some(Arch::X86),
            "x86_64" => Some(Arch::X64),
            "aarch64" => Some(Arch::Arm64),
            _ => None,
        }
    }

    fn machine(self) -> u16 {
        match self {
            Arch::X86 => 0x014c,
            Arch::X64 => 0x8664,
            Arch::Arm64 => 0xaa64,
        }
    }

    fn relocation(self) -> u16 {
        match self {
            Arch::X86 => 7,
            Arch::X64 => 3,
            Arch::Arm64 => 2,
        }
    }
}

/// Reads the pictures out of an `.ico` file, refusing anything Windows would not accept.
pub fn parse_ico(bytes: &[u8]) -> Result<Vec<Image>, String> {
    let header = bytes.get(..6).ok_or("the icon file is too short")?;
    if u16_at(header, 0) != 0 || u16_at(header, 2) != 1 {
        return Err("this is not an .ico file (the header is wrong)".into());
    }
    let count = usize::from(u16_at(header, 4));
    if count == 0 || count > MAX_IMAGES {
        return Err(format!(
            "the icon holds {count} pictures; it needs 1 to {MAX_IMAGES}"
        ));
    }
    let directory_end = 6 + 16 * count;
    if bytes.len() < directory_end {
        return Err("the icon's picture list is cut off".into());
    }
    let mut images = Vec::with_capacity(count);
    for n in 0..count {
        let entry = &bytes[6 + 16 * n..22 + 16 * n];
        let size = u32_at(entry, 8) as usize;
        let offset = u32_at(entry, 12) as usize;
        let end = offset.checked_add(size);
        if size == 0 || offset < directory_end || end.is_none_or(|end| end > bytes.len()) {
            return Err(format!("picture {} points outside the file", n + 1));
        }
        let data = &bytes[offset..offset + size];
        if !data.starts_with(&PNG_MAGIC) && u32_at_or_zero(data, 0) != BITMAP_INFO_HEADER_SIZE {
            return Err(format!("picture {} is neither a PNG nor a bitmap", n + 1));
        }
        images.push(Image {
            width: entry[0],
            height: entry[1],
            colors: entry[2],
            planes: u16_at(entry, 4),
            bits: u16_at(entry, 6),
            data: data.to_vec(),
        });
    }
    Ok(images)
}

/// The object file (`.obj` or `.o`) whose `.rsrc` sections hold the icon group `ICON_ID`, its
/// pictures and [`MANIFEST`].
pub fn coff_object(arch: Arch, images: &[Image]) -> Vec<u8> {
    assert!(
        (1..=MAX_IMAGES).contains(&images.len()),
        "an icon needs 1 to {MAX_IMAGES} pictures"
    );
    let tree = Tree::new(images);
    let blobs = Blobs::new(images);
    let directory = tree.bytes(&blobs);

    let section_headers = 2 * 40;
    let directory_at = 20 + section_headers;
    let relocations_at = directory_at + directory.len();
    let blobs_at = (relocations_at + 10 * blobs.offsets.len()).next_multiple_of(BLOB_ALIGNMENT);
    let symbols_at = blobs_at + blobs.bytes.len();

    let mut out = Vec::new();
    out.extend(arch.machine().to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend((symbols_at as u32).to_le_bytes());
    out.extend((5 + blobs.offsets.len() as u32).to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(FILE_32BIT_MACHINE.to_le_bytes());

    section_header(
        &mut out,
        b".rsrc$01",
        directory.len(),
        directory_at,
        Some((relocations_at, blobs.offsets.len())),
    );
    section_header(&mut out, b".rsrc$02", blobs.bytes.len(), blobs_at, None);

    out.extend(&directory);
    for (n, offset) in tree.entry_offsets().enumerate() {
        out.extend((offset as u32).to_le_bytes());
        out.extend((5 + n as u32).to_le_bytes());
        out.extend(arch.relocation().to_le_bytes());
    }
    out.resize(blobs_at, 0);
    out.extend(&blobs.bytes);

    symbol(&mut out, b"@feat.00", FEAT_00_VALUE, SYMBOL_ABSOLUTE, 0);
    section_symbol(
        &mut out,
        b".rsrc$01",
        1,
        directory.len(),
        blobs.offsets.len(),
    );
    section_symbol(&mut out, b".rsrc$02", 2, blobs.bytes.len(), 0);
    for (n, offset) in blobs.offsets.iter().enumerate() {
        symbol(
            &mut out,
            format!("$R{n:06}").as_bytes(),
            *offset as u32,
            2,
            0,
        );
    }
    out.extend(4u32.to_le_bytes());
    out
}

struct Blobs {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
    sizes: Vec<usize>,
}

impl Blobs {
    fn new(images: &[Image]) -> Blobs {
        let mut blobs = Blobs {
            bytes: Vec::new(),
            offsets: Vec::new(),
            sizes: Vec::new(),
        };
        for image in images {
            blobs.push(&image.data);
        }
        blobs.push(&group_directory(images));
        blobs.push(MANIFEST.as_bytes());
        blobs
    }

    fn push(&mut self, data: &[u8]) {
        self.offsets.push(self.bytes.len());
        self.sizes.push(data.len());
        self.bytes.extend(data);
        let padded = self.bytes.len().next_multiple_of(BLOB_ALIGNMENT);
        self.bytes.resize(padded, 0);
    }
}

fn group_directory(images: &[Image]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + 14 * images.len());
    out.extend(0u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend((images.len() as u16).to_le_bytes());
    for (n, image) in images.iter().enumerate() {
        out.extend([image.width, image.height, image.colors, 0]);
        out.extend(image.planes.max(1).to_le_bytes());
        out.extend(image.bits.to_le_bytes());
        out.extend((image.data.len() as u32).to_le_bytes());
        out.extend((n as u16 + 1).to_le_bytes());
    }
    out
}

/// The three levels of the resource directory (type, then name, then language) and the data
/// entries under them, laid out the way `cvtres` lays them out.
struct Tree {
    pictures: usize,
}

impl Tree {
    fn new(images: &[Image]) -> Tree {
        Tree {
            pictures: images.len(),
        }
    }

    fn root_size() -> usize {
        DIRECTORY_HEADER + 3 * DIRECTORY_ENTRY
    }

    /// Every picture, the icon group and the manifest.
    fn resources(&self) -> usize {
        self.pictures + 2
    }

    fn picture_types_at(&self) -> usize {
        Self::root_size()
    }

    fn group_type_at(&self) -> usize {
        self.picture_types_at() + DIRECTORY_HEADER + self.pictures * DIRECTORY_ENTRY
    }

    fn manifest_type_at(&self) -> usize {
        self.group_type_at() + DIRECTORY_HEADER + DIRECTORY_ENTRY
    }

    fn names_at(&self) -> usize {
        self.manifest_type_at() + DIRECTORY_HEADER + DIRECTORY_ENTRY
    }

    fn name_size() -> usize {
        DIRECTORY_HEADER + DIRECTORY_ENTRY
    }

    fn data_entries_at(&self) -> usize {
        self.names_at() + self.resources() * Self::name_size()
    }

    fn entry_offsets(&self) -> impl Iterator<Item = usize> + use<> {
        let first = self.data_entries_at();
        (0..self.resources()).map(move |n| first + n * DATA_ENTRY)
    }

    fn bytes(&self, blobs: &Blobs) -> Vec<u8> {
        let mut out = Vec::new();
        directory(&mut out, 3);
        entry(
            &mut out,
            RT_ICON,
            SUBDIRECTORY_FLAG | self.picture_types_at() as u32,
        );
        entry(
            &mut out,
            RT_GROUP_ICON,
            SUBDIRECTORY_FLAG | self.group_type_at() as u32,
        );
        entry(
            &mut out,
            RT_MANIFEST,
            SUBDIRECTORY_FLAG | self.manifest_type_at() as u32,
        );

        directory(&mut out, self.pictures);
        for n in 0..self.pictures {
            let at = self.names_at() + n * Self::name_size();
            entry(&mut out, n as u32 + 1, SUBDIRECTORY_FLAG | at as u32);
        }

        directory(&mut out, 1);
        let group_name = self.names_at() + self.pictures * Self::name_size();
        entry(
            &mut out,
            u32::from(ICON_ID),
            SUBDIRECTORY_FLAG | group_name as u32,
        );

        directory(&mut out, 1);
        let manifest_name = group_name + Self::name_size();
        entry(
            &mut out,
            PROGRAM_MANIFEST_ID,
            SUBDIRECTORY_FLAG | manifest_name as u32,
        );

        for n in 0..self.resources() {
            directory(&mut out, 1);
            let at = self.data_entries_at() + n * DATA_ENTRY;
            entry(&mut out, LANGUAGE_EN_US, at as u32);
        }

        for size in &blobs.sizes {
            out.extend(0u32.to_le_bytes());
            out.extend((*size as u32).to_le_bytes());
            out.extend(0u32.to_le_bytes());
            out.extend(0u32.to_le_bytes());
        }
        debug_assert_eq!(
            out.len(),
            self.data_entries_at() + self.resources() * DATA_ENTRY
        );
        out
    }
}

fn directory(out: &mut Vec<u8>, id_entries: usize) {
    out.extend([0u8; 12]);
    out.extend(0u16.to_le_bytes());
    out.extend((id_entries as u16).to_le_bytes());
}

fn entry(out: &mut Vec<u8>, id: u32, target: u32) {
    out.extend(id.to_le_bytes());
    out.extend(target.to_le_bytes());
}

fn section_header(
    out: &mut Vec<u8>,
    name: &[u8; 8],
    size: usize,
    data_at: usize,
    relocations: Option<(usize, usize)>,
) {
    out.extend(name);
    out.extend([0u8; 8]);
    out.extend((size as u32).to_le_bytes());
    out.extend((data_at as u32).to_le_bytes());
    let (relocations_at, count) = relocations.unwrap_or((0, 0));
    out.extend((relocations_at as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend((count as u16).to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(SECTION_FLAGS.to_le_bytes());
}

fn symbol(out: &mut Vec<u8>, name: &[u8], value: u32, section: i16, aux: u8) {
    debug_assert!(name.len() <= 8);
    let mut padded = [0u8; 8];
    padded[..name.len()].copy_from_slice(name);
    out.extend(padded);
    out.extend(value.to_le_bytes());
    out.extend(section.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.push(SYMBOL_STATIC);
    out.push(aux);
}

fn section_symbol(
    out: &mut Vec<u8>,
    name: &[u8; 8],
    section: i16,
    length: usize,
    relocations: usize,
) {
    symbol(out, name, 0, section, 1);
    out.extend((length as u32).to_le_bytes());
    out.extend((relocations as u16).to_le_bytes());
    out.extend([0u8; 12]);
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u32_at_or_zero(bytes: &[u8], at: usize) -> u32 {
    if bytes.len() >= at + 4 {
        u32_at(bytes, at)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_ICON: &[u8] = include_bytes!("../assets/icon/mittens.ico");

    fn png(side: u8, filler: usize) -> Vec<u8> {
        let mut data = PNG_MAGIC.to_vec();
        data.extend([side; 4]);
        data.extend(std::iter::repeat_n(0xab, filler));
        data
    }

    fn bitmap(filler: usize) -> Vec<u8> {
        let mut data = BITMAP_INFO_HEADER_SIZE.to_le_bytes().to_vec();
        data.extend(std::iter::repeat_n(0, filler));
        data
    }

    fn image(side: u8, data: Vec<u8>) -> Image {
        Image {
            width: side,
            height: side,
            colors: 0,
            planes: 1,
            bits: 32,
            data,
        }
    }

    fn ico(pictures: &[(u8, &[u8])]) -> Vec<u8> {
        let mut out = vec![0, 0, 1, 0];
        out.extend((pictures.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * pictures.len();
        for (side, data) in pictures {
            out.extend([*side, *side, 0, 0, 1, 0, 32, 0]);
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((offset as u32).to_le_bytes());
            offset += data.len();
        }
        for (_, data) in pictures {
            out.extend(*data);
        }
        out
    }

    struct Section {
        name: String,
        size: usize,
        data_at: usize,
        relocations_at: usize,
        relocations: usize,
        flags: u32,
    }

    struct Symbol {
        name: String,
        value: u32,
        section: i16,
        aux: usize,
    }

    struct Object<'a> {
        bytes: &'a [u8],
        machine: u16,
        sections: Vec<Section>,
        symbols: Vec<Option<Symbol>>,
    }

    impl<'a> Object<'a> {
        fn read(bytes: &'a [u8]) -> Object<'a> {
            let machine = u16_at(bytes, 0);
            let section_count = usize::from(u16_at(bytes, 2));
            let symbols_at = u32_at(bytes, 8) as usize;
            let symbol_count = u32_at(bytes, 12) as usize;
            assert_eq!(u16_at(bytes, 16), 0, "an object has no optional header");
            let sections = (0..section_count)
                .map(|n| {
                    let at = 20 + 40 * n;
                    let raw = &bytes[at..at + 8];
                    Section {
                        name: String::from_utf8(
                            raw.iter().copied().take_while(|b| *b != 0).collect(),
                        )
                        .unwrap(),
                        size: u32_at(bytes, at + 16) as usize,
                        data_at: u32_at(bytes, at + 20) as usize,
                        relocations_at: u32_at(bytes, at + 24) as usize,
                        relocations: usize::from(u16_at(bytes, at + 32)),
                        flags: u32_at(bytes, at + 36),
                    }
                })
                .collect();
            let mut symbols = Vec::new();
            let mut n = 0;
            while n < symbol_count {
                let at = symbols_at + 18 * n;
                let raw = &bytes[at..at + 8];
                let aux = usize::from(bytes[at + 17]);
                symbols.push(Some(Symbol {
                    name: String::from_utf8(raw.iter().copied().take_while(|b| *b != 0).collect())
                        .unwrap(),
                    value: u32_at(bytes, at + 8),
                    section: u16_at(bytes, at + 12) as i16,
                    aux,
                }));
                symbols.extend((0..aux).map(|_| None));
                n += 1 + aux;
            }
            assert_eq!(symbols.len(), symbol_count);
            let table_end = symbols_at + 18 * symbol_count;
            assert_eq!(u32_at(bytes, table_end), 4, "no long names expected");
            assert_eq!(bytes.len(), table_end + 4);
            Object {
                bytes,
                machine,
                sections,
                symbols,
            }
        }

        fn section(&self, name: &str) -> &Section {
            self.sections.iter().find(|s| s.name == name).unwrap()
        }

        fn data(&self, name: &str) -> &'a [u8] {
            let s = self.section(name);
            &self.bytes[s.data_at..s.data_at + s.size]
        }

        fn resolved_data_rvas(&self, arch_relocation: u16) -> Vec<(usize, u32)> {
            let s = self.section(".rsrc$01");
            (0..s.relocations)
                .map(|n| {
                    let at = s.relocations_at + 10 * n;
                    assert_eq!(u16_at(self.bytes, at + 8), arch_relocation);
                    let symbol = self.symbols[u32_at(self.bytes, at + 4) as usize]
                        .as_ref()
                        .unwrap();
                    assert_eq!(symbol.section, 2, "data lives in .rsrc$02");
                    (u32_at(self.bytes, at) as usize, symbol.value)
                })
                .collect()
        }
    }

    struct Found {
        kind: u32,
        id: u32,
        language: u32,
        data: Vec<u8>,
    }

    fn walk(object: &Object, arch_relocation: u16) -> Vec<Found> {
        let tree = object.data(".rsrc$01");
        let blobs = object.data(".rsrc$02");
        let rvas = object.resolved_data_rvas(arch_relocation);
        let entries = |at: usize| -> Vec<(u32, u32)> {
            assert_eq!(u16_at(tree, at + 12), 0, "no named entries");
            (0..usize::from(u16_at(tree, at + 14)))
                .map(|n| (u32_at(tree, at + 16 + 8 * n), u32_at(tree, at + 20 + 8 * n)))
                .collect()
        };
        let mut found = Vec::new();
        for (kind, kind_target) in entries(0) {
            assert!(kind_target & SUBDIRECTORY_FLAG != 0);
            for (id, id_target) in entries((kind_target & !SUBDIRECTORY_FLAG) as usize) {
                assert!(id_target & SUBDIRECTORY_FLAG != 0);
                for (language, data_target) in entries((id_target & !SUBDIRECTORY_FLAG) as usize) {
                    assert_eq!(data_target & SUBDIRECTORY_FLAG, 0);
                    let at = data_target as usize;
                    let rva = rvas.iter().find(|(place, _)| *place == at).unwrap().1 as usize;
                    assert_eq!(u32_at(tree, at), 0, "the linker adds the address");
                    let size = u32_at(tree, at + 4) as usize;
                    assert_eq!(u32_at(tree, at + 8), 0, "code page");
                    assert_eq!(rva % BLOB_ALIGNMENT, 0, "blobs are aligned");
                    found.push(Found {
                        kind,
                        id,
                        language,
                        data: blobs[rva..rva + size].to_vec(),
                    });
                }
            }
        }
        found
    }

    fn sample() -> Vec<Image> {
        vec![
            image(16, png(16, 7)),
            image(32, bitmap(0)),
            image(0, png(0, 1001)),
        ]
    }

    #[test]
    fn the_real_icon_loads_with_the_standard_sizes() {
        let images = parse_ico(REAL_ICON).unwrap();
        let sizes: Vec<u8> = images.iter().map(|i| i.width).collect();
        assert_eq!(sizes, [16, 24, 32, 48, 64, 128, 0]);
        assert!(images.iter().all(|i| i.width == i.height));
        assert!(images.iter().all(|i| i.data.starts_with(&PNG_MAGIC)));
    }

    #[test]
    fn the_real_icon_becomes_a_valid_object() {
        let images = parse_ico(REAL_ICON).unwrap();
        for arch in [Arch::X86, Arch::X64, Arch::Arm64] {
            let bytes = coff_object(arch, &images);
            let object = Object::read(&bytes);
            assert_eq!(object.machine, arch.machine());
            let found = walk(&object, arch.relocation());
            assert_eq!(found.len(), images.len() + 2);
        }
    }

    #[test]
    fn every_picture_comes_back_byte_for_byte() {
        let images = sample();
        let bytes = coff_object(Arch::X64, &images);
        let found = walk(&Object::read(&bytes), Arch::X64.relocation());
        let pictures: Vec<&Found> = found.iter().filter(|f| f.kind == RT_ICON).collect();
        assert_eq!(pictures.len(), 3);
        for (n, (found, image)) in pictures.iter().zip(&images).enumerate() {
            assert_eq!(found.id, n as u32 + 1);
            assert_eq!(found.language, LANGUAGE_EN_US);
            assert_eq!(found.data, image.data, "picture {n}");
        }
    }

    #[test]
    fn the_group_lists_every_picture_under_its_id() {
        let images = sample();
        let bytes = coff_object(Arch::X64, &images);
        let found = walk(&Object::read(&bytes), Arch::X64.relocation());
        let groups: Vec<&Found> = found.iter().filter(|f| f.kind == RT_GROUP_ICON).collect();
        assert_eq!(groups.len(), 1);
        let group = groups[0];
        assert_eq!(group.id, u32::from(ICON_ID));
        assert_eq!(group.language, LANGUAGE_EN_US);
        assert_eq!(&group.data[..6], [0, 0, 1, 0, 3, 0]);
        assert_eq!(group.data.len(), 6 + 14 * 3);
        for (n, image) in images.iter().enumerate() {
            let entry = &group.data[6 + 14 * n..20 + 14 * n];
            assert_eq!(entry[..2], [image.width, image.height]);
            assert_eq!(u16_at(entry, 4), 1);
            assert_eq!(u16_at(entry, 6), 32);
            assert_eq!(u32_at(entry, 8) as usize, image.data.len());
            assert_eq!(u16_at(entry, 12), n as u16 + 1);
        }
    }

    #[test]
    fn a_picture_that_claims_no_planes_gets_one() {
        let mut flat = image(16, png(16, 3));
        flat.planes = 0;
        let bytes = coff_object(Arch::X64, &[flat]);
        let found = walk(&Object::read(&bytes), Arch::X64.relocation());
        let group = found.iter().find(|f| f.kind == RT_GROUP_ICON).unwrap();
        assert_eq!(u16_at(&group.data, 6 + 4), 1);
    }

    #[test]
    fn a_picture_that_ends_in_zeros_keeps_its_exact_size() {
        let images = vec![image(16, bitmap(2)), image(32, bitmap(5))];
        let bytes = coff_object(Arch::X64, &images);
        let found = walk(&Object::read(&bytes), Arch::X64.relocation());
        assert_eq!(found[0].data.len(), 6);
        assert_eq!(found[1].data.len(), 9);
    }

    #[test]
    fn the_sections_and_symbols_are_what_the_linker_expects() {
        let bytes = coff_object(Arch::X64, &sample());
        let object = Object::read(&bytes);
        let names: Vec<&str> = object.sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, [".rsrc$01", ".rsrc$02"]);
        assert!(object.sections.iter().all(|s| s.flags == SECTION_FLAGS));
        assert_eq!(object.section(".rsrc$02").relocations, 0);

        let symbols: Vec<&Symbol> = object.symbols.iter().flatten().collect();
        let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "@feat.00", ".rsrc$01", ".rsrc$02", "$R000000", "$R000001", "$R000002", "$R000003",
                "$R000004"
            ]
        );
        assert_eq!(symbols[0].section, SYMBOL_ABSOLUTE);
        assert_eq!(symbols[0].value, FEAT_00_VALUE);
        assert_eq!((symbols[1].aux, symbols[2].aux), (1, 1));
        assert_eq!(symbols[3].value, 0);
        let sizes: Vec<usize> = sample().iter().map(|i| i.data.len()).collect();
        let expected_second = sizes[0].next_multiple_of(BLOB_ALIGNMENT);
        assert_eq!(symbols[4].value as usize, expected_second);
        assert_eq!(
            object.section(".rsrc$02").size % BLOB_ALIGNMENT,
            0,
            "every blob keeps the next one aligned"
        );
    }

    #[test]
    fn the_relocation_kind_follows_the_processor() {
        for (arch, kind) in [(Arch::X86, 7), (Arch::X64, 3), (Arch::Arm64, 2)] {
            let bytes = coff_object(arch, &sample());
            let object = Object::read(&bytes);
            assert_eq!(object.resolved_data_rvas(kind).len(), 5);
        }
    }

    #[test]
    fn the_object_does_not_depend_on_the_time() {
        assert_eq!(
            coff_object(Arch::X64, &sample()),
            coff_object(Arch::X64, &sample())
        );
        assert_eq!(u32_at(&coff_object(Arch::X64, &sample()), 4), 0);
    }

    #[test]
    fn one_picture_is_enough() {
        let bytes = coff_object(Arch::X64, &[image(32, png(32, 3))]);
        let found = walk(&Object::read(&bytes), Arch::X64.relocation());
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn the_manifest_is_where_windows_looks_for_it() {
        let bytes = coff_object(Arch::X64, &sample());
        let found = walk(&Object::read(&bytes), Arch::X64.relocation());
        let manifests: Vec<&Found> = found.iter().filter(|f| f.kind == RT_MANIFEST).collect();
        assert_eq!(manifests.len(), 1);
        assert_eq!(manifests[0].id, PROGRAM_MANIFEST_ID);
        assert_eq!(manifests[0].language, LANGUAGE_EN_US);
        assert_eq!(manifests[0].data, MANIFEST.as_bytes());
        let kinds: Vec<u32> = found.iter().map(|f| f.kind).collect();
        assert!(kinds.is_sorted(), "Windows searches the types by halving");
    }

    #[test]
    #[should_panic(expected = "needs 1 to 255 pictures")]
    fn an_object_without_pictures_is_refused() {
        coff_object(Arch::X64, &[]);
    }

    #[test]
    fn the_architecture_names_cargo_uses_are_understood() {
        assert_eq!(Arch::from_cargo("x86"), Some(Arch::X86));
        assert_eq!(Arch::from_cargo("x86_64"), Some(Arch::X64));
        assert_eq!(Arch::from_cargo("aarch64"), Some(Arch::Arm64));
        assert_eq!(Arch::from_cargo("arm64ec"), None);
        assert_eq!(Arch::from_cargo(""), None);
    }

    #[test]
    fn a_well_formed_ico_parses() {
        let file = ico(&[(16, &png(16, 3)), (32, &bitmap(10))]);
        let images = parse_ico(&file).unwrap();
        assert_eq!(images.len(), 2);
        assert_eq!(images[0].width, 16);
        assert_eq!(images[0].planes, 1);
        assert_eq!(images[0].bits, 32);
        assert_eq!(images[1].data, bitmap(10));
    }

    #[test]
    fn a_picture_may_not_overlap_the_picture_list() {
        let mut file = ico(&[(40, &png(40, 3))]);
        file[7] = 0;
        file[8] = 0;
        file[18..22].copy_from_slice(&6u32.to_le_bytes());
        assert_eq!(u32_at(&file, 6), BITMAP_INFO_HEADER_SIZE);
        assert!(parse_ico(&file).is_err());
    }

    #[test]
    fn malformed_ico_files_are_refused() {
        let good = ico(&[(16, &png(16, 3))]);
        let with = |change: &dyn Fn(&mut Vec<u8>)| {
            let mut bytes = good.clone();
            change(&mut bytes);
            parse_ico(&bytes)
        };
        assert!(parse_ico(&[]).is_err());
        assert!(parse_ico(&good[..5]).is_err());
        assert!(
            parse_ico(&good[..20]).is_err(),
            "the picture list is cut off"
        );
        assert!(
            parse_ico(&good[..good.len() - 1]).is_err(),
            "the picture is cut off"
        );
        assert!(with(&|b| b[0] = 1).is_err(), "reserved");
        assert!(with(&|b| b[2] = 2).is_err(), "a cursor file");
        assert!(with(&|b| b[4] = 0).is_err(), "no pictures");
        assert!(with(&|b| b[4] = 2).is_err(), "more pictures than listed");
        assert!(
            with(&|b| b[14..18].copy_from_slice(&0u32.to_le_bytes())).is_err(),
            "empty"
        );
        assert!(
            with(&|b| b[18..22].copy_from_slice(&0u32.to_le_bytes())).is_err(),
            "inside the list"
        );
        assert!(
            with(&|b| b[18..22].copy_from_slice(&u32::MAX.to_le_bytes())).is_err(),
            "far outside"
        );
        assert!(
            with(&|b| b[14..18].copy_from_slice(&u32::MAX.to_le_bytes())).is_err(),
            "a size that overflows"
        );
        assert!(with(&|b| b[22] = 0).is_err(), "not an image");
    }
}
