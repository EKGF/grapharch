//! `grapharch ekgid`: print a new EKGID, the identifier of a use case,
//! persona, story, outcome or data element. Nothing is written to a file: the
//! author puts the identifier in the source.
use {
    anyhow::Result,
    clap::Args,
    grapharch_core::ekgid::Ekgid,
    std::{io::Write, num::NonZeroU32},
};

#[derive(Args)]
pub struct EkgidRequest {
    /// How many EKGIDs to print, one on each line.
    #[arg(long, short = 'n', value_name = "NUMBER", default_value = "1")]
    pub count: NonZeroU32,
}

impl EkgidRequest {
    /// Print the new EKGIDs on standard output, in the order they are made.
    pub fn print(&self) -> Result<()> {
        let mut output = std::io::stdout().lock();
        for _ in 0..self.count.get() {
            writeln!(output, "{}", Ekgid::mint())?;
        }
        Ok(())
    }
}
