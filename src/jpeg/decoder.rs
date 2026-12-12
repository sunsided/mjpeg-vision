//! The scan: blocks one after the other, without a heap.

use super::headers::{Declaration, Headers, MAX_COMPONENTS};
use super::huffman::{BitReader, Table};
use super::{Block, Error};
use crate::ZIGZAG;

/// One block as it comes out of the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodedBlock {
    /// Index of the component: 0 for brightness, 1 and 2 for the colour differences.
    pub component: usize,
    /// Column in the block grid of the component.
    pub x: usize,
    /// Row in the block grid of the component.
    pub y: usize,
    /// Quantized coefficients in natural order, with an absolute DC value.
    pub coefficients: Block,
    /// Entropy-coded size in bits.
    pub bits: u16,
}

/// Reads the blocks of one image in the order of the stream.
///
/// The decoder works on a few kilobytes of its own and never allocates. It borrows the
/// compressed image, which has to be in memory as a whole. As an iterator it yields every
/// block that carries image content, for all components in turn, and ends after the first
/// error.
///
/// ```
/// use mjpeg_vision::Decoder;
///
/// # let image = mjpeg_vision::split(include_bytes!("../../tests/fixtures/420.mjpeg")).next().unwrap();
/// // A grayscale thumbnail with one pixel per block, without any inverse transform.
/// let mut thumbnail = [0_u8; 13 * 8];
/// let decoder = Decoder::new(image)?;
/// let (blocks_wide, _) = decoder.grid(0);
/// let step = i32::from(decoder.table(0)[0]);
///
/// for block in decoder {
///     let block = block?;
///     if block.component == 0 {
///         let mean = i32::from(block.coefficients[0]) * step / 8 + 128;
///         thumbnail[block.y * blocks_wide + block.x] = mean.clamp(0, 255) as u8;
///     }
/// }
/// # assert!(thumbnail.iter().any(|&pixel| pixel > 0));
/// # Ok::<(), mjpeg_vision::Error>(())
/// ```
#[derive(Debug)]
pub struct Decoder<'a> {
    /// Tables and sizes.
    headers: Headers<'a>,
    /// Position in the entropy-coded data.
    reader: BitReader<'a>,
    /// DC value of the previous block of each component.
    predictions: [i16; MAX_COMPONENTS],
    /// Position of the next block.
    cursor: Cursor,
    /// MCUs per row and rows of MCUs.
    mcu_grid: (usize, usize),
}

/// Position of a block in the order of an interleaved scan. The fields are sorted from the
/// slowest to the fastest.
#[derive(Debug, Clone, Copy, Default)]
struct Cursor {
    /// Row of the MCU. Equal to the number of rows at the end of the scan.
    row: usize,
    /// Column of the MCU.
    column: usize,
    /// Index of the component within the MCU.
    component: usize,
    /// Row of the block among those of the component in this MCU.
    v: u8,
    /// Column of the block among those of the component in this MCU.
    h: u8,
}

impl Cursor {
    /// Whether this is the first block of an MCU.
    fn starts_mcu(&self) -> bool {
        (self.component, self.v, self.h) == (0, 0, 0)
    }

    /// Moves to the next block.
    fn advance(&mut self, components: &[Declaration], mcus_wide: usize) {
        let Declaration {
            horizontal,
            vertical,
            ..
        } = components[self.component];

        self.h += 1;
        if self.h < horizontal {
            return;
        }

        self.h = 0;
        self.v += 1;
        if self.v < vertical {
            return;
        }

        self.v = 0;
        self.component += 1;
        if self.component < components.len() {
            return;
        }

        self.component = 0;
        self.column += 1;
        if self.column == mcus_wide {
            self.column = 0;
            self.row += 1;
        }
    }
}

impl<'a> Decoder<'a> {
    /// Reads the headers of an image, for example one found by [`split`](crate::split).
    ///
    /// Huffman tables may be missing, as is common in Motion JPEG. The standard tables of
    /// ITU-T T.81 Annex K take their place.
    ///
    /// # Errors
    ///
    /// - [`Error::Truncated`] if the data ends early or is too short for the declared size.
    /// - [`Error::Corrupt`] if the headers contradict themselves.
    /// - [`Error::Unsupported`] for anything but 8-bit sequential Huffman coding in one scan.
    pub fn new(image: &'a [u8]) -> Result<Self, Error> {
        // Built in place: every move of the decoder would cost a copy on the stack.
        let mut decoder = Self {
            headers: Headers::new(),
            reader: BitReader::new(&[]),
            predictions: [0; MAX_COMPONENTS],
            cursor: Cursor::default(),
            mcu_grid: (0, 0),
        };
        let data = decoder.headers.read(image)?;
        if !decoder.headers.fits_into(data.len()) {
            return Err(Error::Truncated);
        }

        decoder.reader = BitReader::new(data);
        decoder.mcu_grid = decoder.headers.mcu_grid();

        Ok(decoder)
    }

