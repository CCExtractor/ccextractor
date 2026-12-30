use clap::{Parser, ValueEnum};
use lib_ccxr::time::units::Timestamp;
use strum_macros::Display;

/// Release version string sourced from `VERSION` in `src/lib_ccx/lib_ccx.h`.
pub(crate) const CCEXTRACTOR_VERSION: &str = {
    let Ok(version) = std::ffi::CStr::from_bytes_with_nul(crate::bindings::VERSION) else {
        panic!("VERSION must be a NUL-terminated C string");
    };
    let Ok(version) = version.to_str() else {
        panic!("VERSION must be valid UTF-8");
    };
    version
};

const FILE_NAME_RELATED_OPTIONS: &str = "File name related options";
const OUTPUT_FILE_SEGMENTATION: &str = "Output File Segmentation";
const NETWORK_SUPPORT: &str = "Network support";
const OPTION_AFFECT_PROCESSED: &str = "Options that affect what will be processed";
const INPUT_FORMATS: &str = "Input Formats";
const OUTPUT_FORMATS: &str = "Output Formats";
const OPTIONS_AFFECTING_INPUT_FILES: &str = "Options that affect how input files will be processed";
const LEVENSHTEIN_DISTANCE: &str = "Levenshtein distance";
const OUTPUT_AFFECTING_OUTPUT_FILES: &str =
    "Options that affect what kind of output will be produced";
const OUTPUT_AFFECTING_BUFFERING: &str =
    "Options that affect how ccextractor reads and writes (buffering)";
const OUTPUT_AFFECTING_TIMING: &str = "Options that affect timing";
const OUTPUT_AFFECTING_SEGMENT: &str =
    "Options that affect what segment of the input file(s) to process";
const OUTPUT_AFFECTING_CODEC: &str =
    "Options that affect which codec is to be used have to be searched in input";
const ADDING_CREDITS: &str = "Adding start and end credits";
const OUTPUT_AFFECTING_DEBUG_DATA: &str = "Options that affect debug data";
const TELETEXT_OPTIONS: &str = "Teletext related options";
const TRANSCRIPT_OPTIONS: &str = "Transcript customizing options";
const COMMUNICATION_PROTOCOL: &str = "Communication with other programs and console output";
const BURNEDIN_SUBTITLE_EXTRACTION: &str = "Burned-in subtitle extraction";

