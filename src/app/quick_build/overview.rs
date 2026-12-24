//! The page that leads to every publication of a build whose targets are
//! published beside each other, so the output has one place to start.
use {
    super::{
        published::{ENTRY, PublishedTarget},
        targets::FailedTarget,
    },
    anyhow::{Context, Result, ensure},
    grapharch_render_engine::markup::html_escape,
    percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode},
    std::path::{Path, PathBuf},
};

/// Identifies the page, so that a build replaces only its own.
const MARKER: &str = r#"<meta name="generator" content="GraphArch overview">"#;
/// More than the overview of every target a project may declare.
const MAX_BYTES: usize = 4 * 1024 * 1024;
/// Everything but the characters that need no encoding in a URL path.
const PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The overview of one output root.
pub(super) struct Overview {
    file: PathBuf,
    html: String,
}

impl Overview {
    pub(super) async fn of(
        output: &Path,
        published: &[PublishedTarget],
        failed: &[FailedTarget],
    ) -> Result<Self> {
        let mut items = String::new();
        for target in published {
            let publication = target.publication();
            let folder = publication
                .directory
                .strip_prefix(output)
                .context("a publication lies in the output root")?;
            let title = target
                .title()
                .unwrap_or_else(|| folder.display().to_string());
            let title = html_escape(&title);
            if async_fs_io::try_exists(publication.directory.join(ENTRY))
                .await?
            {
                items.push_str(&format!(
                    "<li><a href=\"{}\">{title}</a></li>\n",
                    Self::href(&folder.join(ENTRY))
                ));
                continue;
            }
            // A PDF or RDF target has files and no page.
            let files: Vec<String> = publication
                .manifest
                .files
                .iter()
                .map(|file| {
                    format!(
                        "<a href=\"{}\">{}</a>",
                        Self::href(&folder.join(file)),
                        html_escape(file)
                    )
                })
                .collect(); // bounded: the target's named files.
            items.push_str(&format!(
                "<li>{title}: {}</li>\n",
                files.join(", ")
            ));
        }
        for failure in failed {
            items.push_str(&format!(
                "<li>{}</li>\n",
                html_escape(&failure.message())
            ));
        }
        Ok(Self {
            file: output.join(ENTRY),
            html: format!(
                "<!doctype html>\n<html lang=\"en\"><head><meta \
                 charset=\"utf-8\">{MARKER}<meta name=\"viewport\" \
                 content=\"width=device-width,initial-scale=1\"\
                 ><title>Publications</title><style>:root{{color-scheme:light \
                 dark}}body{{font:1rem/1.6 \
                 system-ui,sans-serif;max-width:44rem;margin:3rem \
                 auto;padding:0 \
                 1rem}}</style></head><body><main><h1>Publications</h1><ul>\\
                 n{items}</ul></main></body></html>\n"
            ),
        })
    }

    /// Write the page, unless the output root holds another one.
    pub(super) async fn write(&self) -> Result<()> {
        if async_fs_io::try_exists(&self.file).await? {
            let existing =
                async_fs_io::read_bounded(&self.file, MAX_BYTES).await?;
            ensure!(
                existing
                    .windows(MARKER.len())
                    .any(|bytes| bytes == MARKER.as_bytes()),
                "refusing to replace {}, which GraphArch did not write; \
                 choose another --output",
                self.file.display()
            );
        }
        async_fs_io::write_bytes(&self.file, self.html.as_bytes()).await?;
        Ok(())
    }

    fn href(path: &Path) -> String {
        let path = path.to_string_lossy().replace('\\', "/");
        html_escape(&utf8_percent_encode(&path, PATH).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_overview_replaces_only_an_overview() -> Result<()> {
        let output = tempfile::tempdir()?;
        let page = |html: &str| {
            Overview {
                file: output.path().join(ENTRY),
                html: html.to_owned(),
            }
        };
        page(MARKER).write().await?;
        page("mine").write().await?;
        let error = page(MARKER).write().await.unwrap_err();
        assert!(
            error.to_string().contains("refusing to replace"),
            "{error}"
        );
        Ok(())
    }

    #[test]
    fn links_are_encoded_paths() {
        assert_eq!(
            Overview::href(Path::new("a b/50%.pdf")),
            "a%20b/50%25.pdf"
        );
    }
}