    /// Width and height in pixels, both at least 1.
    #[must_use]
    pub fn size(&self) -> (u16, u16) {
        (self.headers.width, self.headers.height)
    }

    /// Number of components: 1 for grayscale, 3 for colour.
    #[must_use]
    pub fn components(&self) -> usize {
        self.headers.count
    }

    /// Blocks per row and rows of blocks of a component.
    ///
    /// # Panics
    ///
    /// Panics if `component` is not below [`Decoder::components`].
    #[must_use]
    pub fn grid(&self, component: usize) -> (usize, usize) {
        let (blocks_wide, blocks_high) = self.headers.declared()[component].grid;

        (usize::from(blocks_wide), usize::from(blocks_high))
    }

    /// Quantization steps of a component in natural order. Never zero.
    ///
    /// # Panics
    ///
    /// Panics if `component` is not below [`Decoder::components`].
    #[must_use]
    pub fn table(&self, component: usize) -> &[u16; 64] {
        let slot = self.headers.declared()[component].quantization;

        self.headers.quantization[usize::from(slot)]
            .as_ref()
            .expect("the headers are checked to define the tables in use")
    }

    /// Decodes the block at the cursor. `None` for padding.
    fn read_block(&mut self) -> Result<Option<CodedBlock>, Error> {
        if self.cursor.starts_mcu() {
            self.restart_if_due()?;
        }

        let Cursor {
            row,
            column,
            component,
            v,
            h,
        } = self.cursor;
        let declaration = self.headers.components[component];
        let x = column * usize::from(declaration.horizontal) + usize::from(h);
        let y = row * usize::from(declaration.vertical) + usize::from(v);

        let start = self.reader.consumed();
        let coefficients = self.read_coefficients(component)?;
        let bits = self.reader.consumed().wrapping_sub(start);

        let (blocks_wide, blocks_high) = declaration.grid;
        let is_visible = x < usize::from(blocks_wide) && y < usize::from(blocks_high);

        Ok(is_visible.then(|| CodedBlock {
            component,
            x,
            y,
            coefficients,
            bits: u16::try_from(bits).expect("64 coefficients of at most 27 bits"),
        }))
    }

    /// Passes a restart marker if the current MCU follows one.
    fn restart_if_due(&mut self) -> Result<(), Error> {
        let interval = usize::from(self.headers.restart_interval);
        if interval == 0 {
            return Ok(());
        }

        let mcu = self.cursor.row * self.mcu_grid.0 + self.cursor.column;
        if mcu > 0 && mcu % interval == 0 {
            self.reader.restart()?;
            self.predictions = [0; MAX_COMPONENTS];
        }

        Ok(())
    }

    /// Decodes the coefficients of one block and advances the DC prediction.
    fn read_coefficients(&mut self, component: usize) -> Result<Block, Error> {
        let Declaration { dc, ac, .. } = self.headers.components[component];
        let missing = Error::Corrupt("missing Huffman table");
        let dc = self.headers.dc[usize::from(dc)].as_ref().ok_or(missing)?;
        let ac = self.headers.ac[usize::from(ac)].as_ref().ok_or(missing)?;

        let size = self.reader.symbol(dc)?;
        if size > 11 {
            return Err(Error::Corrupt("DC difference"));
        }

        let mut block = [0; 64];
        block[0] = self.predictions[component]
            .checked_add(self.reader.signed(size)?)
            .ok_or(Error::Corrupt("DC value"))?;
        self.predictions[component] = block[0];

        read_ac(&mut self.reader, ac, &mut block)?;

        Ok(block)
    }
}

impl Iterator for Decoder<'_> {
    type Item = Result<CodedBlock, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let (mcus_wide, mcus_high) = self.mcu_grid;

        while self.cursor.row < mcus_high {
            let result = self.read_block();
            self.cursor.advance(self.headers.declared(), mcus_wide);

            match result {
                Ok(None) => {}
                Ok(Some(block)) => return Some(Ok(block)),
                Err(error) => {
                    self.cursor.row = mcus_high;
                    return Some(Err(error));
                }
            }
        }

        None
    }
}

/// Decodes the 63 AC coefficients: pairs of a run of zeros and a value.
fn read_ac(reader: &mut BitReader, table: &Table, block: &mut Block) -> Result<(), Error> {
    let mut position = 1;

    while position < 64 {
        let symbol = reader.symbol(table)?;
        let run = usize::from(symbol >> 4);

        match symbol & 15 {
            0 if run == 15 => position += 16,
            0 => return Ok(()),
            size @ 1..=10 => {
                let index = ZIGZAG
                    .get(position + run)
                    .ok_or(Error::Corrupt("AC run length"))?;
                block[*index] = reader.signed(size)?;
                position += run + 1;
            }
            _ => return Err(Error::Corrupt("AC coefficient")),
        }
    }

    Ok(())
}
