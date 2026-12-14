//! The stage fence of `src/publication`, as documented in the architecture's
//! code layout: `core` imports no stage; collectors, documentors and renderers
//! import only `core`, their kind's support module and the suites this file
//! allows (a suite below its support module imports only `core`); the planner
//! imports only `core`; `app` may import everything.
//! Test-only code (`#[cfg(test)]` items and the modules they declare) may use
//! other stages as fixtures.
use {
    anyhow::{Context, Result, ensure},
    regex::Regex,
    std::{
        collections::BTreeSet,
        fs,
        path::{Path, PathBuf},
    },
};

/// Suite-to-suite imports within one kind, besides the kind's support module
/// (`support`, or `engine` for renderers) that every suite of the kind may
/// import. `*` allows every suite of the kind. Each edge is a declared
/// allowance:
///
/// - each registry builds or hands work to every suite of its kind;
/// - the collector scanner feeds the Markdown, Image and RDF suites, and the
///   Markdown suite reads image references;
/// - the OWL Class Diagram Renderer Suite is a fragment renderer embedded in
///   every Markdown rendering: the render engine's Markdown pipeline and the
///   Website, PDF and Bookshelf writers resolve class-diagram blocks with it;
/// - the Bookshelf suite composes each module book from the Specification
///   suite's pages and the PDF suite's Typst document.
const SUITE_EDGES: &[(&str, &str, &str)] = &[
    ("collectors", "registry", "*"),
    ("collectors", "scanner", "image"),
    ("collectors", "scanner", "markdown"),
    ("collectors", "scanner", "rdf"),
    ("collectors", "markdown", "image"),
    ("renderers", "registry", "*"),
    ("renderers", "engine", "class_diagram"),
    ("renderers", "website", "class_diagram"),
    ("renderers", "pdf", "class_diagram"),
    ("renderers", "bookshelf", "class_diagram"),
    ("renderers", "bookshelf", "specification"),
    ("renderers", "bookshelf", "pdf"),
];

/// Suites below their kind's support module: the support module imports
/// them, so they import only `core`.
const BELOW_SUPPORT: &[(&str, &str)] = &[("renderers", "class_diagram")];

const KINDS: &[&str] = &["collectors", "documentors", "renderers"];

/// The stage and, for a kind of component, the suite a module belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    stage: String,
    suite: String,
}

impl Place {
    fn of(module: &[String]) -> Option<Self> {
        if module.first().map(String::as_str) != Some("publication") {
            return None;
        }
        let stage = module.get(1)?.clone();
        let suite = if KINDS.contains(&stage.as_str()) {
            module.get(2).cloned().unwrap_or_default()
        } else {
            String::new()
        };
        Some(Self { stage, suite })
    }

    fn support(&self) -> &'static str {
        if self.stage == "renderers" {
            "engine"
        } else {
            "support"
        }
    }

    fn may_import(&self, target: &Self) -> bool {
        if target.stage == "core" || self.stage == "app" || self == target {
            return true;
        }
        match self.stage.as_str() {
            "core" | "planner" => self.stage == target.stage,
            kind => {
                let below =
                    BELOW_SUPPORT.contains(&(kind, self.suite.as_str()));
                target.stage == kind &&
                    (target.suite.is_empty() ||
                        (target.suite == self.support() &&
                            self.suite != self.support() &&
                            !below) ||
                        SUITE_EDGES.iter().any(
                            |(edge_kind, from, to)| {
                                *edge_kind == kind &&
                                    *from == self.suite &&
                                    (*to == "*" || *to == target.suite)
                            },
                        ))
            },
        }
    }
}

