use crate::bindings::{
    cc_bitmap, cc_subtitle, ccx_encoding_type_CCX_ENC_UNICODE, eia608_screen, encoder_ctx,
    get_decoder_line_encoded, subtype_CC_TEXT,
};
use crate::encoder::common::{encode_line, write_raw};
use crate::encoder::g608::write_wrapped;
use crate::ffi_alloc;
use lib_ccxr::debug;
use lib_ccxr::util::log::DebugMessageFlag;
use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_uchar};
use std::ptr;

const SAMI_CLOSE_TAG: &str = "</P></SYNC>\r\n";

fn format_sync_start(ms_start: u64) -> String {
    format!("<SYNC start={ms_start}><P class=\"UNKNOWNCC\">\r\n")
}

fn format_sync_clear(ms_end: u64) -> String {
    format!("<SYNC start={ms_end}><P class=\"UNKNOWNCC\">&nbsp;</P></SYNC>\r\n\r\n")
}

fn split_escaped_newlines(s: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i + 1 < s.len() {
        if &s[i..i + 2] == b"\\n" {
            out.push(&s[start..i]);
            i += 2;
            start = i;
        } else {
            i += 1;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn write_encoded_str(context: &mut encoder_ctx, text: &str) -> Result<c_int, c_int> {
    if context.encoding != ccx_encoding_type_CCX_ENC_UNICODE {
        debug!(msg_type = DebugMessageFlag::DECODER_608; "\r{text}\n");
    }
    let buffer_slice =
        unsafe { std::slice::from_raw_parts_mut(context.buffer, context.capacity as usize) };
    let used = encode_line(context, buffer_slice, text.as_bytes());
    let fd = unsafe { (*context.out).fh };
    let written = write_raw(fd, buffer_slice.as_ptr() as *const _, used as usize);
    if written != used as isize {
        return Err(written as c_int);
    }
    Ok(written as c_int)
}

fn write_encoded_wrapped(context: &mut encoder_ctx, text: &str) {
    if context.encoding != ccx_encoding_type_CCX_ENC_UNICODE {
        debug!(msg_type = DebugMessageFlag::DECODER_608; "\r{text}\n");
    }
    let buffer_slice =
        unsafe { std::slice::from_raw_parts_mut(context.buffer, context.capacity as usize) };
    let used = encode_line(context, buffer_slice, text.as_bytes());
    let fd = unsafe { (*context.out).fh };
    let _ = write_wrapped(fd, &buffer_slice[..used as usize]);
}

/// Write a byte string (with literal `\n` line breaks) in SAMI format.
pub fn write_stringz_as_sami(
    string: &[u8],
    context: &mut encoder_ctx,
    ms_start: i64,
    ms_end: i64,
) -> c_int {
    if let Err(e) = write_encoded_str(context, &format_sync_start(ms_start as u64)) {
        return e;
    }

    let fd = unsafe { (*context.out).fh };
    let br = context.encoded_br;
    let br_len = context.encoded_br_length as usize;
    let crlf = context.encoded_crlf;
    let crlf_len = context.encoded_crlf_length as usize;
    let encoded_br = &br[..br_len];
    let encoded_crlf = &crlf[..crlf_len];

    // Split on literal "\n" escapes to emit each line separately.
    for segment in split_escaped_newlines(string) {
        let mut el = vec![0u8; segment.len() * 2 + 1];
        let u = encode_line(context, &mut el, segment);

        if context.encoding != ccx_encoding_type_CCX_ENC_UNICODE {
            debug!(msg_type = DebugMessageFlag::DECODER_608; "\r");
            if !context.subline.is_null() {
                let subline_str =
                    unsafe { CStr::from_ptr(context.subline as *const c_char) }.to_string_lossy();
                debug!(msg_type = DebugMessageFlag::DECODER_608; "{subline_str}\n");
            }
        }

        let written = write_raw(fd, el.as_ptr() as *const _, u as usize);
        if written != u as isize {
            return written as c_int;
        }

        let written = write_raw(fd, encoded_br.as_ptr() as *const _, encoded_br.len());
        if written != encoded_br.len() as isize {
            return written as c_int;
        }

        let written = write_raw(fd, encoded_crlf.as_ptr() as *const _, encoded_crlf.len());
        if written != encoded_crlf.len() as isize {
            return written as c_int;
        }
    }

    if let Err(e) = write_encoded_str(context, SAMI_CLOSE_TAG) {
        return e;
    }

    // Encode and write the clearing SYNC tag at ms_end.
    match write_encoded_str(context, &format_sync_clear(ms_end as u64)) {
        Ok(n) => n,
        Err(e) => e,
    }
}

/// Write bitmap (OCR) subtitles in SAMI format.
pub fn write_cc_bitmap_as_sami(sub: &mut cc_subtitle, context: &mut encoder_ctx) -> c_int {
    #[cfg(feature = "enable_ocr")]
    {
        use crate::bindings::SUB_EOD_MARKER;

        let fd = unsafe { (*context.out).fh };
        if sub.flags & (SUB_EOD_MARKER as c_int) != 0 {
            context.prev_start = sub.start_time;
        }

        if !sub.data.is_null() {
            let start_tag = format_sync_start(sub.start_time as u64);
            let _ = write_wrapped(fd, start_tag.as_bytes());

            let rects = unsafe {
                std::slice::from_raw_parts(sub.data as *const cc_bitmap, sub.nb_data as usize)
            };
            let br = context.encoded_br;
            let br_len = context.encoded_br_length as usize;
            let crlf = context.encoded_crlf;
            let crlf_len = context.encoded_crlf_length as usize;
            let encoded_br = &br[..br_len];
            let encoded_crlf = &crlf[..crlf_len];

            for i in (0..rects.len()).rev() {
                if !rects[i].ocr_text.is_null() {
                    let ocr = unsafe { CStr::from_ptr(rects[i].ocr_text) }.to_bytes();
                    if !ocr.is_empty()
                        && (context.prev_start != -1 || sub.flags & (SUB_EOD_MARKER as c_int) == 0)
                    {
                        if let Some(first_line) = ocr
                            .split(|&b| b == b'\r' || b == b'\n')
                            .find(|s| !s.is_empty())
                        {
                            let _ = write_wrapped(fd, first_line);
                            if i != 0 {
                                let _ = write_wrapped(fd, encoded_br);
                            }
                            let _ = write_wrapped(fd, encoded_crlf);
                        }
                    }
                }
            }

            let _ = write_wrapped(fd, SAMI_CLOSE_TAG.as_bytes());
        } else {
            let clear_tag = format_sync_clear(sub.start_time as u64);
            let _ = write_wrapped(fd, clear_tag.as_bytes());
        }
    }

    let _ = context;
    if !sub.data.is_null() {
        let rects = unsafe {
            std::slice::from_raw_parts_mut(sub.data as *mut cc_bitmap, sub.nb_data as usize)
        };
        for rect in rects {
            unsafe {
                if !rect.data0.is_null() {
                    ffi_alloc::c_free(rect.data0);
                    rect.data0 = ptr::null_mut();
                }
                if !rect.data1.is_null() {
                    ffi_alloc::c_free(rect.data1);
                    rect.data1 = ptr::null_mut();
                }
                #[cfg(feature = "enable_ocr")]
                if !rect.ocr_text.is_null() {
                    ffi_alloc::c_free(rect.ocr_text);
                    rect.ocr_text = ptr::null_mut();
                }
            }
        }
        unsafe {
            ffi_alloc::c_free(sub.data);
        }
        sub.data = ptr::null_mut();
    }
    sub.nb_data = 0;
    0
}

/// Write a linked list of subtitles in SAMI format.
pub fn write_cc_subtitle_as_sami(sub: &mut cc_subtitle, context: &mut encoder_ctx) -> c_int {
    let mut ret = 0;
    let osub = sub as *mut cc_subtitle;
    let mut cur = osub;
    let mut lsub = osub;

    while !cur.is_null() {
        let cur_ref = unsafe { &mut *cur };
        if cur_ref.type_ == subtype_CC_TEXT {
            if !cur_ref.data.is_null() {
                let text = unsafe { CStr::from_ptr(cur_ref.data as *const c_char) }.to_bytes();
                ret = write_stringz_as_sami(text, context, cur_ref.start_time, cur_ref.end_time);
                unsafe {
                    ffi_alloc::c_free(cur_ref.data);
                }
                cur_ref.data = ptr::null_mut();
            }
            cur_ref.nb_data = 0;
        }
        lsub = cur;
        cur = cur_ref.next;
    }

    while lsub != osub && !lsub.is_null() {
        let prev = unsafe { (*lsub).prev };
        unsafe {
            ffi_alloc::c_free(lsub as *mut _);
        }
        lsub = prev;
    }
    unsafe {
        (*osub).next = ptr::null_mut();
    }

    ret
}

/// Write a CEA-608 screen buffer in SAMI format.
pub fn write_cc_buffer_as_sami(data: &eia608_screen, context: &mut encoder_ctx) -> c_int {
    let mut wrote_something = 0;
    let fd = unsafe { (*context.out).fh };

    write_encoded_wrapped(context, &format_sync_start(data.start_time as u64));

    let br = context.encoded_br;
    let br_len = context.encoded_br_length as usize;
    let crlf = context.encoded_crlf;
    let crlf_len = context.encoded_crlf_length as usize;
    let encoded_br = &br[..br_len];
    let encoded_crlf = &crlf[..crlf_len];

    for i in 0..15 {
        if data.row_used[i] != 0 {
            let length = unsafe {
                get_decoder_line_encoded(
                    context,
                    context.subline as *mut c_uchar,
                    i as c_int,
                    data as *const eia608_screen as *mut eia608_screen,
                )
            };
            let subline_slice =
                unsafe { std::slice::from_raw_parts(context.subline, length as usize) };
            if context.encoding != ccx_encoding_type_CCX_ENC_UNICODE {
                debug!(msg_type = DebugMessageFlag::DECODER_608; "\r");
                let s = String::from_utf8_lossy(subline_slice);
                debug!(msg_type = DebugMessageFlag::DECODER_608; "{s}\n");
            }
            let _ = write_wrapped(fd, subline_slice);
            wrote_something = 1;
            if i != 14 {
                let _ = write_wrapped(fd, encoded_br);
            }
            let _ = write_wrapped(fd, encoded_crlf);
        }
    }

    write_encoded_wrapped(context, SAMI_CLOSE_TAG);
    // -1 to prevent overlap with the next caption
    write_encoded_wrapped(
        context,
        &format_sync_clear(data.end_time.saturating_sub(1) as u64),
    );

    wrote_something
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::bindings::{
        ccx_encoding_type_CCX_ENC_LATIN_1, ccx_encoding_type_CCX_ENC_UTF_8, ccx_s_write,
    };
    use lib_ccxr::util::log::{set_logger, CCExtractorLogger, DebugMessageMask, OutputTarget};
    use std::io::{Read, Seek, SeekFrom};
    use std::os::unix::io::AsRawFd;
    use std::sync::Once;
    use tempfile::tempfile;

    fn init_test_logger() {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            let _ = set_logger(CCExtractorLogger::new(
                OutputTarget::Quiet,
                DebugMessageMask::new(DebugMessageFlag::VERBOSE, DebugMessageFlag::VERBOSE),
                false,
            ));
        });
    }

    fn make_ctx(
        encoding: u32,
        fd: c_int,
        buffer: &mut [u8],
        subline: &mut [u8],
        out: &mut ccx_s_write,
    ) -> encoder_ctx {
        let mut ctx: encoder_ctx = unsafe { std::mem::zeroed() };
        out.fh = fd;
        ctx.out = out;
        ctx.buffer = buffer.as_mut_ptr();
        ctx.subline = subline.as_mut_ptr();
        ctx.capacity = buffer.len() as u32;
        ctx.encoding = encoding;
        if encoding == ccx_encoding_type_CCX_ENC_UNICODE {
            ctx.encoded_br[..8].copy_from_slice(&[b'<', 0, b'B', 0, b'R', 0, b'>', 0]);
            ctx.encoded_br_length = 8;
            ctx.encoded_crlf[..4].copy_from_slice(&[b'\r', 0, b'\n', 0]);
            ctx.encoded_crlf_length = 4;
        } else {
            ctx.encoded_br[..4].copy_from_slice(b"<BR>");
            ctx.encoded_br_length = 4;
            ctx.encoded_crlf[..2].copy_from_slice(b"\r\n");
            ctx.encoded_crlf_length = 2;
        }
        ctx
    }

    fn read_all(file: &mut std::fs::File) -> Vec<u8> {
        file.seek(SeekFrom::Start(0)).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        bytes
    }

    fn to_utf16le(s: &str) -> Vec<u8> {
        s.bytes().flat_map(|b| [b, 0]).collect()
    }

    #[test]
    fn test_split_escaped_newlines() {
        assert_eq!(split_escaped_newlines(b""), Vec::<&[u8]>::new());
        assert_eq!(split_escaped_newlines(b"Hi\\n"), vec![b"Hi".as_slice()]);
        assert_eq!(
            split_escaped_newlines(b"A\\nB\\n"),
            vec![b"A".as_slice(), b"B".as_slice()]
        );
        assert_eq!(
            split_escaped_newlines(b"Line 1\\nLine 2"),
            vec![b"Line 1".as_slice(), b"Line 2".as_slice()]
        );
    }

    #[test]
    fn test_write_stringz_as_sami_utf8_multiline() {
        init_test_logger();
        let mut file = tempfile().unwrap();
        let mut buf = [0u8; 4096];
        let mut subline = [0u8; 1024];
        let mut out: ccx_s_write = unsafe { std::mem::zeroed() };
        let mut ctx = make_ctx(
            ccx_encoding_type_CCX_ENC_UTF_8,
            file.as_raw_fd(),
            &mut buf,
            &mut subline,
            &mut out,
        );

        let ret = write_stringz_as_sami(b"Line 1\\nLine 2", &mut ctx, 1000, 3500);
        assert!(ret > 0);

        let expected = concat!(
            "<SYNC start=1000><P class=\"UNKNOWNCC\">\r\n",
            "Line 1<BR>\r\n",
            "Line 2<BR>\r\n",
            "</P></SYNC>\r\n",
            "<SYNC start=3500><P class=\"UNKNOWNCC\">&nbsp;</P></SYNC>\r\n\r\n",
        );
        assert_eq!(String::from_utf8(read_all(&mut file)).unwrap(), expected);
    }

    #[test]
    fn test_write_stringz_as_sami_empty_and_trailing_newline() {
        init_test_logger();
        let mut file = tempfile().unwrap();
        let mut buf = [0u8; 4096];
        let mut subline = [0u8; 1024];
        let mut out: ccx_s_write = unsafe { std::mem::zeroed() };
        let mut ctx = make_ctx(
            ccx_encoding_type_CCX_ENC_UTF_8,
            file.as_raw_fd(),
            &mut buf,
            &mut subline,
            &mut out,
        );

        write_stringz_as_sami(b"", &mut ctx, 0, 100);
        let expected_empty = concat!(
            "<SYNC start=0><P class=\"UNKNOWNCC\">\r\n",
            "</P></SYNC>\r\n",
            "<SYNC start=100><P class=\"UNKNOWNCC\">&nbsp;</P></SYNC>\r\n\r\n",
        );
        assert_eq!(
            String::from_utf8(read_all(&mut file)).unwrap(),
            expected_empty
        );

        let mut file2 = tempfile().unwrap();
        out.fh = file2.as_raw_fd();
        ctx.out = &mut out;
        write_stringz_as_sami(b"Hi\\n", &mut ctx, 200, 400);
        let expected_trailing = concat!(
            "<SYNC start=200><P class=\"UNKNOWNCC\">\r\n",
            "Hi<BR>\r\n",
            "</P></SYNC>\r\n",
            "<SYNC start=400><P class=\"UNKNOWNCC\">&nbsp;</P></SYNC>\r\n\r\n",
        );
        assert_eq!(
            String::from_utf8(read_all(&mut file2)).unwrap(),
            expected_trailing
        );
    }

    #[test]
    fn test_write_stringz_as_sami_preserves_latin1_bytes() {
        init_test_logger();
        let mut file = tempfile().unwrap();
        let mut buf = [0u8; 4096];
        let mut subline = [0u8; 1024];
        let mut out: ccx_s_write = unsafe { std::mem::zeroed() };
        let mut ctx = make_ctx(
            ccx_encoding_type_CCX_ENC_LATIN_1,
            file.as_raw_fd(),
            &mut buf,
            &mut subline,
            &mut out,
        );

        // 0xE9 is 'é' in Latin-1 (invalid standalone UTF-8 byte).
        write_stringz_as_sami(b"caf\xe9", &mut ctx, 0, 500);
        let mut expected = b"<SYNC start=0><P class=\"UNKNOWNCC\">\r\n".to_vec();
        expected.extend_from_slice(b"caf\xe9<BR>\r\n");
        expected.extend_from_slice(
            b"</P></SYNC>\r\n<SYNC start=500><P class=\"UNKNOWNCC\">&nbsp;</P></SYNC>\r\n\r\n",
        );
        assert_eq!(read_all(&mut file), expected);
    }

    #[test]
    fn test_write_stringz_as_sami_unicode() {
        init_test_logger();
        let mut file = tempfile().unwrap();
        let mut buf = [0u8; 4096];
        let mut subline = [0u8; 1024];
        let mut out: ccx_s_write = unsafe { std::mem::zeroed() };
        let mut ctx = make_ctx(
            ccx_encoding_type_CCX_ENC_UNICODE,
            file.as_raw_fd(),
            &mut buf,
            &mut subline,
            &mut out,
        );

        let ret = write_stringz_as_sami(b"Hi", &mut ctx, 0, 2000);
        assert!(ret > 0);

        let expected = to_utf16le(concat!(
            "<SYNC start=0><P class=\"UNKNOWNCC\">\r\n",
            "Hi<BR>\r\n",
            "</P></SYNC>\r\n",
            "<SYNC start=2000><P class=\"UNKNOWNCC\">&nbsp;</P></SYNC>\r\n\r\n",
        ));
        assert_eq!(read_all(&mut file), expected);
    }

    #[test]
    fn test_format_sync_helpers() {
        assert_eq!(
            format_sync_start(1234),
            "<SYNC start=1234><P class=\"UNKNOWNCC\">\r\n"
        );
        assert_eq!(
            format_sync_clear(5678),
            "<SYNC start=5678><P class=\"UNKNOWNCC\">&nbsp;</P></SYNC>\r\n\r\n"
        );
    }

    #[test]
    fn test_write_cc_subtitle_as_sami_linked_list() {
        init_test_logger();
        let mut file = tempfile().unwrap();
        let mut buf = [0u8; 4096];
        let mut subline = [0u8; 1024];
        let mut out: ccx_s_write = unsafe { std::mem::zeroed() };
        let mut ctx = make_ctx(
            ccx_encoding_type_CCX_ENC_UTF_8,
            file.as_raw_fd(),
            &mut buf,
            &mut subline,
            &mut out,
        );

        unsafe fn c_strdup(s: &[u8]) -> *mut std::os::raw::c_void {
            let p = ffi_alloc::realloc(ptr::null_mut(), s.len() + 1) as *mut u8;
            assert!(!p.is_null());
            ptr::copy_nonoverlapping(s.as_ptr(), p, s.len());
            *p.add(s.len()) = 0;
            p as *mut std::os::raw::c_void
        }

        let mut first: cc_subtitle = unsafe { std::mem::zeroed() };
        first.type_ = subtype_CC_TEXT;
        first.start_time = 100;
        first.end_time = 500;
        first.data = unsafe { c_strdup(b"First") };

        let second = unsafe {
            let p = ffi_alloc::realloc(ptr::null_mut(), std::mem::size_of::<cc_subtitle>())
                as *mut cc_subtitle;
            assert!(!p.is_null());
            ptr::write_bytes(p, 0, 1);
            (*p).type_ = subtype_CC_TEXT;
            (*p).start_time = 600;
            (*p).end_time = 1000;
            (*p).data = c_strdup(b"Second");
            (*p).prev = &mut first;
            p
        };
        first.next = second;

        let ret = write_cc_subtitle_as_sami(&mut first, &mut ctx);
        assert!(ret > 0);
        assert!(first.data.is_null());
        assert!(first.next.is_null());

        let expected = concat!(
            "<SYNC start=100><P class=\"UNKNOWNCC\">\r\n",
            "First<BR>\r\n",
            "</P></SYNC>\r\n",
            "<SYNC start=500><P class=\"UNKNOWNCC\">&nbsp;</P></SYNC>\r\n\r\n",
            "<SYNC start=600><P class=\"UNKNOWNCC\">\r\n",
            "Second<BR>\r\n",
            "</P></SYNC>\r\n",
            "<SYNC start=1000><P class=\"UNKNOWNCC\">&nbsp;</P></SYNC>\r\n\r\n",
        );
        assert_eq!(String::from_utf8(read_all(&mut file)).unwrap(), expected);
    }

    #[cfg(feature = "enable_ocr")]
    #[test]
    fn test_bitmap_two_rects() {
        init_test_logger();
        let mut file = tempfile().unwrap();
        let mut buf = [0u8; 4096];
        let mut subline = [0u8; 1024];
        let mut out: ccx_s_write = unsafe { std::mem::zeroed() };
        let mut ctx = make_ctx(
            ccx_encoding_type_CCX_ENC_UTF_8,
            file.as_raw_fd(),
            &mut buf,
            &mut subline,
            &mut out,
        );

        let rects = unsafe {
            let size = 2 * std::mem::size_of::<cc_bitmap>();
            let rects = ffi_alloc::realloc(ptr::null_mut(), size) as *mut cc_bitmap;
            assert!(!rects.is_null());
            ptr::write_bytes(rects, 0, 2);
            for (i, text) in [&b"bottom\0"[..], b"top\0"].iter().enumerate() {
                let p = ffi_alloc::realloc(ptr::null_mut(), text.len()) as *mut u8;
                assert!(!p.is_null());
                ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
                (*rects.add(i)).ocr_text = p as *mut c_char;
            }
            rects
        };

        let mut sub: cc_subtitle = unsafe { std::mem::zeroed() };
        sub.data = rects as _;
        sub.nb_data = 2;
        sub.start_time = 100;

        write_cc_bitmap_as_sami(&mut sub, &mut ctx);

        assert!(sub.data.is_null());
        let expected =
            "<SYNC start=100><P class=\"UNKNOWNCC\">\r\ntop<BR>\r\nbottom\r\n</P></SYNC>\r\n";
        assert_eq!(read_all(&mut file), expected.as_bytes());
    }
}
