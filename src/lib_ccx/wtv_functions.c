#include "lib_ccx.h"
#include "ccx_common_option.h"
#include "wtv_constants.h"
#include "activity.h"
#include "file_buffer.h"

int check_stream_id(int stream_id, int video_streams[], int num_streams);
int add_skip_chunks(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb, uint32_t offset, uint32_t flag);
void init_chunked_buffer(struct wtv_chunked_buffer *cb);
uint64_t get_meta_chunk_start(uint64_t offset);
uint64_t time_to_pes_time(uint64_t time);
void add_chunk(struct wtv_chunked_buffer *cb, uint64_t value);
int qsort_cmpint(const void *a, const void *b);
void get_sized_buffer(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb, uint32_t size);
void skip_sized_buffer(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb, uint32_t size);
int read_header(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb);

// Helper function for qsort (64bit int sort)
int qsort_cmpint(const void *a, const void *b)
{
	uint64_t va = *(const uint64_t *)a;
	uint64_t vb = *(const uint64_t *)b;
	if (va < vb)
	{
		return -1;
	}
	if (va > vb)
	{
		return 1;
	}
	return 0;
}

// Check if the passed stream_id is in the list of stream_ids we care about
// Return true if it is.
int check_stream_id(int stream_id, int video_streams[], int num_streams)
{
	int x;
	for (x = 0; x < num_streams; x++)
		if (video_streams[x] == stream_id)
			return 1;
	return 0;
}

// Check if the passed stream_id is a teletext stream
int check_teletext_stream_id(int stream_id, int teletext_streams[], int num_teletext_streams)
{
	int x;
	for (x = 0; x < num_teletext_streams; x++)
		if (teletext_streams[x] == stream_id)
			return 1;
	return 0;
}

// Init passes wtv_chunked_buffer struct
void init_chunked_buffer(struct wtv_chunked_buffer *cb)
{
	cb->count = 0;
	cb->buffer = NULL;
	cb->buffer_size = 0;
	int x;
	for (x = 0; x < 256; x++)
		cb->skip_chunks[x] = -1;
}

// Calculate the actual file offset of the passed skip value.
uint64_t get_meta_chunk_start(uint64_t offset)
{
	return offset * WTV_CHUNK_SIZE & WTV_META_CHUNK_MASK;
}

// Convert WTV time to PES time
uint64_t time_to_pes_time(uint64_t time)
{
	return ((time / 10000) * 90);
}

// Read the actual values of the passed lookup offset and add them to
// the list of chunks to skip as necessary. Returns false on error.
int add_skip_chunks(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb, uint32_t offset, uint32_t flag)
{

	uint32_t value;
	int64_t result;
	uint64_t start = ctx->past;
	buffered_seek(ctx, (int)((offset * WTV_CHUNK_SIZE) - start));
	uint64_t seek_back = 0 - ((offset * WTV_CHUNK_SIZE) - start);

	result = buffered_read(ctx, (unsigned char *)&value, 4);
	if (result != 4)
		return 0;
	seek_back -= 4;
	while (value != 0)
	{
		dbg_print(CCX_DMT_PARSE, "value: %llx\n", get_meta_chunk_start(value));
		result = buffered_read(ctx, (unsigned char *)&value, 4);
		if (result != 4)
			return 0;
		add_chunk(cb, get_meta_chunk_start(value));
		seek_back -= 4;
	}
	buffered_seek(ctx, (int)seek_back);
	return 1;
}

void add_chunk(struct wtv_chunked_buffer *cb, uint64_t value)
{
	int x;
	for (x = 0; x < cb->count; x++)
		if (cb->skip_chunks[x] == value)
			return;
	// Reserve one slot for the -1 sentinel (and stay within uint8_t count).
	if ((size_t)cb->count >= (sizeof(cb->skip_chunks) / sizeof(cb->skip_chunks[0])) - 1)
	{
		return;
	}
	cb->skip_chunks[cb->count] = value;
	cb->count++;
}

