#include "ccx_demuxer.h"
#include "ccx_common_common.h"
#include "lib_ccx.h"
#include "dvb_subtitle_decoder.h"

/**
	We need stream info from PMT table when any of the following Condition meets:
	1) Dont have any caption stream registered to be extracted
	2) Want a streams per program, and program_number has never been registered
	3) We need single stream and its info about codec and buffertype is incomplete
*/
int need_cap_info(struct ccx_demuxer *ctx, int program_number)
{
	struct cap_info *iter;
	if (list_empty(&ctx->cinfo_tree.all_stream))
	{
		return CCX_TRUE;
	}

	if (ctx->ts_allprogram == CCX_TRUE)
	{
		list_for_each_entry(iter, &ctx->cinfo_tree.pg_stream, pg_stream, struct cap_info)
		{
			if (iter->program_number == program_number)
				return CCX_FALSE;
		}
		return CCX_TRUE;
	}
	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		if (iter->codec == CCX_CODEC_NONE)
			return CCX_TRUE;
		if (iter->stream == CCX_STREAM_TYPE_UNKNOWNSTREAM)
			return CCX_TRUE;
	}

	return CCX_FALSE;
}

/**
	Warn once about a caption stream that is about to be discarded because it is not
	the single PID that get_best_stream() selected for this program.

	DVB subtitles are deliberately excluded: extra DVB PIDs are picked up later by the
	multi-language loop in process_non_multiprogram_general_loop(), so they are not lost
	and must stay silent. Teletext, ISDB and ATSC caption PIDs have no such handling, so
	without this notice they would disappear with no indication at all (issue #2333).

	The caller only reaches this for a stream whose ignore flag is still clear, which
	keeps the message to one line per PID instead of one per demuxer iteration.
*/
static void warn_ignored_caption_stream(struct cap_info *iter)
{
	const char *codec_name;

	/* Every video elementary stream is registered as CCX_CODEC_ATSC_CC because 608/708
	   can ride inside it, so an ignored video PID is not a caption stream the user lost
	   and --datapid is not the way to reach it. Those PIDs also keep being fed to the
	   decoder when --analyze-video-stream is on. Warn only about the caption-only PIDs. */
	if (iter->stream == CCX_STREAM_TYPE_VIDEO_MPEG2 ||
	    iter->stream == CCX_STREAM_TYPE_VIDEO_H264 ||
	    iter->stream == CCX_STREAM_TYPE_VIDEO_HEVC)
	{
		return;
	}

	switch (iter->codec)
	{
		case CCX_CODEC_TELETEXT:
			codec_name = "Teletext";
			break;
		case CCX_CODEC_ISDB_CC:
			codec_name = "ISDB";
			break;
		case CCX_CODEC_ATSC_CC:
			codec_name = "ATSC";
			break;
		default:
			return;
	}

	mprint("Warning: %s caption stream ID %d (0x%x) for SID %d (0x%x) will be ignored - only one caption stream per program is extracted.\n",
	       codec_name, iter->pid, (unsigned int)iter->pid, iter->program_number, (unsigned int)iter->program_number);
	mprint("         Use --datapid %d to extract it in a separate run.\n", iter->pid);
}

void ignore_other_stream(struct ccx_demuxer *ctx, int pid)
{
	struct cap_info *iter;
	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		if (iter->pid != pid && iter->codec != CCX_CODEC_DVB)
		{
			if (!iter->ignore)
			{
				warn_ignored_caption_stream(iter);
			}
			iter->ignore = 1;
		}
	}
}

int get_programme_number(struct ccx_demuxer *ctx, int pid)
{
	struct cap_info *iter;
	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		if (iter->pid == pid)
			return iter->program_number;
	}
	return CCX_UNKNOWN;
}

struct cap_info *get_sib_stream_by_type(struct cap_info *program, enum ccx_code_type type)
{
	struct cap_info *iter;
	struct cap_info *fallback = NULL;

	list_for_each_entry(iter, &program->sib_head, sib_stream, struct cap_info)
	{
		if (iter->codec == type)
		{
			if (type == CCX_CODEC_ATSC_CC &&
			    iter->stream != CCX_STREAM_TYPE_VIDEO_MPEG2 &&
			    iter->stream != CCX_STREAM_TYPE_VIDEO_H264 &&
			    iter->stream != CCX_STREAM_TYPE_VIDEO_HEVC)
			{
				if (!fallback)
				{
					fallback = iter;
				}
				continue;
			}
			return iter;
		}
	}
	return fallback;
}
struct cap_info *get_best_sib_stream(struct cap_info *program)
{
	struct cap_info *info;

