//! The raw upload of a tile: how many bytes cross to the graphics card, how they are laid
//! out in 32-bit words, and the numbers the `unpack` shader needs. No GPU is used here.

use bytemuck::{Pod, Zeroable};
use rvox_core::{Error, IntensityWindow, Result};
use rvox_features::RawBlock;

/// Bytes that cross to the GPU for the values of one tile of `voxels` voxels with
/// `bytes_per_voxel` bytes each: 1 (8-bit scan), 2 (16-bit scan) or 4 (float block).
///
/// Formula: `ceil(voxels * bytes_per_voxel / 4) * 4`, that is, the size of the values rounded
/// up to whole 32-bit words, because the card reads the data as words. Example: 5 voxels of
/// 8 bit are 5 bytes, sent as 2 words = 8 bytes; 1 000 000 voxels are 1 000 000 bytes (8 bit),
/// 2 000 000 bytes (16 bit) or 4 000 000 bytes (float). The small numbers that describe the
/// filters and passes are not counted.
pub fn upload_bytes(voxels: u64, bytes_per_voxel: u32) -> u64 {
    voxels.saturating_mul(bytes_per_voxel as u64).div_ceil(4).saturating_mul(4)
}

/// The values of a raw tile as bytes, without a copy. A 16-bit value is stored low byte first
/// (RVox runs on little-endian computers only), which is what the shader expects.
pub(crate) fn raw_bytes(raw: &RawBlock) -> &[u8] {
    match raw {
        RawBlock::U8(b) => &b.data,
        RawBlock::U16(b) => bytemuck::cast_slice(&b.data),
    }
}

/// Cut the bytes of a tile for the upload: the part that fills whole 32-bit words (sent as it
/// is) and, when bytes are left over, one last word padded with zeros.
///
/// Formula: `whole = floor(length / 4) * 4`. Example: 7 bytes give 4 bytes as they are and the
/// word of the last 3 bytes plus one 0.
pub(crate) fn split_words(bytes: &[u8]) -> (&[u8], Option<[u8; 4]>) {
    let (whole, rest) = bytes.split_at(bytes.len() / 4 * 4);
    let last = (!rest.is_empty()).then(|| {
        let mut word = [0u8; 4];
        word[..rest.len()].copy_from_slice(rest);
        word
    });
    (whole, last)
}

/// The uniform block of `unpack.wgsl` (`struct Unpack` in WGSL, 16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct UnpackUniform {
    pub size: [u32; 3],
    pub per_word: u32,
}

/// What the unpack pass needs for one tile: the uniform block and the conversion table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UnpackParams {
    pub uniform: UnpackUniform,
    /// Size of the block in voxels (the same as in `uniform`).
    pub size: [u32; 3],
    /// The float value of every possible raw value: 256 entries for 8 bit, 65536 for 16 bit.
    pub table: Vec<f32>,
}

impl UnpackParams {
    /// The numbers for one tile. A window with a bound that is not a finite number is an
    /// error: it has no useful meaning.
    pub(crate) fn new(raw: &RawBlock, window: IntensityWindow) -> Result<Self> {
        // Width of the window, hi - lo. It can be infinite for huge finite bounds.
        let span = window.hi - window.lo;
        if !(window.lo.is_finite() && window.hi.is_finite() && span.is_finite()) {
            return Err(Error::invalid(format!(
                "the intensity window must have finite bounds, got {} to {}",
                window.lo, window.hi
            )));
        }
        let uniform = UnpackUniform {
            size: raw.size(),
            // 4 values of 8 bit or 2 values of 16 bit fill one 32-bit word.
            per_word: match raw {
                RawBlock::U8(_) => 4,
                RawBlock::U16(_) => 2,
            },
        };
        Ok(Self { uniform, size: raw.size(), table: conversion_table(raw.max_value(), window) })
    }
}

