//! Huffman decoding of the entropy-coded segment.

use super::Error;

/// Table K.3: DC differences of luma. Sixteen code counts, then the symbols.
const DC_LUMA: &[u8] = &[
    0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
    0x08, 0x09, 0x0a, 0x0b,
];

/// Table K.4: DC differences of chroma.
const DC_CHROMA: &[u8] = &[
    0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
    0x08, 0x09, 0x0a, 0x0b,
];

/// Table K.5: AC coefficients of luma.
const AC_LUMA: &[u8] = &[
    0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125, 0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05,
    0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1,
    0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a,
    0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38,
    0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
    0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78,
    0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97,
    0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5,
    0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3,
    0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9,
    0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// Table K.6: AC coefficients of chroma.
const AC_CHROMA: &[u8] = &[
    0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119, 0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05,
    0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42,
    0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24,
    0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37,
    0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57,
    0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77,
    0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95,
    0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3,
    0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
    0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8,
    0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// Number of leading code bits resolved by one table lookup. Longer codes are rare.
/// More bits cost memory for every table and did not make decoding faster in measurements.
const FAST_BITS: u32 = 6;

/// What a Huffman table is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Sizes of DC differences.
    Dc,
    /// Run lengths and sizes of AC coefficients.
    Ac,
}

/// A canonical Huffman code. The symbols stay in the image.
#[derive(Debug, Clone, Copy)]
pub struct Table<'a> {
    /// Code length and symbol for every possible [`FAST_BITS`]-bit prefix. Length 0 marks a
    /// prefix that belongs to a longer code, or to none.
    fast: [(u8, u8); 1 << FAST_BITS],
    /// For each code length, the first 16-bit value that belongs to a longer code. Codes are
    /// left-aligned to 16 bits.
    limits: [u32; 17],
    /// For each code length, the offset from a code to its index in `symbols`, modulo 2^16.
    offsets: [u16; 17],
    /// Symbols in order of their codes.
    symbols: &'a [u8],
}

impl<'a> Table<'a> {
    /// Builds a table from a DHT definition: sixteen code counts, then the symbols.
    ///
    /// Returns the table and the number of bytes used.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] if symbols are missing, [`Error::Corrupt`] if the counts do not
    /// describe a prefix code.
    pub fn parse(definition: &'a [u8]) -> Result<(Self, usize), Error> {
        let (counts, rest) = definition.split_at_checked(16).ok_or(Error::Truncated)?;
        let total = counts.iter().map(|&count| usize::from(count)).sum();
        let symbols = rest.get(..total).ok_or(Error::Truncated)?;

        let mut table = Self {
            fast: [(0, 0); 1 << FAST_BITS],
            limits: [0; 17],
            offsets: [0; 17],
            symbols,
        };
        table.assign_codes(counts)?;

        Ok((table, 16 + total))
    }

    /// The table that applies when the stream defines none: Annex K for luma or chroma.
    pub fn standard(class: Class, chroma: bool) -> Self {
        let definition = match (class, chroma) {
            (Class::Dc, false) => DC_LUMA,
            (Class::Dc, true) => DC_CHROMA,
            (Class::Ac, false) => AC_LUMA,
            (Class::Ac, true) => AC_CHROMA,
        };

        Self::parse(definition)
            .expect("the standard tables are valid")
            .0
    }

    /// Assigns consecutive codes to the symbols, shortest codes first (T.81, Annex C).
    fn assign_codes(&mut self, counts: &[u8]) -> Result<(), Error> {
        let mut code = 0_u32;
        let mut index = 0_u16;

        for (length, &count) in (1_u32..).zip(counts) {
            let slot = length as usize;
            self.offsets[slot] = index.wrapping_sub(low_bits(code));

            for _ in 0..count {
                self.fill_fast(code, length, self.symbols[usize::from(index)]);
                code += 1;
                index += 1;
            }

            if code > 1 << length {
                return Err(Error::Corrupt("Huffman code counts"));
            }

            self.limits[slot] = code << (16 - length);
            code <<= 1;
        }

        Ok(())
    }

    /// Registers a code for every lookup prefix that starts with it.
    fn fill_fast(&mut self, code: u32, length: u32, symbol: u8) {
        if length > FAST_BITS {
            return;
        }

        let spare = FAST_BITS - length;
        let first = (code << spare) as usize;
        let entry = (length.to_le_bytes()[0], symbol);

        // Out of range only for over-full code counts, which `assign_codes` rejects.
        if let Some(prefixes) = self.fast.get_mut(first..first + (1 << spare)) {
            prefixes.fill(entry);
        }
    }