// skip_sized_buffer. Same as get_sized_buffer, only without actually copying any data
// in to the buffer.
void skip_sized_buffer(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb, uint32_t size)
{
	if (cb->buffer != NULL && cb->buffer_size > 0)
	{
		free(cb->buffer);
	}
	cb->buffer = NULL;
	cb->buffer_size = 0;
	uint64_t start = cb->filepos;
	if (cb->chunk < (sizeof(cb->skip_chunks) / sizeof(cb->skip_chunks[0])) &&
	    cb->skip_chunks[cb->chunk] != (uint64_t)-1 &&
	    cb->skip_chunks[cb->chunk] >= start && start + size > cb->skip_chunks[cb->chunk])
	{
		uint64_t skip = (cb->skip_chunks[cb->chunk] - start) + (WTV_META_CHUNK_SIZE) + (size - (cb->skip_chunks[cb->chunk] - start));
		buffered_seek(ctx, (int)skip);
		cb->filepos += skip;
		cb->chunk++;
	}
	else
	{
		buffered_seek(ctx, size);
		cb->filepos += size;
	}
	ctx->past = cb->filepos;
}

// Largest element we are willing to believe. Real WTV elements are a few KB; a
// length beyond this means we are no longer looking at an element header.
#define WTV_MAX_ELEMENT_LEN (16 * 1024 * 1024)
// How far to hunt for the next element header before giving up.
#define WTV_RESYNC_LIMIT (4 * 1024 * 1024)
// PES wrapper layout for raw WTV teletext packets (14-byte header, 8 bytes after length field).
#define WTV_TELETEXT_PES_HEADER_LEN 14
#define WTV_TELETEXT_PES_EXT_LEN 8
#define WTV_TELETEXT_MAX_PES_PAYLOAD (0xFFFFU - WTV_TELETEXT_PES_EXT_LEN)

// The bulk of the GUIDs that start a timeline element share these 15 trailing
// bytes and differ only in the first (data, sync, index, stream1, stream2...),
// which makes them a dependable anchor when re-synchronising.
static const uint8_t wtv_guid_tail[15] = {
    0xC3, 0xD2, 0xC2, 0x7E, 0x9A, 0xDA, 0x11, 0x8B, 0xF7, 0x00, 0x07, 0xE9, 0x5E, 0xAD, 0x8D};

static int wtv_len_plausible(uint32_t raw_len)
{
	return raw_len >= 32 && raw_len <= WTV_MAX_ELEMENT_LEN;
}

static int wtv_is_anchor(const uint8_t *hdr)
{
	uint32_t raw_len;
	if (memcmp(hdr + 1, wtv_guid_tail, sizeof(wtv_guid_tail)) != 0)
		return 0;
	memcpy(&raw_len, hdr + 16, 4);
	return wtv_len_plausible(raw_len);
}

// Walk forward until a plausible element header shows up, keeping a rolling
// 32-byte window so the caller ends up positioned exactly as it would after a
// normal header read. Returns 1 when re-synchronised.
static int wtv_resync(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb, uint8_t *hdr)
{
	uint64_t scanned = 0;

	while (scanned < WTV_RESYNC_LIMIT)
	{
		memmove(hdr, hdr + 8, 24);
		get_sized_buffer(ctx, cb, 8);
		if (cb->buffer == NULL)
			return 0;
		memcpy(hdr + 24, cb->buffer, 8);
		scanned += 8;
		if (wtv_is_anchor(hdr))
		{
			mprint("\nWTV: lost element alignment, resynchronised after %llu bytes.\n",
			       (unsigned long long)scanned);
			return 1;
		}
	}
	mprint("\nWTV: lost element alignment and could not resynchronise.\n");
	return 0;
}

static void handle_premature_eof(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb)
{
	free(cb->buffer);
	cb->buffer_size = 0;
	ctx->past = cb->filepos;
	cb->buffer = NULL;
	mprint("\nPremature end of file!\n");
}

