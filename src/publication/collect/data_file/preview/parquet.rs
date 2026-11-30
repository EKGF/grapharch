//! The schema and row count of a Parquet file, from its footer alone.
use {
    super::{
        Field,
        Preview,
        thrift::{Kind, Reader},
    },
    anyhow::{Result, bail, ensure},
    std::io::SeekFrom,
    tokio::io::{AsyncRead, AsyncReadExt, AsyncSeek, AsyncSeekExt},
};

/// Largest footer read.
const MAX_FOOTER_BYTES: u32 = 4 * 1024 * 1024;
const MAGIC: &[u8; 4] = b"PAR1";

/// One schema element of the footer.
struct Element {
    name:     String,
    physical: Option<i64>,
    children: usize,
}

/// The leaf columns and declared rows of a Parquet file. Only the footer is
/// read.
pub(crate) async fn schema(
    mut file: impl AsyncRead + AsyncSeek + Unpin,
    size: u64,
) -> Result<Preview> {
    ensure!(
        size >= 12,
        "Parquet file is shorter than its framing"
    );
    let mut tail = [0u8; 8];
    file.seek(SeekFrom::End(-8)).await?;
    file.read_exact(&mut tail).await?;
    ensure!(
        &tail[4..] == MAGIC,
        "Parquet file lacks its closing PAR1 marker"
    );
    let length = u32::from_le_bytes(tail[..4].try_into()?);
    ensure!(
        length <= MAX_FOOTER_BYTES && u64::from(length) + 12 <= size,
        "Parquet footer of {length} bytes exceeds the {MAX_FOOTER_BYTES} byte \
         budget or the file"
    );
    file.seek(SeekFrom::End(-8 - i64::from(length))).await?;
    let mut footer = vec![0u8; length as usize]; // bounded: MAX_FOOTER_BYTES.
    file.read_exact(&mut footer).await?;
    decode(&footer)
}

fn decode(footer: &[u8]) -> Result<Preview> {
    let mut reader = Reader::new(footer);
    let mut elements = Vec::new(); // bounded: footer bytes.
    let mut rows = None;
    let mut previous = 0;
    while let Some((id, kind)) = reader.field(&mut previous)? {
        match (id, kind) {
            (2, Kind::List) => {
                let (element, size) = reader.list()?;
                ensure!(
                    element == Kind::Struct,
                    "Parquet schema must list structs"
                );
                for _ in 0..size {
                    elements.push(element_of(&mut reader)?);
                }
            },
            (3, Kind::I64) => rows = Some(u64::try_from(reader.integer()?)?),
            (_, kind) => reader.skip(kind)?,
        }
    }
    let mut preview = Preview { rows, ..Preview::default() };
    let Some((root, rest)) = elements.split_first() else {
        bail!("Parquet footer has no schema")
    };
    let mut path = Vec::new(); // bounded: schema depth.
    let mut remaining = vec![root.children]; // bounded: schema depth.
    for element in rest {
        while remaining.last() == Some(&0) {
            remaining.pop();
            path.pop();
        }
        let Some(open) = remaining.last_mut() else {
            bail!("Parquet schema has more elements than its root declares")
        };
        *open -= 1;
        if element.children > 0 {
            path.push(element.name.as_str());
            remaining.push(element.children);
            continue;
        }
        let name = path
            .iter()
            .copied()
            .chain([element.name.as_str()])
            .collect::<Vec<_>>()
            .join(".");
        if !preview.push(Field { name, kind: element.physical.map(physical) }) {
            break;
        }
    }
    Ok(preview)
}

fn element_of(reader: &mut Reader<'_>) -> Result<Element> {
    let mut element = Element {
        name:     String::new(),
        physical: None,
        children: 0,
    };
    let mut previous = 0;
    while let Some((id, kind)) = reader.field(&mut previous)? {
        match (id, kind) {
            (1, Kind::I32) => element.physical = Some(reader.integer()?),
            (4, Kind::Binary) => {
                element.name = String::from_utf8(reader.binary()?.to_vec())?
            },
            (5, Kind::I32) => {
                element.children = usize::try_from(reader.integer()?)?
            },
            (_, kind) => reader.skip(kind)?,
        }
    }
    ensure!(
        !element.name.is_empty(),
        "Parquet schema element has no name"
    );
    Ok(element)
}

fn physical(code: i64) -> String {
    match code {
        0 => "BOOLEAN",
        1 => "INT32",
        2 => "INT64",
        3 => "INT96",
        4 => "FLOAT",
        5 => "DOUBLE",
        6 => "BYTE_ARRAY",
        7 => "FIXED_LEN_BYTE_ARRAY",
        _ => return format!("type {code}"),
    }
    .into()
}