	info = get_sib_stream_by_type(program, CCX_CODEC_TELETEXT);
	if (info)
		return info;

	info = get_sib_stream_by_type(program, CCX_CODEC_DVB);
	if (info)
		return info;

	info = get_sib_stream_by_type(program, CCX_CODEC_ATSC_CC);
	if (info)
		return info;

	return NULL;
}

void ignore_other_sib_stream(struct cap_info *head, int pid)
{
	struct cap_info *iter;
	list_for_each_entry(iter, &head->sib_head, sib_stream, struct cap_info)
	{
		if (iter->pid != pid && iter->codec != CCX_CODEC_DVB)
		{
			if (!iter->ignore)
			{
				warn_ignored_caption_stream(iter);
			}
			iter->ignore = 1;
		}
	}
}

int get_video_stream(struct ccx_demuxer *ctx)
{
	struct cap_info *iter;
	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		if (iter->stream == CCX_STREAM_TYPE_VIDEO_MPEG2 ||
		    iter->stream == CCX_STREAM_TYPE_VIDEO_H264 ||
		    iter->stream == CCX_STREAM_TYPE_VIDEO_HEVC)
			return iter->pid;
	}
	return -1;
}

/*
 * If a video stream with ATSC_CC is known but has not sent PES data yet
 * (saw_pesstart == 0), wait before selecting a private VBI fallback.
 * Once the fallback has buffered more than 64 KiB without any video PES
 * arriving, treat the video stream as absent and use the fallback.
 */
#define ATSC_CC_VIDEO_WAIT_FALLBACK_BYTES 65536

int get_best_stream(struct ccx_demuxer *ctx)
{
	struct cap_info *iter;

	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		if (iter->codec == CCX_CODEC_TELETEXT)
			return iter->pid;
	}
	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		if (iter->codec == CCX_CODEC_DVB)
			return iter->pid;
	}

	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		if (iter->codec == CCX_CODEC_ISDB_CC)
			return iter->pid;
	}

	struct cap_info *fallback = NULL;
	int has_pending_video = 0;
	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		// If saw_pesstart is 0 then stream doesn't have payload. Helps against empty streams
		if (iter->codec == CCX_CODEC_ATSC_CC)
		{
			int is_video = (iter->stream == CCX_STREAM_TYPE_VIDEO_MPEG2 ||
					iter->stream == CCX_STREAM_TYPE_VIDEO_H264 ||
					iter->stream == CCX_STREAM_TYPE_VIDEO_HEVC);
			if (iter->saw_pesstart)
			{
				if (is_video)
				{
					return iter->pid;
				}
				if (!fallback)
				{
					fallback = iter;
				}
			}
			else if (is_video)
			{
				has_pending_video = 1;
			}
		}
	}
	if (fallback && (!has_pending_video || fallback->capbuflen > ATSC_CC_VIDEO_WAIT_FALLBACK_BYTES))
	{
		return fallback->pid;
	}

	return -1;
}

struct demuxer_data *get_data_stream(struct demuxer_data *data, int pid)
{
	struct demuxer_data *ptr = data;
	for (ptr = data; ptr; ptr = ptr->next_stream)
		if (ptr->stream_pid == pid && ptr->len > 0)
			return ptr;

	return NULL;
}
int need_cap_info_for_pid(struct ccx_demuxer *ctx, int pid)
{
	struct cap_info *iter;
	if (list_empty(&ctx->cinfo_tree.all_stream))
	{
		return CCX_FALSE;
	}

	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		if (iter->pid == pid && iter->stream == CCX_STREAM_TYPE_UNKNOWNSTREAM)
			return CCX_TRUE;
	}
	return CCX_FALSE;
}

