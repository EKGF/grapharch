//! The dataset of a collected specification between its collection and its
//! rendering. A build can publish many versions, so all but one of them wait
//! in a file and not in memory.
use {
    anyhow::{Context, Result},
    grapharch_core::{dataset::Dataset, network::Network},
};

/// A dataset in memory, or its export.
pub(in crate::app::quick_build) enum HeldDataset {
    Memory(Dataset),
    File { graph: tempfile::TempPath, network: Network },
}

impl HeldDataset {
    /// Move the dataset to a file, which goes when this value does.
    pub(super) async fn release(&mut self) -> Result<()> {
        let Self::Memory(dataset) = self else {
            return Ok(());
        };
        let graph = tempfile::Builder::new()
            .prefix("grapharch-version-")
            .suffix(".nq")
            .tempfile()?
            .into_temp_path();
        dataset
            .export(graph.to_path_buf())
            .await
            .context("keep a collected specification in a file")?;
        let network = dataset.network().clone();
        *self = Self::File { graph, network };
        Ok(())
    }

    /// The dataset, read back when it waits in a file.
    pub(super) async fn open(&self) -> Result<Dataset> {
        match self {
            Self::Memory(dataset) => Ok(dataset.clone()),
            Self::File { graph, network } => {
                let dataset = Dataset::memory()?.with_network(network.clone());
                dataset
                    .import(graph.to_path_buf())
                    .await
                    .context("read a collected specification back")?;
                Ok(dataset)
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        std::sync::{Arc, atomic::AtomicUsize},
    };

    const GRAPH: &str = "<urn:test:s> <urn:test:p> _:b <urn:test:g> .\n_:b \
                         <urn:test:q> \"x\"@en <urn:test:g> .\n";

    async fn exported(dataset: &Dataset) -> Result<Vec<String>> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("graph.nq");
        dataset.export(file.clone()).await?;
        let mut lines: Vec<String> = std::fs::read_to_string(file)?
            .lines()
            .map(str::to_owned)
            .collect();
        lines.sort();
        Ok(lines)
    }

    #[tokio::test]
    async fn a_released_dataset_leaves_memory_and_comes_back_whole()
    -> Result<()> {
        let folder = tempfile::tempdir()?;
        let input = folder.path().join("input.nq");
        std::fs::write(&input, GRAPH)?;
        let dataset = Dataset::memory()?.with_network(Network::offline());
        dataset.import(input).await?;
        let before = exported(&dataset).await?;
        let memory: std::sync::Weak<AtomicUsize> =
            Arc::downgrade(&dataset.select_calls);
        let mut held = HeldDataset::Memory(dataset);
        assert!(memory.upgrade().is_some());
        held.release().await?;
        assert!(
            memory.upgrade().is_none(),
            "the released dataset is still in memory"
        );
        held.release().await?;
        for _ in 0..2 {
            let restored = held.open().await?;
            assert_eq!(exported(&restored).await?, before);
            assert!(restored.network().is_offline());
        }
        let HeldDataset::File { graph, .. } = &held else {
            anyhow::bail!("the dataset waits in a file")
        };
        let graph = graph.to_path_buf();
        assert!(graph.is_file());
        drop(held);
        assert!(!graph.exists(), "the file goes with the value");
        Ok(())
    }
}
