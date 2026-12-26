//! TV screen to be displayed
//!
//! TV screen contains the captions to be displayed.
//! Captions are added to TV screen from a window when any of DSW, HDW, TGW, DLW or CR commands are received  

use std::cmp::Ordering;
#[cfg(unix)]
use std::os::unix::prelude::IntoRawFd;
#[cfg(windows)]
use std::os::windows::io::IntoRawHandle;
use std::{ffi::CStr, fs::File};

#[cfg(windows)]
use crate::bindings::_get_osfhandle;

use super::output::{color_to_hex, is_utf16_charset, write_char, write_symbol, Writer};
use super::timing::{get_scc_time_str, get_time_str};
use super::{CCX_DTVCC_SCREENGRID_COLUMNS, CCX_DTVCC_SCREENGRID_ROWS};
use crate::{
    bindings::*,
    current_fps,
    utils::{is_false, is_true},
};
use encoding_rs::Encoding;

use log::{debug, warn};

impl dtvcc_tv_screen {
    /// Clear all text from TV screen
    pub fn clear(&mut self) {
        for row in 0..CCX_DTVCC_SCREENGRID_ROWS as usize {
            self.chars[row].fill(dtvcc_symbol::default());
        }
        self.time_ms_hide = -1;
        self.time_ms_show = -1;
    }

    /// Update TV screen show time
    pub fn update_time_show(&mut self, time: LLONG) {
        let prev_time_str = get_time_str(self.time_ms_show);
        let curr_time_str = get_time_str(time);
        debug!("Screen show time: {prev_time_str} -> {curr_time_str}");
        if self.time_ms_show == -1 || self.time_ms_show > time {
            self.time_ms_show = time;
        }
    }

    /// Update TV screen hide time
    pub fn update_time_hide(&mut self, time: LLONG) {
        let prev_time_str = get_time_str(self.time_ms_hide);
        let curr_time_str = get_time_str(time);
        debug!("Screen hide time: {prev_time_str} -> {curr_time_str}");
        if self.time_ms_hide == -1 || self.time_ms_hide < time {
            self.time_ms_hide = time;
        }
    }

    /// Write captions to the output file
    ///
    /// Opens a new file when called for the first time.
    /// Uses the already open file on subsequent calls.
    pub fn writer_output(&self, writer: &mut Writer) -> Result<(), String> {
        debug!(
            "dtvcc_writer_output: writing... [{:?}][{}]",
            unsafe { CStr::from_ptr(writer.writer_ctx.filename) },
            writer.writer_ctx.fd
        );

        #[cfg(unix)]
        if writer.writer_ctx.filename.is_null() && writer.writer_ctx.fd < 0 {
            return Err("Filename missing".to_owned());
        } else if writer.writer_ctx.fd < 0 {
            let filename = unsafe {
                CStr::from_ptr(writer.writer_ctx.filename)
                    .to_str()
                    .map_err(|err| err.to_string())
            }?;
            debug!("dtvcc_writer_output: creating {filename}");
            let file = File::create(filename).map_err(|err| format!("{}: {}", filename, err))?;
            writer.writer_ctx.fd = file.into_raw_fd();

            if is_false(writer.no_bom) {
                if writer.encoding == ccx_encoding_type_CCX_ENC_UNICODE {
                    let bom = [0xff, 0xfe];
                    writer.write_to_file(&bom)?;
                } else if writer.encoding == ccx_encoding_type_CCX_ENC_UTF_8 {
                    let bom = [0xef, 0xbb, 0xbf];
                    writer.write_to_file(&bom)?;
                }
            }
        }

        #[cfg(windows)]
        if writer.writer_ctx.fhandle.is_null() {
            // Check if fd is valid (file was already opened by C code)
            // If so, convert fd to fhandle to avoid creating a new file (which would truncate)
            if writer.writer_ctx.fd >= 0 {
                let handle = unsafe { _get_osfhandle(writer.writer_ctx.fd) };
                if handle != -1 {
                    debug!(
                        "dtvcc_writer_output: converting fd {} to fhandle",
                        writer.writer_ctx.fd
                    );
                    writer.writer_ctx.fhandle = handle as *mut _;
                }
            }

            // If fhandle is still null, we need to create a new file
            if writer.writer_ctx.fhandle.is_null() {
                if writer.writer_ctx.filename.is_null() {
                    return Err("Filename missing".to_owned())?;
                }
                let filename = unsafe {
                    CStr::from_ptr(writer.writer_ctx.filename)
                        .to_str()
                        .map_err(|err| err.to_string())
                }?;
                debug!("dtvcc_writer_output: creating {}", filename);
                let file =
                    File::create(filename).map_err(|err| format!("{}: {}", filename, err))?;
                writer.writer_ctx.fhandle = file.into_raw_handle();

                if is_false(writer.no_bom) {
                    if writer.encoding == ccx_encoding_type_CCX_ENC_UNICODE {
                        let bom = [0xff, 0xfe];
                        writer.write_to_file(&bom)?;
                    } else if writer.encoding == ccx_encoding_type_CCX_ENC_UTF_8 {
                        let bom = [0xef, 0xbb, 0xbf];
                        writer.write_to_file(&bom)?;
                    }
                }
            }
        }
        self.write(writer);
        Ok(())
    }

    /// Returns the bounds in which captions are present
    pub fn get_write_interval(&self, row_index: usize) -> (usize, usize) {
        let mut first = 0;
        let mut last = 0;

        for col in 0..CCX_DTVCC_SCREENGRID_COLUMNS as usize {
            if self.chars[row_index][col].is_set() {
                first = col;
                break;
            }
        }
        for col in (0..(CCX_DTVCC_SCREENGRID_COLUMNS as usize - 1)).rev() {
            if self.chars[row_index][col].is_set() {
                last = col;
                break;
            }
        }
        (first, last)
    }

    /// Write captions according to the output file type
    ///
    /// Calls the respective function for the output file type
    pub fn write(&self, writer: &mut Writer) {
        let result = match writer.write_format {
            ccx_output_format::CCX_OF_SRT => self.write_srt(writer),
            ccx_output_format::CCX_OF_SAMI => self.write_sami(writer),
            ccx_output_format::CCX_OF_TRANSCRIPT => self.write_transcript(writer),
            ccx_output_format::CCX_OF_SCC => self.write_scc(writer),
            _ => {
                self.write_debug();
                Err("Unsupported write format".to_owned())
            }
        };
        if let Err(err) = result {
            warn!("{err}");
        }
    }

