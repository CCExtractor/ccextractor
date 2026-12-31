#include "lib_ccx.h"
#include "ccx_common_option.h"
#include "ccx_encoders_common.h"
#include "utility.h"
#include "ccx_encoders_helpers.h"
#include "ocr.h"
#include <ctype.h>

static int ccx_strncasecmp(const char *s1, const char *s2, size_t n)
{
	for (size_t i = 0; i < n; i++)
	{
		int c1 = tolower((unsigned char)s1[i]);
		int c2 = tolower((unsigned char)s2[i]);
		if (c1 != c2)
			return c1 - c2;
		if (c1 == 0)
			return 0;
	}
	return 0;
}

typedef struct
{
	const char *from;
	size_t from_len;
	const char *to;
	size_t to_len;
} tag_map_t;

static const tag_map_t html_to_ass[] = {
    {"<i>", 3, "{\\i1}", 5},
    {"</i>", 4, "{\\i0}", 5},
    {"<u>", 3, "{\\u1}", 5},
    {"</u>", 4, "{\\u0}", 5},
    {"<b>", 3, "{\\b1}", 5},
    {"</b>", 4, "{\\b0}", 5},
};
#define NUM_TAG_MAPS (sizeof(html_to_ass) / sizeof(html_to_ass[0]))

static void ass_position_from_row_col(
    int row,
    int col,
    int play_res_x,
    int play_res_y,
    int *out_x,
    int *out_y)
{
	/* vertical: matches FFmpeg's 0.1 + 0.0533*i formula (0.80/15 = 0.05333) */
	double top = play_res_y * 0.10;
	double row_step = (play_res_y * 0.80) / 15.0;
	*out_y = (int)(top + row * row_step + 0.5);

	/* horizontal: matches FFmpeg's 0.1 + 0.025*j (0.025 = 0.80/32, 32 cells) */
	double left = play_res_x * 0.10;
	double col_step = play_res_x * 0.025;
	*out_x = (int)(left + col * col_step + 0.5);
}