// get_sized_buffer will alloc and set a buffer in the passed wtv_chunked_buffer struct
// it will handle any meta data chunks that need to be skipped in the file
// Will print error messages and return a null buffer on error.
void get_sized_buffer(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb, uint32_t size)
{
	int64_t result;
	if (cb->buffer != NULL && cb->buffer_size > 0)
	{
		free(cb->buffer);
	}

	if (size > WTV_MAX_ALLOC)
	{
		mprint("\nRequested buffer of %i > %i bytes (WTV_MAX_ALLOC)!\n", size, WTV_MAX_ALLOC);
		cb->buffer = NULL;
		return;
	}

	cb->buffer = (uint8_t *)malloc(size);
	if (!cb->buffer)
	{
		mprint("\nOut of memory allocating buffer of %i bytes!\n", size);
		cb->buffer_size = 0;
		return;
	}
	cb->buffer_size = size;
	uint64_t start = cb->filepos;

	if (cb->chunk < (sizeof(cb->skip_chunks) / sizeof(cb->skip_chunks[0])) &&
	    cb->skip_chunks[cb->chunk] != (uint64_t)-1 &&
	    cb->skip_chunks[cb->chunk] >= start && (start + size) > cb->skip_chunks[cb->chunk])
	{
		size_t first_part = (size_t)(cb->skip_chunks[cb->chunk] - start);
		size_t second_part = (size_t)size - first_part;
		result = buffered_read(ctx, cb->buffer, first_part);
		if (result != (int64_t)first_part)
		{
			handle_premature_eof(ctx, cb);
			return;
		}
		cb->filepos += first_part;
		buffered_seek(ctx, WTV_META_CHUNK_SIZE);
		cb->filepos += WTV_META_CHUNK_SIZE;
		result = buffered_read(ctx, cb->buffer + first_part, second_part);
		cb->filepos += second_part;
		cb->chunk++;
		if (result != (int64_t)second_part)
		{
			handle_premature_eof(ctx, cb);
			return;
		}
	}
	else
	{
		result = buffered_read(ctx, cb->buffer, size);
		cb->filepos += size;
		if (result != size)
		{
			handle_premature_eof(ctx, cb);
			return;
		}
	}
	ctx->past = cb->filepos;
	return;
}