#[derive(Debug, Parser)]
#[command(name = "CCExtractor")]
#[command(author = "Carlos Fernandez Sanz, Volker Quetschke.")]
#[command(version = CCEXTRACTOR_VERSION)]
#[command(about = "Teletext portions taken from Petr Kutalek's telxcc
--------------------------------------------------------------------------
Originally based on McPoodle's tools. Check his page for lots of information
on closed captions technical details.
(http://www.theneitherworld.com/mcpoodle/SCC_TOOLS/DOCS/SCC_TOOLS.HTML)

This tool home page:
http://www.ccextractor.org
  Extracts closed captions and teletext subtitles from video streams.
    (DVB, .TS, ReplayTV 4000 and 5000, dvr-ms, bttv, Tivo, Dish Network,
     .mp4, HDHomeRun are known to work).

  Syntax:
  ccextractor [options] inputfile1 [inputfile2...] [-o outputfilename]
")]
#[command(
    help_template = "{name} {version}, {author}.\n{about}\n {all-args} {tab}\n
An example command for burned-in subtitle extraction is as follows:
ccextractor video.mp4 --hardsubx --subcolor white --detect-italics --whiteness-thresh 90 --conf-thresh 60

Notes on File name related options:
  You can pass as many input files as you need. They will be processed in order.
  If a file name is suffixed by +, ccextractor will try to follow a numerical
  sequence. For example, DVD001.VOB+ means DVD001.VOB, DVD002.VOB and so on
  until there are no more files.
  Output will be one single file (either raw or srt). Use this if you made your
  recording in several cuts (to skip commercials for example) but you want one
  subtitle file with contiguous timing.

Notes on Options that affect what will be processed:
  In general, if you want English subtitles you don't need to use these options
  as they are broadcast in field 1, channel 1. If you want the second language
  (usually Spanish) you may need to try -2, or -cc2, or both.

Notes on Levenshtein distance:
  When processing teletext files CCExtractor tries to correct typos by
  comparing consecutive lines. If line N+1 is almost identical to line N except
  for minor changes (plus next characters) then it assumes that line N that a
  typo that was corrected in N+1. This is currently implemented in teletext
  because it's where samples files that could benefit from this were available.
  You can adjust, or disable, the algorithm settings with the following
  parameters.

Notes on times:
  --startat and --endat times are used first, then -delay.
  So if you use --srt -startat 3:00 --endat 5:00 --delay 120000, ccextractor will
  generate a .srt file, with only data from 3:00 to 5:00 in the input file(s)
  and then add that (huge) delay, which would make the final file start at
  5:00 and end at 7:00.

Notes on codec options:
  If codec type is not selected then first elementary stream suitable for 
  subtitle is selected, please consider --teletext -noteletext override this
  option.
  no-codec and codec parameter must not be same if found to be same 
  then parameter of no-codec is ignored, this flag should be passed 
  once, more then one are not supported yet and last parameter would 
  taken in consideration

Notes on adding credits:
  CCExtractor can _try_ to add a custom message (for credits for example) at
  the start and end of the file, looking for a window where there are no
  captions. If there is no such window, then no text will be added.
  The start window must be between the times given and must have enough time
  to display the message for at least the specified time.

Notes on the CEA-708 decoder:
	By default, ccextractor now extracts both CEA-608 and CEA-708 subtitles
	if they are present in the input. This results in two output files: one
	for CEA-608 and one for CEA-708.
	To extract only CEA-608 subtitles, use -1, -2, or -12.
	To extract only CEA-708 subtitles, use -svc.
	To extract both CEA-608 and CEA-708 subtitles, use both -1/-2/-12 and -svc.
  While it is starting to be useful, it's
  a work in progress. A number of things don't work yet in the decoder
  itself, and many of the auxiliary tools (case conversion to name one)
  won't do anything yet. Feel free to submit samples that cause problems
  and feature requests.

Notes on spupng output format:
  One .xml file is created per output field. A set of .png files are created in
  a directory with the same base name as the corresponding .xml file(s), but with
  a .d extension. Each .png file will contain an image representing one caption
  and named subNNNN.png, starting with sub0000.png.
  For example, the command:
    ccextractor --out=spupng input.mpg
  will create the files:
    input.xml
    input.d/sub0000.png
    input.d/sub0001.png
    ...
  The command:
    ccextractor --out=spupng -o /tmp/output --output-field both input.mpg
  will create the files:
    /tmp/output_1.xml
    /tmp/output_1.d/sub0000.png
    /tmp/output_1.d/sub0001.png
    ...
    /tmp/output_2.xml
    /tmp/output_2.d/sub0000.png
    /tmp/output_2.d/sub0001.png
    ..."
)]
#[command(arg_required_else_help = true)]
pub struct Args {
    /// file(s) to process
    #[arg(value_name = "inputfile")]
    pub inputfile: Option<Vec<String>>,
    /// Use -o parameters to define output filename if you don't
    /// like the default ones (same as infile plus _1 or _2 when
    /// needed and file extension, e.g. .srt).
    #[arg(short, value_name="outputfilename", verbatim_doc_comment, help_heading=FILE_NAME_RELATED_OPTIONS)]
    pub output: Option<String>,
    /// Write output to stdout (console) instead of file. If
    /// stdout is used, then -o can't be used. Also
    /// --stdout will redirect all messages to stderr (error).
    #[arg(long, verbatim_doc_comment, help_heading=FILE_NAME_RELATED_OPTIONS)]
    pub stdout: bool,
    /// Dump the PES Header to stdout (console). This is
    /// used for debugging purposes to see the contents
    /// of each PES packet header.
    #[arg(long, verbatim_doc_comment, help_heading=FILE_NAME_RELATED_OPTIONS)]
    pub pesheader: bool,
    /// Write the DVB subtitle debug traces to console.
    #[arg(long, help_heading=FILE_NAME_RELATED_OPTIONS)]
    pub debugdvbsub: bool,
    /// Ignore PTS jumps (default).
    #[arg(long, help_heading=FILE_NAME_RELATED_OPTIONS)]
    pub ignoreptsjumps: bool,
    /// fix pts jumps. Use this parameter if you
    /// experience timeline resets/jumps in the output.
    #[arg(long, verbatim_doc_comment, conflicts_with="ignoreptsjumps", help_heading=FILE_NAME_RELATED_OPTIONS)]
    pub fixptsjumps: bool,
    /// Reads input from stdin (console) instead of file.
    /// Alternatively, - can be used instead of --stdin
    #[arg(long, verbatim_doc_comment, help_heading=FILE_NAME_RELATED_OPTIONS)]
    pub stdin: bool,
    #[arg(long, value_name="x", help_heading=OUTPUT_FILE_SEGMENTATION)]
    pub outinterval: Option<i32>,
    /// When segmenting files, do it only after a I frame
    /// trying to behave like FFmpeg
    #[arg(long, alias="key", verbatim_doc_comment, help_heading=OUTPUT_FILE_SEGMENTATION)]
    pub segmentonkeyonly: bool,
    /// Read the input via UDP (listening in the specified port)
    /// instead of reading a file.
    /// Host and src can be a hostname or IPv4 address.
    /// If host is not specified then listens on the local host.
    #[arg(long, value_name="[[src@]host:]port", verbatim_doc_comment, help_heading=NETWORK_SUPPORT)]
    pub udp: Option<String>,
    /// Can be a hostname or IPv4 address.
    #[arg(long, value_name="port", verbatim_doc_comment, help_heading=NETWORK_SUPPORT)]
    pub src: Option<String>,
    /// Sends data in BIN format to the server
    /// according to the CCExtractor's protocol over
    /// TCP. For IPv6 use [address]:port
    #[arg(long, value_name="host[:port]", verbatim_doc_comment, help_heading=NETWORK_SUPPORT, value_parser=parse_sendto)]
    pub sendto: Option<String>,
    /// Port for --sendto when the address does not include one
    #[arg(long, value_name="port", verbatim_doc_comment, help_heading=NETWORK_SUPPORT)]
    pub sendto_port: Option<u16>,
    /// Reads the input data in BIN format according to
    /// CCExtractor's protocol, listening specified port on the
    /// local host
    #[arg(long, value_name="port", verbatim_doc_comment, help_heading=NETWORK_SUPPORT)]
    pub tcp: Option<u16>,
    /// Sets server password for new connections to
    /// tcp server
    #[arg(long, alias="tcppassword", value_name="password", verbatim_doc_comment, help_heading=NETWORK_SUPPORT)]
    pub tcp_password: Option<String>,
    /// Sends to the server short description about
    /// captions e.g. channel name or file name
    #[arg(long, alias="tcpdesc", value_name="description", verbatim_doc_comment, help_heading=NETWORK_SUPPORT)]
    pub tcp_description: Option<String>,
    /// Values: 1 = Output Field 1
    ///         2 = Output Field 2
    ///         both = Both Output Field 1 and 2
    /// Defaults to 1
    #[arg(long, value_name="field", verbatim_doc_comment, help_heading=OPTION_AFFECT_PROCESSED)]
    pub output_field: Option<String>,
    /// Use --append to prevent overwriting of existing files. The output will be
    /// appended instead.
    #[arg(long, verbatim_doc_comment, help_heading=OPTION_AFFECT_PROCESSED)]
    pub append: bool,
    /// When in srt/sami mode, process captions in channel 2
    /// instead of channel 1.
    #[arg(long, alias="CC2", verbatim_doc_comment, help_heading=OPTION_AFFECT_PROCESSED)]
    pub cc2: bool,
    /// Enable CEA-708 (DTVCC) captions processing for the listed
    /// services. The parameter is a comma delimited list
    /// of services numbers, such as "1,2" to process the
    /// primary and secondary language services.
    /// Pass "all" to process all services found.
    /// If captions in a service are stored in 16-bit encoding,
    /// you can specify what charset or encoding was used. Pass
    /// its name after service number (e.g. "1[EUC-KR],3" or
    /// "all[EUC-KR]") and it will encode specified charset to
    /// UTF-8 using iconv. See iconv documentation to check if
    /// required encoding/charset is supported.
    #[arg(long="service", alias="svc", value_name="services", verbatim_doc_comment, help_heading=OPTION_AFFECT_PROCESSED)]
    pub cea708services: Option<String>,
    /// With the exception of McPoodle's raw format, which is just the closed
    /// caption data with no other info, CCExtractor can usually detect the
    /// input format correctly. Use this parameter to override the detected
    #[arg(long, alias="in", value_name="format",verbatim_doc_comment, help_heading=INPUT_FORMATS)]
    pub input: Option<InFormat>,
    #[arg(long, hide = true)]
    pub es: bool,
    #[arg(long, hide = true)]
    pub ts: bool,
    #[arg(long, hide = true)]
    pub ps: bool,
    #[arg(long, hide = true)]
    pub asf: bool,
    #[arg(long, hide = true)]
    pub wtv: bool,
    #[arg(long, hide = true)]
    pub mp4: bool,
    #[arg(long, hide = true)]
    pub mkv: bool,
    #[arg(long, hide = true)]
    pub dvr_ms: bool,
    #[arg(long, value_name="format", help_heading=OUTPUT_FORMATS)]
    pub out: Option<OutFormat>,

