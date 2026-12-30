//! Provides basic utilities used throughout the program.
//!
//! # Conversion Guide
//!
//! | From                                       | To                             |
//! |--------------------------------------------|--------------------------------|
//! | `PARITY_8`                                 | [`parity`]                     |
//! | `REVERSE_8`                                | [`reverse`]                    |
//! | `UNHAM_8_4`                                | [`decode_hamming_8_4`]         |
//! | `unham_24_18`                              | [`decode_hamming_24_18`]       |
//! | `levenshtein_dist`, levenshtein_dist_char` | [`levenshtein`](levenshtein()) |
//! | `get_basename`                             | [`get_basename`]               |
//! | `create_outfilename`                       | [`create_outfilename`]         |

pub mod bits;
pub mod encoders_helper;
pub mod encoding;
pub mod hex;
pub mod levenshtein;
pub mod log;
pub mod time;

use std::os::raw::c_char;

/// Helper function that converts a Rust-String (`string`) to C-String (`buffer`).
///
/// # Safety
///
/// `buffer` must have enough allocated space for `string` to fit.
pub fn write_string_into_pointer(buffer: *mut c_char, string: &str) {
    let buffer = unsafe { std::slice::from_raw_parts_mut(buffer as *mut u8, string.len() + 1) };
    buffer[..string.len()].copy_from_slice(string.as_bytes());
    buffer[string.len()] = b'\0';
}

/// Returns the filename without its final extension, preserving any directory path.
///
/// Operates on raw bytes (`&[u8]`) so non-UTF-8 filenames are preserved byte-for-byte,
/// matching the C fallback in `src/lib_ccx/utility.c`.
///
/// If there is no extension after the last directory separator, the original bytes are returned.
///
/// Rust equivalent for `get_basename` function in C.
pub fn get_basename_bytes(filename: &[u8]) -> Vec<u8> {
    let search_start = filename
        .iter()
        .rposition(|&b| b == b'/' || b == b'\\')
        .map_or(0, |idx| idx + 1);
    if let Some(dot_offset) = filename[search_start..].iter().rposition(|&b| b == b'.') {
        filename[..search_start + dot_offset].to_vec()
    } else {
        filename.to_vec()
    }
}

/// Returns the filename without its final extension, preserving any directory path.
///
/// UTF-8 wrapper around [`get_basename_bytes`].
///
/// If there is no extension after the last directory separator, the original string is returned.
///
/// Rust equivalent for `get_basename` function in C.
pub fn get_basename(filename: &str) -> String {
    String::from_utf8(get_basename_bytes(filename.as_bytes())).expect("filename is valid UTF-8")
}

/// Creates an output filename by concatenating `basename`, `suffix`, and `extension`.
///
/// Operates on raw bytes (`&[u8]`) so non-UTF-8 components are preserved byte-for-byte.
///
/// Returns an empty `Vec` if all three components are `None` or empty.
///
/// Rust equivalent for `create_outfilename` function in C.
pub fn create_outfilename_bytes(
    basename: Option<&[u8]>,
    suffix: Option<&[u8]>,
    extension: Option<&[u8]>,
) -> Vec<u8> {
    let b = basename.unwrap_or(&[]);
    let s = suffix.unwrap_or(&[]);
    let e = extension.unwrap_or(&[]);

    let mut out = Vec::with_capacity(b.len() + s.len() + e.len());
    out.extend_from_slice(b);
    out.extend_from_slice(s);
    out.extend_from_slice(e);
    out
}