    /// Finds the code at the start of `window`, the next 16 bits of the stream.
    ///
    /// Returns the code length and the symbol, or `None` if no code matches.
    fn lookup(&self, window: u32) -> Option<(u32, u8)> {
        let (length, symbol) = self.fast[(window >> (16 - FAST_BITS)) as usize];
        if length > 0 {
            return Some((u32::from(length), symbol));
        }

        let length = (FAST_BITS + 1..=16).find(|&length| window < self.limits[length as usize])?;
        let code = low_bits(window >> (16 - length));
        let index = code.wrapping_add(self.offsets[length as usize]);

        Some((length, *self.symbols.get(usize::from(index))?))
    }
}

/// The lower 16 bits of a value.
fn low_bits(value: u32) -> u16 {
    let [low, high, ..] = value.to_le_bytes();

    u16::from_le_bytes([low, high])
}

/// Reads bits from an entropy-coded segment and removes the byte stuffing.
#[derive(Debug)]
pub struct BitReader<'a> {
    /// Bytes from the start of the segment to the end of the image.
    data: &'a [u8],
    /// Next byte to load. Stays on a marker once it reaches one.
    position: usize,
    /// Loaded bits that are not consumed yet, right-aligned. A 32-bit word keeps this fast
    /// on microcontrollers.
    buffer: u32,
    /// Number of valid bits in `buffer`.
    available: u32,
    /// Bits handed out so far, modulo 2^32.
    consumed: u32,
}

impl<'a> BitReader<'a> {
    /// Starts at the first byte after a scan header.
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            position: 0,
            buffer: 0,
            available: 0,
            consumed: 0,
        }
    }

    /// Bits handed out so far, without stuffing and modulo 2^32.
    pub fn consumed(&self) -> u32 {
        self.consumed
    }

    /// Reads one Huffman-coded symbol.
    ///
    /// # Errors
    ///
    /// [`Error::Corrupt`] if no code matches, [`Error::Truncated`] at the end of the segment.
    pub fn symbol(&mut self, table: &Table) -> Result<u8, Error> {
        self.fill();
        let window = self.peek(16);

        match table.lookup(window) {
            Some((length, symbol)) => {
                self.consume(length)?;
                Ok(symbol)
            }
            None if self.available < 16 => Err(Error::Truncated),
            None => Err(Error::Corrupt("Huffman code")),
        }
    }

    /// Reads a signed value of `size` bits, at most 11 (T.81, EXTEND).
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] at the end of the segment.
    pub fn signed(&mut self, size: u8) -> Result<i16, Error> {
        if size == 0 {
            return Ok(0);
        }

        self.fill();
        let value = self.peek(u32::from(size));
        self.consume(u32::from(size))?;

        let value = i16::try_from(value).expect("at most 11 bits");
        let is_negative = value < 1 << (size - 1);

        Ok(if is_negative {
            value - (1 << size) + 1
        } else {
            value
        })
    }

    /// Skips the padding bits and the restart marker that end a restart interval.
    ///
    /// # Errors
    ///
    /// [`Error::Corrupt`] if the next marker is not a restart marker or data is left over.
    pub fn restart(&mut self) -> Result<(), Error> {
        self.fill();

        let marker = self.data.get(self.position + 1).ok_or(Error::Truncated)?;
        if self.available >= 8 || !(0xd0..=0xd7).contains(marker) {
            return Err(Error::Corrupt("restart interval"));
        }

        self.position += 2;
        self.buffer = 0;
        self.available = 0;

        Ok(())
    }

    /// Loads whole bytes until at least 25 bits are available or a marker is reached.
    fn fill(&mut self) {
        while self.available <= 24 {
            let Some(&byte) = self.data.get(self.position) else {
                return;
            };

            if byte == 0xff {
                match self.data.get(self.position + 1) {
                    Some(0x00) => self.position += 1,
                    // Optional fill byte in front of a marker.
                    Some(0xff) => {
                        self.position += 1;
                        continue;
                    }
                    _ => return,
                }
            }

            self.position += 1;
            self.buffer = self.buffer << 8 | u32::from(byte);
            self.available += 8;
        }
    }

    /// The next `count` bits, padded with zeros past the end. `count` is at most 16.
    fn peek(&self, count: u32) -> u32 {
        let aligned = if self.available >= count {
            self.buffer >> (self.available - count)
        } else {
            self.buffer << (count - self.available)
        };

        aligned & ((1 << count) - 1)
    }

    /// Marks bits as used.
    fn consume(&mut self, count: u32) -> Result<(), Error> {
        self.available = self.available.checked_sub(count).ok_or(Error::Truncated)?;
        self.consumed = self.consumed.wrapping_add(count);

        Ok(())
    }
}