    /// Format for -out=report output (e.g. json)
    #[arg(long = "report-format", value_name = "FORMAT", help_heading=OUTPUT_FORMATS)]
    pub report_format: Option<String>,

    #[arg(long, hide = true)]
    pub srt: bool,

    #[arg(long, hide = true)]
    pub webvtt: bool,
    #[arg(long, hide = true)]
    pub sami: bool,
    #[arg(long, hide = true)]
    pub smi: bool,
    #[arg(long, hide = true)]
    pub dvdraw: bool,
    #[arg(long, hide = true)]
    pub mcc: bool,
    #[arg(long, alias = "transcript", hide = true)]
    pub txt: bool,
    #[arg(long, alias = "timedtranscript", hide = true)]
    pub ttxt: bool,
    #[arg(long, hide = true)]
    pub null: bool,
    /// Use GOP for timing instead of PTS. This only applies
    /// to Program or Transport Streams with MPEG2 data and
    /// overrides the default PTS timing.
    /// GOP timing is always used for Elementary Streams.
    #[arg(long, alias="gt", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub goptime: bool,
    /// Never use GOP timing (use PTS), even if ccextractor
    /// detects GOP timing is the reasonable choice.
    #[arg(long, aliases=["nogt", "nogoptime"], verbatim_doc_comment, conflicts_with="goptime", help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub no_goptime: bool,
    /// Fix padding - some cards (or providers, or whatever)
    /// seem to send 0000 as CC padding instead of 8080. If you
    /// get bad timing, this might solve it.
    #[arg(long, alias="fp", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub fixpadding: bool,
    /// Use 90090 (instead of 90000) as MPEG clock frequency.
    /// (reported to be needed at least by Panasonic DMR-ES15
    /// DVD Recorder)
    #[arg(long="90090", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub mpeg90090: bool,
    /// Set the frame rate for Scenarist Closed Captioning (SCC) input parsing and output encoding.
    /// Valid values: 23.98/23.976, 29.97 (default)/29, 24, 25, 30
    /// Example: --scc-framerate 25
    #[arg(long="scc-framerate", verbatim_doc_comment, value_name="fps", help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub scc_framerate: Option<String>,
    /// Enable bandwidth-aware timing for SCC output (issue #1120).
    /// When enabled, captions are pre-loaded ahead of their display time
    /// based on the EIA-608 transmission bandwidth (2 bytes/frame).
    /// This ensures YouTube and broadcast compliance by preventing
    /// caption collisions. Use this for professional SCC output.
    #[arg(long="scc-accurate-timing", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub scc_accurate_timing: bool,
    /// By default, ccextractor will process input files in
    /// sequence as if they were all one large file (i.e.
    /// split by a generic, non video-aware tool. If you
    /// are processing video that was split with a editing
    /// tool, use --videoedited so ccextractor doesn't try to rebuild
    /// the original timing.
    #[arg(long, alias="ve", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub videoedited: bool,
    /// Consider the file as a continuous stream that is
    /// growing as ccextractor processes it, so don't try
    /// to figure out its size and don't terminate processing
    /// when reaching the current end (i.e. wait for more
    /// data to arrive). If the optional parameter secs is
    /// present, it means the number of seconds without any
    /// new data after which ccextractor should exit. Use
    /// this parameter if you want to process a live stream
    /// but not kill ccextractor externally.
    /// Note: If --s is used then only one input file is
    /// allowed.
    #[arg(short, long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub stream: Option<String>,
    /// Use the pic_order_cnt_lsb in AVC/H.264 data streams
    /// to order the CC information.  The default way is to
    /// use the PTS information.  Use this switch only when
    /// needed.
    #[arg(long, alias="poc", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub usepicorder: bool,
    /// Force MythTV code branch.
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub myth: bool,
    /// Disable MythTV code branch.
    /// The MythTV branch is needed for analog captures where
    /// the closed caption data is stored in the VBI, such as
    /// those with bttv cards (Hauppage 250 for example). This
    /// is detected automatically so you don't need to worry
    /// about this unless autodetection doesn't work for you.
    #[arg(long, verbatim_doc_comment, conflicts_with="myth", help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub no_myth: bool,
    /// This switch works around a bug in Windows 7's built in
    /// software to convert *.wtv to *.dvr-ms. For analog NTSC
    /// recordings the CC information is marked as digital
    /// captions. Use this switch only when needed.
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub wtvconvertfix: bool,
    /// Read the captions from the MPEG2 video stream rather
    /// than the captions stream in WTV files
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub wtvmpeg2: bool,
    /// In TS mode, specifically select a program to process.
    /// Not needed if the TS only has one. If this parameter
    /// is not specified and CCExtractor detects more than one
    /// program in the input, it will list the programs found
    /// and terminate without doing anything, unless
    /// --autoprogram (see below) is used.
    #[arg(long, alias="pn", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub program_number: Option<String>,
    /// If there's more than one program in the stream, just use
    /// the first one we find that contains a suitable stream.
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub autoprogram: bool,
    /// Uses multiple programs from the same input stream.
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub multiprogram: bool,
    /// List all tracks found in the input file and exit without
    /// processing. Useful for exploring media files before extraction.
    #[arg(long = "list-tracks", short = 'L', verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub list_tracks: bool,
    /// Don't try to find out the stream for caption/teletext
    /// data, just use this one instead.
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub datapid: Option<String>,
    /// Instead of selecting the stream by its PID, select it
    /// by its type (pick the stream that has this type in
    /// the PMT)
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub datastreamtype: Option<String>,
    /// Assume the data is of this type, don't autodetect. This
    /// parameter may be needed if --datapid or --datastreamtype
    /// is used and CCExtractor cannot determine how to process
    /// the stream. The value will usually be 2 (MPEG video) or
    /// 6 (MPEG private data).
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub streamtype: Option<String>,
    /// If the video was recorder using a Hauppauge card, it
    /// might need special processing. This parameter will
    /// force the special treatment.
    #[arg(long, alias="haup", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub hauppauge: bool,
    /// In MP4 files the closed caption data can be embedded in
    /// the video track or in a dedicated CC track. If a
    /// dedicated track is detected it will be processed instead
    /// of the video track. If you need to force the video track
    /// to be processed instead use this option.
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub mp4vidtrack: bool,
    /// Some streams come with broadcast date information. When
    /// such data is available, CCExtractor will set its time
    /// reference to the received data. Use this parameter if
    /// you prefer your own reference. Note: Current this only
    /// affects Teletext in timed transcript with --datets.
    #[arg(long, alias="noautotimeref", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub no_autotimeref: bool,
    /// Ignore SCTE-20 data if present.
    #[arg(long, alias="noscte20", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub no_scte20: bool,
    /// Create a separate file for CSS instead of inline.
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub webvtt_create_css: bool,
    /// Enable debug so the calculated distance for each two
    /// strings is displayed. The output includes both strings,
    /// the calculated distance, the maximum allowed distance,
    /// and whether the strings are ultimately considered  
    /// equivalent or not, i.e. the calculated distance is
    /// less or equal than the max allowed.
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub deblev: bool,
    /// Analyze the video stream even if it's not used for
    /// subtitles. This allows to provide video information.
    #[arg(long, alias="anvid", verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub analyzevideo: bool,
    /// Enable the X-TIMESTAMP-MAP header for WebVTT (HLS)
    #[arg(long, verbatim_doc_comment, help_heading=OPTIONS_AFFECTING_INPUT_FILES)]
    pub timestamp_map: bool,
    /// Legacy spelling kept for old scripts. The header used to be on by
    /// default and this turned it off; it is now off unless --timestamp-map
    /// is given, so this flag has nothing left to do.
    #[arg(long, alias = "ntm", hide = true, conflicts_with = "timestamp_map")]
    pub no_timestamp_map: bool,
    /// Don't attempt to correct typos with Levenshtein distance.
    #[arg(long, alias="nolevdist", verbatim_doc_comment, help_heading=LEVENSHTEIN_DISTANCE)]
    pub no_levdist: bool,
    /// Minimum distance we always allow regardless
    /// of the length of the strings.Default 2.
    /// This means that if the calculated distance
    /// is 0,1 or 2, we consider the strings to be equivalent.
    #[arg(long, value_name="value", verbatim_doc_comment, help_heading=LEVENSHTEIN_DISTANCE)]
    pub levdistmincnt: Option<String>,
    /// Maximum distance we allow, as a percentage of
    /// the shortest string length. Default 10%.0
    /// For example, consider a comparison of one string of
    ///      30 characters and one of 60 characters. We want to
    /// determine whether the first 30 characters of the longer
    /// string are more or less the same as the shortest string,
    ///      i.e. whether the longest string  is the shortest one
    /// plus new characters and maybe some corrections. Since
    /// the shortest string is 30 characters and  the default
    /// percentage is 10%, we would allow a distance of up
    /// to 3 between the first 30 characters.
    #[arg(long, value_name="value", verbatim_doc_comment, help_heading=LEVENSHTEIN_DISTANCE)]
    pub levdistmaxpct: Option<String>,
    /// (Experimental) Produces a chapter file from MP4 files.
    /// Note that this must only be used with MP4 files,
    /// for other files it will simply generate subtitles file.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub chapters: bool,
    /// Append a BOM (Byte Order Mark) to output files.
    /// Note that most text processing tools in linux will not
    /// like BOM.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub bom: bool,
    /// Do not append a BOM (Byte Order Mark) to output
    /// files. Note that this may break files when using
    /// Windows. This is the default in non-Windows builds.
    #[arg(long, alias="nobom", verbatim_doc_comment, conflicts_with="bom", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub no_bom: bool,
    /// Encode subtitles in Unicode instead of Latin-1.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub unicode: bool,
    /// Encode subtitles in UTF-8 (no longer needed.
    /// because UTF-8 is now the default).
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub utf8: bool,
    /// Encode subtitles in Latin-1
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub latin1: bool,
    /// For .srt/.sami/.vtt, don't add font color tags.
    #[arg(long, aliases=["nofc", "nofontcolor"], verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub no_fontcolor: bool,
    /// For .srt/.sami/.vtt, don't covert html unsafe character
    #[arg(long, alias="nohtmlescape", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub no_htmlescape: bool,
    /// For .srt/.sami/.vtt, don't add typesetting tags.
    #[arg(long, aliases=["nots", "notypesetting"], verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub no_typesetting: bool,
    /// Trim lines.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub trim: bool,
    /// Select a different default color (instead of
    /// white). This causes all output in .srt/.smi/.vtt
    /// files to have a font tag, which makes the files
    /// larger. Add the color you want in RGB, such as
    /// --defaultcolor #FF0000 for red.
    #[arg(long, alias="dc", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub defaultcolor: Option<String>,
    /// Sentence capitalization. Use if you hate
    /// ALL CAPS in subtitles.
    #[arg(long, alias="sc", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub sentencecap: bool,
    /// Add the contents of 'file' to the list of words
    /// that must be capitalized. For example, if file
    /// is a plain text file that contains
    ///
    /// Tony
    /// Alan
    ///
    /// Whenever those words are found they will be written
    /// exactly as they appear in the file.
    /// Use one line per word. Lines starting with # are
    /// considered comments and discarded.
    #[arg(long, alias="caf", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub capfile: Option<String>,
    /// Censors profane words from subtitles.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub kf: bool,
    /// Add the contents of <file> to the list of words that.
    /// must be censored. The content of <file>, follows the
    /// same syntax as for the capitalization file
    #[arg(long, verbatim_doc_comment, value_name="file", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub profanity_file: Option<String>,
    /// Split output text so each frame contains a complete
    /// sentence. Timings are adjusted based on number of
    /// characters
    #[arg(long, alias="sbs", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub splitbysentence: bool,
    /// For timed transcripts that have an absolute date
    /// instead of a timestamp relative to the file start), use
    /// this time reference (UNIX timestamp). 0 => Use current
    /// system time.
    /// ccextractor will automatically switch to transport
    /// stream UTC timestamps when available.
    #[arg(long, verbatim_doc_comment, value_name="REF", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub unixts: Option<String>,
    /// In transcripts, write time as YYYYMMDDHHMMss,ms.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub datets: bool,
    /// In transcripts, write time as ss,ms
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub sects: bool,
    /// Transcripts are generated with a specific format
    /// that is convenient for a specific project, feel
    /// free to play with it but be aware that this format
    /// is really live - don't rely on its output format
    /// not changing between versions.
    #[arg(long, alias="UCLA", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub ucla: bool,
    /// Map Latin symbols to Cyrillic ones in special cases
    /// of Russian Teletext files (issue #1086)
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub latrusmap: bool,
    /// Force Latin G0 charset for Teletext, ignoring any Cyrillic
    /// designation in the stream. Use when broadcasts incorrectly
    /// signal Cyrillic but content is Latin (issue #1395)
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub ttxtforcelatin: bool,
    /// In timed transcripts, all XDS information will be saved
    /// to the output file.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub xds: bool,
    /// Use LF (UNIX) instead of CRLF (DOS, Windows) as line
    /// terminator.
    #[arg(long, alias="LF", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub lf: bool,
    /// Use \0 instead of CRLF or LF for frame termination (see '--lf')
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub null_terminated: bool,
    /// For MCC Files, force dropframe frame count.
    #[arg(long, alias="DF", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub df: bool,
    /// Based on position on screen, attempt to determine
    /// the different speakers and a dash (-) when each
    /// of them talks (.srt/.vtt only, --trim required).
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub autodash: bool,
    /// produce an XMLTV file containing the EPG data from
    /// the source TS file. Mode: 1 = full output
    /// 2 = live output. 3 = both
    #[arg(long, verbatim_doc_comment, value_name="mode", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub xmltv: Option<String>,
    /// interval of x seconds between writing live mode xmltv output.
    #[arg(long, verbatim_doc_comment, value_name="x", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub xmltvliveinterval: Option<String>,
    /// interval of x seconds between writing full file xmltv output.
    #[arg(long, verbatim_doc_comment, value_name="x", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub xmltvoutputinterval: Option<String>,
    /// Only print current events for xmltv output.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub xmltvonlycurrent: bool,
    /// Create a .sem file for each output file that is open
    /// and delete it on file close.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub sem: bool,
    /// For DVB subtitles, select which language's caption
    /// stream will be processed. e.g. 'eng' for English.
    /// If there are multiple languages, only this specified
    /// language stream will be processed (default).
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub dvblang: Option<String>,
    /// Manually select the name of the Tesseract .traineddata
    /// file. Helpful if you want to OCR a caption stream of
    /// one language with the data of another language.
    /// e.g. '-dvblang chs --ocrlang chi_tra' will decode the
    /// Chinese (Simplified) caption stream but perform OCR
    /// using the Chinese (Traditional) trained data
    /// This option is also helpful when the traineddata file
    /// has non standard names that don't follow ISO specs
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub ocrlang: Option<String>,
    /// How to quantize the bitmap before passing it to tesseract
    /// for OCR'ing.
    /// 0: Don't quantize at all.
    /// 1: Use CCExtractor's internal function (default).
    /// 2: Reduce distinct color count in image for faster results.
    #[arg(long, verbatim_doc_comment, value_name="mode", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub quant: Option<u8>,
    /// Select the OEM mode for Tesseract.
    /// Available modes :
    /// 0: OEM_TESSERACT_ONLY - the fastest mode.
    /// 1: OEM_LSTM_ONLY - use LSTM algorithm for recognition.
    /// 2: OEM_TESSERACT_LSTM_COMBINED - both algorithms.
    /// Default value depends on the tesseract version linked :
    /// Tesseract v3 : default mode is 0,
    /// Tesseract v4 : default mode is 1.
    #[arg(long, verbatim_doc_comment, value_name="mode", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub oem: Option<u8>,
    /// Select the PSM mode for Tesseract.
    /// Available Page segmentation modes:
    /// 0    Orientation and script detection (OSD) only.
    /// 1    Automatic page segmentation with OSD.
    /// 2    Automatic page segmentation, but no OSD, or OCR.
    /// 3    Fully automatic page segmentation, but no OSD. (Default)
    /// 4    Assume a single column of text of variable sizes.
    /// 5    Assume a single uniform block of vertically aligned text.
    /// 6    Assume a single uniform block of text.
    /// 7    Treat the image as a single text line.
    /// 8    Treat the image as a single word.
    /// 9    Treat the image as a single word in a circle.
    /// 10    Treat the image as a single character.
    /// 11    Sparse text. Find as much text as possible in no particular order.
    /// 12    Sparse text with OSD.
    /// 13    Raw line. Treat the image as a single text line,
    /// bypassing hacks that are Tesseract-specific.
    #[arg(long, verbatim_doc_comment, value_name="mode", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub psm: Option<u8>,
    /// Split subtitle images into lines before OCR.
    /// Uses PSM 7 (single text line mode) for each line,
    /// which can improve accuracy for multi-line bitmap subtitles
    /// (VOBSUB, DVD, DVB).
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub ocr_line_split: bool,
    /// Disable the OCR character blacklist.
    /// By default, CCExtractor blacklists characters like |, \, `, _
    /// that are commonly misrecognized (e.g. 'I' as '|').
    /// Use this flag to disable the blacklist.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub no_ocr_blacklist: bool,
    /// For MKV subtitles, select which language's caption
    /// stream will be processed. e.g. 'eng' for English.
    /// Language codes can be either the 3 letters bibliographic
    /// ISO-639-2 form (like "fre" for french) or a language
    /// code followed by a dash and a country code for specialities
    /// in languages (like "fre-ca" for Canadian French).
    #[arg(long, verbatim_doc_comment, value_name="lang", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub mkvlang: Option<String>,
    /// When processing DVB don't use the OCR to write the text as
    /// comments in the XML file.
    #[arg(long, alias="nospupngocr", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub no_spupngocr: bool,
    /// Specify the full path of the font that is to be used when
    /// generating SPUPNG files. If not specified, you need to
    /// have the default font installed (Helvetica for macOS, Calibri
    /// for Windows, and Noto for other operating systems at their
    /// default location)
    #[arg(long, verbatim_doc_comment, value_name="path", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub font: Option<String>,
    /// Specify the full path of the italics font that is to be used when
    /// generating SPUPNG files. If not specified, you need to
    /// have the default font installed (Helvetica Oblique for macOS, Calibri Italic
    /// for Windows, and NotoSans Italic for other operating systems at their
    /// default location)
    #[arg(long, verbatim_doc_comment, value_name="path", help_heading=OUTPUT_AFFECTING_OUTPUT_FILES)]
    pub italics: Option<String>,
    /// Forces input buffering.
    #[arg(long, alias="bi", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_BUFFERING)]
    pub bufferinput: bool,
    /// Disables input buffering.
    #[arg(long, aliases=["nobi", "nobufferinput"], verbatim_doc_comment, conflicts_with="bufferinput", help_heading=OUTPUT_AFFECTING_BUFFERING)]
    pub no_bufferinput: bool,
    /// Specify a size for reading, in bytes (suffix with K or
    /// or M for kilobytes and megabytes). Default is 16M.
    #[arg(long, alias="bs", verbatim_doc_comment, value_name="val", help_heading=OUTPUT_AFFECTING_BUFFERING, value_parser=parse_buffer_size)]
    pub buffersize: Option<i32>,
    /// keep-output-close. If used then CCExtractor will close
    /// the output file after writing each subtitle frame and
    /// attempt to create it again when needed.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_BUFFERING)]
    pub koc: bool,
    /// Flush the file buffer whenever content is written.
    #[arg(long, alias="ff", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_BUFFERING)]
    pub forceflush: bool,
    /// Direct Roll-Up. When in roll-up mode, write character by
    /// character instead of line by line. Note that this
    /// produces (much) larger files.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_BUFFERING)]
    pub dru: bool,
    /// If you hate the repeated lines caused by the roll-up
    /// emulation, you can have ccextractor write only one
    /// line at a time, getting rid of these repeated lines.
    #[arg(long, aliases=["noru", "norollup"], verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_BUFFERING)]
    pub no_rollup: bool,
    /// roll-up captions can consist of 2, 3 or 4 visible
    /// lines at any time (the number of lines is part of
    /// the transmission). If having 3 or 4 lines annoys
    /// you you can use --ru to force the decoder to always
    /// use 1, 2 or 3 lines. Note that 1 line is not
    /// a real mode rollup mode, so CCExtractor does what
    /// it can.
    /// In --ru1 the start timestamp is actually the timestamp
    /// of the first character received which is possibly more
    /// accurate.
    #[arg(long="ru1", conflicts_with="rollup2", verbatim_doc_comment, value_name="type", help_heading=OUTPUT_AFFECTING_BUFFERING)]
    pub rollup1: bool,
    #[arg(long="ru2", conflicts_with="rollup3", verbatim_doc_comment, value_name="type", help_heading=OUTPUT_AFFECTING_BUFFERING)]
    pub rollup2: bool,
    #[arg(long="ru3", conflicts_with="rollup1", verbatim_doc_comment, value_name="type", help_heading=OUTPUT_AFFECTING_BUFFERING)]
    pub rollup3: bool,
    /// For srt/sami/webvtt, add this number of milliseconds to
    /// all times. For example, --delay 400 makes subtitles
    /// appear 400ms late. You can also use negative numbers
    /// to make subs appear early.
    #[arg(long, allow_negative_numbers=true, verbatim_doc_comment, value_name="ms", help_heading=OUTPUT_AFFECTING_TIMING)]
    pub delay: Option<i64>,
    /// Only write caption information that starts after the
    /// given time.
    /// Time can be seconds, MM:SS or HH:MM:SS.
    /// The hours component in HH:MM:SS is limited to 255.
    /// For example, --startat 3:00 means 'start writing from
    /// minute 3.
    #[arg(long, verbatim_doc_comment, value_name="time", help_heading=OUTPUT_AFFECTING_SEGMENT, value_parser=Timestamp::parse_optional_hhmmss_from_str)]
    pub startat: Option<Timestamp>,
    /// Stop processing after the given time (same format as
    /// --startat).
    /// The --startat and --endat options are honored in all
    /// output formats.  In all formats with timing information
    /// the times are unchanged.
    #[arg(long, verbatim_doc_comment, value_name="time", help_heading=OUTPUT_AFFECTING_SEGMENT, value_parser=Timestamp::parse_optional_hhmmss_from_str)]
    pub endat: Option<Timestamp>,
    /// Write 'num' screenfuls and terminate processing.
    #[arg(long, alias="scr", verbatim_doc_comment, value_name="num", help_heading=OUTPUT_AFFECTING_SEGMENT)]
    pub screenfuls: Option<String>,
    /// --codec dvbsub
    ///     select the dvb subtitle from all elementary stream,
    ///     if stream of dvb subtitle type is not found then
    ///     nothing is selected and no subtitle is generated
    /// --codec teletext
    ///     select the teletext subtitle from elementary stream
    #[arg(long, verbatim_doc_comment, value_name="value", help_heading=OUTPUT_AFFECTING_CODEC)]
    pub codec: Option<CCXCodec>,
    /// --no-codec dvbsub
    ///     ignore dvb subtitle and follow default behaviour
    /// --no-codec teletext
    ///     ignore teletext subtitle
    #[arg(long, alias="nocodec", verbatim_doc_comment, conflicts_with="codec", value_name="value", help_heading=OUTPUT_AFFECTING_CODEC)]
    pub no_codec: Option<CCXCodec>,
    /// Write this text as start credits. If there are
    /// several lines, separate them with the
    /// characters \n, for example Line1\nLine 2.
    #[arg(long, verbatim_doc_comment, value_name="text", help_heading=ADDING_CREDITS)]
    pub startcreditstext: Option<String>,
    /// Don't display the start credits before this
    /// time (S, or MM:SS). Default: 0
    #[arg(long, verbatim_doc_comment, value_name="time", help_heading=ADDING_CREDITS, value_parser=Timestamp::parse_optional_hhmmss_from_str)]
    pub startcreditsnotbefore: Option<Timestamp>,
    /// Don't display the start credits after this
    /// time (S, or MM:SS). Default: 5:00
    #[arg(long, verbatim_doc_comment, value_name="time", help_heading=ADDING_CREDITS, value_parser=Timestamp::parse_optional_hhmmss_from_str)]
    pub startcreditsnotafter: Option<Timestamp>,
    /// Start credits need to be displayed for at least
    /// this time (S, or MM:SS). Default: 2
    #[arg(long, verbatim_doc_comment, value_name="time", help_heading=ADDING_CREDITS, value_parser=Timestamp::parse_optional_hhmmss_from_str)]
    pub startcreditsforatleast: Option<Timestamp>,
    /// Start credits should be displayed for at most
    /// this time (S, or MM:SS). Default: 5
    #[arg(long, verbatim_doc_comment, value_name="time", help_heading=ADDING_CREDITS, value_parser=Timestamp::parse_optional_hhmmss_from_str)]
    pub startcreditsforatmost: Option<Timestamp>,
    /// Write this text as end credits. If there are
    /// several lines, separate them with the
    /// characters \n, for example Line1\nLine 2.
    #[arg(long, verbatim_doc_comment, value_name="txt", help_heading=ADDING_CREDITS)]
    pub endcreditstext: Option<String>,
    /// End credits need to be displayed for at least
    /// this time (S, or MM:SS). Default: 2
    #[arg(long, verbatim_doc_comment, value_name="time", help_heading=ADDING_CREDITS, value_parser=Timestamp::parse_optional_hhmmss_from_str)]
    pub endcreditsforatleast: Option<Timestamp>,
    /// End credits should be displayed for at most
    /// this time (S, or MM:SS). Default: 5
    #[arg(long, verbatim_doc_comment, value_name="time", help_heading=ADDING_CREDITS, value_parser=Timestamp::parse_optional_hhmmss_from_str)]
    pub endcreditsforatmost: Option<Timestamp>,
    /// Show lots of debugging output.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub debug: bool,
    /// Print debug traces from the EIA-608 decoder.
    /// If you need to submit a bug report, please send
    /// the output from this option.
    #[arg(long="608", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub eia608: bool,
    /// Print debug information from the (currently
    /// in development) EIA-708 (DTV) decoder.
    #[arg(long="708", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub eia708: bool,
    /// Enable lots of time stamp output.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub goppts: bool,
    /// Enable XDS debug data (lots of it).
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub xdsdebug: bool,
    /// Print debug info about the analysed elementary
    /// video stream.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub vides: bool,
    /// Print debug trace with the raw 608/708 data with
    /// time stamps.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub cbraw: bool,
    /// Disable the syncing code.  Only useful for debugging
    /// purposes.
    #[arg(long, alias="nosync", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub no_sync: bool,
    /// Disable the removal of trailing padding blocks
    /// when exporting to bin format.  Only useful for
    /// for debugging purposes.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub fullbin: bool,
    /// Print debug info about the parsed container
    /// file. (Only for TS/ASF files at the moment.)
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub parsedebug: bool,
    /// Print Program Association Table dump.
    #[arg(long="parsePAT", aliases=["pat", "parsepat"], verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub parse_pat: bool,
    /// Print Program Map Table dump.
    #[arg(long="parsePMT", aliases=["pmt", "parsepmt"], verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub parse_pmt: bool,
    /// Hex-dump defective TS packets.
    #[arg(long, verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub dumpdef: bool,
    /// If no CC packets are detected based on the PMT, try
    /// to find data in all packets by scanning.
    #[arg(long, alias="investigate_packets", verbatim_doc_comment, help_heading=OUTPUT_AFFECTING_DEBUG_DATA)]
    pub investigate_packets: bool,
    /// Use this page for subtitles (if this parameter
    /// is not used, try to autodetect). In Spain the
    /// page is always 888, may vary in other countries.
    /// You can specify multiple pages by using --tpage
    /// multiple times (e.g., --tpage 891 --tpage 892).
    /// Each page will be output to a separate file with
    /// suffix _pNNN (e.g., output_p891.srt, output_p892.srt).
    #[arg(long, verbatim_doc_comment, value_name="page", action = clap::ArgAction::Append, help_heading=TELETEXT_OPTIONS)]
    pub tpage: Option<Vec<u16>>,
    /// Extract all teletext subtitle pages found in the stream.
    /// Each page will be output to a separate file with
    /// suffix _pNNN (e.g., output_p891.srt, output_p892.srt).
    #[arg(long, verbatim_doc_comment, help_heading=TELETEXT_OPTIONS)]
    pub tpages_all: bool,
    /// Enable verbose mode in the teletext decoder.
    #[arg(long, verbatim_doc_comment, help_heading=TELETEXT_OPTIONS)]
    pub tverbose: bool,
    /// Force teletext mode even if teletext is not detected.
    /// If used, you should also pass --datapid to specify
    /// the stream ID you want to process.
    #[arg(long, verbatim_doc_comment, help_heading=TELETEXT_OPTIONS)]
    pub teletext: bool,
    /// Disable teletext processing. This might be needed
    /// for video streams that have both teletext packets
    /// and CEA-608/708 packets (if teletext is processed
    /// then CEA-608/708 processing is disabled).
    #[arg(long, alias="noteletext", verbatim_doc_comment, conflicts_with="teletext", help_heading=TELETEXT_OPTIONS)]
    pub no_teletext: bool,
    /// Use the passed format to customize the (Timed) Transcript
    /// output. The format must be like this: 1100100 (7 digits).
    /// These indicate whether the next things should be
    /// displayed or not in the (timed) transcript. They
    /// represent (in order):
    ///     - Display start time
    ///     - Display end time
    ///     - Display caption mode
    ///     - Display caption channel
    ///     - Use a relative timestamp ( relative to the sample)
    ///     - Display XDS info
    ///     - Use colors
    /// Examples:
    /// 0000101 is the default setting for transcripts
    /// 1110101 is the default for timed transcripts
    /// 1111001 is the default setting for --ucla
    /// Make sure you use this parameter after others that might
    /// affect these settings (--out, --ucla, --xds, --txt,
    /// --ttxt ...)
    #[arg(long, verbatim_doc_comment, value_name="format", help_heading=TRANSCRIPT_OPTIONS)]
    pub customtxt: Option<u32>,
    /// Report progress and interesting events to stderr
    /// in a easy to parse format. This is intended to be
    /// used by other programs. See docs directory for.
    /// details.
    #[arg(long, alias="gui_mode_reports", verbatim_doc_comment, help_heading=COMMUNICATION_PROTOCOL)]
    pub gui_mode_reports: bool,
    /// Suppress the output of the progress bar
    #[arg(long, alias="no_progress_bar", verbatim_doc_comment, help_heading=COMMUNICATION_PROTOCOL)]
    pub no_progress_bar: bool,
    /// Don't write any message.
    #[arg(long, verbatim_doc_comment, help_heading=COMMUNICATION_PROTOCOL)]
    pub quiet: bool,
    /// Enable the burned-in subtitle extraction subsystem.
    ///
    /// NOTE: This is needed to use the below burned-in
    ///       subtitle extractor options
    #[arg(long, verbatim_doc_comment, help_heading=BURNEDIN_SUBTITLE_EXTRACTION)]
    pub hardsubx: bool,
    /// Search for burned-in ticker text at the bottom of
    /// the screen.
    #[arg(long, alias="tickertape", verbatim_doc_comment, help_heading=BURNEDIN_SUBTITLE_EXTRACTION)]
    pub tickertext: bool,
    /// Set the OCR mode to either frame-wise, word-wise
    /// or letter wise.
    /// e.g. --ocr-mode frame (default), --ocr-mode word,
    /// --ocr-mode letter
    #[arg(long = "ocr-mode", alias="ocr_mode", verbatim_doc_comment, value_name="mode", help_heading=BURNEDIN_SUBTITLE_EXTRACTION)]
    pub ocr_mode: Option<String>,
    /// Specify the color of the subtitles
    /// Possible values are in the set
    /// {white,yellow,green,cyan,blue,magenta,red}.
    /// Alternatively, a custom hue value between 1 and 360
    /// may also be specified.
    /// e.g. --subcolor white or --subcolor 270 (for violet).
    /// Refer to an HSV color chart for values.
    #[arg(long, alias="sub_color", verbatim_doc_comment, value_name="color", help_heading=BURNEDIN_SUBTITLE_EXTRACTION)]
    pub subcolor: Option<String>,
    /// Specify the minimum duration that a subtitle line
    /// must exist on the screen.
    /// The value is specified in seconds.
    /// A lower value gives better results, but takes more
    /// processing time.
    /// The recommended value is 0.5 (default).
    /// e.g. --min-sub-duration 1.0 (for a duration of 1 second)
    #[arg(long = "min-sub-duration", alias="min_sub_duration", verbatim_doc_comment, value_name="duration", help_heading=BURNEDIN_SUBTITLE_EXTRACTION)]
    pub min_sub_duration: Option<f32>,
    /// Specify whether italics are to be detected from the
    /// OCR text.
    /// Italic detection automatically enforces the OCR mode
    /// to be word-wise
    #[arg(long = "detect-italics", alias="detect_italics", verbatim_doc_comment, help_heading=BURNEDIN_SUBTITLE_EXTRACTION)]
    pub detect_italics: bool,
    /// Specify the classifier confidence threshold between
    /// 1 and 100.
    /// Try and use a threshold which works for you if you get
    /// a lot of garbage text.
    /// e.g. --conf-thresh 50
    #[arg(long = "conf-thresh", alias="conf_thresh", verbatim_doc_comment, help_heading=BURNEDIN_SUBTITLE_EXTRACTION)]
    pub conf_thresh: Option<f32>,
    /// For white subtitles only, specify the luminance
    /// threshold between 1 and 100
    /// This threshold is content dependent, and adjusting
    /// values may give you better results
    /// Recommended values are in the range 80 to 100.
    /// The default value is 95
    #[arg(long = "whiteness-thresh", aliases=["whiteness_thresh", "lum_thresh"], verbatim_doc_comment, value_name="threshold", help_heading=BURNEDIN_SUBTITLE_EXTRACTION)]
    pub whiteness_thresh: Option<f32>,
    /// This option will be used if the file should have both
    /// closed captions and burned in subtitles
    #[arg(long, verbatim_doc_comment, help_heading=BURNEDIN_SUBTITLE_EXTRACTION)]
    pub hcc: bool,
    #[cfg(feature = "with_libcurl")]
    #[arg(long, hide = true)]
    pub curlposturl: Option<String>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum CCXCodec {
    Dvbsub,
    Teletext,
}

#[derive(Display, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum InFormat {
    /// For Transport Streams.
    Ts,
    /// For Program Streams.
    Ps,
    /// For Elementary Streams.
    Es,
    /// ASF container (such as DVR-MS).
    Asf,
    /// Windows Television (WTV).
    Wtv,
    /// CCExtractor's own binary format.
    Bin,
    /// For McPoodle's raw files.
    Raw,
    /// MP4/MOV/M4V and similar.
    Mp4,
    /// BDAV MPEG-2 Transport Stream.
    M2ts,
    /// Matroska container and WebM.
    Mkv,
    /// Material Exchange Format (MXF).
    Mxf,
    /// Scenarist Closed Caption (SCC).
    Scc,
    #[cfg(feature = "wtv_debug")]
    // For WTV Debug mode only
    Hex,
}

