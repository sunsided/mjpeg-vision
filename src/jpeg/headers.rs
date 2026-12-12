//! Marker segments in front of the scan.

use super::Error;
use super::huffman::{Class, Table};
use super::stream::segment_length;
use crate::ZIGZAG;

/// Start of image.
const SOI: u8 = 0xd8;
/// End of image.
const EOI: u8 = 0xd9;
/// Start of scan.
const SOS: u8 = 0xda;
/// Definition of quantization tables.
const DQT: u8 = 0xdb;
/// Definition of Huffman tables. Shares the range of the frame headers.
const DHT: u8 = 0xc4;
/// Definition of the restart interval.
const DRI: u8 = 0xdd;

/// Largest number of components: brightness and two colour differences.
pub const MAX_COMPONENTS: usize = 3;

/// A component as declared in the frame and scan headers.
#[derive(Debug, Clone, Copy, Default)]
pub struct Declaration {
    /// Identifier the scan header refers to.
    id: u8,
    /// Horizontal sampling factor, 1 to 4.
    pub horizontal: u8,
    /// Vertical sampling factor, 1 to 4.
    pub vertical: u8,
    /// Quantization table slot, 0 to 3.
    pub quantization: u8,
    /// Slot of the Huffman table for DC differences, 0 or 1.
    pub dc: u8,
    /// Slot of the Huffman table for AC coefficients, 0 or 1.
    pub ac: u8,
    /// Blocks per row and rows of blocks that carry image content.
    pub grid: (u16, u16),
}