/// Creates an output filename by concatenating `basename`, `suffix`, and `extension`.
///
/// UTF-8 wrapper around [`create_outfilename_bytes`].
///
/// Returns an empty string if all three components are `None` or empty.
///
/// Rust equivalent for `create_outfilename` function in C.
pub fn create_outfilename(
    basename: Option<&str>,
    suffix: Option<&str>,
    extension: Option<&str>,
) -> String {
    let b = basename.map(|s| s.as_bytes());
    let s = suffix.map(|s| s.as_bytes());
    let e = extension.map(|s| s.as_bytes());
    String::from_utf8(create_outfilename_bytes(b, s, e)).expect("output filename is valid UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_write_string_into_pointer() {
        let test_string = "CCExtractor is the best";
        let mut buffer = vec![0u8; test_string.len() + 1];
        let buffer_ptr = buffer.as_mut_ptr() as *mut c_char;

        write_string_into_pointer(buffer_ptr, test_string);

        assert_eq!(&buffer[..test_string.len()], test_string.as_bytes());
        assert_eq!(buffer[test_string.len()], 0); // Check null terminator
    }

    #[test]
    fn test_get_basename() {
        // Standard full paths preserving parent directory
        assert_eq!(get_basename("/home/user/sample.ts"), "/home/user/sample");
        assert_eq!(get_basename("/dir/sub/video.mp4"), "/dir/sub/video");
        assert_eq!(
            get_basename("C:\\Users\\user\\video.mp4"),
            "C:\\Users\\user\\video"
        );

        // Relative paths
        assert_eq!(get_basename("./sample.ts"), "./sample");
        assert_eq!(
            get_basename("../folder.v1/sample.ts"),
            "../folder.v1/sample"
        );
        assert_eq!(get_basename("../dir.name/video"), "../dir.name/video");
        assert_eq!(get_basename("./video"), "./video");

        // Compound extensions (only the last extension is stripped)
        assert_eq!(get_basename("sample.ts.vtt"), "sample.ts");
        assert_eq!(get_basename("archive.part1.mp4"), "archive.part1");

        // Single filename with or without extension
        assert_eq!(get_basename("video.mp4"), "video");
        assert_eq!(get_basename("sample"), "sample");

        // Hidden files and edge cases
        assert_eq!(get_basename(".hidden"), "");
        assert_eq!(get_basename(""), "");
        assert_eq!(get_basename("/path/to/.hidden"), "/path/to/");
    }

    #[test]
    fn test_create_outfilename() {
        // All parts present
        assert_eq!(
            create_outfilename(Some("video"), Some("_en"), Some(".srt")),
            "video_en.srt"
        );

        // Missing suffix
        assert_eq!(
            create_outfilename(Some("video"), None, Some(".srt")),
            "video.srt"
        );

        // Missing extension
        assert_eq!(
            create_outfilename(Some("video"), Some("_track1"), None),
            "video_track1"
        );

        // Missing basename
        assert_eq!(
            create_outfilename(None, Some("out"), Some(".txt")),
            "out.txt"
        );
        assert_eq!(create_outfilename(None, None, Some(".srt")), ".srt");

        // Empty combinations
        assert_eq!(create_outfilename(None, None, None), "");
        assert_eq!(create_outfilename(Some(""), Some(""), Some("")), "");
        assert_eq!(create_outfilename(Some(""), None, Some("")), "");
    }

    #[test]
    fn test_get_basename_bytes() {
        // Standard full paths preserving parent directory
        assert_eq!(
            get_basename_bytes(b"/home/user/sample.ts"),
            b"/home/user/sample"
        );
        assert_eq!(get_basename_bytes(b"/dir/sub/video.mp4"), b"/dir/sub/video");
        assert_eq!(
            get_basename_bytes(b"C:\\Users\\user\\video.mp4"),
            b"C:\\Users\\user\\video"
        );

        // Relative paths
        assert_eq!(get_basename_bytes(b"./sample.ts"), b"./sample");
        assert_eq!(
            get_basename_bytes(b"../folder.v1/sample.ts"),
            b"../folder.v1/sample"
        );
        assert_eq!(
            get_basename_bytes(b"../dir.name/video"),
            b"../dir.name/video"
        );
        assert_eq!(get_basename_bytes(b"./video"), b"./video");

        // Compound extensions (only the last extension is stripped)
        assert_eq!(get_basename_bytes(b"sample.ts.vtt"), b"sample.ts");
        assert_eq!(get_basename_bytes(b"archive.part1.mp4"), b"archive.part1");

        // Single filename with or without extension
        assert_eq!(get_basename_bytes(b"video.mp4"), b"video");
        assert_eq!(get_basename_bytes(b"sample"), b"sample");

        // Hidden files and edge cases
        assert_eq!(get_basename_bytes(b".hidden"), b"");
        assert_eq!(get_basename_bytes(b""), b"");
        assert_eq!(get_basename_bytes(b"/path/to/.hidden"), b"/path/to/");

        // Non-UTF-8 bytes preserved (caf\xe9.ts -> caf\xe9)
        assert_eq!(get_basename_bytes(b"caf\xe9.ts"), b"caf\xe9");

        // Directory path with non-UTF-8 bytes preserved
        assert_eq!(
            get_basename_bytes(b"/dir/caf\xe9/sample.ts"),
            b"/dir/caf\xe9/sample"
        );
    }

    #[test]
    fn test_create_outfilename_bytes() {
        // All parts present
        assert_eq!(
            create_outfilename_bytes(Some(b"video"), Some(b"_en"), Some(b".srt")),
            b"video_en.srt"
        );

        // Missing suffix
        assert_eq!(
            create_outfilename_bytes(Some(b"video"), None, Some(b".srt")),
            b"video.srt"
        );

        // Missing extension
        assert_eq!(
            create_outfilename_bytes(Some(b"video"), Some(b"_track1"), None),
            b"video_track1"
        );

        // Missing basename
        assert_eq!(
            create_outfilename_bytes(None, Some(b"out"), Some(b".txt")),
            b"out.txt"
        );
        assert_eq!(create_outfilename_bytes(None, None, Some(b".srt")), b".srt");

        // Empty combinations
        assert_eq!(create_outfilename_bytes(None, None, None), b"");
        assert_eq!(
            create_outfilename_bytes(Some(b""), Some(b""), Some(b"")),
            b""
        );
        assert_eq!(create_outfilename_bytes(Some(b""), None, Some(b"")), b"");

        // Non-UTF-8 basename bytes preserved (caf\xe9 + .srt -> caf\xe9.srt)
        assert_eq!(
            create_outfilename_bytes(Some(b"caf\xe9"), None, Some(b".srt")),
            b"caf\xe9.srt"
        );
    }
}