int write_stringz_as_ssa(char *string, struct encoder_ctx *context, LLONG ms_start, LLONG ms_end)
{
	int used;
	unsigned h1, m1, s1, ms1;
	unsigned h2, m2, s2, ms2;
	char timeline[128];

	if (!string || !string[0])
		return 0;

	millis_to_time(ms_start, &h1, &m1, &s1, &ms1);
	millis_to_time(ms_end - 1, &h2, &m2, &s2, &ms2); // -1 To prevent overlapping with next line.

	snprintf(timeline, sizeof(timeline), "Dialogue: 0,%u:%02u:%02u.%02u,%u:%02u:%02u.%02u,Default,,0000,0000,0000,,",
		 h1, m1, s1, ms1 / 10, h2, m2, s2, ms2 / 10);
	used = encode_line(context, context->buffer, (unsigned char *)timeline);
	dbg_print(CCX_DMT_DECODER_608, "\n- - - ASS/SSA caption - - -\n");
	dbg_print(CCX_DMT_DECODER_608, "%s", timeline);

	write_wrapped(context->out->fh, context->buffer, used);
	int len = strlen(string);
	unsigned char *unescaped = (unsigned char *)malloc(len * 2 + 1);
	if (!unescaped)
		fatal(EXIT_NOT_ENOUGH_MEMORY, "In write_stringz_as_ssa() - not enough memory for unescaped buffer.\n");
	int pos_r = 0;
	int pos_w = 0;
	// Scan for \n in the string and replace it with a 0
	while (pos_r < len)
	{
		if (pos_r < len - 1 && string[pos_r] == '\\' && string[pos_r + 1] == 'n')
		{
			unescaped[pos_w++] = 0;
			pos_r += 2;
			continue;
		}

		int matched = 0;
		for (size_t i = 0; i < NUM_TAG_MAPS; i++)
		{
			const tag_map_t *m = &html_to_ass[i];
			if (ccx_strncasecmp(string + pos_r, m->from, m->from_len) == 0)
			{
				memcpy(unescaped + pos_w, m->to, m->to_len);
				pos_w += m->to_len;
				pos_r += m->from_len;
				matched = 1;
				break;
			}
		}
		if (matched)
			continue;

		if (ccx_strncasecmp(string + pos_r, "<font color=\"#", 14) == 0)
		{
			if (pos_r + 21 < len && string[pos_r + 20] == '"' && string[pos_r + 21] == '>')
			{
				char r1 = string[pos_r + 14], r2 = string[pos_r + 15];
				char g1 = string[pos_r + 16], g2 = string[pos_r + 17];
				char b1 = string[pos_r + 18], b2 = string[pos_r + 19];
				char ssa_col[14];
				snprintf(ssa_col, sizeof(ssa_col), "{\\c&H%c%c%c%c%c%c&}", b1, b2, g1, g2, r1, r2);
				memcpy(unescaped + pos_w, ssa_col, 13);
				pos_w += 13;
				pos_r += 22; // Skip up to and including '>'
			}
			else
			{
				while (pos_r < len && string[pos_r] != '>')
					pos_r++;
				if (pos_r < len)
					pos_r++; // Skip '>'
			}
			continue;
		}

		if (ccx_strncasecmp(string + pos_r, "<font", 5) == 0)
		{
			while (pos_r < len && string[pos_r] != '>')
				pos_r++;
			if (pos_r < len)
				pos_r++;
			continue;
		}
		if (ccx_strncasecmp(string + pos_r, "</font>", 7) == 0)
		{
			memcpy(unescaped + pos_w, "{\\c}", 4);
			pos_w += 4;
			pos_r += 7;
			continue;
		}

		unescaped[pos_w++] = string[pos_r++];
	}
	unescaped[pos_w] = 0;
	unsigned char *el = (unsigned char *)malloc((size_t)pos_w * 2 + 1); // encode_line writes up to 2 bytes per char (UTF-16LE) + NUL
	if (!el)
	{
		free(unescaped);
		fatal(EXIT_NOT_ENOUGH_MEMORY, "In write_stringz_as_ssa() - not enough memory for el buffer.\n");
	}
	unsigned char newline_buf[5]; // UTF-16LE "\\N" (4 bytes) + NUL
	unsigned int newline_len = encode_line(context, newline_buf, (unsigned char *)"\\N");
	// Now read the unescaped string (now several string'z and write them)
	unsigned char *begin = unescaped;
	while (begin < unescaped + pos_w)
	{
		unsigned int u = encode_line(context, el, begin);
		if (context->encoding != CCX_ENC_UNICODE)
		{
			dbg_print(CCX_DMT_DECODER_608, "\r");
			dbg_print(CCX_DMT_DECODER_608, "%s\n", context->subline);
		}
		write_wrapped(context->out->fh, el, u);
		write_wrapped(context->out->fh, newline_buf, newline_len);
		begin += strlen((const char *)begin) + 1;
	}

	dbg_print(CCX_DMT_DECODER_608, "- - - - - - - - - - - -\r\n");

	write_wrapped(context->out->fh, context->encoded_crlf, context->encoded_crlf_length);
	free(el);
	free(unescaped);

	return 0;
}

int write_cc_bitmap_as_ssa(struct cc_subtitle *sub, struct encoder_ctx *context)
{
	int ret = 0;
#ifdef ENABLE_OCR
	struct cc_bitmap *rect;
	unsigned h1, m1, s1, ms1;
	unsigned h2, m2, s2, ms2;
	char timeline[128];
	int len = 0;
	int used;
	int i = 0;
	char *str;

	if (sub->nb_data == 0)
		return 0;

	if (sub->flags & SUB_EOD_MARKER)
		context->prev_start = sub->start_time;

	str = paraof_ocrtext(sub, context);
	if (str)
	{
		// SSA format - change "\r\n" to "\N"
		len = strlen(str);
		for (int i = 0; i < len - 1; i++)
		{
			if (str[i] == '\r' && str[i + 1] == '\n')
			{
				str[i] = '\\';
				str[i + 1] = 'N';
				i++;
			}
		}
		if (context->prev_start != -1 || !(sub->flags & SUB_EOD_MARKER))
		{
			millis_to_time(sub->start_time, &h1, &m1, &s1, &ms1);
			millis_to_time(sub->end_time - 1, &h2, &m2, &s2, &ms2); // -1 To prevent overlapping with next line.

			snprintf(timeline, sizeof(timeline), "Dialogue: 0,%u:%02u:%02u.%02u,%u:%02u:%02u.%02u,Default,,0000,0000,0000,,",
				 h1, m1, s1, ms1 / 10, h2, m2, s2, ms2 / 10);
			used = encode_line(context, context->buffer, (unsigned char *)timeline);
			write_wrapped(context->out->fh, context->buffer, used);
			write_wrapped(context->out->fh, str, len);
			write_wrapped(context->out->fh, context->encoded_crlf, context->encoded_crlf_length);
		}
		freep(&str);
	}
	for (i = 0, rect = sub->data; i < sub->nb_data; i++, rect++)
	{
		freep(&rect->data0);
		freep(&rect->data1);
	}
#endif
	sub->nb_data = 0;
	freep(&sub->data);
	return ret;
}