/// The float value of every raw value, computed on the CPU with the CPU rule:
/// `table[raw] = window.apply(raw / max)`.
///
/// Why a table and not the formula in the shader: a graphics card may round a division a
/// little differently from the CPU. With the table the card only LOOKS UP the number that
/// the CPU computed, so the input of the GPU path is bit for bit the input of the CPU path
/// on every card. The table is small: 256 numbers (1 KiB) for 8 bit, 65536 numbers
/// (256 KiB) for 16 bit.
/// Example, 8 bit, window 0.2 to 0.6: raw 128 is 128 / 255 = 0.502, and
/// (0.502 - 0.2) / 0.4 = 0.755, so table[128] = 0.755.
pub(crate) fn conversion_table(max: u32, window: IntensityWindow) -> Vec<f32> {
    (0..=max).map(|raw| window.apply(raw as f32 / max as f32)).collect()
}

/// Rust twin of `unpack.wgsl`, for tests on machines without a graphics card.
#[cfg(test)]
pub(crate) mod twin {
    use super::*;

    /// The words the shader sees: the two parts of [`split_words`], four bytes per word,
    /// the first byte in the lowest bits.
    pub(crate) fn pack(bytes: &[u8]) -> Vec<u32> {
        let (whole, last) = split_words(bytes);
        whole.as_chunks::<4>().0.iter().map(|&w| u32::from_le_bytes(w)).chain(last.map(u32::from_le_bytes)).collect()
    }

    /// `raw_value` of the shader. Formula: word = i / per_word, place = i % per_word,
    /// bits = 32 / per_word, value = (words[word] >> (place * bits)) & (2^bits - 1).
    /// Example, 8 bit: voxel 6 is in word 1 at place 2, so in bits 16..23.
    pub(crate) fn raw_value(words: &[u32], per_word: u32, i: u32) -> u32 {
        let bits = 32 / per_word;
        let shift = (i % per_word) * bits;
        (words[(i / per_word) as usize] >> shift) & ((1u32 << bits) - 1)
    }