/// Replace comments and string or character literal contents with spaces,
/// keeping every offset and line break.
fn blank(source: &str) -> String {
    let character = Regex::new(
        r"^'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'",
    )
    .expect("valid pattern");
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let mut i = 0;
    let fill = |out: &mut Vec<u8>, from: usize, to: usize| {
        for byte in &mut out[from..to] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    while i < bytes.len() {
        let rest = &source[i..];
        if rest.starts_with("//") {
            let end = rest.find('\n').map_or(bytes.len(), |n| i + n);
            fill(&mut out, i, end);
            i = end;
        } else if rest.starts_with("/*") {
            let (mut depth, mut j) = (1, i + 2);
            while j < bytes.len() && depth > 0 {
                if source[j..].starts_with("/*") {
                    depth += 1;
                    j += 2;
                } else if source[j..].starts_with("*/") {
                    depth -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            fill(&mut out, i, j);
            i = j;
        } else if let Some(raw) = raw_string(source, i) {
            fill(&mut out, i + 1, raw - 1);
            i = raw;
        } else if bytes[i] == b'"' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] != b'"' {
                j += if bytes[j] == b'\\' { 2 } else { 1 };
            }
            fill(&mut out, i + 1, j.min(bytes.len()));
            i = j + 1;
        } else if let Some(literal) =
            (bytes[i] == b'\'').then(|| character.find(rest)).flatten()
        {
            fill(&mut out, i + 1, i + literal.end() - 1);
            i += literal.end();
        } else {
            i += 1;
        }
    }
    String::from_utf8(out).expect("blanking keeps UTF-8 boundaries")
}

/// The end of a raw string literal starting at `at`, if one starts there.
fn raw_string(source: &str, at: usize) -> Option<usize> {
    let before = source[..at].chars().next_back();
    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let rest = source[at..].strip_prefix('b').unwrap_or(&source[at..]);
    let hashes = rest.strip_prefix('r')?;
    let count = hashes.len() - hashes.trim_start_matches('#').len();
    let body = hashes[count..].strip_prefix('"')?;
    let close = format!("\"{}", "#".repeat(count));
    let start = source.len() - body.len();
    Some(
        body.find(&close)
            .map_or(source.len(), |n| start + n + close.len()),
    )
}

/// Byte ranges of `#[cfg(test)]` items and of inline `mod` scopes.
struct Scopes {
    tests:   Vec<(usize, usize)>,
    modules: Vec<(usize, usize, String)>,
}

impl Scopes {
    fn read(text: &str) -> Self {
        let matching = |open: usize| {
            let mut depth = 0;
            for (n, c) in text[open..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' if depth == 1 => return open + n + 1,
                    '}' => depth -= 1,
                    _ => {},
                }
            }
            text.len()
        };
        let item_end = |from: usize| {
            let semi = text[from..].find(';').map(|n| from + n);
            let brace = text[from..].find('{').map(|n| from + n);
            match (semi, brace) {
                (Some(semi), Some(brace)) if semi < brace => semi + 1,
                (_, Some(brace)) => matching(brace),
                (Some(semi), None) => semi + 1,
                (None, None) => text.len(),
            }
        };
        let cfg = Regex::new(r"#\[cfg\(test\)\]").expect("valid pattern");
        let tests = cfg
            .find_iter(text)
            .map(|found| (found.start(), item_end(found.end())))
            .collect();
        let inline = Regex::new(r"\bmod\s+(\w+)\s*\{").expect("valid pattern");
        let modules = inline
            .captures_iter(text)
            .map(|captures| {
                let whole = captures.get(0).expect("match");
                (
                    whole.start(),
                    matching(whole.end() - 1),
                    captures[1].to_owned(),
                )
            })
            .collect();
        Self { tests, modules }
    }

    fn is_test(&self, at: usize) -> bool {
        self.tests
            .iter()
            .any(|(from, to)| (*from..*to).contains(&at))
    }

    fn module_at(&self, base: &[String], at: usize) -> Vec<String> {
        let mut module = base.to_vec();
        let mut inner: Vec<_> = self
            .modules
            .iter()
            .filter(|(from, to, _)| (*from..*to).contains(&at))
            .collect();
        inner.sort();
        module.extend(inner.into_iter().map(|(_, _, name)| name.clone()));
        module
    }
}

/// Expand a `use` tree into its leaf paths.
fn leaves(tree: &str, prefix: &str, out: &mut Vec<String>) {
    let tree = tree.trim();
    let Some(open) = tree.find('{') else {
        let path = tree.split(" as ").next().unwrap_or(tree);
        out.push(format!(
            "{prefix}{}",
            path.split_whitespace().collect::<String>()
        ));
        return;
    };
    let head: String = tree[..open].split_whitespace().collect();
    let inner = &tree[open + 1..tree.rfind('}').unwrap_or(tree.len())];
    let (mut depth, mut start) = (0, 0);
    for (n, c) in inner.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                leaves(&inner[start..n], &format!("{prefix}{head}"), out);
                start = n + 1;
            },
            _ => {},
        }
    }
    leaves(&inner[start..], &format!("{prefix}{head}"), out);
}