    /// Write all captions from the row to the output file
    ///
    /// If use_colors is 'true' then <font color="xxx"></font> tags are added to the output
    pub fn write_row(
        &self,
        writer: &mut Writer,
        row_index: usize,
        use_colors: bool,
    ) -> Result<(), String> {
        let mut buf = Vec::new();
        let mut pen_color = dtvcc_pen_color::default();
        let mut pen_attribs = dtvcc_pen_attribs::default();
        let (first, last) = self.get_write_interval(row_index);
        debug!("First: {first}, Last: {last}");

        let has_service_charset =
            writer.writer_ctx.cd != (-1_isize) as iconv_t && !writer.writer_ctx.charset.is_null();

        // Determine if we should use UTF-16 mode (2 bytes for all chars) or
        // variable-width mode (1 byte for ASCII, 2 bytes for extended chars).
        // UTF-16/UCS-2 encodings require 2 bytes even for ASCII.
        // Variable-width encodings (EUC-KR, CP949, Shift-JIS, etc.) use 1 byte for ASCII.
        let use_utf16 = if has_service_charset {
            let charset = unsafe {
                CStr::from_ptr(writer.writer_ctx.charset)
                    .to_str()
                    .unwrap_or("")
            };
            is_utf16_charset(charset)
        } else {
            // No charset specified - default to variable-width for backward compatibility
            // with raw byte output (no encoding conversion)
            false
        };

        let mut has_p16 = false;
        for i in 0..last + 1 {
            if use_colors {
                self.change_pen_color(
                    &pen_color,
                    writer.no_font_color,
                    row_index,
                    i,
                    false,
                    &mut buf,
                );
            }
            self.change_pen_attribs(
                &pen_attribs,
                writer.no_font_color,
                row_index,
                i,
                false,
                &mut buf,
            );
            self.change_pen_attribs(
                &pen_attribs,
                writer.no_font_color,
                row_index,
                i,
                true,
                &mut buf,
            );
            if use_colors {
                self.change_pen_color(
                    &pen_color,
                    writer.no_font_color,
                    row_index,
                    i,
                    true,
                    &mut buf,
                )
            }
            pen_color = self.pen_colors[row_index][i];
            pen_attribs = self.pen_attribs[row_index][i];
            if i < first {
                buf.push(b' ');
            } else if has_service_charset {
                write_char(&self.chars[row_index][i], &mut buf, use_utf16);
            } else if self.chars[row_index][i].is_p16() {
                has_p16 = true;
                write_char(&self.chars[row_index][i], &mut buf, false);
            } else {
                write_symbol(&self.chars[row_index][i], &mut buf);
            }
        }
        // there can be unclosed tags or colors after the last symbol in a row
        if use_colors {
            self.change_pen_color(
                &pen_color,
                writer.no_font_color,
                row_index,
                CCX_DTVCC_SCREENGRID_COLUMNS as usize,
                false,
                &mut buf,
            )
        }
        self.change_pen_attribs(
            &pen_attribs,
            writer.no_font_color,
            row_index,
            CCX_DTVCC_SCREENGRID_COLUMNS as usize,
            false,
            &mut buf,
        );
        // Tags can still be crossed e.g <f><i>text</f></i>, but testing HTML code has shown that they still are handled correctly.
        if has_service_charset {
            let charset = unsafe {
                CStr::from_ptr(writer.writer_ctx.charset)
                    .to_str()
                    .map_err(|err| err.to_string())?
            };
            debug!("Charset: {charset}");
            if let Some(encoding) = Encoding::for_label(charset.as_bytes()) {
                let (cow, _encoding_used, had_errors) = encoding.decode(&buf);
                if had_errors {
                    println!("Warning: Had errors during encoding from {charset} to UTF-8");
                }
                if _encoding_used != encoding {
                    println!(
                        "Warning: Encoding specified ({}) does not match encoding detected ({})",
                        charset,
                        _encoding_used.name()
                    );
                }
                writer.write_encoded_str(&cow)?;
            } else {
                writer.write_encoded_bytes(&buf)?;
            }
        } else if has_p16 {
            writer.write_to_file(&buf)?;
        } else {
            writer.write_encoded_bytes(&buf)?;
        }

        Ok(())
    }

    /// Write captions in SRT format
    pub fn write_srt(&self, writer: &mut Writer) -> Result<(), String> {
        if self.is_screen_empty(writer) {
            return Ok(());
        }
        if self.time_ms_show + writer.subs_delay < 0 {
            return Ok(());
        }

        let time_show = get_time_str(self.time_ms_show + writer.subs_delay);
        let time_hide = get_time_str(self.time_ms_hide + writer.subs_delay);

        let counter = *writer.cea_708_counter;
        let line = format!("{}{}{} --> {}", counter, "\r\n", time_show, time_hide);
        writer.write_encoded_str(&line)?;
        writer.write_crlf()?;

        for row_index in 0..CCX_DTVCC_SCREENGRID_ROWS as usize {
            if !self.is_row_empty(row_index) {
                self.write_row(writer, row_index, true)?;
                writer.write_crlf()?;
            }
        }
        writer.write_crlf()?;
        Ok(())
    }

    /// Write captions in Transcripts format
    pub fn write_transcript(&self, writer: &mut Writer) -> Result<(), String> {
        if self.is_screen_empty(writer) {
            return Ok(());
        }
        if self.time_ms_show + writer.subs_delay < 0 {
            return Ok(());
        }

        let time_show = get_time_str(self.time_ms_show + writer.subs_delay);
        let time_hide = get_time_str(self.time_ms_hide + writer.subs_delay);

        let mut wrote_something = false;
        for row_index in 0..CCX_DTVCC_SCREENGRID_ROWS as usize {
            if !self.is_row_empty(row_index) {
                if wrote_something {
                    writer.write_crlf()?;
                }

                let mut buf = String::new();

                if is_true(writer.transcript_settings.showStartTime) {
                    buf.push_str(&time_show);
                    buf.push('|');
                }
                if is_true(writer.transcript_settings.showEndTime) {
                    buf.push_str(&time_hide);
                    buf.push('|');
                }
                if is_true(writer.transcript_settings.showCC) {
                    buf.push_str("CC1|"); //always CC1 because CEA-708 is field-independent
                }
                if is_true(writer.transcript_settings.showMode) {
                    buf.push_str("POP|"); //TODO caption mode(pop, rollup, etc.)
                }
                writer.write_encoded_str(&buf)?;
                self.write_row(writer, row_index, false)?;
                wrote_something = true;
            }
        }
        let end_frame = writer.end_frame.clone();
        writer.write_to_file(&end_frame)?;
        Ok(())
    }

