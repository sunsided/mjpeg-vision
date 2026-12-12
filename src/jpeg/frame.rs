//! Whole frames in memory, for the analysis that needs them.

use super::{Block, CodedBlock, Decoder, Error};

/// One decoded frame: coefficients of all components, no pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Width in pixels, at least 1.
    pub width: u16,
    /// Height in pixels, at least 1.
    pub height: u16,
    /// Components in the order of the frame header: luma first, then Cb and Cr if present.
    /// Never empty.
    components: Vec<Component>,
}

impl Frame {
    /// Decodes a single JPEG image, for example one range found by [`split`](crate::split).
    ///
    /// Huffman tables may be missing, as is common in Motion JPEG. The standard tables of
    /// ITU-T T.81 Annex K take their place.
    ///
    /// # Errors
    ///
    /// - [`Error::Truncated`] if the data ends early.
    /// - [`Error::Corrupt`] if the data contradicts itself.
    /// - [`Error::Unsupported`] for anything but 8-bit sequential Huffman coding in one scan.
    pub fn decode(image: &[u8]) -> Result<Self, Error> {
        let mut decoder = Decoder::new(image)?;
        let (width, height) = decoder.size();
        let mut components: Vec<_> = (0..decoder.components())
            .map(|index| Component::empty(decoder.grid(index), *decoder.table(index)))
            .collect();

        for block in &mut decoder {
            let block = block?;
            components[block.component].store(&block);
        }

        Ok(Self {
            width,
            height,
            components,
        })
    }

    /// The brightness component, which all analysis in this crate works on.
    #[must_use]
    pub fn luma(&self) -> &Component {
        &self.components[0]
    }

    /// All components in the order of the frame header: luma first, then Cb and Cr if present.
    #[must_use]
    pub fn components(&self) -> &[Component] {
        &self.components
    }
}

/// The blocks of one colour component, with everything needed to interpret them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    /// Blocks per row, without the padding that interleaved scans add. At least 1.
    blocks_wide: usize,
    /// Rows of blocks, without padding. At least 1.
    blocks_high: usize,
    /// Quantization step per coefficient in natural order. Never zero.
    table: [u16; 64],
    /// Blocks row by row, `blocks_wide * blocks_high` of them.
    blocks: Vec<Block>,
    /// Entropy-coded size of each block in bits, parallel to `blocks`.
    bits: Vec<u16>,
}

impl Component {
    /// A grid of zeros to be filled by [`Component::store`].
    fn empty((blocks_wide, blocks_high): (usize, usize), table: [u16; 64]) -> Self {
        let count = blocks_wide * blocks_high;

        Self {
            blocks_wide,
            blocks_high,
            table,
            blocks: vec![[0; 64]; count],
            bits: vec![0; count],
        }
    }

    /// Puts a decoded block into its place.
    fn store(&mut self, block: &CodedBlock) {
        let index = block.y * self.blocks_wide + block.x;

        self.blocks[index] = block.coefficients;
        self.bits[index] = block.bits;
    }

    /// Builds a component from coefficients of another source, such as a hardware decoder.
    /// The coded sizes are zero.
    ///
    /// Returns `None` if the grid is empty, if `blocks` does not fill it exactly, or if
    /// `table` contains a zero.
    #[must_use]
    pub fn new(blocks_wide: usize, table: [u16; 64], blocks: Vec<Block>) -> Option<Self> {
        let fills_grid = !blocks.is_empty() && blocks.len().checked_rem(blocks_wide) == Some(0);

        (fills_grid && !table.contains(&0)).then(|| Self {
            blocks_wide,
            blocks_high: blocks.len() / blocks_wide,
            table,
            bits: vec![0; blocks.len()],
            blocks,
        })
    }

    /// Blocks per row.
    #[must_use]
    pub fn blocks_wide(&self) -> usize {
        self.blocks_wide
    }

    /// Rows of blocks.
    #[must_use]
    pub fn blocks_high(&self) -> usize {
        self.blocks_high
    }

    /// Quantization step of each coefficient in natural order. Cameras may change it from
    /// frame to frame.
    #[must_use]
    pub fn table(&self) -> &[u16; 64] {
        &self.table
    }

    /// The quantized blocks, row by row.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Entropy-coded size of each block in bits, parallel to [`Component::blocks`].
    ///
    /// This is the price the encoder paid for the spatial detail of the block. Nothing in
    /// this crate derives motion from it; `PATENTS.md` explains why.
    #[must_use]
    pub fn bits(&self) -> &[u16] {
        &self.bits
    }

    /// Whether both components have the same number of blocks in each direction.
    #[must_use]
    pub fn same_grid(&self, other: &Self) -> bool {
        (self.blocks_wide, self.blocks_high) == (other.blocks_wide, other.blocks_high)
    }
}
