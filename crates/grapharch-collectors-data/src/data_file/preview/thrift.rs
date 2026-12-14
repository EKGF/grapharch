//! The subset of the Thrift compact protocol that Parquet footers use.
use anyhow::{Result, bail, ensure};

/// Deepest nesting of structs, lists and maps skipped.
const MAX_DEPTH: usize = 32;

/// A compact-protocol value type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    True,
    False,
    Byte,
    I16,
    I32,
    I64,
    Double,
    Binary,
    List,
    Set,
    Map,
    Struct,
}

impl Kind {
    fn of(nibble: u8) -> Result<Self> {
        Ok(match nibble {
            1 => Self::True,
            2 => Self::False,
            3 => Self::Byte,
            4 => Self::I16,
            5 => Self::I32,
            6 => Self::I64,
            7 => Self::Double,
            8 => Self::Binary,
            9 => Self::List,
            10 => Self::Set,
            11 => Self::Map,
            12 => Self::Struct,
            other => bail!("invalid Thrift compact type {other}"),
        })
    }
}

/// A cursor over one encoded struct.
pub(super) struct Reader<'a> {
    bytes:    &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self { Self { bytes, position: 0 } }

    fn byte(&mut self) -> Result<u8> {
        let byte = *self
            .bytes
            .get(self.position)
            .ok_or_else(|| anyhow::anyhow!("truncated Thrift data"))?;
        self.position += 1;
        Ok(byte)
    }

    fn varint(&mut self) -> Result<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        bail!("Thrift varint exceeds 64 bits")
    }

    pub(super) fn integer(&mut self) -> Result<i64> {
        let raw = self.varint()?;
        Ok((raw >> 1) as i64 ^ -((raw & 1) as i64))
    }

    pub(super) fn binary(&mut self) -> Result<&'a [u8]> {
        let length = usize::try_from(self.varint()?)?;
        let end = self
            .position
            .checked_add(length)
            .filter(|end| *end <= self.bytes.len());
        let end =
            end.ok_or_else(|| anyhow::anyhow!("truncated Thrift binary"))?;
        let value = &self.bytes[self.position..end];
        self.position = end;
        Ok(value)
    }

    /// The next field of the current struct, or `None` at its end.
    pub(super) fn field(
        &mut self,
        previous: &mut i16,
    ) -> Result<Option<(i16, Kind)>> {
        let header = self.byte()?;
        if header == 0 {
            return Ok(None);
        }
        let delta = header >> 4;
        let id = if delta == 0 {
            i16::try_from(self.integer()?)?
        } else {
            *previous + i16::from(delta)
        };
        *previous = id;
        Ok(Some((id, Kind::of(header & 0x0f)?)))
    }

    /// The element type and length of a list or set.
    pub(super) fn list(&mut self) -> Result<(Kind, usize)> {
        let header = self.byte()?;
        let size = match header >> 4 {
            15 => usize::try_from(self.varint()?)?,
            short => usize::from(short),
        };
        ensure!(
            size <= self.bytes.len(),
            "Thrift list longer than its data"
        );
        Ok((Kind::of(header & 0x0f)?, size))
    }

    pub(super) fn skip(&mut self, kind: Kind) -> Result<()> {
        self.skip_at(kind, 0)
    }

    fn skip_at(&mut self, kind: Kind, depth: usize) -> Result<()> {
        ensure!(depth <= MAX_DEPTH, "Thrift data nests too deeply");
        match kind {
            Kind::True | Kind::False => {},
            Kind::Byte => {
                self.byte()?;
            },
            Kind::I16 | Kind::I32 | Kind::I64 => {
                self.varint()?;
            },
            Kind::Double => {
                for _ in 0..8 {
                    self.byte()?;
                }
            },
            Kind::Binary => {
                self.binary()?;
            },
            Kind::List | Kind::Set => {
                let (element, size) = self.list()?;
                for _ in 0..size {
                    self.skip_element(element, depth + 1)?;
                }
            },
            Kind::Map => {
                let size = usize::try_from(self.varint()?)?;
                if size > 0 {
                    let types = self.byte()?;
                    let (key, value) =
                        (Kind::of(types >> 4)?, Kind::of(types & 0x0f)?);
                    for _ in 0..size {
                        self.skip_element(key, depth + 1)?;
                        self.skip_element(value, depth + 1)?;
                    }
                }
            },
            Kind::Struct => {
                let mut previous = 0;
                while let Some((_, kind)) = self.field(&mut previous)? {
                    self.skip_at(kind, depth + 1)?;
                }
            },
        }
        Ok(())
    }

    /// Collection elements encode booleans as a whole byte.
    fn skip_element(&mut self, kind: Kind, depth: usize) -> Result<()> {
        if matches!(kind, Kind::True | Kind::False) {
            self.byte()?;
            return Ok(());
        }
        self.skip_at(kind, depth)
    }
}