    /// Write captions in SAMI format
    pub fn write_sami(&self, writer: &mut Writer) -> Result<(), String> {
        if self.is_screen_empty(writer) {
            return Err("Sami:- Screen is empty".to_owned());
        }
        if self.time_ms_show + writer.subs_delay < 0 {
            return Err(format!(
                "Sami:- timing is -ve, {}:{}",
                self.time_ms_show, writer.subs_delay
            ));
        }
        if self.cc_count == 1 {
            self.write_sami_header(writer)?;
        }
        let buf = format!(
            "<sync start={}><p class=\"unknowncc\">\r\n",
            self.time_ms_show + writer.subs_delay
        );
        writer.write_encoded_str(&buf)?;

        for row_index in 0..CCX_DTVCC_SCREENGRID_ROWS as usize {
            if !self.is_row_empty(row_index) {
                self.write_row(writer, row_index, true)?;
                writer.write_encoded_str("<br>\r\n")?;
            }
        }
        let buf = format!(
            "<sync start={}><p class=\"unknowncc\">&nbsp;</p></sync>\r\n\r\n",
            self.time_ms_hide + writer.subs_delay
        );
        writer.write_encoded_str(&buf)?;
        Ok(())
    }

    /// Writes the header according to the SAMI format
    pub fn write_sami_header(&self, writer: &mut Writer) -> Result<(), String> {
        let buf = "<sami>\r\n\
                            <head>\r\n\
                            <style type=\"text/css\">\r\n\
                            <!--\r\n\
                            p {margin-left: 16pt; margin-right: 16pt; margin-bottom: 16pt; margin-top: 16pt;\r\n\
                            text-align: center; font-size: 18pt; font-family: arial; font-weight: bold; color: #f0f0f0;}\r\n\
                            .unknowncc {Name:Unknown; lang:en-US; SAMIType:CC;}\r\n\
                            -->\r\n\
                            </style>\r\n\
                            </head>\r\n\r\n\
                            <body>\r\n";

        writer.write_encoded_str(buf)?;
        Ok(())
    }

    fn count_captions_lines_scc(&self) -> usize {
        (0..CCX_DTVCC_SCREENGRID_ROWS)
            .filter(|&row_index| !self.is_row_empty(row_index as usize))
            .count()
    }

    /// Write captions in SCC format
    pub fn write_scc(&self, writer: &mut Writer) -> Result<(), String> {
        fn adjust_odd_parity(value: u8) -> u8 {
            let mut ones = 0;
            for i in 0..=7 {
                if value & (1 << i) != 0 {
                    ones += 1;
                }
            }
            if ones % 2 == 0 {
                0b10000000 | value
            } else {
                value
            }
        }
        // This function is designed to assign appropriate SSC labels for positioning subtitles based on their length.
        // In some scenarios where the video stream provides lengthy subtitles that cannot fit within a single line.
        // Single-line subtitle can be placed in 15th row(most bottom row)
        // 2 line length subtitles can be placed in 14th and 15th row
        // 3 line length subtitles can be placed in 13th, 14th and 15th row
        fn add_needed_scc_labels(
            buf: &mut String,
            total_subtitle_count: usize,
            current_subtitle_count: usize,
        ) {
            match total_subtitle_count {
                // row 15, column 00
                1 => buf.push_str(" 94e0 94e0"),
                2 => {
                    if current_subtitle_count == 1 {
                        // row 14, column 00
                        buf.push_str(" 9440 9440");
                    } else {
                        // row 15, column 00
                        buf.push_str(" 94e0 94e0")
                    }
                }
                _ => {
                    if current_subtitle_count == 1 {
                        // row 13, column 04
                        buf.push_str(" 13e0 13e0");
                    } else if current_subtitle_count == 2 {
                        // row 14, column 00
                        buf.push_str(" 9440 9440");
                    } else {
                        // row 15, column 00
                        buf.push_str(" 94e0 94e0")
                    }
                }
            }
        }
        // The header must be the first line of the file. cc_count is 1 on the
        // first screen printed for this service, so write it then, before any
        // early return for an empty screen.
        if self.cc_count == 1 {
            writer.write_to_file(b"Scenarist_SCC V1.0\n\n")?;
        }

        if self.is_screen_empty(writer) {
            return Ok(());
        }

        if self.time_ms_show + writer.subs_delay < 0 {
            return Ok(());
        }

        // Shift by --delay, like the other formats
        let time_ms_show = self.time_ms_show + writer.subs_delay;
        let time_ms_hide = self.time_ms_hide + writer.subs_delay;

        if writer.old_cc_time_end == 0 {
            writer.old_cc_time_end = time_ms_show as i32;
        }

        let mut buf = String::new();
        let mut time_show = ccx_boundary_time::get_time(time_ms_show);
        let time_end = ccx_boundary_time::get_time(time_ms_hide);
        // One frame duration in milliseconds (truncated like the C path)
        let one_frame_ms =
            unsafe { (1000.0 / lib_ccxr::time::units::scc_frame_rate(current_fps)) as i64 };

        // Caption overlapping situation
        match writer.old_cc_time_end.cmp(&(time_show.time_in_ms as i32)) {
            Ordering::Greater => {
                // Correct the frame delay
                time_show.time_in_ms -= one_frame_ms;
                buf.push_str(&(get_scc_time_str(time_show) + "\t942c 942c ").to_owned());
                // Clear the buffer and start pop on caption
                buf.push_str("94ae 94ae 9420 9420");
            }
            Ordering::Less => {
                // Clear the screen for new caption
                let time_to_display = ccx_boundary_time::get_time(writer.old_cc_time_end as i64);
                buf.push_str(&(get_scc_time_str(time_to_display) + "\t942c 942c \n\n").to_owned());
                // Correct the frame delay
                time_show.time_in_ms -= one_frame_ms;
                // Clear the buffer and start pop on caption in new time
                buf.push_str(&(get_scc_time_str(time_show) + "\t94ae 94ae 9420 9420").to_owned());
            }
            Ordering::Equal => {
                time_show.time_in_ms -= one_frame_ms;
                buf.push_str(
                    &(get_scc_time_str(time_show) + "\t942c 942c 94ae 94ae 9420 9420").to_owned(),
                );
            }
        }

        let total_subtitle_count = self.count_captions_lines_scc();
        let mut current_subtitle_count = 0;

        for row_index in 0..CCX_DTVCC_SCREENGRID_ROWS as usize {
            if !self.is_row_empty(row_index) {
                current_subtitle_count += 1;
                add_needed_scc_labels(&mut buf, total_subtitle_count, current_subtitle_count);

                let (first, last) = self.get_write_interval(row_index);
                debug!("First: {first}, Last: {last}");

                let mut bytes_written = 0;
                for i in 0..last + 1 {
                    if bytes_written % 2 == 0 {
                        buf.push(' ');
                    }
                    let adjusted_val = adjust_odd_parity(self.chars[row_index][i].sym as u8);
                    buf = format!("{buf}{adjusted_val:x}");
                    bytes_written += 1;
                }
                // add 0x80 padding and form byte pair if the last byte pair is not form
                if bytes_written % 2 == 1 {
                    buf.push_str("80 ");
                } else {
                    buf.push(' ');
                }
            }
        }

        // Display caption (942f 942f)
        buf.push_str("942f 942f \n\n");
        writer.write_to_file(buf.as_bytes())?;

        writer.old_cc_time_end = time_end.time_in_ms as i32;
        Ok(())
    }

