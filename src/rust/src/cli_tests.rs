//! Command line tests that go through the real entry point, `ccxr_parse_parameters`, and check
//! the C `ccx_options` it fills in. The tests in parser.rs stop at the Rust `Options`, so they
//! can't see problems in the legacy spelling conversion or in the copy to C.

use std::ffi::{CStr, CString};
use std::sync::Mutex;

use serial_test::serial;

use crate::bindings::*;
use crate::{ccx_options, ccxr_parse_parameters, tlt_config, usercolor_rgb};

/// `ccxr_parse_parameters` writes to global C state, so these tests must not run concurrently.
static PARSE_LOCK: Mutex<()> = Mutex::new(());

/// Value of `CCX_DMT_DECODER_608` in ccx_common_constants.h
const CCX_DMT_DECODER_608: i64 = 0x10;

struct ParsedCState {
    code: i32,
    options: ccx_s_options,
    teletext: ccx_s_teletext_config,
    usercolor_rgb: [u8; 8],
    file_buffer_size: i32,
    mpeg_clock_freq: i32,
    cap_words: Vec<String>,
    prof_words: Vec<String>,
}

/// Copy the words out of a C word list.
///
/// # Safety
///
/// `list.words` must point to `list.len` valid C strings, unless `list.len` is 0.
unsafe fn words_of(list: *const word_list) -> Vec<String> {
    let list = std::ptr::read(list);
    (0..list.len)
        .filter_map(|i| c_string(*list.words.add(i)))
        .collect()
}

/// Run `args` (without the program name) the way `main()` does, and return a snapshot of the
/// exit code and C options/globals before releasing `PARSE_LOCK`.
fn parse_to_c_state(args: &[&str]) -> ParsedCState {
    let _guard = PARSE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let arguments: Vec<CString> = std::iter::once(&"ccextractor")
        .chain(args.iter())
        .map(|arg| CString::new(*arg).unwrap())
        .collect();
    let mut argv: Vec<*mut std::os::raw::c_char> = arguments
        .iter()
        .map(|arg| arg.as_ptr().cast_mut())
        .collect();
    // Each pointer refers to a CString that lives until the end of this function
    unsafe {
        // Start from the zeroed state the globals have in test builds, so a test can't see values
        // left by another one. The old strings are leaked on purpose: copies returned by earlier
        // calls may still point to them.
        ccx_options = std::mem::zeroed();
        tlt_config = std::mem::zeroed();
        crate::FILEBUFFERSIZE = 0;
        crate::MPEG_CLOCK_FREQ = 90_000;
        crate::capitalization_list = std::mem::zeroed();
        crate::profane = std::mem::zeroed();
        usercolor_rgb = [0; 8];
        let code = ccxr_parse_parameters(argv.len() as _, argv.as_mut_ptr());
        ParsedCState {
            code,
            options: std::ptr::read(&raw const ccx_options),
            teletext: std::ptr::read(&raw const tlt_config),
            usercolor_rgb: std::ptr::read(&raw const usercolor_rgb),
            file_buffer_size: crate::FILEBUFFERSIZE,
            mpeg_clock_freq: crate::MPEG_CLOCK_FREQ,
            cap_words: words_of(&raw const crate::capitalization_list),
            prof_words: words_of(&raw const crate::profane),
        }
    }
}

fn parse_to_c(args: &[&str]) -> (i32, ccx_s_options, ccx_s_teletext_config) {
    let state = parse_to_c_state(args);
    (state.code, state.options, state.teletext)
}

fn parse_to_c_with_usercolor(
    args: &[&str],
) -> (i32, ccx_s_options, ccx_s_teletext_config, [u8; 8]) {
    let state = parse_to_c_state(args);
    (
        state.code,
        state.options,
        state.teletext,
        state.usercolor_rgb,
    )
}