// read_header will read all the required information from
// the wtv header/root sections and calculate the skip_chunks.
// If successful, will return with the file positioned
// at the start of the data dir
int read_header(struct ccx_demuxer *ctx, struct wtv_chunked_buffer *cb)
{
	int64_t result;
	ctx->startbytes_avail = (int)buffered_read_opt(ctx, ctx->startbytes, STARTBYTESLENGTH);
	return_to_buffer(ctx, ctx->startbytes, ctx->startbytes_avail);

	uint8_t *parsebuf;
	parsebuf = (uint8_t *)malloc(1024);
	if (!parsebuf)
	{
		mprint("\nOut of memory allocating parse buffer!\n");
		return CCX_EOF;
	}
	result = buffered_read(ctx, parsebuf, 0x42);
	ctx->past += result;
	if (result != 0x42)
	{
		mprint("\nPremature end of file!\n");
		free(parsebuf);
		return CCX_EOF;
	}
	// Expecting WTV header
	if (!memcmp(parsebuf, WTV_HEADER, 16))
	{
		dbg_print(CCX_DMT_PARSE, "\nWTV header\n");
	}
	else
	{
		mprint("\nMissing WTV header. Abort.\n");
		free(parsebuf);
		return CCX_EOF;
	}

	// Next read just enough to get the location of the root directory
	uint32_t filelen;
	uint32_t root_dir;
	memcpy(&filelen, parsebuf + 0x30, 4);
	dbg_print(CCX_DMT_PARSE, "filelen: %x\n", filelen);
	memcpy(&root_dir, parsebuf + 0x38, 4);
	dbg_print(CCX_DMT_PARSE, "root_dir: %x\n", root_dir);

	// Seek to start of the root dir. Typically 0x1100
	result = buffered_skip(ctx, (root_dir * WTV_CHUNK_SIZE) - 0x42);
	ctx->past += (root_dir * WTV_CHUNK_SIZE) - 0x42;

	if (result != (root_dir * WTV_CHUNK_SIZE) - 0x42)
		return CCX_EOF;

	// Read and calculate the meta data chunks in the file we need to skip over
	// while parsing the file.
	int end = 0;
	while (!end)
	{
		result = buffered_read(ctx, parsebuf, 32);
		int x;
		for (x = 0; x < 16; x++)
			dbg_print(CCX_DMT_PARSE, "%02X ", parsebuf[x]);
		dbg_print(CCX_DMT_PARSE, "\n");

		if (result != 32)
		{
			mprint("\nPremature end of file!\n");
			free(parsebuf);
			return CCX_EOF;
		}
		ctx->past += 32;
		if (!memcmp(parsebuf, WTV_EOF, 16))
		{
			dbg_print(CCX_DMT_PARSE, "WTV EOF\n");
			end = 1;
		}
		else
		{

			uint16_t len;
			uint64_t file_length;
			memcpy(&len, parsebuf + 16, 2);
			dbg_print(CCX_DMT_PARSE, "len: %x\n", len);
			memcpy(&file_length, parsebuf + 24, 8);
			dbg_print(CCX_DMT_PARSE, "file_length: %" PRIx64 "\n", file_length);
			if (len < 32)
			{
				// len counts the 32 byte record as well, so anything
				// shorter makes len - 32 wrap round in the size_t that
				// buffered_read() takes for its count.
				mprint("Metadata entry shorter than its own header!\n");
				free(parsebuf);
				return CCX_EOF;
			}
			if (len > 1024)
			{
				mprint("Too large for buffer!\n");
				free(parsebuf);
				return CCX_EOF;
			}
			uint32_t body_len = (uint32_t)len - 32;
			result = buffered_read(ctx, parsebuf, len - 32);
			if (result != len - 32)
			{
				mprint("Premature end of file!\n");
				free(parsebuf);
				return CCX_EOF;
			}
			ctx->past += len - 32;
			// Read a unicode string
			uint32_t text_len;
			memcpy(&text_len, parsebuf, 4); // text_len is number of unicode chars, not bytes.
			dbg_print(CCX_DMT_PARSE, "text_len: %x\n", text_len);
			// text_len is a character count taken from the file. The string
			// it describes starts 8 bytes into the body and is two bytes per
			// character, so it has to fit in what was actually read: the loop
			// below otherwise walks off parsebuf, and malloc(text_len + 1)
			// wraps to malloc(0) at UINT32_MAX while string[text_len] still
			// writes 4 GB away.
			if (body_len < 8 || text_len > (body_len - 8) / 2)
			{
				mprint("Metadata string longer than its entry!\n");
				free(parsebuf);
				return CCX_EOF;
			}
			char *string;
			string = (char *)malloc(text_len + 1); // alloc for ascii
			if (!string)
			{
				mprint("\nOut of memory allocating string buffer!\n");
				free(parsebuf);
				return CCX_EOF;
			}
			string[text_len] = '\0';
			for (x = 0; x < text_len; x++)
			{
				memcpy(&string[x], parsebuf + 8 + (x * 2), 1); // unicode converted to ascii
			}
			dbg_print(CCX_DMT_PARSE, "string: %s\n", string);
			// Ignore everything that doesn't contain the text ".entries."
			if (strstr(string, WTV_TABLE_ENTRIES) != NULL)
			{
				uint32_t value;
				uint32_t flag;
				// Both reads sit past the string, so they need eight more
				// bytes of body than the string itself does.
				if (text_len * 2 + 16 > body_len)
				{
					mprint("Metadata entry has no room for its value!\n");
					free(string);
					free(parsebuf);
					return CCX_EOF;
				}
				memcpy(&value, parsebuf + (text_len * 2) + 8, 4);
				memcpy(&flag, parsebuf + (text_len * 2) + 4 + 8, 4);
				dbg_print(CCX_DMT_PARSE, "value: %x\n", value);
				dbg_print(CCX_DMT_PARSE, "flag: %x\n", flag);
				if (!add_skip_chunks(ctx, cb, value, flag))
				{
					mprint("Premature end of file!\n");
					free(parsebuf);
					free(string);
					return CCX_EOF;
				}
			}
			free(string);
		}
	}
	// Our list of skip_chunks is now complete
	// Sort it (not sure if this is needed, but it doesn't hurt).
	qsort(cb->skip_chunks, cb->count, sizeof(uint64_t), qsort_cmpint);
	dbg_print(CCX_DMT_PARSE, "skip_chunks: ");
	int x;
	for (x = 0; x < cb->count; x++)
		dbg_print(CCX_DMT_PARSE, "%llx, ", cb->skip_chunks[x]);
	dbg_print(CCX_DMT_PARSE, "\n");

	// Seek forward to the start of the data dir
	// Typically 0x40000
	if (cb->chunk >= (sizeof(cb->skip_chunks) / sizeof(cb->skip_chunks[0])) ||
	    cb->skip_chunks[cb->chunk] == (uint64_t)-1)
	{
		free(parsebuf);
		return CCX_EOF;
	}
	result = buffered_skip(ctx, (int)((cb->skip_chunks[cb->chunk] + WTV_META_CHUNK_SIZE) - ctx->past));
	cb->filepos = (cb->skip_chunks[cb->chunk] + WTV_META_CHUNK_SIZE);
	cb->chunk++;
	ctx->past = cb->filepos;
	free(parsebuf);
	return CCX_OK;
}