    /// Write debug messages
    ///
    /// Write all characters,show and hide time as a debug log
    pub fn write_debug(&self) {
        let time_show = get_time_str(self.time_ms_show);
        let time_hide = get_time_str(self.time_ms_hide);
        debug!("{time_show} --> {time_hide}");

        for row_index in 0..CCX_DTVCC_SCREENGRID_ROWS as usize {
            if !self.is_row_empty(row_index) {
                let mut buf = String::new();
                let (first, last) = self.get_write_interval(row_index);
                for sym in self.chars[row_index][first..=last].iter() {
                    buf.push_str(&format!("{:04X},", sym.sym));
                }
                debug!("{buf}");
            }
        }
    }

    /// Returns `true` if TV screen has no text
    ///
    /// If any text is found then 708 counter is incremented
    pub fn is_screen_empty(&self, writer: &mut Writer) -> bool {
        for index in 0..CCX_DTVCC_SCREENGRID_ROWS as usize {
            if !self.is_row_empty(index) {
                // we will write subtitle
                *writer.cea_708_counter += 1;
                return false;
            }
        }
        true
    }

    /// Returns `true` if row has no text
    pub fn is_row_empty(&self, row_index: usize) -> bool {
        for col_index in 0..CCX_DTVCC_SCREENGRID_COLUMNS as usize {
            if self.chars[row_index][col_index].is_set() {
                return false;
            }
        }
        true
    }

    /// Add underline(<u>) and italic(<i>) tags according to the pen attributes
    ///
    /// Open specifies if tag is an opening or closing tag
    pub fn change_pen_attribs(
        &self,
        pen_attribs: &dtvcc_pen_attribs,
        no_font_color: bool,
        row_index: usize,
        col_index: usize,
        open: bool,
        buf: &mut Vec<u8>,
    ) {
        if no_font_color {
            return;
        }
        let new_pen_attribs = if col_index >= CCX_DTVCC_SCREENGRID_COLUMNS as usize {
            dtvcc_pen_attribs::default()
        } else {
            self.pen_attribs[row_index][col_index]
        };

        if pen_attribs.italic != new_pen_attribs.italic {
            if is_true(pen_attribs.italic) && !open {
                buf.extend_from_slice(b"</i>");
            } else if is_false(pen_attribs.italic) && open {
                buf.extend_from_slice(b"<i>");
            }
        }
        if pen_attribs.underline != new_pen_attribs.underline {
            if is_true(pen_attribs.underline) && !open {
                buf.extend_from_slice(b"</u>");
            } else if is_false(pen_attribs.underline) && open {
                buf.extend_from_slice(b"<u>");
            }
        }
    }

    /// Add font(<font color="xxx">) tag according to the pen color
    ///
    /// Open specifies if tag is an opening or closing tag
    pub fn change_pen_color(
        &self,
        pen_color: &dtvcc_pen_color,
        no_font_color: bool,
        row_index: usize,
        col_index: usize,
        open: bool,
        buf: &mut Vec<u8>,
    ) {
        if no_font_color {
            return;
        }
        let new_pen_color = if col_index >= CCX_DTVCC_SCREENGRID_COLUMNS as usize {
            dtvcc_pen_color::default()
        } else {
            self.pen_colors[row_index][col_index]
        };
        if pen_color.fg_color != new_pen_color.fg_color {
            if pen_color.fg_color != 0x3F && !open {
                // should close older non-white color
                buf.extend_from_slice(b"</font>");
            } else if new_pen_color.fg_color != 0x3F && open {
                debug!("Colors: {col_index}");
                let (mut red, mut green, mut blue) = color_to_hex(new_pen_color.fg_color as u8);
                red *= 255 / 3;
                green *= 255 / 3;
                blue *= 255 / 3;
                let font_tag = format!("<font color=\"#{red:02x}{green:02x}{blue:02x}\">");
                buf.extend_from_slice(font_tag.as_bytes());
            }
        }
    }
}

#[cfg(test)]
mod test {
    use crate::utils::get_zero_allocated_obj;

    use super::*;

    #[test]
    fn test_clear() {
        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.time_ms_show = 1000;
        screen.time_ms_hide = 2000;
        screen.chars = [[dtvcc_symbol { sym: 1, init: 2 }; CCX_DTVCC_SCREENGRID_COLUMNS as usize];
            CCX_DTVCC_SCREENGRID_ROWS as usize];

        // Clear the screen will clear the chars and timings
        screen.clear();

        assert_eq!(screen.time_ms_show, -1);
        assert_eq!(screen.time_ms_hide, -1);
        for row in 0..CCX_DTVCC_SCREENGRID_ROWS as usize {
            for col in 0..CCX_DTVCC_SCREENGRID_COLUMNS as usize {
                assert_eq!(screen.chars[row][col], dtvcc_symbol::default());
            }
        }
    }

