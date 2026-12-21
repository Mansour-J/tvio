//! Writes the one kind of zip file an APK needs: nothing compressed, everything aligned, so
//! Android can use code and pictures straight from the file instead of unpacking them.

pub struct Zip {
    out: Vec<u8>,
    directory: Vec<u8>,
    count: u16,
}

/// 1 January 1980, the zip format's zero. A real time would make every build different.
const DATE: u16 = 0x0021;

impl Zip {
    pub fn new() -> Self {
        Self { out: Vec::new(), directory: Vec::new(), count: 0 }
    }

    /// Adds a file whose contents start at a multiple of `align`.
    pub fn add(&mut self, name: &str, data: &[u8], align: usize) {
        let at = self.out.len() as u32;
        let size = data.len() as u32;
        // Shared by both headers: version, flags (names are UTF-8), stored, time and date.
        let mut common = Vec::new();
        for v in [10u16, 0x0800, 0, 0, DATE] {
            common.extend(v.to_le_bytes());
        }
        for v in [crc32fast::hash(data), size, size] {
            common.extend(v.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());

        // Android's own padding field: an identifier, a length, the alignment, then zeros.
        let start = self.out.len() + 30 + name.len() + 6;
        let padding = start.next_multiple_of(align) - start;
        let mut extra = Vec::new();
        for v in [0xd935u16, 2 + padding as u16, align as u16] {
            extra.extend(v.to_le_bytes());
        }
        extra.resize(6 + padding, 0);

        self.out.extend(0x0403_4b50u32.to_le_bytes());
        self.out.extend(&common);
        self.out.extend((extra.len() as u16).to_le_bytes());
        self.out.extend(name.as_bytes());
        self.out.extend(extra);
        self.out.extend(data);

        self.directory.extend(0x0201_4b50u32.to_le_bytes());
        self.directory.extend(10u16.to_le_bytes());
        self.directory.extend(common);
        // No extra field, comment, disk number or attributes.
        self.directory.extend([0; 12]);
        self.directory.extend(at.to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.count += 1;
    }

    pub fn finish(mut self) -> Vec<u8> {
        let at = self.out.len() as u32;
        let size = self.directory.len() as u32;
        self.out.extend(self.directory);
        self.out.extend(0x0605_4b50u32.to_le_bytes());
        for v in [0, 0, self.count, self.count] {
            self.out.extend(v.to_le_bytes());
        }
        self.out.extend(size.to_le_bytes());
        self.out.extend(at.to_le_bytes());
        self.out.extend(0u16.to_le_bytes());
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contents_start_where_asked() {
        let mut z = Zip::new();
        z.add("a.txt", b"hello", 4);
        z.add("lib/x/libtvio.so", &[7; 100], 16384);
        z.add("b", b"", 4);
        let out = z.finish();
        let find = |what: &[u8]| out.windows(what.len()).position(|w| w == what).unwrap();
        assert_eq!(find(b"hello") % 4, 0);
        assert_eq!(find(&[7; 100]), 16384);
        // The end record points back at the directory, which lists all three.
        let end = &out[out.len() - 22..];
        assert_eq!(u16::from_le_bytes([end[10], end[11]]), 3);
        let at = u32::from_le_bytes(end[16..20].try_into().unwrap()) as usize;
        assert_eq!(out[at..at + 4], 0x0201_4b50u32.to_le_bytes());
    }
}
