//! EKGIDs for the things of a test. A test names a use case, story, persona,
//! outcome or data element `ekgid:pier`, and [`name`] writes its EKGID in
//! that place before the build, so that the Turtle of a test stays readable.
//!
//! Only tests make an EKGID of a name; a real one is never calculated. The
//! name is spelled in its first digits, so the things of a test sort as their
//! names do, and a few digits of a checksum follow. The files of
//! `tests/fixtures` state the same EKGIDs in full.
use std::path::Path;

/// What a test writes before the name of a thing.
const MARK: &str = "ekgid:";
/// The bytes of a name that its EKGID spells.
const SPELLED: usize = 12;

/// The EKGID of the thing that a test calls `name`.
pub fn ekgid(name: &str) -> String {
    let mut digits = String::with_capacity(32);
    for index in 0..SPELLED {
        let byte = name.as_bytes().get(index).copied().unwrap_or(0);
        digits.push_str(&format!("{byte:02x}"));
    }
    // FNV-1a, so that long names with one start differ.
    let checksum = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    format!(
        "urn:uuid:{}-{}-7{}-8{}-{}{:06x}",
        &digits[..8],
        &digits[8..12],
        &digits[12..15],
        &digits[15..18],
        &digits[18..],
        checksum & 0x00ff_ffff
    )
}

/// `text` with the EKGID of each `ekgid:name` in its place.
pub fn named(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(MARK) {
        let after = &rest[start + MARK.len()..];
        let length = after
            .find(|letter: char| {
                !(letter.is_ascii_alphanumeric() || "-_".contains(letter))
            })
            .unwrap_or(after.len());
        let own_word = !rest[..start]
            .ends_with(|letter: char| letter.is_ascii_alphanumeric());
        written.push_str(&rest[..start]);
        if length > 0 && own_word {
            written.push_str(&format!("<{}>", ekgid(&after[..length])));
        } else {
            written.push_str(MARK);
        }
        rest = &after[if length > 0 && own_word { length } else { 0 }..];
    }
    written.push_str(rest);
    written
}

/// Write the EKGID of each `ekgid:name` in the Turtle files of `directory`.
pub fn name(directory: &Path) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            name(&path);
        } else if path.extension().is_some_and(|kind| kind == "ttl") {
            let text = std::fs::read_to_string(&path).unwrap();
            if text.contains(MARK) {
                std::fs::write(&path, named(&text)).unwrap();
            }
        }
    }
}