/// Everything learned from the segments in front of the scan. No heap: the size is fixed, and
/// Huffman symbols are borrowed from the image.
#[derive(Debug)]
pub struct Headers<'a> {
    /// Width in pixels. Zero before the frame header.
    pub width: u16,
    /// Height in pixels. Zero before the frame header.
    pub height: u16,
    /// Number of valid entries in `components`: 0 before the frame header, then 1 or 3.
    pub count: usize,
    /// The components in the order of the frame header.
    pub components: [Declaration; MAX_COMPONENTS],
    /// Quantization tables in natural order, by slot.
    pub quantization: [Option<[u16; 64]>; 4],
    /// DC Huffman tables by slot. All slots in use are filled once the scan begins.
    pub dc: [Option<Table<'a>>; 2],
    /// AC Huffman tables by slot. All slots in use are filled once the scan begins.
    pub ac: [Option<Table<'a>>; 2],
    /// MCUs between restart markers, 0 for none.
    pub restart_interval: u16,
}

impl<'a> Headers<'a> {
    /// Starts without any information.
    pub const fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            count: 0,
            components: [Declaration {
                id: 0,
                horizontal: 1,
                vertical: 1,
                quantization: 0,
                dc: 0,
                ac: 0,
                grid: (0, 0),
            }; MAX_COMPONENTS],
            quantization: [None; 4],
            dc: [None; 2],
            ac: [None; 2],
            restart_interval: 0,
        }
    }

    /// Reads all segments up to and including the scan header. Returns the bytes behind it.
    pub fn read(&mut self, image: &'a [u8]) -> Result<&'a [u8], Error> {
        let mut rest = image
            .strip_prefix(&[0xff, SOI])
            .ok_or(Error::Corrupt("missing start marker"))?;

        loop {
            let (marker, segment, behind) = next_segment(rest)?;
            rest = behind;

            match marker {
                DQT => self.read_quantization(segment)?,
                DHT => self.read_huffman(segment)?,
                DRI => self.read_restart_interval(segment)?,
                0xc0 | 0xc1 => self.read_frame(segment)?,
                0xc2 => return Err(Error::Unsupported("progressive coding")),
                0xc3..=0xcf => return Err(Error::Unsupported("lossless or arithmetic coding")),
                SOS => {
                    self.read_scan(segment)?;
                    return Ok(rest);
                }
                EOI => return Err(Error::Corrupt("image without a scan")),
                _ => {}
            }
        }
    }

    /// The components of the image.
    pub fn declared(&self) -> &[Declaration] {
        &self.components[..self.count]
    }

    /// Largest sampling factors: how many blocks an MCU spans in each direction.
    fn mcu_blocks(&self) -> (usize, usize) {
        let horizontal = self.declared().iter().map(|c| c.horizontal).max();
        let vertical = self.declared().iter().map(|c| c.vertical).max();

        (
            usize::from(horizontal.unwrap_or(1)),
            usize::from(vertical.unwrap_or(1)),
        )
    }

    /// MCUs per row and rows of MCUs.
    pub fn mcu_grid(&self) -> (usize, usize) {
        let (horizontal, vertical) = self.mcu_blocks();

        (
            usize::from(self.width).div_ceil(8 * horizontal),
            usize::from(self.height).div_ceil(8 * vertical),
        )
    }

    /// Computes the grids of all components once, because small processors divide slowly.
    fn lay_out(&mut self) {
        let (horizontal, vertical) = self.mcu_blocks();
        let blocks = |size: u16, factor: u8, largest: usize| {
            let samples = (usize::from(size) * usize::from(factor)).div_ceil(largest);
            u16::try_from(samples.div_ceil(8)).expect("fewer blocks than pixels")
        };

        for component in &mut self.components[..self.count] {
            component.grid = (
                blocks(self.width, component.horizontal, horizontal),
                blocks(self.height, component.vertical, vertical),
            );
        }
    }

    /// Whether `bytes` can hold the whole scan. Every block takes at least two bits. Callers
    /// that allocate by the declared size are safe from tiny files that claim to be huge.
    pub fn fits_into(&self, bytes: usize) -> bool {
        let (mcus_wide, mcus_high) = self.mcu_grid();
        let blocks = self.declared().iter().map(|c| c.horizontal * c.vertical);
        let per_mcu: usize = blocks.map(usize::from).sum();

        (mcus_wide * mcus_high)
            .checked_mul(per_mcu)
            .is_some_and(|blocks| blocks <= bytes.saturating_mul(4))
    }

    /// Reads one or more quantization tables.
    fn read_quantization(&mut self, mut segment: &[u8]) -> Result<(), Error> {
        while let Some((&spec, rest)) = segment.split_first() {
            let size = match spec >> 4 {
                0 => 64,
                1 => 128,
                _ => return Err(Error::Corrupt("quantization table precision")),
            };
            let (steps, rest) = rest.split_at_checked(size).ok_or(Error::Truncated)?;
            let slot = self.quantization.get_mut(usize::from(spec & 15));

            *slot.ok_or(Error::Corrupt("quantization table slot"))? = Some(quantization(steps)?);
            segment = rest;
        }

        Ok(())
    }

    /// Reads one or more Huffman tables.
    fn read_huffman(&mut self, mut segment: &'a [u8]) -> Result<(), Error> {
        while let Some((&spec, rest)) = segment.split_first() {
            let tables = match spec >> 4 {
                0 => &mut self.dc,
                1 => &mut self.ac,
                _ => return Err(Error::Corrupt("Huffman table class")),
            };
            let slot = tables.get_mut(usize::from(spec & 15));
            let (table, used) = Table::parse(rest)?;

            *slot.ok_or(Error::Unsupported("more than two Huffman tables per class"))? =
                Some(table);
            segment = &rest[used..];
        }

        Ok(())
    }

    /// Reads the distance between restart markers.
    fn read_restart_interval(&mut self, segment: &[u8]) -> Result<(), Error> {
        let bytes = segment
            .try_into()
            .map_err(|_| Error::Corrupt("restart interval length"))?;
        self.restart_interval = u16::from_be_bytes(bytes);

        Ok(())
    }

    /// Reads the size of the frame and its components.
    fn read_frame(&mut self, segment: &[u8]) -> Result<(), Error> {
        let &[precision, h1, h0, w1, w0, count, ref specs @ ..] = segment else {
            return Err(Error::Corrupt("frame header length"));
        };
        self.height = u16::from_be_bytes([h1, h0]);
        self.width = u16::from_be_bytes([w1, w0]);
        self.count = usize::from(count);

        if precision != 8 {
            return Err(Error::Unsupported("sample precision other than 8 bits"));
        }
        if self.width == 0 || self.height == 0 {
            return Err(Error::Unsupported(
                "image size missing from the frame header",
            ));
        }
        if !matches!(count, 1 | 3) {
            return Err(Error::Unsupported("number of components other than 1 or 3"));
        }
        if specs.len() != self.count * 3 {
            return Err(Error::Corrupt("frame header length"));
        }

        for (component, spec) in self.components.iter_mut().zip(specs.chunks_exact(3)) {
            *component = declaration(spec[0], spec[1], spec[2])?;
        }

        // A lone component is not interleaved: its blocks are coded row by row, whatever
        // sampling factors the header declares.
        if self.count == 1 {
            self.components[0].horizontal = 1;
            self.components[0].vertical = 1;
        }

        self.lay_out();

        Ok(())
    }

    /// Reads the scan header and fills the gaps that the scan may leave to the defaults.
    fn read_scan(&mut self, segment: &[u8]) -> Result<(), Error> {
        if self.count == 0 {
            return Err(Error::Corrupt("scan without a frame header"));
        }

        let selectors = scan_selectors(segment, self.count)?.chunks_exact(2);
        for (component, selector) in self.components.iter_mut().zip(selectors) {
            if component.id != selector[0] {
                return Err(Error::Unsupported(
                    "scan order differs from the frame header",
                ));
            }
            if self.quantization[usize::from(component.quantization)].is_none() {
                return Err(Error::Corrupt("missing quantization table"));
            }

            (component.dc, component.ac) = (selector[1] >> 4, selector[1] & 15);
            require_table(&mut self.dc, Class::Dc, component.dc)?;
            require_table(&mut self.ac, Class::Ac, component.ac)?;
        }

        Ok(())
    }
}