#[derive(Display, Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum OutFormat {
    /// SubRip (default, so not actually needed).
    Srt,
    /// SubStation Alpha.
    Ass,
    /// SubStation Alpha.
    Ssa,
    /// Scenarist Closed Caption Disassembly format.
    Ccd,
    /// Scenarist Closed Caption format.
    Scc,
    /// WebVTT format.
    Webvtt,
    /// WebVTT format with styling.
    WebvttFull,
    /// MS Synchronized Accesible Media Interface.
    Sami,
    /// CC data in CCExtractor's own binary format.
    Bin,
    /// CC data in McPoodle's Broadcast format.
    Raw,
    /// CC data in McPoodle's DVD format.
    Dvdraw,
    /// CC data compressed using MacCaption Format.
    Mcc,
    /// Transcript (no time codes, no roll-up captions, just the plain transcription).
    Txt,
    /// Timed Transcript (transcription with time info).
    Ttxt,
    /// Grid 608 format.
    G608,
    /// SMPTE Timed Text (W3C TTML) format.
    Smptett,
    /// Set of .xml and .png files for use with dvdauthor's spumux.
    /// See "Notes on spupng output format".
    Spupng,
    /// Don't produce any file output.
    Null,
    /// Prints to stdout information about captions in specified input.
    /// Don't produce any file output.
    Report,
    SimpleXml,
    #[cfg(feature = "with_libcurl")]
    /// POST plain transcription frame-by-frame to a
    /// URL specified by --curlposturl. Don't produce
    /// any file output.
    Curl,
}

