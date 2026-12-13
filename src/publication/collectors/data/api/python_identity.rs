//! Lexical import identities under repository-root and src Python layouts.
use anyhow::{Result, ensure};
pub(super) fn symbol(source: &str, target: &str) -> Result<String> {
    let source = source.strip_prefix("src/").unwrap_or(source);
    let module = source
        .strip_suffix(".py")
        .ok_or_else(|| anyhow::anyhow!("Python API source must end in .py"))?
        .replace('/', ".");
    let module = module.strip_suffix(".__init__").unwrap_or(&module);
    if !target.starts_with('.') {
        return Ok(if target.contains('.') {
            target.into()
        } else {
            format!("{module}.{target}")
        });
    }
    let dots = target.chars().take_while(|c| *c == '.').count();
    let mut parts: Vec<_> = module.split('.').collect(); // bounded: a capped source path.
    if !source.ends_with("/__init__.py") {
        parts.pop();
    }
    for _ in 1..dots {
        ensure!(
            parts.pop().is_some(),
            "relative API import escapes package: {target}"
        );
    }
    let suffix = target.trim_start_matches('.');
    ensure!(!suffix.is_empty(), "API import has no symbol");
    parts.push(suffix);
    Ok(parts.join("."))
}