    #[test]
    fn test_update_time_show() {
        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.time_ms_show = -1;

        // Case 1: time_ms_show = -1     -> Update time show
        screen.update_time_show(2000);
        assert_eq!(screen.time_ms_show, 2000);

        // Case 2: time_ms_show > time   -> Update time show
        screen.update_time_show(1000);
        assert_eq!(screen.time_ms_show, 1000);

        // Case 3: time_ms_show < time   -> Do not update time show
        screen.update_time_show(2000);
        assert_eq!(screen.time_ms_show, 1000);
    }

    #[test]
    fn test_update_time_hide() {
        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.time_ms_hide = -1;

        // Case 1: time_ms_show = -1     -> Update time hide
        screen.update_time_hide(2000);
        assert_eq!(screen.time_ms_hide, 2000);

        // Case 2: time_ms_show < time   -> Update time hide
        screen.update_time_hide(3000);
        assert_eq!(screen.time_ms_hide, 3000);

        // Case 3: time_ms_show > time   -> Do not update time hide
        screen.update_time_hide(2000);
        assert_eq!(screen.time_ms_hide, 3000);
    }

    #[test]
    fn test_get_write_interval() {
        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.chars[0][2] = dtvcc_symbol::new(0x41);
        screen.chars[0][3] = dtvcc_symbol::new(0x42);
        screen.chars[0][4] = dtvcc_symbol::new(0x43);
        screen.chars[1][4] = dtvcc_symbol::new(0x43);

        // Mulitple row filed
        assert_eq!(screen.get_write_interval(0), (2, 4));
        // Single row filed
        assert_eq!(screen.get_write_interval(1), (4, 4));
        // Empty rows
        assert_eq!(screen.get_write_interval(2), (0, 0));
    }

    #[test]
    fn test_count_captions_lines_scc() {
        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();

        // No captions
        assert_eq!(screen.count_captions_lines_scc(), 0);

        // Set some non-default values
        screen.chars[0][2] = dtvcc_symbol::new(0x41);
        screen.chars[1][2] = dtvcc_symbol::new(0x42);
        screen.chars[2][2] = dtvcc_symbol::new(0x43);

        assert_eq!(screen.count_captions_lines_scc(), 3);
    }

    #[test]
    fn test_is_row_empty() {
        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();

        // Default emty row check
        assert!(screen.is_row_empty(0));
        assert!(screen.is_row_empty(1));

        // Non-default emty row check
        screen.chars[0][0] = dtvcc_symbol::new(0x51);
        assert!(!screen.is_row_empty(0));
        assert!(screen.is_row_empty(1));
    }

    /// Writes one caption ("A", shown 1.5 s to 2.5 s) with the given
    /// `--delay` and returns what ended up in the output file.
    #[cfg(unix)]
    fn write_screen_with_delay(format: ccx_output_format, subs_delay: LLONG) -> String {
        use std::fs::File;
        use std::io::{Read, Seek, SeekFrom};
        use std::os::unix::io::{FromRawFd, IntoRawFd};
        use tempfile::tempfile;

        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.chars[0][0] = dtvcc_symbol::new(0x41);
        screen.time_ms_show = 1500;
        screen.time_ms_hide = 2500;
        screen.cc_count = 1;

        let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
        writer_ctx.fd = tempfile()
            .expect("Failed to create temp file")
            .into_raw_fd();
        writer_ctx.cd = (-1_isize) as iconv_t;
        let mut transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();
        transcript_settings.showStartTime = 1;
        transcript_settings.showEndTime = 1;

        let mut counter = 0u32;
        let mut writer = Writer::new(
            &mut counter,
            subs_delay,
            format,
            &mut writer_ctx,
            1, // no font tags, the pen colors here are zeroed
            &transcript_settings,
            0,
            b"\r\n",
        );
        screen.write(&mut writer);

        let mut file = unsafe { File::from_raw_fd(writer_ctx.fd) };
        let mut output = String::new();
        file.seek(SeekFrom::Start(0)).unwrap();
        file.read_to_string(&mut output).unwrap();
        output
    }

    #[test]
    #[cfg(unix)]
    fn test_write_srt_applies_subs_delay() {
        let output = write_screen_with_delay(ccx_output_format::CCX_OF_SRT, 0);
        assert_eq!(output, "1\r\n00:00:01,500 --> 00:00:02,500\r\nA\r\n\r\n");

        let output = write_screen_with_delay(ccx_output_format::CCX_OF_SRT, 5000);
        assert_eq!(output, "1\r\n00:00:06,500 --> 00:00:07,500\r\nA\r\n\r\n");

        let output = write_screen_with_delay(ccx_output_format::CCX_OF_SRT, -500);
        assert_eq!(output, "1\r\n00:00:01,000 --> 00:00:02,000\r\nA\r\n\r\n");
    }

    #[test]
    #[cfg(unix)]
    fn test_write_transcript_applies_subs_delay() {
        let output = write_screen_with_delay(ccx_output_format::CCX_OF_TRANSCRIPT, 0);
        assert_eq!(output, "00:00:01,500|00:00:02,500|A\r\n");

        let output = write_screen_with_delay(ccx_output_format::CCX_OF_TRANSCRIPT, 5000);
        assert_eq!(output, "00:00:06,500|00:00:07,500|A\r\n");
    }

    #[test]
    #[cfg(unix)]
    fn test_write_scc_applies_subs_delay() {
        // current_fps is mocked to 30.0 in tests: 1500 ms minus one frame
        // (33 ms) is 1467 ms => 00:00:01:14. cc_count is 1, so the header
        // comes first.
        let output = write_screen_with_delay(ccx_output_format::CCX_OF_SCC, 0);
        assert!(
            output.starts_with("Scenarist_SCC V1.0\n\n00:00:01:14\t"),
            "{}",
            output
        );

        let output = write_screen_with_delay(ccx_output_format::CCX_OF_SCC, 5000);
        assert!(
            output.starts_with("Scenarist_SCC V1.0\n\n00:00:06:14\t"),
            "{}",
            output
        );
    }

