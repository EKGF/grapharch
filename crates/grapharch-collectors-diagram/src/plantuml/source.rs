//! Retain a bounded, local-only PlantUML include closure before documenting it.
use {
    anyhow::{Result, ensure},
    grapharch_core::environment_file::EnvironmentFile,
    std::{
        collections::BTreeMap,
        future::Future,
        path::{Path, PathBuf},
        pin::Pin,
    },
    tokio::io::AsyncReadExt,
};
pub(super) struct Expanded {
    pub code:    String,
    pub sources: BTreeMap<PathBuf, String>,
}
/// One include file replaced by another while expanding, as
/// `build_plantuml` renders a `_dark` variant with its dark theme.
pub(super) struct Substitution {
    /// Canonical path of the include that is replaced.
    pub from: PathBuf,
    /// Canonical path of its replacement.
    pub to:   PathBuf,
}
pub(super) async fn expand(
    root: &Path,
    entry: &Path,
    substitution: Option<&Substitution>,
) -> Result<Expanded> {
    let root = async_fs_io::canonicalize(root).await?;
    let mut result =
        Expanded { code: String::new(), sources: BTreeMap::new() };
    visit(
        &root,
        entry,
        substitution,
        &mut Vec::new(),
        &mut result,
    )
    .await?;
    Ok(result)
}
fn visit<'a>(
    root: &'a Path,
    entry: &'a Path,
    substitution: Option<&'a Substitution>,
    active: &'a mut Vec<PathBuf>,
    result: &'a mut Expanded,
) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
    Box::pin(async move {
        ensure!(
            active.len() < 8,
            "PlantUML include depth exceeds 8 files"
        );
        let path = async_fs_io::canonicalize(entry).await?;
        let path = match substitution {
            Some(Substitution { from, to }) if *from == path => to.clone(),
            _ => path,
        };
        ensure!(
            path.starts_with(root),
            "PlantUML include escapes project root"
        );
        EnvironmentFile::refuse(&path)?;
        ensure!(!active.contains(&path), "PlantUML include cycle");
        if result.sources.contains_key(&path) {
            return Ok(());
        }
        ensure!(
            result.sources.len() < 32,
            "PlantUML include closure exceeds 32 files"
        );
        let file = async_fs_io::AsyncFile::open(&path).await?;
        ensure!(
            file.metadata().await?.len() <= 64 * 1024,
            "PlantUML source exceeds 64 KiB"
        );
        let mut body = String::new(); // bounded: one capped source file plus overflow byte.
        file.take(64 * 1024 + 1).read_to_string(&mut body).await?;
        ensure!(
            body.len() <= 64 * 1024,
            "PlantUML source exceeds 64 KiB"
        );
        let retained: usize = result.sources.values().map(String::len).sum();
        ensure!(
            retained + body.len() <= 128 * 1024,
            "PlantUML retained include closure exceeds 128 KiB"
        );
        result.sources.insert(path.clone(), body.clone());
        active.push(path.clone());
        for line in body.lines() {
            let trimmed = line.trim();
            if let Some(include) = trimmed
                .strip_prefix("!include ")
                .or_else(|| trimmed.strip_prefix("!include_once "))
            {
                let include = include.trim().trim_matches('"');
                ensure!(
                    !include.is_empty() &&
                        !include.starts_with(['/', '<']) &&
                        !include.contains([':', '\\', '%', '$']),
                    "PlantUML includes require explicit local paths"
                );
                let include = path
                    .parent()
                    .expect("canonical file has parent")
                    .join(include);
                visit(root, &include, substitution, active, result).await?;
            } else {
                ensure!(
                    !trimmed.starts_with("!include") &&
                        !trimmed.starts_with("!import") &&
                        !trimmed.starts_with("!theme"),
                    "PlantUML remote, dynamic and implicit theme includes are \
                     unsupported; use a local include"
                );
                result.code.push_str(line);
                result.code.push('\n');
                ensure!(
                    result.code.len() <= 128 * 1024,
                    "PlantUML expanded diagram exceeds 128 KiB"
                );
            }
        }
        active.pop();
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn local_include_expands_but_network_cycles_and_escape_fail()
    -> Result<()> {
        let root = tempfile::tempdir()?;
        async_fs_io::create_dir(root.path().join("theme")).await?;
        async_fs_io::write_bytes(
            root.path().join("theme/light.puml"),
            ("skinparam backgroundColor transparent\n").as_ref(),
        )
        .await?;
        let entry = root.path().join("diagram.puml");
        async_fs_io::write_bytes(
            &entry,
            ("@startuml\n!include theme/light.puml\nclass A\n@enduml\n")
                .as_ref(),
        )
        .await?;
        let output = expand(root.path(), &entry, None).await?;
        assert!(
            output
                .code
                .contains("skinparam backgroundColor transparent")
        );
        for invalid in [
            "!include https://example.org/a.puml",
            "!include ../outside.puml",
            "!include diagram.puml",
        ] {
            async_fs_io::write_bytes(&entry, (invalid).as_ref()).await?;
            assert!(
                expand(root.path(), &entry, None).await.is_err(),
                "{invalid}"
            );
        }
        Ok(())
    }
}
