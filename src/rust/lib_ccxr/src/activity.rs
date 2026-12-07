#![allow(static_mut_refs)] // Temporary fix for mutable static variable
use crate::common::Options;
use std::io;
use std::io::Write;
use std::os::raw::c_ulong;

pub trait ActivityExt {
    fn activity_report_version(&mut self, version: &str);
    /// Writes the GUI-mode version banner to `writer` when GUI reports are enabled.
    fn write_version_report(&self, version: &str, writer: &mut impl Write) -> io::Result<()>;
    fn activity_input_file_closed(&mut self);
    fn activity_input_file_open(&mut self, filename: &str);
    fn activity_report_data_read(&mut self, net_activity_gui: &mut c_ulong);
    fn activity_video_info(
        &mut self,
        hor_size: u32,
        vert_size: u32,
        aspect_ratio: &str,
        framerate: &str,
    );
}
impl ActivityExt for Options {
    fn activity_report_version(&mut self, version: &str) {
        self.write_version_report(version, &mut io::stderr())
            .unwrap();
    }

    fn write_version_report(&self, version: &str, writer: &mut impl Write) -> io::Result<()> {
        if self.gui_mode_reports {
            writeln!(writer, "###VERSION#CCExtractor#{version}")?;
            writer.flush()?;
        }
        Ok(())
    }
    fn activity_input_file_closed(&mut self) {
        if self.gui_mode_reports {
            let mut stderr = io::stderr();
            writeln!(stderr, "###INPUTFILECLOSED").unwrap();
            stderr.flush().unwrap();
        }
    }

    fn activity_input_file_open(&mut self, filename: &str) {
        if self.gui_mode_reports {
            let mut stderr = io::stderr();
            writeln!(stderr, "###INPUTFILEOPEN#{filename}").unwrap();
            stderr.flush().unwrap();
        }
    }

    fn activity_report_data_read(&mut self, net_activity_gui: &mut c_ulong) {
        if self.gui_mode_reports {
            let mut stderr = io::stderr();
            writeln!(stderr, "###DATAREAD#{}", (*net_activity_gui) / 1000).unwrap();
            stderr.flush().unwrap();
        }
    }
    fn activity_video_info(
        &mut self,
        hor_size: u32,
        vert_size: u32,
        aspect_ratio: &str,
        framerate: &str,
    ) {
        if self.gui_mode_reports {
            let mut stderr = io::stderr();
            writeln!(
                stderr,
                "###VIDEOINFO#{}#{}#{}#{}",
                hor_size, vert_size, aspect_ratio, framerate
            )
            .unwrap();
            stderr.flush().unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_write_version_report_uses_passed_version() {
        let opt = Options {
            gui_mode_reports: true,
            ..Default::default()
        };
        let mut buf = Vec::new();
        opt.write_version_report("0.96.6", &mut buf).unwrap();
        assert_eq!(
            String::from_utf8(buf).unwrap(),
            "###VERSION#CCExtractor#0.96.6\n"
        );
    }

    #[test]
    fn test_write_version_report_skips_when_disabled() {
        let opt = Options {
            gui_mode_reports: false,
            ..Default::default()
        };
        let mut buf = Vec::new();
        opt.write_version_report("0.96.6", &mut buf).unwrap();
        assert!(buf.is_empty());
    }
}