    #[test]
    #[cfg(unix)]
    fn test_write_scc_timecode_uses_current_fps() {
        // In test builds current_fps is mocked to 30.0 (see crate::lib.rs).
        use std::io::{Read, Seek, SeekFrom};
        use std::os::unix::io::AsRawFd;
        use tempfile::tempfile;

        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.time_ms_show = 500;
        screen.time_ms_hide = 2000;
        screen.chars[0][0] = dtvcc_symbol::new(0x41);

        let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();
        let mut temp_file = tempfile().expect("Failed to create temp file");
        writer_ctx.fd = temp_file.as_raw_fd();
        writer_ctx.filename = std::ptr::null_mut();

        let mut counter = 0u32;
        let mut writer = Writer::new(
            &mut counter,
            0,
            ccx_output_format::CCX_OF_SCC,
            &mut writer_ctx,
            0,
            &transcript_settings,
            0,
            b"\r\n",
            ccx_encoding_type_CCX_ENC_UTF_8,
        );

        screen
            .write_scc(&mut writer)
            .expect("write_scc should succeed");

        temp_file.seek(SeekFrom::Start(0)).unwrap();
        let mut output = String::new();
        temp_file.read_to_string(&mut output).unwrap();

        // 500 ms minus one frame (33 ms at 30 fps) leaves 467 ms => frame 14.
        // The old hardcoded 29.97 math would produce frame 13 for both steps.
        assert!(
            output.starts_with("00:00:00:14"),
            "unexpected SCC timecode: {:?}",
            output
        );
    }

    /// Runs write_scc on `screen` into a temp file and returns what was written.
    #[cfg(unix)]
    fn write_scc_output(screen: &dtvcc_tv_screen) -> String {
        use std::io::{Read, Seek, SeekFrom};
        use std::os::unix::io::AsRawFd;
        use tempfile::tempfile;

        let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();
        let mut temp_file = tempfile().expect("Failed to create temp file");
        writer_ctx.fd = temp_file.as_raw_fd();
        writer_ctx.filename = std::ptr::null_mut();

        let mut counter = 0u32;
        let mut writer = Writer::new(
            &mut counter,
            0,
            ccx_output_format::CCX_OF_SCC,
            &mut writer_ctx,
            0,
            &transcript_settings,
            0,
            b"\r\n",
        );
        screen
            .write_scc(&mut writer)
            .expect("write_scc should succeed");

        temp_file.seek(SeekFrom::Start(0)).unwrap();
        let mut output = String::new();
        temp_file.read_to_string(&mut output).unwrap();
        output
    }

    #[test]
    #[cfg(unix)]
    fn test_write_scc_header_before_first_caption() {
        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.cc_count = 1; // first screen printed for this service
        screen.time_ms_show = 500;
        screen.time_ms_hide = 2000;
        screen.chars[0][0] = dtvcc_symbol::new(0x41);

        let output = write_scc_output(&screen);
        assert!(
            output.starts_with("Scenarist_SCC V1.0\n\n00:00:00:14\t"),
            "header must come before the first caption: {:?}",
            output
        );
    }

    #[test]
    #[cfg(unix)]
    fn test_write_scc_header_only_once() {
        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.cc_count = 2; // second screen: header was already written
        screen.time_ms_show = 500;
        screen.time_ms_hide = 2000;
        screen.chars[0][0] = dtvcc_symbol::new(0x41);

        let output = write_scc_output(&screen);
        assert!(
            !output.contains("Scenarist_SCC"),
            "header must not be repeated: {:?}",
            output
        );
    }

    #[test]
    #[cfg(unix)]
    fn test_write_scc_header_when_first_screen_empty() {
        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.cc_count = 1;

        let output = write_scc_output(&screen);
        assert_eq!(output, "Scenarist_SCC V1.0\n\n");
    }

    #[test]
    #[cfg(unix)]
    fn test_writer_output_with_valid_fd() {
        // Test that writer_output works when fd is already set (stdout mode)
        // This tests the fix for issue #1693
        use std::fs::File;
        use std::os::unix::io::{FromRawFd, IntoRawFd};
        use tempfile::tempfile;

        let screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();

        // Create a temp file and use its fd (simulates stdout being pre-set)
        let temp_file = tempfile().expect("Failed to create temp file");
        writer_ctx.fd = temp_file.into_raw_fd();
        writer_ctx.filename = std::ptr::null_mut(); // filename is null in stdout mode

        let mut counter = 0u32;
        let mut writer = Writer::new(
            &mut counter,
            0,
            ccx_output_format::CCX_OF_SRT,
            &mut writer_ctx,
            0,
            &transcript_settings,
            0,
            b"\r\n",
            ccx_encoding_type_CCX_ENC_UTF_8,
        );

        // This should succeed without error (fd is valid, not -1)
        let result = screen.writer_output(&mut writer);
        assert!(
            result.is_ok(),
            "writer_output should succeed when fd is valid"
        );

        // Clean up: convert fd back to File so it gets closed on drop
        let _file = unsafe { File::from_raw_fd(writer_ctx.fd) };
    }

    #[test]
    #[cfg(unix)]
    fn test_writer_output_missing_filename_and_fd() {
        // Test that writer_output returns error when both filename and fd are invalid
        // This is the expected behavior that was causing panic before the fix
        let screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();

        // Both filename is null and fd is -1 (invalid state)
        writer_ctx.fd = -1;
        writer_ctx.filename = std::ptr::null_mut();

        let mut counter = 0u32;
        let mut writer = Writer::new(
            &mut counter,
            0,
            ccx_output_format::CCX_OF_SRT,
            &mut writer_ctx,
            0,
            &transcript_settings,
            0,
            b"\r\n",
            ccx_encoding_type_CCX_ENC_UTF_8,
        );

        // This should return an error, not panic
        let result = screen.writer_output(&mut writer);
        assert!(
            result.is_err(),
            "writer_output should return error when filename and fd are invalid"
        );
        assert_eq!(result.unwrap_err(), "Filename missing");
    }

