//! The links of a website to what its build writes after it, such as a
//! specification. They wait in a file until everything is written, so they
//! take no memory while the specifications are built.
use {
    anyhow::Result,
    async_fs_io::{AsyncFile, TempDir},
    grapharch_core::{build_policy::IssueLedger, diagnostics::SourceLocation},
    serde::{Deserialize, Serialize},
    std::borrow::Cow,
    tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, BufWriter, Lines},
};

const FILE: &str = "later-links.jsonl";

/// One link of a website to itself, by where it leads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnLink {
    /// The address of the website that it is beneath; empty for a website
    /// without one.
    pub base:     String,
    /// Its path there, decoded.
    pub path:     String,
    /// The heading or other anchor that it names, decoded.
    pub fragment: String,
    /// What has the link.
    pub origin:   LinkOrigin,
}

/// What has a link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkOrigin {
    /// This place of a page.
    Page(SourceLocation),
    /// The header, footer or navigation: what the link is there.
    Definitions(Cow<'static, str>),
}

/// The links that wait, and the ledger for the issues they turn out to be.
pub struct LaterLinks {
    folder:     TempDir,
    /// Applies the policy and the severities of the website's build.
    pub ledger: IssueLedger,
}

impl LaterLinks {
    /// Keep `links`, if there are any.
    pub async fn keep(
        links: impl ExactSizeIterator<Item = OwnLink>,
        ledger: IssueLedger,
    ) -> Result<Option<Self>> {
        if links.len() == 0 {
            return Ok(None);
        }
        let folder =
            TempDir::create_private(std::env::temp_dir(), "grapharch-links-")
                .await?;
        let mut file =
            BufWriter::new(AsyncFile::create(folder.path().join(FILE)).await?);
        for link in links {
            let mut line = serde_json::to_vec(&link)?;
            line.push(b'\n');
            file.write_all(&line).await?;
        }
        file.flush().await?;
        Ok(Some(Self { folder, ledger }))
    }

    /// The links, one at a time.
    pub async fn read(&self) -> Result<LaterLinkReader> {
        let file = AsyncFile::open(self.folder.path().join(FILE)).await?;
        Ok(LaterLinkReader(BufReader::new(file).lines()))
    }
}

/// Reads the links back in the order in which they were kept.
pub struct LaterLinkReader(Lines<BufReader<AsyncFile>>);

impl LaterLinkReader {
    /// The next link, if any is left.
    pub async fn next(&mut self) -> Result<Option<OwnLink>> {
        Ok(match self.0.next_line().await? {
            Some(line) => Some(serde_json::from_str(&line)?),
            None => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn links_are_read_back_in_order() -> Result<()> {
        let link = |path: &str, origin| {
            OwnLink {
                base: "https://example.org/".into(),
                path: path.into(),
                fragment: "deep\nwater".into(),
                origin,
            }
        };
        let links = [
            link(
                "spec/tides/",
                LinkOrigin::Page(SourceLocation::line("quay.md", 3)),
            ),
            link(
                "spec/boats/",
                LinkOrigin::Definitions("header link".into()),
            ),
        ];
        let kept =
            LaterLinks::keep(links.clone().into_iter(), IssueLedger::default())
                .await?
                .expect("there are links");
        let mut reader = kept.read().await?;
        for link in links {
            assert_eq!(reader.next().await?, Some(link));
        }
        assert_eq!(reader.next().await?, None);
        let none = LaterLinks::keep(std::iter::empty(), IssueLedger::default());
        assert!(none.await?.is_none());
        Ok(())
    }
}
