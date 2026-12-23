//! A little-endian reader over a slice that refuses to run past its end: how the Overwatch reads
//! the binary files Unreal writes, a pak's index (`lading`) and a save game (`gvas`). Each says what
//! it's reading, so a short file is reported as that file's part ending early.

/// The slice ended before what was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndsEarly {
    /// What was being read: "footer", "save file".
    pub what: &'static str,
    /// How far in.
    pub at: usize,
}

pub struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
    what: &'static str,
}

impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8], what: &'static str) -> Cursor<'a> {
        Cursor { bytes, at: 0, what }
    }

    /// What's being read, as `new` was told.
    pub fn what(&self) -> &'static str {
        self.what
    }

    /// How far in the reader is.
    pub fn at(&self) -> usize {
        self.at
    }

    /// Bytes left after where the reader is.
    pub fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], EndsEarly> {
        let bytes: &'a [u8] = self.bytes;
        let end = self.at.checked_add(n).filter(|end| *end <= bytes.len()).ok_or(EndsEarly { what: self.what, at: self.at })?;
        let taken = &bytes[self.at..end];
        self.at = end;
        Ok(taken)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], EndsEarly> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    pub fn u8(&mut self) -> Result<u8, EndsEarly> {
        Ok(self.take(1)?[0])
    }

    pub fn i32(&mut self) -> Result<i32, EndsEarly> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Result<u32, EndsEarly> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn i64(&mut self) -> Result<i64, EndsEarly> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Result<u64, EndsEarly> {
        Ok(u64::from_le_bytes(self.array()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_little_endian_and_a_short_slice_says_where() {
        let mut cursor = Cursor::new(&[1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 9], "test");
        assert_eq!((cursor.i32(), cursor.i32(), cursor.left()), (Ok(1), Ok(-1), 1));
        assert_eq!(cursor.u32(), Err(EndsEarly { what: "test", at: 8 }));
        assert_eq!(cursor.u8(), Ok(9), "a refused read takes nothing");
    }
}