    #[test]
    #[cfg(unix)]
    fn test_writer_output_create_error_names_file() {
        // When the per-service file can't be created (e.g. -o /dev/null makes
        // it /dev/null.p1.svc01.srt), the error must say which file it was.
        use std::ffi::CString;

        let screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();

        // A directory can't be opened as a file.
        let dir = tempfile::tempdir().expect("Failed to create temp dir");
        let path = dir.path().to_str().unwrap().to_owned();
        let filename = CString::new(path.clone()).unwrap();
        writer_ctx.fd = -1;
        writer_ctx.filename = filename.as_ptr() as *mut _;

        let mut counter = 0u32;
        let mut writer = Writer::new(
            &mut counter,
            0,
            ccx_output_format::CCX_OF_SRT,
            &mut writer_ctx,
            0,
            &transcript_settings,
            0,
            b"\r\n",
            ccx_encoding_type_CCX_ENC_UTF_8,
        );

        let err = screen
            .writer_output(&mut writer)
            .expect_err("creating a file over a directory must fail");
        assert!(err.contains(&path), "error should name the file: {}", err);
        assert_eq!(writer_ctx.fd, -1);
    }

    #[test]
    #[cfg(unix)]
    fn test_write_srt_encodings() {
        use std::fs::File;
        use std::io::{Read, Seek, SeekFrom};
        use std::os::unix::io::{FromRawFd, IntoRawFd};
        use tempfile::tempfile;

        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.time_ms_show = 1000;
        screen.time_ms_hide = 2000;
        screen.chars[0][0] = dtvcc_symbol::new(0x76);
        screen.chars[0][1] = dtvcc_symbol::new(0x6f);
        screen.chars[0][2] = dtvcc_symbol::new(0x63);
        screen.chars[0][3] = dtvcc_symbol::new(0xea);

        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();

        {
            let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
            let temp_file = tempfile().expect("Failed to create temp file");
            writer_ctx.fd = temp_file.into_raw_fd();
            writer_ctx.cd = -1 as _;
            let mut counter = 0u32;
            let mut writer = Writer::new(
                &mut counter,
                0,
                ccx_output_format::CCX_OF_SRT,
                &mut writer_ctx,
                0,
                &transcript_settings,
                0,
                b"\r\n",
                ccx_encoding_type_CCX_ENC_UTF_8,
            );
            screen.write_srt(&mut writer).unwrap();
            let mut file = unsafe { File::from_raw_fd(writer_ctx.fd) };
            file.seek(SeekFrom::Start(0)).unwrap();
            let mut output = Vec::new();
            file.read_to_end(&mut output).unwrap();
            assert!(output
                .windows(5)
                .any(|w| w == [0x76, 0x6f, 0x63, 0xc3, 0xaa]));
        }

        {
            let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
            let temp_file = tempfile().expect("Failed to create temp file");
            writer_ctx.fd = temp_file.into_raw_fd();
            writer_ctx.cd = -1 as _;
            let mut counter = 0u32;
            let mut writer = Writer::new(
                &mut counter,
                0,
                ccx_output_format::CCX_OF_SRT,
                &mut writer_ctx,
                0,
                &transcript_settings,
                0,
                b"\r\n",
                ccx_encoding_type_CCX_ENC_LATIN_1,
            );
            screen.write_srt(&mut writer).unwrap();
            let mut file = unsafe { File::from_raw_fd(writer_ctx.fd) };
            file.seek(SeekFrom::Start(0)).unwrap();
            let mut output = Vec::new();
            file.read_to_end(&mut output).unwrap();
            assert!(output.windows(4).any(|w| w == [0x76, 0x6f, 0x63, 0xea]));
            assert!(!output.contains(&0xc3));
        }

        {
            let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
            let temp_file = tempfile().expect("Failed to create temp file");
            writer_ctx.fd = temp_file.into_raw_fd();
            writer_ctx.cd = -1 as _;
            let mut counter = 0u32;
            let mut writer = Writer::new(
                &mut counter,
                0,
                ccx_output_format::CCX_OF_SRT,
                &mut writer_ctx,
                0,
                &transcript_settings,
                0,
                b"\r\n",
                ccx_encoding_type_CCX_ENC_UNICODE,
            );
            screen.write_srt(&mut writer).unwrap();
            let mut file = unsafe { File::from_raw_fd(writer_ctx.fd) };
            file.seek(SeekFrom::Start(0)).unwrap();
            let mut output = Vec::new();
            file.read_to_end(&mut output).unwrap();
            assert!(output
                .windows(8)
                .any(|w| w == [0x76, 0x00, 0x6f, 0x00, 0x63, 0x00, 0xea, 0x00]));
        }
    }

    #[test]
    #[cfg(unix)]
    fn test_writer_output_bom() {
        use std::ffi::CString;
        use std::fs::File;
        use std::io::Read;
        use std::os::unix::io::FromRawFd;

        let screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();

        let temp_dir = tempfile::tempdir().unwrap();

        {
            let file_path = temp_dir.path().join("utf8.srt");
            let c_path = CString::new(file_path.to_str().unwrap()).unwrap();
            let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
            writer_ctx.fd = -1;
            writer_ctx.filename = c_path.into_raw();
            let mut counter = 0u32;
            let mut writer = Writer::new(
                &mut counter,
                0,
                ccx_output_format::CCX_OF_SRT,
                &mut writer_ctx,
                0,
                &transcript_settings,
                0,
                b"\r\n",
                ccx_encoding_type_CCX_ENC_UTF_8,
            );
            screen.writer_output(&mut writer).unwrap();
            let mut file = File::open(&file_path).unwrap();
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).unwrap();
            assert!(buf.starts_with(&[0xef, 0xbb, 0xbf]));
            unsafe {
                let _ = CString::from_raw(writer_ctx.filename);
                let _ = File::from_raw_fd(writer_ctx.fd);
            }
        }