/// The absolute module path a relative or crate path names, if it is one.
fn resolve(module: &[String], path: &str) -> Option<Vec<String>> {
    let mut segments = path.split("::").filter(|s| !s.is_empty()).peekable();
    let mut base = match *segments.peek()? {
        "crate" => {
            segments.next();
            Vec::new()
        },
        "self" | "super" => module.to_vec(),
        _ => return None,
    };
    while let Some(&segment) = segments.peek() {
        match segment {
            "super" => {
                base.pop()?;
            },
            "self" => {},
            _ => break,
        }
        segments.next();
    }
    base.extend(segments.map(str::to_owned));
    Some(base)
}

fn module_of(root: &Path, file: &Path) -> Vec<String> {
    let relative = file
        .strip_prefix(root.parent().expect("src"))
        .expect("under src");
    let mut module: Vec<String> = relative
        .with_extension("")
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if module.last().map(String::as_str) == Some("mod") {
        module.pop();
    }
    module
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            rust_files(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Files of modules declared under `#[cfg(test)]`, and everything below them.
fn test_modules(files: &[PathBuf]) -> Result<BTreeSet<PathBuf>> {
    let declared = Regex::new(
        r#"#\[cfg\(test\)\]\s*(?:#\[path\s*=\s*"([^"]+)"\]\s*)?(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;"#,
    )?;
    let mut roots = BTreeSet::new();
    for file in files {
        let text = fs::read_to_string(file)?;
        let dir = if file.ends_with("mod.rs") {
            file.parent().expect("dir").to_path_buf()
        } else {
            file.with_extension("")
        };
        for captures in declared.captures_iter(&text) {
            if let Some(path) = captures.get(1) {
                roots.insert(file.parent().expect("dir").join(path.as_str()));
            } else {
                roots.insert(dir.join(format!("{}.rs", &captures[2])));
                roots.insert(dir.join(&captures[2]));
            }
        }
    }
    Ok(files
        .iter()
        .filter(|file| roots.iter().any(|root| file.starts_with(root)))
        .cloned()
        .collect())
}

#[test]
fn stages_import_only_what_the_layout_allows() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/publication");
    let mut files = Vec::new();
    rust_files(&root, &mut files)?;
    files.sort();
    let tests = test_modules(&files)?;
    let uses = Regex::new(r"\buse\s+([^;]+);")?;
    let paths =
        Regex::new(r"(?:^|[^\w:])((?:crate|super|self)(?:\s*::\s*\w+)+)")?;
    let visibility = Regex::new(r"pub\s*\(\s*in\s*$")?;
    let mut violations = Vec::new();
    for file in files.iter().filter(|file| !tests.contains(*file)) {
        let base = module_of(&root, file);
        let Some(from) = Place::of(&base) else {
            continue
        };
        let text = blank(&fs::read_to_string(file).context("read source")?);
        let scopes = Scopes::read(&text);
        let mut found = Vec::new();
        for captures in uses.captures_iter(&text) {
            let at = captures.get(0).expect("match").start();
            let mut out = Vec::new();
            leaves(&captures[1], "", &mut out);
            found.extend(out.into_iter().map(|path| (at, path)));
        }
        for captures in paths.captures_iter(&text) {
            let path = captures.get(1).expect("path");
            if !visibility.is_match(&text[..path.start()]) {
                found.push((
                    path.start(),
                    path.as_str().replace(char::is_whitespace, ""),
                ));
            }
        }
        for (at, path) in found {
            if scopes.is_test(at) {
                continue;
            }
            let module = scopes.module_at(&base, at);
            let Some(target) =
                resolve(&module, &path).as_deref().and_then(Place::of)
            else {
                continue;
            };
            if !from.may_import(&target) {
                let line = text[..at].matches('\n').count() + 1;
                let file = file.strip_prefix(&root)?.display();
                violations.push(format!("{file}:{line}: {path}"));
            }
        }
    }
    violations.sort();
    violations.dedup();
    ensure!(
        violations.is_empty(),
        "imports crossing the stage fence:\n{}",
        violations.join("\n")
    );
    Ok(())
}