/// Parse a --buffersize value: a byte count, optionally suffixed with K, M
/// or G (any case). E.g. "8192", "64K", "16M".
pub(crate) fn parse_buffer_size(value: &str) -> Result<i32, String> {
    let value = value.trim();
    let (digits, multiplier) = match value.chars().last() {
        Some('k' | 'K') => (&value[..value.len() - 1], 1024),
        Some('m' | 'M') => (&value[..value.len() - 1], 1024 * 1024),
        Some('g' | 'G') => (&value[..value.len() - 1], 1024 * 1024 * 1024),
        _ => (value, 1),
    };

    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("expected a size in bytes, optionally suffixed with K, M or G".to_string());
    }

    digits
        .parse::<i32>()
        .ok()
        .and_then(|size| size.checked_mul(multiplier))
        .ok_or_else(|| "size is too large".to_string())
}

/// Split a --sendto value into address and optional port.
/// Accepts "host", "host:port", "[ipv6]" and "[ipv6]:port".
pub(crate) fn split_sendto_address(value: &str) -> Result<(String, Option<u16>), String> {
    let parse_port = |port: &str| {
        port.parse::<u16>()
            .map_err(|_| format!("invalid port '{port}'"))
    };

    if let Some(bracketed) = value.strip_prefix('[') {
        let Some(end_bracket) = bracketed.find(']') else {
            return Err("for IPv6 use [address]:port".to_string());
        };
        let addr = &bracketed[..end_bracket];
        let port = match bracketed[end_bracket + 1..].strip_prefix(':') {
            Some(port) => Some(parse_port(port)?),
            None => None,
        };
        return Ok((addr.to_string(), port));
    }

    match value.rfind(':') {
        Some(colon) => Ok((
            value[..colon].to_string(),
            Some(parse_port(&value[colon + 1..])?),
        )),
        None => Ok((value.to_string(), None)),
    }
}

/// clap value parser for --sendto: validates the address, keeps the text.
fn parse_sendto(value: &str) -> Result<String, String> {
    split_sendto_address(value).map(|_| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn test_cli_version_matches_c_header_binding() {
        let header = include_str!("../../lib_ccx/lib_ccx.h");
        let header_version = header
            .lines()
            .find_map(|line| {
                line.trim()
                    .strip_prefix("#define VERSION \"")
                    .and_then(|rest| rest.strip_suffix('"'))
            })
            .expect("lib_ccx.h must define VERSION");

        let bound_version = std::ffi::CStr::from_bytes_with_nul(crate::bindings::VERSION)
            .expect("bindings::VERSION must be NUL-terminated")
            .to_str()
            .expect("bindings::VERSION must be UTF-8");

        assert_eq!(bound_version, header_version);
        assert_eq!(CCEXTRACTOR_VERSION, header_version);
        assert_eq!(Args::command().get_version(), Some(header_version));

        let help = Args::command().render_help().to_string();
        let first_line = help.lines().next().unwrap_or("");
        assert!(
            first_line.starts_with(&format!("CCExtractor {}, ", header_version)),
            "unexpected help header: {}",
            first_line
        );
    }
}