LLONG get_data(struct lib_ccx_ctx *ctx, struct wtv_chunked_buffer *cb, struct demuxer_data *data)
{
	static int video_streams[32];
	static int teletext_streams[32];
	static int alt_stream; // Stream to use for timestamps if the cc stream has broken timestamps
	static int use_alt_stream = 0;
	static int num_streams = 0;
	static int num_teletext_streams = 0;
	static int has_teletext = 0; // Flag to indicate we found teletext streams
	int64_t result;
	struct lib_cc_decode *dec_ctx = update_decoder_list(ctx);

	while (1)
	{
		int bytesread = 0;
		uint8_t guid[16];
		int x;
		uint32_t len;
		uint32_t pad;
		uint32_t stream_id;

		// Read the 32 bytes containing the GUID and length and stream_id info
		uint8_t hdr[32];
		uint32_t raw_len;

		get_sized_buffer(ctx->demux_ctx, cb, 32);
		if (cb->buffer == NULL)
			return CCX_EOF;
		memcpy(hdr, cb->buffer, 32);

		// A length we cannot believe means we are no longer aligned to an element
		// boundary -- reading on would hand a bogus size to the seek/skip helpers.
		// Hunt for the next header instead of trusting it. The end-of-file marker is
		// exempt: it legitimately carries a zero length and is handled further down.
		memcpy(&raw_len, hdr + 16, 4);
		if (memcmp(hdr, WTV_EOF, 16) != 0 && !wtv_len_plausible(raw_len) &&
		    !wtv_resync(ctx->demux_ctx, cb, hdr))
			return CCX_EOF;

		memcpy(&guid, hdr, 16); // Read the GUID

		for (x = 0; x < 16; x++)
			dbg_print(CCX_DMT_PARSE, "%02X ", guid[x]);
		dbg_print(CCX_DMT_PARSE, "\n");

		memcpy(&len, hdr + 16, 4); // Read the length
		len -= 32;
		dbg_print(CCX_DMT_PARSE, "len %X\n", len);
		pad = len % 8 == 0 ? 0 : 8 - (len % 8); // Calculate the padding to add to the length
		// to get to the next GUID
		dbg_print(CCX_DMT_PARSE, "pad %X\n", pad);
		memcpy(&stream_id, hdr + 20, 4);
		stream_id = stream_id & 0x7f; // Read and calculate the stream_id
		dbg_print(CCX_DMT_PARSE, "stream_id: 0x%X\n", stream_id);

		for (x = 0; x < num_streams; x++)
			dbg_print(CCX_DMT_PARSE, "video stream_id: %X\n", video_streams[x]);
		if (!memcmp(guid, WTV_EOF, 16))
		{
			// This is the end of the data in this file
			// read the padding at the end of the file
			// and return one more byte
			uint8_t *parsebuf;

			dbg_print(CCX_DMT_PARSE, "WTV EOF\n");
			parsebuf = (uint8_t *)malloc(1024);
			if (parsebuf)
			{
				do
				{
					result = buffered_read(ctx->demux_ctx, parsebuf, 1024);
					ctx->demux_ctx->past += 1024;
				} while (result == 1024);
				ctx->demux_ctx->past += result;
				free(parsebuf);
			}
			free(cb->buffer);
			cb->buffer = NULL;
			// return one more byte so the final percentage is shown correctly
			if (data->len < BUFSIZE)
			{
				*(data->buffer + data->len) = 0x00;
				data->len++;
			}
			return CCX_EOF;
		}
		if (!memcmp(guid, WTV_STREAM2, 16))
		{
			// The WTV_STREAM2 GUID appears near the start of the data dir
			// It maps stream_ids to the type of stream
			// Structure based on WTV file analysis:
			// Offset 0x0C: mediatype GUID (16 bytes)
			// Offset 0x4C: teletext format GUID (16 bytes) - for MSTVCAPTION streams
			// We read enough data (96 bytes) to get all the info we need
			dbg_print(CCX_DMT_PARSE, "WTV STREAM2\n");
			// Read 96 bytes to get mediatype at 0x0C and format_subtype at 0x4C
			uint32_t read_size = (len > 96) ? 96 : len;
			if (read_size < 0x0c + 16)
			{
				mprint("\nWTV: WTV_STREAM2 element too short (%u bytes).\n", len);
				return CCX_EOF;
			}
			get_sized_buffer(ctx->demux_ctx, cb, read_size);
			if (cb->buffer == NULL)
				return CCX_EOF;
			static unsigned char stream_type[16];
			memcpy(&stream_type, cb->buffer + 0xc, 16); // Read the mediatype GUID at offset 12
			const void *stream_guid;
			if (ccx_options.wtvmpeg2)
				stream_guid = WTV_STREAM_VIDEO; // We want mpeg2 data if the user set -wtvmpeg2
			else
				stream_guid = WTV_STREAM_MSTVCAPTION; // Otherwise we want the MSTV captions stream
			if (!memcmp(stream_type, stream_guid, 16) && num_streams < (int)(sizeof(video_streams) / sizeof(video_streams[0])))
			{
				video_streams[num_streams] = stream_id; // We keep a list of stream ids
				num_streams++;				// Even though there should only be 1
			}
			// For MSTVCAPTION streams, check if it's teletext by examining the format GUID
			// The teletext GUID appears at offset 0x4C from the start of the chunk data
			if (!memcmp(stream_type, WTV_STREAM_MSTVCAPTION, 16) && read_size >= 0x4C + 16)
			{
				static unsigned char format_subtype[16];
				memcpy(&format_subtype, cb->buffer + 0x4C, 16); // Read format GUID at offset 0x4C
				dbg_print(CCX_DMT_PARSE, "MSTVCAPTION format_subtype=%02X%02X%02X%02X...\n",
					  format_subtype[0], format_subtype[1], format_subtype[2], format_subtype[3]);
				// Check for teletext
				if (!memcmp(format_subtype, WTV_STREAM_TELETEXT, 16))
				{
					dbg_print(CCX_DMT_PARSE, "Found DVB Teletext stream, stream_id: 0x%X\n", stream_id);
					mprint("WTV: Found DVB Teletext stream (stream_id=0x%X)\n", stream_id);
					mprint("     Note: WTV teletext uses Microsoft VBI format which may not decode correctly.\n");
					if (num_teletext_streams < (int)(sizeof(teletext_streams) / sizeof(teletext_streams[0])))
					{
						teletext_streams[num_teletext_streams] = stream_id;
						num_teletext_streams++;
					}
					has_teletext = 1;
					// Initialize teletext decoder context
					if (!dec_ctx->private_data)
					{
						dec_ctx->codec = CCX_CODEC_TELETEXT;
						dec_ctx->private_data = telxcc_init();
						if (!dec_ctx->private_data)
						{
							mprint("Error: Failed to initialize teletext decoder\n");
						}
					}
				}
			}
			if (memcmp(stream_type, WTV_STREAM_AUDIO, 16))
				alt_stream = stream_id;
			len -= read_size;
		}
		if (!memcmp(guid, WTV_TIMING, 16) && ((use_alt_stream < WTV_CC_TIMESTAMP_MAGIC_THRESH && (check_stream_id(stream_id, video_streams, num_streams) || check_teletext_stream_id(stream_id, teletext_streams, num_teletext_streams))) || (use_alt_stream == WTV_CC_TIMESTAMP_MAGIC_THRESH && stream_id == alt_stream)))
		{
			int64_t time;
			// The WTV_TIMING GUID contains a timestamp for the given stream_id
			dbg_print(CCX_DMT_PARSE, "WTV TIMING\n");
			get_sized_buffer(ctx->demux_ctx, cb, 0x8 + 0x8);
			if (cb->buffer == NULL)
				return CCX_EOF;

			memcpy(&time, cb->buffer + 0x8, 8); // Read the timestamp
			dbg_print(CCX_DMT_PARSE, "TIME: %" PRId64 "\n", time);
			if (time != -1 && time != WTV_CC_TIMESTAMP_MAGIC)
			{ // Ignore -1 timestamps
				LLONG pes_time = time_to_pes_time(time);
				set_current_pts(dec_ctx->timing, pes_time);
				// Set min_pts and sync_pts on first valid timestamp to enable fts_now calculation
				if (dec_ctx->timing->min_pts == 0x01FFFFFFFF || pes_time < dec_ctx->timing->min_pts)
				{
					dec_ctx->timing->min_pts = pes_time;
					// Also set sync_pts to prevent PTS jump detection from triggering
					// when pts_set becomes MinPtsSet (sync_pts - current_pts would be huge otherwise)
					dec_ctx->timing->sync_pts = pes_time;
				}
				// pts_set = 2 (MinPtsSet) is required for proper fts_now calculation
				dec_ctx->timing->pts_set = 2;
				frames_since_ref_time = 0;
				set_fts(dec_ctx->timing);
			}
			else if (time == WTV_CC_TIMESTAMP_MAGIC && stream_id != alt_stream)
			{
				use_alt_stream++;
				mprint("WARNING: %i WTV_CC_TIMESTAMP_MAGIC detected in cc timestamps. \n", use_alt_stream);
				if (use_alt_stream == WTV_CC_TIMESTAMP_MAGIC_THRESH)
					mprint("WARNING: WTV_CC_TIMESTAMP_MAGIC_THRESH reached. Switching to alt timestamps!\n");
			}
			len -= 16;
		}
		if (!memcmp(guid, WTV_DATA, 16) && check_stream_id(stream_id, video_streams, num_streams) && dec_ctx->timing->current_pts != 0 && (ccx_options.wtvmpeg2 || (!ccx_options.wtvmpeg2 && len == 2)))
		{
			// This is the data for a stream we want to process
			dbg_print(CCX_DMT_PARSE, "\nWTV DATA\n");
			if (len > BUFSIZE - data->len)
			{
				mprint("\nWTV: data packet (%u bytes) exceeds remaining buffer capacity.\n", len);
				return CCX_EOF;
			}
			get_sized_buffer(ctx->demux_ctx, cb, len);
			if (cb->buffer == NULL)
				return CCX_EOF;
			memcpy(data->buffer + data->len, cb->buffer, len);
			data->len += len;
			bytesread += (int)len;
			frames_since_ref_time++;
			set_fts(dec_ctx->timing);
			if (pad > 0)
			{ // Make sure we skip any padding too, since we are returning here
				skip_sized_buffer(ctx->demux_ctx, cb, pad);
			}
			return bytesread;
		}
		// Handle DVB Teletext data
		// Note: WTV teletext format is Microsoft-specific and differs from DVB teletext.
		// The data is not in standard DVB teletext data unit format, so decoding support
		// is currently limited. The stream is detected and passed to the decoder which
		// will process what it can parse.
		if (!memcmp(guid, WTV_DATA, 16) && check_teletext_stream_id(stream_id, teletext_streams, num_teletext_streams) && dec_ctx->timing->current_pts != 0)
		{
			if (len > WTV_TELETEXT_MAX_PES_PAYLOAD || (size_t)len + WTV_TELETEXT_PES_HEADER_LEN > BUFSIZE - data->len)
			{
				mprint("\nWTV: teletext packet (%u bytes) exceeds PES or buffer limits.\n", len);
				return CCX_EOF;
			}
			get_sized_buffer(ctx->demux_ctx, cb, len);
			if (cb->buffer == NULL)
				return CCX_EOF;

			// WTV teletext data is raw VBI data, not PES-encapsulated.
			// Wrap it in a PES header for the teletext decoder.
			uint16_t pes_len = len + WTV_TELETEXT_PES_EXT_LEN; // payload + header fields after length
			int64_t pts = dec_ctx->timing->current_pts;

			// Add PES header (14 bytes)
			data->buffer[data->len++] = 0x00; // start code
			data->buffer[data->len++] = 0x00;
			data->buffer[data->len++] = 0x01;
			data->buffer[data->len++] = 0xBD; // Private Stream 1
			data->buffer[data->len++] = (pes_len >> 8) & 0xFF;
			data->buffer[data->len++] = pes_len & 0xFF;
			data->buffer[data->len++] = 0x80; // PES flags
			data->buffer[data->len++] = 0x80; // PTS present
			data->buffer[data->len++] = 0x05; // header data length

			// Encode PTS (33-bit value in 5 bytes)
			data->buffer[data->len++] = (uint8_t)(0x21 | ((pts >> 29) & 0x0E));
			data->buffer[data->len++] = (uint8_t)((pts >> 22) & 0xFF);
			data->buffer[data->len++] = (uint8_t)(0x01 | ((pts >> 14) & 0xFE));
			data->buffer[data->len++] = (uint8_t)((pts >> 7) & 0xFF);
			data->buffer[data->len++] = (uint8_t)(0x01 | ((pts << 1) & 0xFE));

			// Add teletext data
			memcpy(data->buffer + data->len, cb->buffer, len);
			data->len += len;
			bytesread += (int)(14 + len);
			data->codec = CCX_CODEC_TELETEXT;
			data->bufferdatatype = CCX_TELETEXT;
			frames_since_ref_time++;
			set_fts(dec_ctx->timing);
			if (pad > 0)
			{
				skip_sized_buffer(ctx->demux_ctx, cb, pad);
			}
			return bytesread;
		}
		if (len + pad > 0)
		{
			// skip any remaining data
			// For any unhandled GUIDs this will be len+pad
			// For others it will just be pad
			skip_sized_buffer(ctx->demux_ctx, cb, len + pad);
		}
	}
}

int wtv_get_more_data(struct lib_ccx_ctx *ctx, struct demuxer_data **ppdata)
{
	static struct wtv_chunked_buffer cb;
	int ret = CCX_OK;
	struct demuxer_data *data;

	if (!*ppdata)
	{
		*ppdata = alloc_demuxer_data();
		if (!*ppdata)
			return -1;
		data = *ppdata;
		// TODO Set to dummy, find and set actual value
		data->program_number = 1;
		data->stream_pid = 1;
		data->codec = CCX_CODEC_ATSC_CC;
	}
	else
	{
		data = *ppdata;
	}

	if (firstcall)
	{
		init_chunked_buffer(&cb);

		if (ccx_options.wtvmpeg2)
			data->bufferdatatype = CCX_PES;
		else
			data->bufferdatatype = CCX_RAW;

		ret = read_header(ctx->demux_ctx, &cb);
		if (ret != CCX_OK)
		{
			// read_header returned an error
			// read_header will have printed the error message
			return ret;
		}
		firstcall = 0;
	}
	ret = get_data(ctx, &cb, data);

	return ret;
}