static void *init_private_data(enum ccx_code_type codec)
{
	switch (codec)
	{
		case CCX_CODEC_TELETEXT:
			return telxcc_init();
		case CCX_CODEC_DVB:
			return dvbsub_init_decoder(NULL);
		default:
			return NULL;
	}
}
int update_capinfo(struct ccx_demuxer *ctx, int pid, enum ccx_stream_type stream, enum ccx_code_type codec, int pn, void *private_data, const char *lang)
{
	struct cap_info *ptr;
	struct cap_info *tmp;
	struct cap_info *program_iter;
	if (!ctx)
	{
		errno = EINVAL;
		return -1;
	}

	if (ctx->ts_datastreamtype != CCX_STREAM_TYPE_UNKNOWNSTREAM && ctx->ts_datastreamtype != stream)
	{
		errno = EINVAL;
		return -1;
	}

	ptr = &ctx->cinfo_tree;

	list_for_each_entry(tmp, &ptr->all_stream, all_stream, struct cap_info)
	{
		if (tmp->pid == pid)
		{
			if (tmp->stream == CCX_STREAM_TYPE_UNKNOWNSTREAM || tmp->codec == CCX_CODEC_NONE)
			{
				if (stream != CCX_STREAM_TYPE_UNKNOWNSTREAM)
					tmp->stream = stream;
				if (codec != CCX_CODEC_NONE)
				{
					tmp->codec = codec;
					// Use provided private_data if available, otherwise create new one
					if (private_data)
						tmp->codec_private_data = private_data;
					else
						tmp->codec_private_data = init_private_data(codec);
				}

				tmp->saw_pesstart = 0;
				tmp->capbuflen = 0;
				tmp->capbufsize = 0;
				tmp->ignore = 0;
			}
			if (lang)
			{
				strncpy(tmp->lang, lang, 3);
				tmp->lang[3] = '\0';
			}
			else
			{
				tmp->lang[0] = '\0';
			}
			return CCX_OK;
		}
	}

	if (ctx->flag_ts_forced_cappid == CCX_TRUE)
		return CCX_EINVAL;

	tmp = malloc(sizeof(struct cap_info));
	if (!tmp)
	{
		return -1;
	}

	tmp->pid = pid;
	tmp->stream = stream;
	tmp->codec = codec;
	tmp->program_number = pn;

	tmp->saw_pesstart = 0;
	tmp->capbuflen = 0;
	tmp->capbufsize = 0;
	tmp->capbuf = NULL;
	tmp->ignore = CCX_FALSE;
	if (!private_data && codec != CCX_CODEC_NONE)
		tmp->codec_private_data = init_private_data(codec);
	else
		tmp->codec_private_data = private_data;
	if (lang)
	{
		strncpy(tmp->lang, lang, 3);
		tmp->lang[3] = '\0';
	}
	else
	{
		tmp->lang[0] = '\0';
	}

	list_add_tail(&(tmp->all_stream), &(ptr->all_stream));

	list_for_each_entry(program_iter, &ptr->pg_stream, pg_stream, struct cap_info)
	{
		if (program_iter->program_number == pn)
		{
			list_add_tail(&(tmp->sib_stream), &(program_iter->sib_head));
			return CCX_OK;
		}
	}
	INIT_LIST_HEAD(&(tmp->sib_head));
	list_add_tail(&(tmp->sib_stream), &(tmp->sib_head));
	list_add_tail(&(tmp->pg_stream), &(ptr->pg_stream));

	return 0;
}

void dinit_cap(struct ccx_demuxer *ctx)
{
	struct cap_info *iter;
	struct lib_ccx_ctx *lctx = (struct lib_ccx_ctx *)ctx->parent;

	while (!list_empty(&ctx->cinfo_tree.all_stream))
	{
		iter = list_entry(ctx->cinfo_tree.all_stream.next, struct cap_info, all_stream);
		list_del(&iter->all_stream);
		freep(&iter->capbuf);
		// Free codec-specific private data to prevent memory leaks
		// The pointer may have been NULLed by dinit_libraries if it was shared
		if (iter->codec_private_data)
		{
			void *saved_private_data = iter->codec_private_data;
			if (iter->codec == CCX_CODEC_DVB)
				dvbsub_close_decoder(&iter->codec_private_data);
			else if (iter->codec == CCX_CODEC_TELETEXT)
				telxcc_close(&iter->codec_private_data, NULL);
			else
				free(iter->codec_private_data);

			// Also NULL out any decoder contexts that shared this private_data pointer
			// to prevent use-after-free when PAT changes during stream processing
			if (lctx)
			{
				struct lib_cc_decode *dec_ctx;
				list_for_each_entry(dec_ctx, &lctx->dec_ctx_head, list, struct lib_cc_decode)
				{
					if (dec_ctx->private_data == saved_private_data)
						dec_ctx->private_data = NULL;
				}
			}
		}
		free(iter);
	}
	INIT_LIST_HEAD(&ctx->cinfo_tree.all_stream);
	INIT_LIST_HEAD(&ctx->cinfo_tree.sib_stream);
	INIT_LIST_HEAD(&ctx->cinfo_tree.pg_stream);
}

struct cap_info *get_cinfo(struct ccx_demuxer *ctx, int pid)
{
	struct cap_info *iter;

	list_for_each_entry(iter, &ctx->cinfo_tree.all_stream, all_stream, struct cap_info)
	{
		if (iter->pid == pid && iter->codec != CCX_CODEC_NONE && iter->stream != CCX_STREAM_TYPE_UNKNOWNSTREAM)
			return iter;
	}
	return NULL;
}
