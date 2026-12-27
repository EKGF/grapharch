//! Sorts lines of any number in bounded memory.
use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Seek, Write},
};

/// Most bytes of lines in memory.
const RUN_BYTES: usize = 64 * 1024 * 1024;

/// Takes lines, whole or in pieces, and gives each different one once, in
/// the order of its bytes.
pub(super) struct LineSorter {
    /// Lines that are not in a run yet.
    // bounded: `run_bytes` and one line.
    pending: Vec<u8>,
    run_bytes: usize,
    /// Sorted lines in temporary files.
    // bounded: one for each `run_bytes` of the lines.
    runs: Vec<File>,
}

impl Default for LineSorter {
    fn default() -> Self { Self::with_run_bytes(RUN_BYTES) }
}

impl LineSorter {
    fn with_run_bytes(run_bytes: usize) -> Self {
        Self { pending: Vec::new(), run_bytes, runs: Vec::new() }
    }

    /// Write every line to `output`.
    pub(super) fn finish(mut self, mut output: impl Write) -> io::Result<()> {
        if self.runs.is_empty() {
            return Self::write_sorted(&self.pending, &mut output);
        }
        self.end_run()?;
        let mut readers = self
            .runs
            .into_iter()
            .map(|mut run| {
                run.rewind()?;
                Ok(BufReader::new(run))
            })
            .collect::<io::Result<Vec<_>>>()?; // bounded: `runs`.
        // bounded: one line for each run.
        let mut next = BinaryHeap::new();
        for (index, reader) in readers.iter_mut().enumerate() {
            let mut line = Vec::new();
            if reader.read_until(b'\n', &mut line)? > 0 {
                next.push(Reverse((line, index)));
            }
        }
        let mut last = Vec::new();
        while let Some(Reverse((mut line, index))) = next.pop() {
            if line != last {
                output.write_all(&line)?;
                last.clone_from(&line);
            }
            line.clear();
            if readers[index].read_until(b'\n', &mut line)? > 0 {
                next.push(Reverse((line, index)));
            }
        }
        Ok(())
    }

    fn end_run(&mut self) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let mut run = BufWriter::new(tempfile::tempfile()?);
        Self::write_sorted(&self.pending, &mut run)?;
        self.runs
            .push(run.into_inner().map_err(|e| e.into_error())?);
        self.pending.clear();
        Ok(())
    }

    fn write_sorted(lines: &[u8], output: &mut impl Write) -> io::Result<()> {
        // bounded: the lines of one run.
        let mut sorted: Vec<&[u8]> =
            lines.split_inclusive(|byte| *byte == b'\n').collect();
        sorted.sort_unstable();
        sorted.dedup();
        sorted
            .into_iter()
            .try_for_each(|line| output.write_all(line))
    }
}

impl Write for LineSorter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(bytes);
        if self.pending.len() >= self.run_bytes && self.pending.ends_with(b"\n")
        {
            self.end_run()?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(run_bytes: usize, pieces: &[&str]) -> io::Result<String> {
        let mut sorter = LineSorter::with_run_bytes(run_bytes);
        for piece in pieces {
            sorter.write_all(piece.as_bytes())?;
        }
        let mut output = Vec::new();
        sorter.finish(&mut output)?;
        String::from_utf8(output).map_err(io::Error::other)
    }

    #[test]
    fn lines_have_one_order_however_many_runs_hold_them() -> io::Result<()> {
        let pieces = ["b 1\n", "a", " 2\nc 3\n", "b 1\n", "a 10\n", "d\n"];
        for run_bytes in [1, 6, 9, 1024] {
            assert_eq!(
                sorted(run_bytes, &pieces)?,
                "a 10\na 2\nb 1\nc 3\nd\n",
                "{run_bytes}"
            );
        }
        assert_eq!(sorted(1, &[])?, "");
        Ok(())
    }
}