        {
            let file_path = temp_dir.path().join("unicode.srt");
            let c_path = CString::new(file_path.to_str().unwrap()).unwrap();
            let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
            writer_ctx.fd = -1;
            writer_ctx.filename = c_path.into_raw();
            let mut counter = 0u32;
            let mut writer = Writer::new(
                &mut counter,
                0,
                ccx_output_format::CCX_OF_SRT,
                &mut writer_ctx,
                0,
                &transcript_settings,
                0,
                b"\r\n",
                ccx_encoding_type_CCX_ENC_UNICODE,
            );
            screen.writer_output(&mut writer).unwrap();
            let mut file = File::open(&file_path).unwrap();
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).unwrap();
            assert!(buf.starts_with(&[0xff, 0xfe]));
            unsafe {
                let _ = CString::from_raw(writer_ctx.filename);
                let _ = File::from_raw_fd(writer_ctx.fd);
            }
        }

        {
            let file_path = temp_dir.path().join("latin1.srt");
            let c_path = CString::new(file_path.to_str().unwrap()).unwrap();
            let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
            writer_ctx.fd = -1;
            writer_ctx.filename = c_path.into_raw();
            let mut counter = 0u32;
            let mut writer = Writer::new(
                &mut counter,
                0,
                ccx_output_format::CCX_OF_SRT,
                &mut writer_ctx,
                0,
                &transcript_settings,
                0,
                b"\r\n",
                ccx_encoding_type_CCX_ENC_LATIN_1,
            );
            screen.writer_output(&mut writer).unwrap();
            let mut file = File::open(&file_path).unwrap();
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).unwrap();
            assert!(!buf.starts_with(&[0xef, 0xbb, 0xbf]));
            assert!(!buf.starts_with(&[0xff, 0xfe]));
            unsafe {
                let _ = CString::from_raw(writer_ctx.filename);
                let _ = File::from_raw_fd(writer_ctx.fd);
            }
        }
    }

    #[test]
    #[cfg(unix)]
    fn test_write_row_service_charset_override() {
        use std::ffi::CString;
        use std::fs::File;
        use std::io::{Read, Seek, SeekFrom};
        use std::os::unix::io::{FromRawFd, IntoRawFd};
        use tempfile::tempfile;

        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.chars[0][0] = dtvcc_symbol::new(0x76);
        screen.chars[0][1] = dtvcc_symbol::new(0x6f);
        screen.chars[0][2] = dtvcc_symbol::new(0x63);
        screen.chars[0][3] = dtvcc_symbol::new(0xea);

        let charset_c = CString::new("ISO-8859-1").unwrap();
        let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
        let temp_file = tempfile().expect("Failed to create temp file");
        writer_ctx.fd = temp_file.into_raw_fd();
        writer_ctx.charset = charset_c.as_ptr() as *mut _;
        writer_ctx.cd = 1 as _;

        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();
        let mut counter = 0u32;
        let mut writer = Writer::new(
            &mut counter,
            0,
            ccx_output_format::CCX_OF_SRT,
            &mut writer_ctx,
            0,
            &transcript_settings,
            0,
            b"\r\n",
            ccx_encoding_type_CCX_ENC_UTF_8,
        );

        screen.write_row(&mut writer, 0, false).unwrap();

        let mut file = unsafe { File::from_raw_fd(writer_ctx.fd) };
        file.seek(SeekFrom::Start(0)).unwrap();
        let mut output = Vec::new();
        file.read_to_end(&mut output).unwrap();
        assert_eq!(output, vec![0x76, 0x6f, 0x63, 0xc3, 0xaa]);
    }

    #[test]
    #[cfg(unix)]
    fn test_write_srt_sparse_row_no_nul_bytes() {
        use std::fs::File;
        use std::io::{Read, Seek, SeekFrom};
        use std::os::unix::io::{FromRawFd, IntoRawFd};
        use tempfile::tempfile;

        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        screen.time_ms_show = 1000;
        screen.time_ms_hide = 2000;
        screen.chars[0][0] = dtvcc_symbol::new(0x41);
        screen.chars[0][1] = dtvcc_symbol { sym: 0, init: 0 };
        screen.chars[0][2] = dtvcc_symbol::new(0xea);

        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();
        let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
        let temp_file = tempfile().unwrap();
        writer_ctx.fd = temp_file.into_raw_fd();
        writer_ctx.cd = -1 as _;

        let mut counter = 0u32;
        let mut writer = Writer::new(
            &mut counter,
            0,
            ccx_output_format::CCX_OF_SRT,
            &mut writer_ctx,
            0,
            &transcript_settings,
            0,
            b"\r\n",
            ccx_encoding_type_CCX_ENC_UTF_8,
        );

        screen.write_srt(&mut writer).unwrap();

        let mut file = unsafe { File::from_raw_fd(writer_ctx.fd) };
        file.seek(SeekFrom::Start(0)).unwrap();
        let mut output = Vec::new();
        file.read_to_end(&mut output).unwrap();

        assert!(!output.contains(&0x00));
        assert!(output.windows(4).any(|w| w == [0x41, 0x20, 0xc3, 0xaa]));
    }

    #[test]
    #[cfg(unix)]
    fn test_write_row_p16_no_charset_raw_bytes() {
        use std::fs::File;
        use std::io::{Read, Seek, SeekFrom};
        use std::os::unix::io::{FromRawFd, IntoRawFd};
        use tempfile::tempfile;

        let mut screen = get_zero_allocated_obj::<dtvcc_tv_screen>();
        let p16_sym = dtvcc_symbol::new_16(0xB0, 0xA1);
        assert!(p16_sym.is_set());
        assert!(p16_sym.is_p16());
        screen.chars[0][0] = p16_sym;
        assert!(!screen.is_row_empty(0));

        let transcript_settings = get_zero_allocated_obj::<ccx_encoders_transcript_format>();
        let mut writer_ctx = get_zero_allocated_obj::<dtvcc_writer_ctx>();
        let temp_file = tempfile().unwrap();
        writer_ctx.fd = temp_file.into_raw_fd();
        writer_ctx.cd = -1 as _;

        let mut counter = 0u32;
        let mut writer = Writer::new(
            &mut counter,
            0,
            ccx_output_format::CCX_OF_SRT,
            &mut writer_ctx,
            0,
            &transcript_settings,
            0,
            b"\r\n",
            ccx_encoding_type_CCX_ENC_UTF_8,
        );

        screen.write_row(&mut writer, 0, false).unwrap();

        let mut file = unsafe { File::from_raw_fd(writer_ctx.fd) };
        file.seek(SeekFrom::Start(0)).unwrap();
        let mut output = Vec::new();
        file.read_to_end(&mut output).unwrap();

        assert_eq!(output, vec![0xB0, 0xA1]);
    }
}
