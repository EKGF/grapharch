//! Readable, collision-free routes that mirror a file's repository path.
use anyhow::{Result, ensure};

pub(crate) const INDEX_ROUTE: &str = "data/datasets/";

/// The page route of the distribution at `path`.
pub(crate) fn of(path: &str) -> Result<String> { under(INDEX_ROUTE, path) }

/// The route below `index` of the file at `path`: each path segment kept,
/// with bytes outside `[A-Za-z0-9._-]` and `~` escaped as `~hh`.
pub(in crate::publication::documentors) fn under(
    index: &str,
    path: &str,
) -> Result<String> {
    let mut route = String::from(index);
    for segment in path.split('/') {
        ensure!(
            !segment.is_empty() && segment != "." && segment != "..",
            "distribution path {path} has an empty or relative segment"
        );
        for byte in segment.bytes() {
            if byte.is_ascii_alphanumeric() ||
                matches!(byte, b'-' | b'_' | b'.')
            {
                route.push(char::from(byte));
            } else {
                route.push_str(&format!("~{byte:02x}"));
            }
        }
        route.push('/');
    }
    Ok(route)
}

#[cfg(test)]
mod tests {
    #[test]
    fn routes_mirror_paths_and_escape_other_bytes() {
        assert_eq!(
            super::of("data/berths.csv").unwrap(),
            "data/datasets/data/berths.csv/"
        );
        assert_eq!(
            super::of("a b/~x.json").unwrap(),
            "data/datasets/a~20b/~7ex.json/"
        );
        assert!(super::of("../x.csv").is_err());
    }
}