    /// The conversion of the shader: a look-up of the raw value in the table.
    pub(crate) fn normalise(p: &UnpackParams, raw: u32) -> f32 {
        p.table[raw as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Block;

    fn block_u8(data: Vec<u8>) -> RawBlock {
        RawBlock::U8(Block { size: [data.len() as u32, 1, 1], data })
    }

    fn block_u16(data: Vec<u16>) -> RawBlock {
        RawBlock::U16(Block { size: [data.len() as u32, 1, 1], data })
    }

    #[test]
    fn upload_bytes_hand_values() {
        assert_eq!(upload_bytes(1_000_000, 1), 1_000_000);
        assert_eq!(upload_bytes(1_000_000, 2), 2_000_000);
        assert_eq!(upload_bytes(1_000_000, 4), 4_000_000);
        assert_eq!([0, 1, 4, 5].map(|n| upload_bytes(n, 1)), [0, 4, 4, 8]);
        assert_eq!([0, 1, 2, 3].map(|n| upload_bytes(n, 2)), [0, 4, 4, 8]);
        assert_eq!(upload_bytes(10, 0), 0);
        assert_eq!(upload_bytes(u64::MAX, 4), u64::MAX);
    }

    /// The raw upload is never larger than the float block on the card, so the buffer limit
    /// checks of the float block also cover the raw buffer.
    #[test]
    fn raw_upload_is_never_larger_than_the_float_block() {
        for voxels in 1..100 {
            for bytes_per_voxel in [1, 2] {
                assert!(upload_bytes(voxels, bytes_per_voxel) <= upload_bytes(voxels, 4));
            }
        }
    }

    #[test]
    fn pack_then_unpack_gives_the_values_back() {
        for len in [0usize, 1, 2, 3, 4, 5, 7, 8] {
            // Values with different high and low bytes, and the largest value.
            let small: Vec<u8> = (0..len).map(|i| 255 - 31 * i as u8).collect();
            let large: Vec<u16> = (0..len).map(|i| 65535 - 4099 * i as u16).collect();
            for (raw, want, per_word) in [
                (block_u8(small.clone()), small.iter().map(|&v| v as u32).collect::<Vec<_>>(), 4u32),
                (block_u16(large.clone()), large.iter().map(|&v| v as u32).collect(), 2),
            ] {
                let bytes = raw_bytes(&raw);
                assert_eq!(bytes.len(), raw.bytes());
                let words = twin::pack(bytes);
                assert_eq!(words.len(), len.div_ceil(per_word as usize), "{len} values");
                assert_eq!(words.len() as u64 * 4, upload_bytes(len as u64, 4 / per_word));
                let got: Vec<u32> = (0..len as u32).map(|i| twin::raw_value(&words, per_word, i)).collect();
                assert_eq!(got, want, "{len} values, {per_word} per word");
                // The padding of the last word is zero.
                for i in len as u32..words.len() as u32 * per_word {
                    assert_eq!(twin::raw_value(&words, per_word, i), 0);
                }
            }
        }
    }

    #[test]
    fn words_by_hand() {
        assert_eq!(twin::pack(&[40, 30, 20, 10, 5]), vec![0x0A14_1E28, 5]);
        assert_eq!(twin::pack(raw_bytes(&block_u16(vec![0x0102, 0x0304, 0xFFFF]))), vec![0x0304_0102, 0xFFFF]);
        let (whole, last) = split_words(&[1, 2, 3, 4, 5, 6, 7]);
        assert_eq!((whole, last), (&[1u8, 2, 3, 4][..], Some([5, 6, 7, 0])));
        assert_eq!(split_words(&[]), (&[][..], None));
    }

    /// The twin of the shader gives the CPU numbers for every raw value of both depths.
    #[test]
    fn shader_twin_equals_the_cpu_normalisation() {
        let all_u8 = block_u8((0..=u8::MAX).collect());
        let all_u16 = block_u16((0..=u16::MAX).collect());
        let at_51 = 51.0f32 / 255.0;
        let windows = [
            (0.0, 1.0),
            (0.2, 0.7),
            (0.5, 0.5),
            (at_51, at_51),
            (0.7, 0.2),
            (0.0, 0.0),
            (1.0, 1.0),
            (-1.0, -1.0),
            (2.0, 2.0),
        ];
        for raw in [&all_u8, &all_u16] {
            for (lo, hi) in windows {
                let window = IntensityWindow { lo, hi };
                let params = UnpackParams::new(raw, window).expect("params");
                let want = rvox_features::normalise(raw, window);
                for (i, w) in want.data.iter().enumerate() {
                    let got = twin::normalise(&params, i as u32);
                    assert_eq!(got.to_bits(), w.to_bits(), "raw {i}, window {lo} {hi}: {got} against {w}");
                }
            }
        }
    }

    #[test]
    fn table_by_hand_and_bad_windows() {
        let raw = block_u8(vec![0]);
        let table = |lo: f32, hi: f32| UnpackParams::new(&raw, IntensityWindow { lo, hi }).expect("params").table;
        // 8 bit, window 0.2 to 0.6: raw 128 is 0.502, and (0.502 - 0.2) / 0.4 = 0.755.
        let t = table(0.2, 0.6);
        assert_eq!(t.len(), 256);
        assert!((t[128] - 0.75490195).abs() < 1e-6 && t[0] == 0.0 && t[255] == 1.0);
        // A window without width is a step: 51 / 255 is exactly 0.2, which is not above 0.2.
        let t = table(0.2, 0.2);
        assert_eq!((t[51], t[52]), (0.0, 1.0));
        assert!(table(-1.0, -1.0).iter().all(|&v| v == 1.0), "every value is above");
        assert!(table(1.0, 1.0).iter().all(|&v| v == 0.0), "no value is above");
        assert_eq!(UnpackParams::new(&block_u16(vec![0]), IntensityWindow::default()).expect("params").table.len(), 65536);
        assert_eq!(std::mem::size_of::<UnpackUniform>(), 16);
        let huge = (-3e38f32, 3e38f32);
        for (lo, hi) in [(f32::NAN, 1.0), (0.0, f32::INFINITY), (f32::NEG_INFINITY, 1.0), huge] {
            assert!(UnpackParams::new(&raw, IntensityWindow { lo, hi }).is_err(), "{lo} {hi}");
        }
    }
}