int write_cc_subtitle_as_ssa(struct cc_subtitle *sub, struct encoder_ctx *context)
{
	int ret = 0;
	struct cc_subtitle *osub = sub;
	struct cc_subtitle *lsub = sub;

	while (sub)
	{
		if (sub->type == CC_TEXT)
		{
			ret = write_stringz_as_ssa(sub->data, context, sub->start_time, sub->end_time);
			freep(&sub->data);
			sub->nb_data = 0;
			ret = 1;
		}
		lsub = sub;
		sub = sub->next;
	}
	while (lsub != osub)
	{
		sub = lsub->prev;
		freep(&lsub);
		lsub = sub;
	}

	return ret;
}
int write_cc_buffer_as_ssa(struct eia608_screen *data, struct encoder_ctx *context)
{
	int used;
	unsigned h1, m1, s1, ms1;
	unsigned h2, m2, s2, ms2;
	int wrote_something = 0;

	int prev_line_start = -1, prev_line_end = -1;	    // Column in which the previous line started and ended, for autodash
	int prev_line_center1 = -1, prev_line_center2 = -1; // Center column of previous line text

	int first_row = -1;
	int last_row = -1;
	int x, y;
	char pos_tag[64];

	for (int i = 0; i < 15; i++)
	{
		if (data->row_used[i])
		{
			first_row = i;
			break;
		}
	}

	for (int i = 14; i >= 0; i--)
	{
		if (data->row_used[i])
		{
			last_row = i;
			break;
		}
	}

	if (first_row < 0)
		return 0;

	millis_to_time(data->start_time, &h1, &m1, &s1, &ms1);
	millis_to_time(data->end_time - 1, &h2, &m2, &s2, &ms2); // -1 To prevent overlapping with next line.
	char timeline[128];
	snprintf(timeline, sizeof(timeline), "Dialogue: 0,%u:%02u:%02u.%02u,%u:%02u:%02u.%02u,Default,,0000,0000,0000,,",
		 h1, m1, s1, ms1 / 10, h2, m2, s2, ms2 / 10);
	used = encode_line(context, context->buffer, (unsigned char *)timeline);

	dbg_print(CCX_DMT_DECODER_608, "\n- - - ASS/SSA caption - - -\n");
	dbg_print(CCX_DMT_DECODER_608, "%s", timeline);

	write_wrapped(context->out->fh, context->buffer, used);

	/*
	 * ASS precise positioning note:
	 * We emit {\an7\pos(x,y)} using ASS script resolution coordinates.
	 * PlayResX/PlayResY are explicitly declared in the SSA header (384x288),
	 * which is the SSA/libass default resolution and ensures consistent
	 * positioning across players.
	 *
	 * Positioning is intentionally guarded to avoid regressions when
	 * caption layout information is ambiguous.
	 */

	/* ---- ASS precise positioning ---- */

	/*
	 * Only apply ASS positioning when:
	 * - At least one row is present
	 * - And captions occupy a single logical region (1–2 adjacent rows)
	 * Otherwise, fall back to legacy SSA positioning.
	 */

	if ((last_row - first_row) <= 1)
	{
		int first_col = 31;

		for (int r = first_row; r <= last_row; r++)
		{
			if (!data->row_used[r])
				continue;

			int f = -1, l = -1;

			find_limit_characters(
			    data->characters[r],
			    &f,
			    &l,
			    CCX_DECODER_608_SCREEN_WIDTH);

			/* Fallback: row_used but only control/padding bytes present */
			if (f < 0)
			{
				unsigned char *line = data->characters[r];
				for (int c = 0; c < CCX_DECODER_608_SCREEN_WIDTH; c++)
				{
					if (line[c] != ' ' && line[c] != 0 && line[c] != 0x89) /* match find_limit_characters */
					{
						f = c;
						break;
					}
				}
			}

			/* Safety clamp: fully empty row defaults to left edge */
			if (f < 0)
				f = 0;

			if (f < first_col)
				first_col = f;
		}

		ass_position_from_row_col(first_row, first_col, 384, 288, &x, &y);

		snprintf(
		    pos_tag,
		    sizeof(pos_tag),
		    "{\\an7\\pos(%d,%d)}",
		    x, y);

		write_wrapped(context->out->fh, pos_tag, strlen(pos_tag));
	}

	int line_count = 0;
	for (int i = 0; i < 15; i++)
	{
		if (data->row_used[i])
		{
			if (context->autodash && context->trim_subs)
			{
				int first = 0, last = 31, center1 = -1, center2 = -1;
				unsigned char *line = data->characters[i];
				int do_dash = 1, colon_pos = -1;
				find_limit_characters(line, &first, &last, CCX_DECODER_608_SCREEN_WIDTH);
				if (first == -1 || last == -1) // Probably a bug somewhere though
					break;
				// Is there a speaker named, for example: TOM: What are you doing?
				for (int j = first; j <= last; j++)
				{
					if (line[j] == ':')
					{
						colon_pos = j;
						break;
					}
					if (!isupper(line[j]))
						break;
				}
				if (prev_line_start == -1)
					do_dash = 0;
				if (first == prev_line_start) // Case of left alignment
					do_dash = 0;
				if (last == prev_line_end) // Right align
					do_dash = 0;
				if (first > prev_line_start && last < prev_line_end) // Fully contained
					do_dash = 0;
				if ((first > prev_line_start && first < prev_line_end) || // Overlap
				    (last > prev_line_start && last < prev_line_end))
					do_dash = 0;

				center1 = (first + last) / 2;
				if (colon_pos != -1)
				{
					while (colon_pos < CCX_DECODER_608_SCREEN_WIDTH &&
					       (line[colon_pos] == ':' ||
						line[colon_pos] == ' ' ||
						line[colon_pos] == 0x89))
						colon_pos++; // Find actual text
					center2 = (colon_pos + last) / 2;
				}
				else
					center2 = center1;

				if (center1 >= prev_line_center1 - 1 && center1 <= prev_line_center1 + 1 && center1 != -1) // Center align
					do_dash = 0;
				if (center2 >= prev_line_center2 - 2 && center1 <= prev_line_center2 + 2 && center1 != -1) // Center align
					do_dash = 0;

				if (do_dash)
					write_wrapped(context->out->fh, "- ", 2);
				prev_line_start = first;
				prev_line_end = last;
				prev_line_center1 = center1;
				prev_line_center2 = center2;
			}
			int length = get_decoder_line_encoded(context, context->subline, i, data);
			if (context->encoding != CCX_ENC_UNICODE)
			{
				dbg_print(CCX_DMT_DECODER_608, "\r");
				dbg_print(CCX_DMT_DECODER_608, "%s\n", context->subline);
			}
			if (line_count)
			{
				write_wrapped(context->out->fh, "\\N", 2);
			}
			write_wrapped(context->out->fh, context->subline, length);
			line_count++;
			wrote_something = 1;
		}
	}

	dbg_print(CCX_DMT_DECODER_608, "- - - - - - - - - - - -\r\n");

	write_wrapped(context->out->fh, context->encoded_crlf, context->encoded_crlf_length);
	return wrote_something;
}