/// Fills an empty slot with the standard table: slot 0 for luma, slot 1 for chroma.
fn require_table(tables: &mut [Option<Table>; 2], class: Class, slot: u8) -> Result<(), Error> {
    tables
        .get_mut(usize::from(slot))
        .ok_or(Error::Unsupported("more than two Huffman tables per class"))?
        .get_or_insert_with(|| Table::standard(class, slot == 1));

    Ok(())
}

/// Splits the next marker segment off `data`: its marker, its payload and what follows.
fn next_segment(data: &[u8]) -> Result<(u8, &[u8], &[u8]), Error> {
    let fill = data.iter().take_while(|&&byte| byte == 0xff).count();
    let (&marker, rest) = data[fill..].split_first().ok_or(Error::Truncated)?;
    if fill == 0 {
        return Err(Error::Corrupt("expected a marker"));
    }
    if marker == EOI {
        return Ok((marker, &[], rest));
    }

    let declared = rest.get(..2).ok_or(Error::Truncated)?;
    let length = segment_length(declared).ok_or(Error::Corrupt("segment length"))?;
    let (segment, rest) = rest.split_at_checked(length).ok_or(Error::Truncated)?;

    Ok((marker, &segment[2..], rest))
}

/// Sorts 8- or 16-bit quantization steps from zigzag into natural order.
fn quantization(steps: &[u8]) -> Result<[u16; 64], Error> {
    let width = steps.len() / 64;
    let mut table = [0; 64];

    for (bytes, &index) in steps.chunks_exact(width).zip(&ZIGZAG) {
        table[index] = bytes
            .iter()
            .fold(0, |step, &byte| step << 8 | u16::from(byte));
    }

    if table.contains(&0) {
        return Err(Error::Corrupt("quantization step of zero"));
    }

    Ok(table)
}

/// Validates one component of the frame header.
fn declaration(id: u8, sampling: u8, table: u8) -> Result<Declaration, Error> {
    let (horizontal, vertical) = (sampling >> 4, sampling & 15);

    if !(1..=4).contains(&horizontal) || !(1..=4).contains(&vertical) {
        return Err(Error::Corrupt("sampling factor"));
    }
    if table > 3 {
        return Err(Error::Corrupt("quantization table slot"));
    }

    Ok(Declaration {
        id,
        horizontal,
        vertical,
        quantization: table,
        dc: 0,
        ac: 0,
        grid: (0, 0),
    })
}

/// Validates the scan header and returns its component selectors: pairs of component
/// identifier and Huffman table slots.
fn scan_selectors(segment: &[u8], components: usize) -> Result<&[u8], Error> {
    let (&count, rest) = segment
        .split_first()
        .ok_or(Error::Corrupt("scan header length"))?;
    if usize::from(count) != components {
        return Err(Error::Unsupported("components in separate scans"));
    }

    let (selectors, spectral) = rest
        .split_at_checked(2 * components)
        .ok_or(Error::Corrupt("scan header length"))?;
    if spectral != [0, 63, 0] {
        return Err(Error::Corrupt("spectral selection of a sequential scan"));
    }

    Ok(selectors)
}