/// The C string `ptr` points to, or `None` if it is null.
fn c_string(ptr: *const std::os::raw::c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    Some(
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// One command line case: ways to write some options, and a check on the C options they give.
struct Case {
    /// Each entry is one way to write the same thing (for example the new and the old spelling).
    /// All of them must be accepted and pass `check`.
    spellings: &'static [&'static [&'static str]],
    /// Input sources like `--stdin` don't allow an input file. The other cases get one.
    with_input_file: bool,
    check: fn(&ccx_s_options, &ccx_s_teletext_config) -> bool,
    check_globals: Option<fn(i32, i32) -> bool>,
}

impl Case {
    /// The arguments of one spelling, after the program name.
    fn args(&self, spelling: &[&'static str]) -> Vec<&'static str> {
        let input: &[&'static str] = if self.with_input_file {
            &["input.ts"]
        } else {
            &[]
        };
        input.iter().chain(spelling).copied().collect()
    }
}

/// A case whose arguments follow an input file.
fn case(
    spellings: &'static [&'static [&'static str]],
    check: fn(&ccx_s_options, &ccx_s_teletext_config) -> bool,
) -> Case {
    Case {
        spellings,
        with_input_file: true,
        check,
        check_globals: None,
    }
}

fn case_globals(
    spellings: &'static [&'static [&'static str]],
    check_globals: fn(i32, i32) -> bool,
) -> Case {
    Case {
        spellings,
        with_input_file: true,
        check: |_, _| true,
        check_globals: Some(check_globals),
    }
}

/// A case for an input source that doesn't allow an input file.
fn case_without_input_file(
    spellings: &'static [&'static [&'static str]],
    check: fn(&ccx_s_options, &ccx_s_teletext_config) -> bool,
) -> Case {
    Case {
        spellings,
        with_input_file: false,
        check,
        check_globals: None,
    }
}

/// Every command line case. An option counts as tested only if a case here uses it (see
/// `test_every_option_has_a_case`).
fn cases() -> Vec<Case> {
    vec![
        case(
            &[&["--delay", "-500"], &["--delay=-500"], &["-delay", "-500"]],
            |o, _| o.enc_cfg.subs_delay == -500,
        ),
        case(
            &[&["--out=webvtt"], &["-out=webvtt"], &["--webvtt"]],
            |o, _| {
                o.write_format == ccx_output_format::CCX_OF_WEBVTT
                    && o.enc_cfg.write_format == ccx_output_format::CCX_OF_WEBVTT
            },
        ),
        case(&[&["--ucla"], &["-ucla"], &["-UCLA"]], |o, _| o.ucla == 1),
        case(&[&["--608"], &["-608"]], |o, _| {
            o.debug_mask & CCX_DMT_DECODER_608 != 0
        }),
        case(&[&["--no-fontcolor"], &["-nofontcolor"]], |o, _| {
            o.nofontcolor == 1 && o.enc_cfg.no_font_color == 1
        }),
        case(
            &[&["--gui-mode-reports"], &["--gui_mode_reports"]],
            |o, _| o.gui_mode_reports == 1,
        ),
        case(
            &[&["--startat", "1:30"], &["-startat", "00:01:30"]],
            |o, _| o.extraction_start.set == 1 && o.extraction_start.time_in_ms == 90_000,
        ),
        case(&[&["--sentencecap"], &["-sc"]], |o, _| {
            o.enc_cfg.sentence_cap == 1
        }),
        case(&[&["--mkvlang", "eng"]], |o, _| {
            c_string(o.mkvlang).as_deref() == Some("eng")
        }),
        // The C config keeps the decimal page number; ccextractor.c converts it to BCD
        case(&[&["--tpage", "777"]], |_, t| t.page == 777),
        // The C options keep the --stream timeout in seconds
        case(&[&["--stream", "5"], &["-s", "5"]], |o, _| {
            o.live_stream == 5
        }),
        // Without a number, as in C, there is no timeout
        case(&[&["--stream"], &["-s"]], |o, _| o.live_stream == -1),
        // Input formats set the C demuxer mode
        case(&[&["--es"], &["-es"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_ELEMENTARY_OR_NOT_FOUND as _
        }),
        case(&[&["--ts"], &["-ts"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_TRANSPORT as _
        }),
        case(&[&["--ps"], &["-ps"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_PROGRAM as _
        }),
        case(
            &[&["--asf"], &["-asf"], &["--dvr-ms"], &["-dvr-ms"]],
            |o, _| o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_ASF as _,
        ),
        case(&[&["--wtv"], &["-wtv"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_WTV as _
        }),
        case(&[&["--mp4"], &["-mp4"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_MP4 as _
        }),
        case(&[&["--mkv"], &["-mkv"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_MKV as _
        }),
        case(
            &[
                &["--datastreamtype", "0x24"],
                &["--datastreamtype=0x24"],
                &["--datastreamtype", "36"],
                &["-datastreamtype", "0x24"],
            ],
            |o, _| o.demux_cfg.ts_datastreamtype == ccx_stream_type_CCX_STREAM_TYPE_VIDEO_HEVC as _,
        ),
        case(
            &[&["--datastreamtype", "0x02"], &["--datastreamtype", "2"]],
            |o, _| {
                o.demux_cfg.ts_datastreamtype == ccx_stream_type_CCX_STREAM_TYPE_VIDEO_MPEG2 as _
            },
        ),
        case(
            &[
                &["--streamtype", "0x24"],
                &["--streamtype=0x24"],
                &["--streamtype", "36"],
                &["-streamtype", "0x24"],
            ],
            |o, _| {
                o.demux_cfg.ts_forced_streamtype == ccx_stream_type_CCX_STREAM_TYPE_VIDEO_HEVC as _
            },
        ),
        case(
            &[&["--streamtype", "0x06"], &["--streamtype", "6"]],
            |o, _| {
                o.demux_cfg.ts_forced_streamtype
                    == ccx_stream_type_CCX_STREAM_TYPE_PRIVATE_MPEG2 as _
            },
        ),
        case(&[&["--null-terminated"]], |o, _| {
            o.enc_cfg.frame_terminator_0 == 1
        }),
        case(&[&["--out=report", "--report-format", "JSON"]], |o, _| {
            c_string(o.report_format).as_deref() == Some("json")
        }),
        // Output formats. SRT is also the default, so write_format_rewritten shows that the
        // option was used.
        case(&[&["--srt"], &["-srt"]], |o, _| {
            output_format_is(o, ccx_output_format::CCX_OF_SRT)
        }),
        case(&[&["--sami"], &["-sami"]], |o, _| {
            output_format_is(o, ccx_output_format::CCX_OF_SAMI)
        }),
        case(&[&["--dvdraw"], &["-dvdraw"]], |o, _| {
            output_format_is(o, ccx_output_format::CCX_OF_DVDRAW)
        }),
        case(&[&["--mcc"], &["-mcc"]], |o, _| {
            output_format_is(o, ccx_output_format::CCX_OF_MCC)
        }),
        case(&[&["--null"], &["-null"]], |o, _| {
            output_format_is(o, ccx_output_format::CCX_OF_NULL)
        }),
        // Like v0.94, stdin has no timeout: it is read until it closes
        case_without_input_file(&[&["--stdin"], &["-stdin"]], |o, _| {
            o.input_source == ccx_datasource_CCX_DS_STDIN as _ && o.live_stream == -1
        }),
        case_without_input_file(&[&["--udp", "1234"], &["-udp", "1234"]], |o, _| {
            o.input_source == ccx_datasource_CCX_DS_NETWORK as _ && o.udpport == 1234
        }),
        case_without_input_file(&[&["--udp", "127.0.0.1:5000"]], |o, _| {
            c_string(o.udpaddr).as_deref() == Some("127.0.0.1") && o.udpport == 5000
        }),
        case_without_input_file(&[&["--udp", "10.0.0.1@239.1.1.1:5001"]], |o, _| {
            c_string(o.udpsrc).as_deref() == Some("10.0.0.1")
                && c_string(o.udpaddr).as_deref() == Some("239.1.1.1")
                && o.udpport == 5001
        }),
        case(
            &[&["--defaultcolor", "#FF0000"], &["-dc", "#FF0000"]],
            |o, _| o.settings_608.default_color == ccx_decoder_608_color_code_COL_USERDEFINED as _,
        ),
        // TCP input is always CCExtractor's binary format (RCWT)
        case_without_input_file(&[&["--tcp", "7311"], &["-tcp", "7311"]], |o, _| {
            o.input_source == ccx_datasource_CCX_DS_TCP as _
                && c_string(o.tcpport).as_deref() == Some("7311")
                && o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_RCWT as _
        }),
        // File name, segmentation, and network options
        case(&[&["--stdout"], &["-stdout"]], |o, _| {
            o.cc_to_stdout == 1 && o.enc_cfg.cc_to_stdout == 1 && o.messages_target == 2
        }),
        case(&[&["--pesheader"], &["-pesheader"]], |o, _| {
            o.pes_header_to_stdout == 1
        }),
        case(&[&["--ignoreptsjumps"], &["-ignoreptsjumps"]], |o, _| {
            o.ignore_pts_jumps == 1
        }),
        case(&[&["--fixptsjumps"], &["-fixptsjumps"]], |o, _| {
            o.ignore_pts_jumps == 0
        }),
        case(
            &[&["--outinterval", "60"], &["-outinterval", "60"]],
            |o, _| o.out_interval == 60,
        ),
        case(&[&["--segmentonkeyonly"], &["-key"]], |o, _| {
            o.segment_on_key_frames_only == 1 && o.analyze_video_stream == 1
        }),
        case(
            &[
                &["--sendto", "127.0.0.1:5000"],
                &["-sendto", "127.0.0.1:5000"],
            ],
            |o, _| {
                o.send_to_srv == 1
                    && c_string(o.srv_addr).as_deref() == Some("127.0.0.1")
                    && c_string(o.srv_port).as_deref() == Some("5000")
                    && o.write_format == ccx_output_format::CCX_OF_RCWT
            },
        ),
        case(&[&["--sendto", "[::1]:5000"]], |o, _| {
            o.send_to_srv == 1
                && c_string(o.srv_addr).as_deref() == Some("::1")
                && c_string(o.srv_port).as_deref() == Some("5000")
        }),
        case(
            &[&["--tcp-password", "secret"], &["-tcppassword", "secret"]],
            |o, _| c_string(o.tcp_password).as_deref() == Some("secret"),
        ),
        case(
            &[&["--tcp-description", "ch1"], &["-tcpdesc", "ch1"]],
            |o, _| c_string(o.tcp_desc).as_deref() == Some("ch1"),
        ),
        // Processing selection and input/output formats
        case(&[&["--output-field", "1"], &["-1"]], |o, _| {
            o.extract == 1 && o.enc_cfg.extract == 1 && o.is_608_enabled == 1
        }),
        case(&[&["--output-field", "2"], &["-2"]], |o, _| {
            o.extract == 2 && o.enc_cfg.extract == 2 && o.is_608_enabled == 1
        }),
        case(
            &[
                &["--output-field", "both"],
                &["--output-field", "12"],
                &["-12"],
            ],
            |o, _| o.extract == 12 && o.enc_cfg.extract == 12 && o.is_608_enabled == 1,
        ),
        case(&[&["--append"], &["-append"]], |o, _| {
            o.append_mode == 1 && o.enc_cfg.append_mode == 1
        }),
        case(&[&["--cc2"], &["-cc2"], &["-CC2"]], |o, _| {
            o.cc_channel == 2
        }),
        case(&[&["--service", "1,2"], &["-svc", "1,2"]], |o, _| {
            o.is_708_enabled == 1
                && o.settings_dtvcc.enabled == 1
                && o.settings_dtvcc.active_services_count == 2
                && o.settings_dtvcc.services_enabled[0] == 1
                && o.settings_dtvcc.services_enabled[1] == 1
                && o.enc_cfg.extract_only_708 == 1
                && o.extract == 0
        }),
        case(&[&["--service", "all"], &["-svc", "all"]], |o, _| {
            o.is_708_enabled == 1 && o.settings_dtvcc.active_services_count == 63
        }),
        case(&[&["--input", "m2ts"], &["-in=m2ts"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_TRANSPORT as _
        }),
        case(&[&["--input", "raw"], &["-in=raw"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_MCPOODLESRAW as _
        }),
        case(&[&["--input", "bin"], &["-in=bin"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_RCWT as _
        }),
        case(&[&["--input", "mxf"], &["-in=mxf"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_MXF as _
        }),
        case(&[&["--input", "scc"], &["-in=scc"]], |o, _| {
            o.demux_cfg.auto_stream == ccx_stream_mode_enum_CCX_SM_SCC as _
        }),
        case(
            &[&["--txt"], &["-txt"], &["--transcript"], &["-transcript"]],
            |o, _| {
                output_format_is(o, ccx_output_format::CCX_OF_TRANSCRIPT)
                    && o.settings_dtvcc.no_rollup == 1
            },
        ),
        case(
            &[
                &["--ttxt"],
                &["-ttxt"],
                &["--timedtranscript"],
                &["-timedtranscript"],
            ],
            |o, _| {
                output_format_is(o, ccx_output_format::CCX_OF_TRANSCRIPT)
                    && o.date_format == ccx_output_date_format::ODF_HHMMSSMS
                    && o.transcript_settings.showStartTime == 1
                    && o.transcript_settings.showEndTime == 1
                    && o.transcript_settings.showMode == 1
                    && o.transcript_settings.showCC == 0
            },
        ),
        // Input processing, timing, TS, and container flags
        case(&[&["--goptime"], &["-gt"]], |o, _| o.use_gop_as_pts == 1),
        case(
            &[&["--no-goptime"], &["-nogt"], &["--nogoptime"]],
            |o, _| o.use_gop_as_pts == -1,
        ),
        case(&[&["--fixpadding"], &["-fp"]], |o, _| o.fix_padding == 1),
        case_globals(&[&["--90090"], &["-90090"]], |_, freq| freq == 90_090),
        case(&[&["--scc-framerate", "25"]], |o, _| {
            o.scc_framerate == 2 && o.enc_cfg.scc_framerate == 2
        }),
        case(&[&["--scc-framerate", "23.98"]], |o, _| {
            o.scc_framerate == 4 && o.enc_cfg.scc_framerate == 4
        }),
        case(&[&["--scc-accurate-timing"]], |o, _| {
            o.enc_cfg.scc_accurate_timing == 1
        }),
        case(&[&["--videoedited"], &["-ve"]], |o, _| o.binary_concat == 0),
        case(&[&["--wtvconvertfix"], &["-wtvconvertfix"]], |o, _| {
            o.wtvconvertfix == 1
        }),
        case(&[&["--wtvmpeg2"], &["-wtvmpeg2"]], |o, _| o.wtvmpeg2 == 1),
        case(
            &[
                &["--program-number", "5"],
                &["-pn", "5"],
                &["--program-number", "0x5"],
            ],
            |o, _| {
                o.demux_cfg.ts_forced_program == 5 && o.demux_cfg.ts_forced_program_selected == 1
            },
        ),
        case(&[&["--autoprogram"], &["-autoprogram"]], |o, _| {
            o.demux_cfg.ts_autoprogram == 1
        }),
        case(&[&["--multiprogram"], &["-multiprogram"]], |o, _| {
            o.multiprogram == 1 && o.demux_cfg.ts_allprogram == 1
        }),
        case(&[&["--datapid", "100"], &["--datapid", "0x64"]], |o, _| {
            o.demux_cfg.nb_ts_cappid == 1 && o.demux_cfg.ts_cappids[0] == 100
        }),
        case(&[&["--hauppauge"], &["-haup"]], |o, _| {
            o.hauppauge_mode == 1
        }),
        case(&[&["--mp4vidtrack"], &["-mp4vidtrack"]], |o, _| {
            o.mp4vidtrack == 1
        }),
        case(&[&["--no-autotimeref"], &["-noautotimeref"]], |o, t| {
            o.noautotimeref == 1 && t.noautotimeref == 1
        }),
        case(&[&["--no-scte20"], &["-noscte20"]], |o, _| o.noscte20 == 1),
        case(&[&["--webvtt-create-css"]], |o, _| o.webvtt_create_css == 1),
        case(&[&["--analyzevideo"], &["-anvid"]], |o, _| {
            o.analyze_video_stream == 1
        }),
        case(&[&["--timestamp-map"]], |o, _| o.timestamp_map == 1),
        case(&[&["--no-timestamp-map"], &["-ntm"]], |o, _| {
            o.timestamp_map == 0
        }),
        // Levenshtein distance
        case(&[&["--no-levdist"], &["-nolevdist"]], |o, t| {
            o.dolevdist == 0 && t.dolevdist == 0
        }),
        case(&[&["--levdistmincnt", "4"]], |o, t| {
            o.levdistmincnt == 4 && t.levdistmincnt == 4
        }),
        case(&[&["--levdistmaxpct", "25"]], |o, t| {
            o.levdistmaxpct == 25 && t.levdistmaxpct == 25
        }),
        // Output formatting, transcript, XMLTV, and OCR/SPUPNG options
        case(&[&["--chapters"], &["-chapters"]], |o, _| {
            o.extract_chapters == 1
        }),
        case(&[&["--bom"], &["-bom"]], |o, _| o.enc_cfg.no_bom == 0),
        case(&[&["--no-bom"], &["-nobom"]], |o, _| o.enc_cfg.no_bom == 1),
        case(&[&["--no-htmlescape"], &["--nohtmlescape"]], |o, t| {
            o.nohtmlescape == 1 && t.nohtmlescape == 1
        }),
        case(
            &[&["--no-typesetting"], &["-nots"], &["--notypesetting"]],
            |o, _| o.notypesetting == 1 && o.enc_cfg.no_type_setting == 1,
        ),
        case(
            &[&["--capfile", "caps.txt"], &["-caf", "caps.txt"]],
            |o, _| o.enc_cfg.sentence_cap == 1,
        ),
        case(&[&["--kf"], &["-kf"]], |o, _| {
            o.enc_cfg.filter_profanity == 1
        }),
        case(&[&["--profanity-file", "profane.txt"]], |o, _| {
            o.enc_cfg.filter_profanity == 1
        }),
        case(&[&["--splitbysentence"], &["-sbs"]], |o, _| {
            o.enc_cfg.splitbysentence == 1
        }),
        case(&[&["--datets"], &["-datets"]], |o, t| {
            o.date_format == ccx_output_date_format::ODF_DATE
                && o.enc_cfg.date_format == ccx_output_date_format::ODF_DATE
                && t.date_format == ccx_output_date_format::ODF_DATE
        }),
        case(&[&["--sects"], &["-sects"]], |o, t| {
            o.date_format == ccx_output_date_format::ODF_SECONDS
                && o.enc_cfg.date_format == ccx_output_date_format::ODF_SECONDS
                && t.date_format == ccx_output_date_format::ODF_SECONDS
        }),
        case(&[&["--latrusmap"]], |_, t| t.latrusmap == 1),
        case(&[&["--ttxtforcelatin"]], |_, t| t.forceg0latin == 1),
        case(&[&["--xds"], &["-xds"]], |o, _| {
            o.transcript_settings.xds == 1 && o.enc_cfg.transcript_settings.xds == 1
        }),
        case(&[&["--df"], &["-df"], &["-DF"]], |o, _| {
            o.enc_cfg.force_dropframe == 1
        }),
        case(&[&["--autodash"], &["-autodash"]], |o, _| {
            o.enc_cfg.autodash == 1
        }),
        case(&[&["--xmltv", "3"], &["-xmltv", "3"]], |o, _| o.xmltv == 3),
        case(&[&["--xmltvliveinterval", "15"]], |o, _| {
            o.xmltvliveinterval == 15
        }),
        case(&[&["--xmltvoutputinterval", "30"]], |o, _| {
            o.xmltvoutputinterval == 30
        }),
        case(&[&["--xmltvonlycurrent"]], |o, _| o.xmltvonlycurrent == 1),
        case(&[&["--sem"], &["-sem"]], |o, _| {
            o.enc_cfg.with_semaphore == 1
        }),
        case(&[&["--dvblang", "eng"], &["-dvblang", "eng"]], |o, _| {
            c_string(o.dvblang).as_deref() == Some("eng")
        }),
        case(&[&["--ocrlang", "chi_tra"]], |o, _| {
            c_string(o.ocrlang).as_deref() == Some("chi_tra")
        }),
        case(&[&["--quant", "2"]], |o, _| o.ocr_quantmode == 2),
        case(&[&["--oem", "1"]], |o, _| o.ocr_oem == 1),
        case(&[&["--psm", "7"]], |o, _| o.psm == 7),
        case(&[&["--ocr-line-split"]], |o, _| o.ocr_line_split == 1),
        case(&[&["--no-ocr-blacklist"]], |o, _| o.ocr_blacklist == 0),
        case(&[&["--no-spupngocr"], &["-nospupngocr"]], |o, _| {
            o.enc_cfg.nospupngocr == 1
        }),
        case(&[&["--font", "/tmp/font.ttf"]], |o, _| {
            c_string(o.enc_cfg.render_font).as_deref() == Some("/tmp/font.ttf")
        }),
        case(&[&["--italics", "/tmp/italics.ttf"]], |o, _| {
            c_string(o.enc_cfg.render_font_italics).as_deref() == Some("/tmp/italics.ttf")
        }),
        // Buffering and roll-up
        case(&[&["--bufferinput"], &["-bi"]], |o, _| o.buffer_input == 1),
        case(
            &[&["--no-bufferinput"], &["-nobi"], &["--nobufferinput"]],
            |o, _| o.buffer_input == 0,
        ),
        case_globals(&[&["--buffersize", "64K"], &["-bs", "64K"]], |fbs, _| {
            fbs == 65_536
        }),
        case(&[&["--koc"], &["-koc"]], |o, _| o.keep_output_closed == 1),
        case(&[&["--forceflush"], &["-ff"]], |o, _| {
            o.force_flush == 1 && o.enc_cfg.force_flush == 1
        }),
        case(&[&["--dru"], &["-dru"]], |o, _| {
            o.settings_608.direct_rollup == 1
        }),
        case(&[&["--no-rollup"], &["-noru"], &["--norollup"]], |o, _| {
            o.no_rollup == 1 && o.settings_608.no_rollup == 1 && o.settings_dtvcc.no_rollup == 1
        }),
        case(&[&["--ru1"], &["-ru1"]], |o, _| {
            o.settings_608.force_rollup == 1
        }),
        case(&[&["--ru2"], &["-ru2"]], |o, _| {
            o.settings_608.force_rollup == 2
        }),
        case(&[&["--ru3"], &["-ru3"]], |o, _| {
            o.settings_608.force_rollup == 3
        }),
        // Segment, codec, credits, teletext, and console options
        case(&[&["--endat", "2:30"], &["-endat", "00:02:30"]], |o, t| {
            o.extraction_end.set == 1
                && o.extraction_end.time_in_ms == 150_000
                && t.extraction_end.set == 1
                && t.extraction_end.time_in_ms == 150_000
        }),
        case(&[&["--screenfuls", "5"], &["-scr", "5"]], |o, _| {
            o.settings_608.screens_to_process == 5
        }),
        case(&[&["--codec", "dvbsub"]], |o, _| {
            o.demux_cfg.codec == ccx_code_type_CCX_CODEC_DVB as _
        }),
        case(
            &[&["--no-codec", "teletext"], &["-nocodec", "teletext"]],
            |o, _| o.demux_cfg.nocodec == ccx_code_type_CCX_CODEC_TELETEXT as _,
        ),
        case(&[&["--startcreditstext", "Intro"]], |o, _| {
            c_string(o.enc_cfg.start_credits_text).as_deref() == Some("Intro")
        }),
        case(&[&["--startcreditsnotbefore", "10"]], |o, _| {
            o.enc_cfg.startcreditsnotbefore.set == 1
                && o.enc_cfg.startcreditsnotbefore.time_in_ms == 10_000
        }),
        case(&[&["--startcreditsnotafter", "2:00"]], |o, _| {
            o.enc_cfg.startcreditsnotafter.set == 1
                && o.enc_cfg.startcreditsnotafter.time_in_ms == 120_000
        }),
        case(&[&["--startcreditsforatleast", "3"]], |o, _| {
            o.enc_cfg.startcreditsforatleast.set == 1
                && o.enc_cfg.startcreditsforatleast.time_in_ms == 3_000
        }),
        case(&[&["--startcreditsforatmost", "8"]], |o, _| {
            o.enc_cfg.startcreditsforatmost.set == 1
                && o.enc_cfg.startcreditsforatmost.time_in_ms == 8_000
        }),
        case(&[&["--endcreditstext", "Outro"]], |o, _| {
            c_string(o.enc_cfg.end_credits_text).as_deref() == Some("Outro")
        }),
        case(&[&["--endcreditsforatleast", "4"]], |o, _| {
            o.enc_cfg.endcreditsforatleast.set == 1
                && o.enc_cfg.endcreditsforatleast.time_in_ms == 4_000
        }),
        case(&[&["--endcreditsforatmost", "9"]], |o, _| {
            o.enc_cfg.endcreditsforatmost.set == 1
                && o.enc_cfg.endcreditsforatmost.time_in_ms == 9_000
        }),
        case(&[&["--no-sync"], &["-nosync"]], |o, _| o.nosync == 1),
        case(&[&["--fullbin"], &["-fullbin"]], |o, _| o.fullbin == 1),
        case(
            &[&["--investigate-packets"], &["-investigate_packets"]],
            |o, _| o.investigate_packets == 1,
        ),
        case(&[&["--tpages-all"]], |_, t| t.extract_all_pages == 1),
        case(&[&["--teletext"], &["-teletext"]], |o, _| {
            o.demux_cfg.codec == ccx_code_type_CCX_CODEC_TELETEXT as _
        }),
        case(&[&["--no-teletext"], &["-noteletext"]], |o, _| {
            o.demux_cfg.nocodec == ccx_code_type_CCX_CODEC_TELETEXT as _
        }),
        case(
            &[
                &["--no-progress-bar"],
                &["--no_progress_bar"],
                &["-no_progress_bar"],
            ],
            |o, _| o.no_progress_bar == 1,
        ),
        case(&[&["--quiet"], &["-quiet"]], |o, _| o.messages_target == 0),
        case(&[&["--tickertext"], &["-tickertape"]], |o, _| {
            o.tickertext == 1
        }),
    ]
}

/// Whether an output format option set `format` in both C places and marked it as chosen.
fn output_format_is(o: &ccx_s_options, format: ccx_output_format) -> bool {
    o.write_format == format && o.enc_cfg.write_format == format && o.write_format_rewritten == 1
}

#[test]
#[serial]
fn test_cases_reach_c() {
    for case in cases() {
        for spelling in case.spellings {
            let args = case.args(spelling);
            let state = parse_to_c_state(&args);
            assert_eq!(state.code, 0, "{:?} was rejected", args);
            assert!(
                (case.check)(&state.options, &state.teletext),
                "{:?} did not reach C as expected",
                args
            );
            if let Some(check_globals) = case.check_globals {
                assert!(
                    check_globals(state.file_buffer_size, state.mpeg_clock_freq),
                    "{:?} globals did not reach C as expected",
                    args
                );
            }
        }
    }
}

#[test]
#[serial]
fn test_word_files_reach_c() {
    use std::io::Write;

    let mut cap_file = tempfile::NamedTempFile::new().unwrap();
    // None of these words are in the built-in lists, so they can only come from the files
    writeln!(cap_file, "Zyxcorp\nQwertyville").unwrap();
    let cap_path = cap_file.path().to_str().unwrap();

    let mut prof_file = tempfile::NamedTempFile::new().unwrap();
    writeln!(prof_file, "frobnicate").unwrap();
    let prof_path = prof_file.path().to_str().unwrap();

    let state = parse_to_c_state(&[
        "input.ts",
        "--capfile",
        cap_path,
        "--profanity-file",
        prof_path,
    ]);
    assert_eq!(state.code, 0);
    assert_eq!(state.options.enc_cfg.sentence_cap, 1);
    assert_eq!(state.options.enc_cfg.filter_profanity, 1);
    assert_eq!(
        c_string(state.options.sentence_cap_file).as_deref(),
        Some(cap_path)
    );
    assert_eq!(
        c_string(state.options.filter_profanity_file).as_deref(),
        Some(prof_path)
    );
    for word in ["Zyxcorp", "Qwertyville"] {
        assert!(
            state.cap_words.iter().any(|w| w == word),
            "{} was not loaded from the capitalization file",
            word
        );
    }
    assert!(
        state.prof_words.iter().any(|w| w == "frobnicate"),
        "the profanity file was not loaded"
    );
}

#[test]
#[serial]
fn test_each_parse_starts_fresh() {
    // copy_from_rust only copies enc_cfg while enc_cfg.output_filename is unset, so the second
    // parse would not reach C if it saw the output file name left by the first
    assert_eq!(parse_to_c(&["input.ts", "-o", "out.srt"]).0, 0);
    let (code, options, _) = parse_to_c(&["input.ts", "--sentencecap"]);
    assert_eq!(code, 0);
    assert_eq!(options.enc_cfg.sentence_cap, 1);
}

#[test]
#[serial]
fn test_defaultcolor_sets_usercolor_rgb() {
    for (spelling, expected) in [
        (["input.ts", "--defaultcolor", "#FF0000"], b"#FF0000\0"),
        (["input.ts", "-dc", "#00FF00"], b"#00FF00\0"),
    ] {
        let (code, options, _, rgb) = parse_to_c_with_usercolor(&spelling);
        assert_eq!(code, 0, "{:?} was rejected", spelling);
        assert_eq!(
            options.settings_608.default_color,
            ccx_decoder_608_color_code_COL_USERDEFINED as _
        );
        assert_eq!(&rgb, expected);
    }
}

#[test]
#[serial]
fn test_unknown_option_is_rejected() {
    let (code, _, _) = parse_to_c(&["input.ts", "--no-such-option"]);
    assert_ne!(code, 0);
}

/// Long names of the options that `args` sets, as clap sees them after the legacy spellings are
/// converted.
fn options_set_by(args: &[&str]) -> Vec<String> {
    use clap::parser::ValueSource;
    use clap::CommandFactory;

    let command = crate::args::Args::command();
    let argv = std::iter::once("ccextractor")
        .chain(args.iter().copied())
        .map(String::from)
        .collect();
    let matches = command
        .clone()
        .try_get_matches_from(crate::normalize_legacy_args(argv))
        .unwrap_or_else(|e| panic!("{:?} was rejected: {}", args, e));
    command
        .get_arguments()
        .filter(|arg| matches.value_source(arg.get_id().as_str()) == Some(ValueSource::CommandLine))
        .filter_map(|arg| arg.get_long().map(String::from))
        .collect()
}

/// Options that no case in `cases()` uses yet. When you add a case for one, remove it from this
/// list.
const UNTESTED_OPTIONS: &[&str] = &[
    // Defined in Args but currently ignored in parser.rs
    "src",
    "sendto-port",
    // Opens and parses the input file directly during CLI parsing
    "list-tracks",
    // Options with dedicated open PRs (left untested here to avoid overlaps)
    "debugdvbsub",
    "smi",
    "myth",
    "no-myth",
    "usepicorder",
    "unicode",
    "utf8",
    "latin1",
    "trim",
    "unixts",
    "lf",
    "customtxt",
    "debug",
    "708",
    "goppts",
    "xdsdebug",
    "vides",
    "cbraw",
    "parsedebug",
    "parsePAT",
    "parsePMT",
    "dumpdef",
    "deblev",
    "tverbose",
    // Burned-in subtitle extraction (requires hardsubx_ocr feature)
    "hardsubx",
    "ocr-mode",
    "subcolor",
    "min-sub-duration",
    "detect-italics",
    "conf-thresh",
    "whiteness-thresh",
    "hcc",
    // Only in builds with the with_libcurl feature
    #[cfg(feature = "with_libcurl")]
    "curlposturl",
];

#[test]
fn test_every_option_has_a_case() {
    use clap::CommandFactory;

    let options: Vec<String> = crate::args::Args::command()
        .get_arguments()
        .filter_map(|arg| arg.get_long().map(String::from))
        .collect();
    let mut tested = std::collections::HashSet::new();
    for case in cases() {
        for spelling in case.spellings {
            tested.extend(options_set_by(&case.args(spelling)));
        }
    }

    let untested: Vec<&String> = options
        .iter()
        .filter(|option| !tested.contains(*option) && !UNTESTED_OPTIONS.contains(&option.as_str()))
        .collect();
    assert!(
        untested.is_empty(),
        "These options have no case in cases(), please add one: {:?}",
        untested
    );

    let now_tested: Vec<&&str> = UNTESTED_OPTIONS
        .iter()
        .filter(|option| tested.contains(**option))
        .collect();
    assert!(
        now_tested.is_empty(),
        "These options have a case now, remove them from UNTESTED_OPTIONS: {:?}",
        now_tested
    );

    let not_options: Vec<&&str> = UNTESTED_OPTIONS
        .iter()
        .filter(|option| !options.iter().any(|known| known == *option))
        .collect();
    assert!(
        not_options.is_empty(),
        "These are not options, remove them from UNTESTED_OPTIONS: {:?}",
        not_options
    );
}
