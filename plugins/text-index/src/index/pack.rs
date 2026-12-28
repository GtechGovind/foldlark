//! Makes the text of documents small, with what Windows brings along.

use windows::Win32::Storage::Compression::{
    COMPRESS_ALGORITHM_XPRESS_HUFF, COMPRESSOR_HANDLE, CloseCompressor, CloseDecompressor, Compress, CreateCompressor,
    CreateDecompressor, DECOMPRESSOR_HANDLE, Decompress,
};

/// The most text we ever keep of one document, so a damaged index cannot ask for more memory.
const LARGEST: usize = 64 << 20;

pub fn pack(text: &str) -> Option<Vec<u8>> {
    let mut handle = COMPRESSOR_HANDLE::default();
    // Text that cannot be made smaller grows by a few bytes at most.
    let mut packed = vec![0; text.len() + text.len() / 8 + 1024];
    let mut size = 0;
    // SAFETY: the pointers and their lengths belong to `text` and `packed`, and the handle is closed once.
    let done = unsafe {
        CreateCompressor(COMPRESS_ALGORITHM_XPRESS_HUFF, None, &mut handle).ok()?;
        let into = Some(packed.as_mut_ptr().cast());
        let done = Compress(handle, Some(text.as_ptr().cast()), text.len(), into, packed.len(), &mut size);
        let _ = CloseCompressor(handle);
        done
    };
    done.ok()?;
    packed.truncate(size);
    Some(packed)
}

pub fn unpack(packed: &[u8]) -> Option<String> {
    let mut handle = DECOMPRESSOR_HANDLE::default();
    let from = Some(packed.as_ptr().cast());
    let mut size = 0;
    // SAFETY: as above. The first call only asks for the size.
    let text = unsafe {
        CreateDecompressor(COMPRESS_ALGORITHM_XPRESS_HUFF, None, &mut handle).ok()?;
        let _ = Decompress(handle, from, packed.len(), None, 0, Some(&mut size));
        let mut text = vec![0; if size <= LARGEST { size } else { 0 }];
        let done = Decompress(handle, from, packed.len(), Some(text.as_mut_ptr().cast()), text.len(), Some(&mut size));
        let _ = CloseDecompressor(handle);
        done.ok().map(|()| text)
    };
    String::from_utf8(text?).ok()
}

#[cfg(test)]
#[path = "../../tests/unit/index/pack.rs"]
mod tests;
