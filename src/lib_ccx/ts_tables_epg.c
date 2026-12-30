#include "lib_ccx.h"
#include "ccx_common_option.h"
#include "dvb_subtitle_decoder.h"
#include "utility.h"
#include <stdbool.h>
#ifdef WIN32
#if defined(__MINGW64__) || defined(__MINGW32__)
#include <iconv.h>
#else
#include "..\\thirdparty\\win_iconv\\iconv.h"
#endif
#else
#include "iconv.h"
#endif

// Prints a string to a file pointer, escaping XML special chars
// Works with UTF-8
void EPG_fprintxml(FILE *f, char *string)
{
	char *p = string;
	char *start = p;
	while (*p != '\0')
	{
		switch (*p)
		{
			case '<':
				fwrite(start, 1, p - start, f);
				fprintf(f, "&lt;");
				start = p + 1;
				break;
			case '>':
				fwrite(start, 1, p - start, f);
				fprintf(f, "&gt;");
				start = p + 1;
				break;
			case '"':
				fwrite(start, 1, p - start, f);
				fprintf(f, "&quot;");
				start = p + 1;
				break;
			case '&':
				fwrite(start, 1, p - start, f);
				fprintf(f, "&amp;");
				start = p + 1;
				break;
			case '\'':
				fwrite(start, 1, p - start, f);
				fprintf(f, "&apos;");
				start = p + 1;
				break;
		}
		p++;
	}
	fwrite(start, 1, p - start, f);
}

// ATSC ETT prototypes
void EPG_ATSC_decode_ETT_text(uint8_t *offset, uint32_t length, struct EPG_event *event);

void EPG_ATSC_decode_ETT_text(uint8_t *offset, uint32_t length, struct EPG_event *event)
{
	uint8_t number_strings;
	int i, j;
	uint8_t *offset_end = offset + length;
	char ISO_639_language_code[4];

	if (offset >= offset_end)
		return;

	number_strings = offset[0];
	offset++;

	for (i = 0; i < number_strings && offset < offset_end; i++)
	{
		uint8_t number_segments;

		if (offset + 4 > offset_end)
			return;

		ISO_639_language_code[0] = offset[0];
		ISO_639_language_code[1] = offset[1];
		ISO_639_language_code[2] = offset[2];
		ISO_639_language_code[3] = '\0';

		number_segments = offset[3];
		offset += 4;

		for (j = 0; j < number_segments && offset < offset_end; j++)
		{
			uint8_t number_bytes;

			if (offset + 3 > offset_end)
				return;

			number_bytes = offset[2];
			offset += 3;

			if (offset + number_bytes > offset_end)
				return;

			if (number_bytes > 0 && number_bytes < 500 && event->extended_text == NULL)
			{
				event->extended_text = malloc(number_bytes + 1);
				if (event->extended_text)
				{
					memcpy(event->extended_text, offset, number_bytes);
					event->extended_text[number_bytes] = '\0';
					memcpy(event->extended_ISO_639_language_code, ISO_639_language_code, 4);
				}
			}
			offset += number_bytes;
		}
	}
}

// Fills given string with given (event.*_time_string) ATSC time converted to XMLTV style time string
void EPG_ATSC_calc_time(char *output, uint32_t time)
{
	struct tm timeinfo;
	timeinfo.tm_year = 1980 - 1900;
	timeinfo.tm_mon = 0;
	timeinfo.tm_mday = 6;
	timeinfo.tm_sec = 0 + time;
	timeinfo.tm_min = 0;
	timeinfo.tm_hour = 0;
	timeinfo.tm_isdst = -1;
	mktime(&timeinfo);
	snprintf(output, 74, "%02d%02d%02d%02d%02d%02d +0000", timeinfo.tm_year + 1900, timeinfo.tm_mon + 1, timeinfo.tm_mday, timeinfo.tm_hour, timeinfo.tm_min, timeinfo.tm_sec);
}

// Fills event.start_time_string in XMLTV format with passed DVB time
void EPG_DVB_calc_start_time(struct EPG_event *event, uint64_t time)
{
	uint64_t mjd = time >> 24;
	event->start_time_string[0] = '\0';
	if (mjd > 0)
	{
		long y, m, d, k;
		struct tm timeinfo = {0};

		// algo: ETSI EN 300 468 - ANNEX C
		y = (long)((mjd - 15078.2) / 365.25);
		m = (long)((mjd - 14956.1 - (long)(y * 365.25)) / 30.6001);
		d = (long)(mjd - 14956 - (long)(y * 365.25) - (long)(m * 30.6001));
		k = (m == 14 || m == 15) ? 1 : 0;
		y = y + k + 1900;
		m = m - 1 - k * 12;

		timeinfo.tm_year = y - 1900;
		timeinfo.tm_mon = m - 1;
		timeinfo.tm_mday = d;

		// Decode BCD time (lower 24 bits: HHMMSS)
		uint32_t bcd = (uint32_t)(time & 0xFFFFFF);

		timeinfo.tm_sec = (bcd & 0x0f) + (10 * ((bcd & 0xf0) >> 4));

		timeinfo.tm_min = ((bcd & 0x0f00) >> 8) + (10 * ((bcd & 0xf000) >> 12));

		timeinfo.tm_hour = ((bcd & 0x0f0000) >> 16) + (10 * ((bcd & 0xf00000) >> 20));

		timeinfo.tm_isdst = -1;

		mktime(&timeinfo);

		snprintf(event->start_time_string,
			 sizeof(event->start_time_string),
			 "%04d%02d%02d%02d%02d%02d +0000",
			 timeinfo.tm_year + 1900,
			 timeinfo.tm_mon + 1,
			 timeinfo.tm_mday,
			 timeinfo.tm_hour,
			 timeinfo.tm_min,
			 timeinfo.tm_sec);
	}
}

// Fills event.end_time_string in XMLTV with passed DVB time + duration
void EPG_DVB_calc_end_time(struct EPG_event *event, uint64_t time, uint32_t duration)
{
	uint64_t mjd = time >> 24;
	event->end_time_string[0] = '\0';
	if (mjd > 0)
	{
		long y, m, d, k;
		struct tm timeinfo;

		// algo: ETSI EN 300 468 - ANNEX C
		y = (long)((mjd - 15078.2) / 365.25);
		m = (long)((mjd - 14956.1 - (long)(y * 365.25)) / 30.6001);
		d = (long)(mjd - 14956 - (long)(y * 365.25) - (long)(m * 30.6001));
		k = (m == 14 || m == 15) ? 1 : 0;
		y = y + k + 1900;
		m = m - 1 - k * 12;

		timeinfo.tm_year = y - 1900;
		timeinfo.tm_mon = m - 1;
		timeinfo.tm_mday = d;

		timeinfo.tm_sec = (time & 0x0f) + (10 * ((time & 0xf0) >> 4)) + (duration & 0x0f) + (10 * ((duration & 0xf0) >> 4));
		timeinfo.tm_min = ((time & 0x0f00) >> 8) + (10 * ((time & 0xf000) >> 4) >> 8) + ((duration & 0x0f00) >> 8) + (10 * ((duration & 0xf000) >> 4) >> 8);
		timeinfo.tm_hour = ((time & 0x0f0000) >> 16) + (10 * ((time & 0xf00000) >> 4) >> 16) + ((duration & 0x0f0000) >> 16) + (10 * ((duration & 0xf00000) >> 4) >> 16);
		timeinfo.tm_isdst = -1;
		mktime(&timeinfo);
		snprintf(event->end_time_string, sizeof(event->end_time_string), "%02d%02d%02d%02d%02d%02d +0000", timeinfo.tm_year + 1900, timeinfo.tm_mon + 1, timeinfo.tm_mday, timeinfo.tm_hour, timeinfo.tm_min, timeinfo.tm_sec);
	}
}

// returns english string description of the passed DVB category ID
char *EPG_DVB_content_type_to_string(uint8_t cat)
{
	struct table
	{
		uint8_t cat;
		char *name;
	};
	struct table t[] = {
	    {0x00, "reserved"},
	    {0x10, "movie/drama (general)"},
	    {0x11, "detective/thriller"},
	    {0x12, "adventure/western/war"},
	    {0x13, "science fiction/fantasy/horror"},
	    {0x14, "comedy"},
	    {0x15, "soap/melodram/folkloric"},
	    {0x16, "romance"},
	    {0x17, "serious/classical/religious/historical movie/drama"},
	    {0x18, "adult movie/drama"},
	    {0x1E, "reserved"},
	    {0x1F, "user defined"},
	    {0x20, "news/current affairs (general)"},
	    {0x21, "news/weather report"},
	    {0x22, "news magazine"},
	    {0x23, "documentary"},
	    {0x24, "discussion/interview/debate"},
	    {0x2E, "reserved"},
	    {0x2F, "user defined"},
	    {0x30, "show/game show (general)"},
	    {0x31, "game show/quiz/contest"},
	    {0x32, "variety show"},
	    {0x33, "talk show"},
	    {0x3E, "reserved"},
	    {0x3F, "user defined"},
	    {0x40, "sports (general)"},
	    {0x41, "special events"},
	    {0x42, "sports magazine"},
	    {0x43, "football/soccer"},
	    {0x44, "tennis/squash"},
	    {0x45, "team sports"},
	    {0x46, "athletics"},
	    {0x47, "motor sport"},
	    {0x48, "water sport"},
	    {0x49, "winter sport"},
	    {0x4A, "equestrian"},
	    {0x4B, "martial sports"},
	    {0x4E, "reserved"},
	    {0x4F, "user defined"},
	    {0x50, "childrens's/youth program (general)"},
	    {0x51, "pre-school children's program"},
	    {0x52, "entertainment (6-14 year old)"},
	    {0x53, "entertainment (10-16 year old)"},
	    {0x54, "information/education/school program"},
	    {0x55, "cartoon/puppets"},
	    {0x5E, "reserved"},
	    {0x5F, "user defined"},
	    {0x60, "music/ballet/dance (general)"},
	    {0x61, "rock/pop"},
	    {0x62, "serious music/classic music"},
	    {0x63, "folk/traditional music"},
	    {0x64, "jazz"},
	    {0x65, "musical/opera"},
	    {0x66, "ballet"},
	    {0x6E, "reserved"},
	    {0x6F, "user defined"},
	    {0x70, "arts/culture (without music, general)"},
	    {0x71, "performing arts"},
	    {0x72, "fine arts"},
	    {0x73, "religion"},
	    {0x74, "popular culture/traditional arts"},
	    {0x75, "literature"},
	    {0x76, "film/cinema"},
	    {0x77, "experimental film/video"},
	    {0x78, "broadcasting/press"},
	    {0x79, "new media"},
	    {0x7A, "arts/culture magazine"},
	    {0x7B, "fashion"},
	    {0x7E, "reserved"},
	    {0x7F, "user defined"},
	    {0x80, "social/political issues/economics (general)"},
	    {0x81, "magazines/reports/documentary"},
	    {0x82, "economics/social advisory"},
	    {0x83, "remarkable people"},
	    {0x8E, "reserved"},
	    {0x8F, "user defined"},
	    {0x90, "education/science/factual topics (general)"},
	    {0x91, "nature/animals/environment"},
	    {0x92, "technology/natural science"},
	    {0x93, "medicine/physiology/psychology"},
	    {0x94, "foreign countries/expeditions"},
	    {0x95, "social/spiritual science"},
	    {0x96, "further education"},
	    {0x97, "languages"},
	    {0x9E, "reserved"},
	    {0x9F, "user defined"},
	    {0xA0, "leisure hobbies (general)"},
	    {0xA1, "tourism/travel"},
	    {0xA2, "handicraft"},
	    {0xA3, "motoring"},
	    {0xA4, "fitness & health"},
	    {0xA5, "cooking"},
	    {0xA6, "advertisement/shopping"},
	    {0xA7, "gardening"},
	    {0xAE, "reserved"},
	    {0xAF, "user defined"},
	    {0xB0, "original language"},
	    {0xB1, "black & white"},
	    {0xB2, "unpublished"},
	    {0xB3, "live broadcast"},
	    {0xBE, "reserved"},
	    {0xBF, "user defined"},
	    {0xEF, "reserved"},
	    {0xFF, "user defined"},
	    {0x00, NULL},
	};
	struct table *p = t;
	while (p->name != NULL)
	{
		if (cat == p->cat)
			return p->name;
		p++;
	}
	return "undefined content";
}

// Prints given event to already opened XMLTV file.
// Prints given event to already opened XMLTV file.
void EPG_print_event(struct EPG_event *event, uint32_t channel, FILE *f)
{
	int i;
	fprintf(f, "\t<programme");
	fprintf(f, " start=\"");
	fprintf(f, "%s", event->start_time_string);
	fprintf(f, "\"");
	fprintf(f, " stop=\"");
	fprintf(f, "%s", event->end_time_string);
	fprintf(f, "\"");
	fprintf(f, " channel=\"%i\">", channel);

	if (event->has_simple)
	{
		fprintf(f, "\n\t\t<title lang=\"%s\">", event->ISO_639_language_code);
		EPG_fprintxml(f, event->event_name);
		fprintf(f, "</title>");

		// Only output sub-title if event->text is not empty
		// (for actual episode titles, not descriptions)
		if (event->text != NULL && strlen(event->text) > 0)
		{
			fprintf(f, "\n\t\t<sub-title lang=\"%s\">", event->ISO_639_language_code);
			EPG_fprintxml(f, event->text);
			fprintf(f, "</sub-title>");
		}
	}

	// Put extended text (ETT data) in <desc> where it belongs
	if (event->extended_text != NULL && strlen(event->extended_text) > 0)
	{
		fprintf(f, "\n\t\t<desc lang=\"%s\">", event->extended_ISO_639_language_code);
		EPG_fprintxml(f, event->extended_text);
		fprintf(f, "</desc>");
	}

	for (i = 0; i < event->num_ratings; i++)
	{
		if (event->ratings[i].age > 0 && event->ratings[i].age < 0x10)
		{
			fprintf(f, "\n\t\t<rating system=\"dvb.si.rating,%s\">%i</rating>",
				event->ratings[i].country_code, event->ratings[i].age + 3);
		}
	}

	for (i = 0; i < event->num_categories; i++)
	{
		fprintf(f, "\n\t\t<category lang=\"en\">");
		EPG_fprintxml(f, EPG_DVB_content_type_to_string(event->categories[i]));
		fprintf(f, "</category>");
	}

	fprintf(f, "\n\t\t<ts-meta-id>%i</ts-meta-id>", event->id);
	fprintf(f, "\n\t</programme>\n");
}

void EPG_output_net(struct lib_ccx_ctx *ctx)
{
	int i;
	unsigned j;
	struct EPG_event *event;

	/* TODO: don't remove until someone fixes segfault with -xmltv 2 */
	if (ctx->demux_ctx == NULL)
		return;

	if (ctx->demux_ctx->nb_program == 0)
		return;

	for (i = 0; i < ctx->demux_ctx->nb_program; i++)
	{
		if (ctx->demux_ctx->pinfo[i].program_number == ccx_options.demux_cfg.ts_forced_program)
			break;
	}

	if (i == ctx->demux_ctx->nb_program)
		return;

	for (j = 0; j < ctx->eit_programs[i].array_len; j++)
	{
		event = &(ctx->eit_programs[i].epg_events[j]);
		if (event->live_output == true)
			continue;

		event->live_output = true;

		char *category = NULL;
		if (event->num_categories > 0)
			category = EPG_DVB_content_type_to_string(event->categories[0]);

		net_send_epg(
		    event->start_time_string, event->end_time_string,
		    event->event_name,
		    event->extended_text,
		    event->ISO_639_language_code,
		    category);
	}
}

// Creates fills and closes a new XMLTV file for live mode output.
// File should include only events not previously output.
void EPG_output_live(struct lib_ccx_ctx *ctx)
{
	int c = false, i, j;
	FILE *f;
	char *filename, *finalfilename;
	for (i = 0; i < ctx->demux_ctx->nb_program; i++)
	{
		for (j = 0; j < ctx->eit_programs[i].array_len; j++)
			if (ctx->eit_programs[i].epg_events[j].live_output == false)
			{
				c = true;
			}
	}
	if (!c)
		return;

	size_t filename_size = strlen(ctx->basefilename) + 30;
	filename = malloc(filename_size);
	if (!filename)
	{
		fatal(EXIT_NOT_ENOUGH_MEMORY, "In EPG_output_live: Out of memory allocating filename.");
	}
	snprintf(filename, filename_size, "%s_%i.xml.part", ctx->basefilename, ctx->epg_last_live_output);
	f = fopen(filename, "w");
	if (!f)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rUnable to open %s\n", filename);
		free(filename);
		return;
	}

	fprintf(f, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE tv SYSTEM \"xmltv.dtd\">\n\n<tv>\n");
	for (i = 0; i < ctx->demux_ctx->nb_program; i++)
	{
		fprintf(f, "  <channel id=\"%i\">\n", ctx->demux_ctx->pinfo[i].program_number);

		// Output virtual channel number if available (e.g., "2.1")
		if (ctx->demux_ctx->pinfo[i].virtual_channel[0] != '\0')
		{
			fprintf(f, "    <display-name>%s</display-name>\n",
				ctx->demux_ctx->pinfo[i].virtual_channel);
		}

		// Output call sign if available (e.g., "KTVU-HD")
		if (ctx->demux_ctx->pinfo[i].name[0] != '\0')
		{
			fprintf(f, "    <display-name>");
			EPG_fprintxml(f, ctx->demux_ctx->pinfo[i].name);
			fprintf(f, "</display-name>\n");
		}

		// Fallback to program number if nothing else available
		if (ctx->demux_ctx->pinfo[i].name[0] == '\0' &&
		    ctx->demux_ctx->pinfo[i].virtual_channel[0] == '\0')
		{
			fprintf(f, "    <display-name>%i</display-name>\n",
				ctx->demux_ctx->pinfo[i].program_number);
		}

		fprintf(f, "  </channel>\n");
	}

	for (i = 0; i < ctx->demux_ctx->nb_program; i++)
	{
		for (j = 0; j < ctx->eit_programs[i].array_len; j++)
			if (ctx->eit_programs[i].epg_events[j].live_output == false)
			{
				ctx->eit_programs[i].epg_events[j].live_output = true;
				EPG_print_event(&ctx->eit_programs[i].epg_events[j], ctx->demux_ctx->pinfo[i].program_number, f);
			}
	}
	fprintf(f, "</tv>");
	fclose(f);
	finalfilename = malloc(strlen(filename) + 30);
	if (!finalfilename)
	{
		free(filename);
		fatal(EXIT_NOT_ENOUGH_MEMORY, "In EPG_output_live: Out of memory allocating finalfilename.");
	}
	memcpy(finalfilename, filename, strlen(filename) - 5);
	finalfilename[strlen(filename) - 5] = '\0';
	rename(filename, finalfilename);
	free(filename);
	free(finalfilename);
}

// Creates fills and closes a new XMLTV file for full output mode.
// File should include all events in memory.
void EPG_output(struct lib_ccx_ctx *ctx)
{
	FILE *f;
	char *filename;
	int i, j, ce;

	size_t filename_size = strlen(ctx->basefilename) + 9;
	filename = malloc(filename_size);
	if (filename == NULL)
		return;

	snprintf(filename, filename_size, "%s_epg.xml", ctx->basefilename);
	f = fopen(filename, "w");
	if (!f)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rUnable to open %s\n", filename);
		freep(&filename);
		return;
	}
	freep(&filename);

	fprintf(f, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE tv SYSTEM \"xmltv.dtd\">\n\n<tv>\n");
	for (i = 0; i < ctx->demux_ctx->nb_program; i++)
	{
		fprintf(f, "  <channel id=\"%i\">\n", ctx->demux_ctx->pinfo[i].program_number);

		// Output virtual channel number if available (e.g., "2.1")
		if (ctx->demux_ctx->pinfo[i].virtual_channel[0] != '\0')
		{
			fprintf(f, "    <display-name>%s</display-name>\n",
				ctx->demux_ctx->pinfo[i].virtual_channel);
		}

		// Output call sign if available (e.g., "KTVU-HD")
		if (ctx->demux_ctx->pinfo[i].name[0] != '\0')
		{
			fprintf(f, "    <display-name>");
			EPG_fprintxml(f, ctx->demux_ctx->pinfo[i].name);
			fprintf(f, "</display-name>\n");
		}

		// Fallback to program number if nothing else available
		if (ctx->demux_ctx->pinfo[i].name[0] == '\0' &&
		    ctx->demux_ctx->pinfo[i].virtual_channel[0] == '\0')
		{
			fprintf(f, "    <display-name>%i</display-name>\n",
				ctx->demux_ctx->pinfo[i].program_number);
		}

		fprintf(f, "  </channel>\n");
	}

	if (ccx_options.xmltvonlycurrent == 0)
	{ // print all events
		for (i = 0; i < ctx->demux_ctx->nb_program; i++)
		{
			for (j = 0; j < ctx->eit_programs[i].array_len; j++)
				EPG_print_event(&ctx->eit_programs[i].epg_events[j], ctx->demux_ctx->pinfo[i].program_number, f);
		}

		// This fixes ATSC streams where VCT creates programs but EIT events
		// end up in fallback storage due to source_id mapping issues
		if (ctx->eit_programs[TS_PMT_MAP_SIZE].array_len > 0)
		{
			for (j = 0; j < ctx->eit_programs[TS_PMT_MAP_SIZE].array_len; j++)
				EPG_print_event(&ctx->eit_programs[TS_PMT_MAP_SIZE].epg_events[j], ctx->eit_programs[TS_PMT_MAP_SIZE].epg_events[j].service_id, f);
		}
		else
		{ // print current events only
			for (i = 0; i < ctx->demux_ctx->nb_program; i++)
			{
				ce = ctx->eit_current_events[i];
				for (j = 0; j < ctx->eit_programs[i].array_len; j++)
				{
					if (ce == ctx->eit_programs[i].epg_events[j].id)
						EPG_print_event(&ctx->eit_programs[i].epg_events[j], ctx->demux_ctx->pinfo[i].program_number, f);
				}
			}
		}
		fprintf(f, "</tv>");
		fclose(f);
	}
}

// Free all memory allocated for given event
void EPG_free_event(struct EPG_event *event)
{
	if (event->has_simple)
	{
		free(event->event_name);
		free(event->text);
	}
	if (event->extended_text != NULL)
		free(event->extended_text);
	if (event->num_ratings > 0)
		free(event->ratings);
	if (event->num_categories > 0)
		free(event->categories);
}

// compare 2 events. Return false if they are different.
int EPG_event_cmp(struct EPG_event *e1, struct EPG_event *e2)
{
	if (e1->id != e2->id || (strcmp(e1->start_time_string, e2->start_time_string) != 0) || (strcmp(e1->end_time_string, e2->end_time_string) != 0))
		return false;
	// could add full checking of strings here if desired.
	return true;
}

// Add given event to array of events.
// Return FALSE if nothing changed, TRUE if this is a new or updated event.
int EPG_add_event(struct lib_ccx_ctx *ctx, int32_t pmt_map, struct EPG_event *event)
{
	int j;

	for (j = 0; j < ctx->eit_programs[pmt_map].array_len; j++)
	{
		if (ctx->eit_programs[pmt_map].epg_events[j].id == event->id)
		{
			if (EPG_event_cmp(event, &ctx->eit_programs[pmt_map].epg_events[j]))
				return false; // event already in array, nothing to do
			else
			{ // event with this id is already in the array but something has changed. Update it.
				event->count = ctx->eit_programs[pmt_map].epg_events[j].count;
				EPG_free_event(&ctx->eit_programs[pmt_map].epg_events[j]);
				memcpy(&ctx->eit_programs[pmt_map].epg_events[j], event, sizeof(struct EPG_event));
				return true;
			}
		}
	}
	// id not in array. Add new event;
	event->count = 0;
	memcpy(&ctx->eit_programs[pmt_map].epg_events[ctx->eit_programs[pmt_map].array_len], event, sizeof(struct EPG_event));
	ctx->eit_programs[pmt_map].array_len++;
	return true;
}

// EN 300 468 V1.3.1 (1998-02)
// 6.2.4 Content descriptor
void EPG_decode_content_descriptor(uint8_t *offset, uint32_t descriptor_length, struct EPG_event *event)
{
	int i;
	int num_items = descriptor_length / 2;
	if (num_items == 0)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid EIT content_descriptor length detected.\n");
		return;
	}
	event->categories = malloc(1 * num_items);
	if (!event->categories)
	{
		fatal(EXIT_NOT_ENOUGH_MEMORY, "In EPG_decode_content_descriptor: Out of memory allocating categories.");
	}
	event->num_categories = num_items;
	for (i = 0; i < num_items; i++)
	{
		event->categories[i] = offset[0];
		offset += 2;
	}
}

// EN 300 468 V1.3.1 (1998-02)
// 6.2.20 Parental rating description
void EPG_decode_parental_rating_descriptor(uint8_t *offset, uint32_t descriptor_length, struct EPG_event *event)
{
	int i;
	int num_items = descriptor_length / 4;
	struct EPG_rating *ratings;

	if (num_items == 0)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid EIT parental_rating length detected.\n");
		return;
	}
	event->ratings = malloc(sizeof(struct EPG_rating) * num_items);
	if (!event->ratings)
	{
		fatal(EXIT_NOT_ENOUGH_MEMORY, "In EPG_decode_parental_rating_descriptor: Out of memory allocating ratings.");
	}

	ratings = event->ratings;
	event->num_ratings = num_items;
	for (i = 0; i < descriptor_length / 4; i++)
	{
		ratings[i].country_code[0] = offset[0];
		ratings[i].country_code[1] = offset[1];
		ratings[i].country_code[2] = offset[2];
		ratings[i].country_code[3] = '\0';
		if (offset[3] == 0x00 || offset[3] >= 0x10)
			ratings[i].age = 0;
		else
			ratings[i].age = offset[3];
		offset += 4;
	}
}

// an ugly function to convert from dvb codepages to UTF-8859-9 using iconv
// returns a null terminated UTF8-strings
// EN 300 468 V1.7.1 (2006-05)
// A.2 Selection of Character table
char *EPG_DVB_decode_string(uint8_t *in, size_t size)
{
	uint8_t *out;
	uint16_t decode_buffer_size = (size * 4) + 1;
	uint8_t *decode_buffer = malloc(decode_buffer_size);
	if (!decode_buffer)
	{
		fatal(EXIT_NOT_ENOUGH_MEMORY, "In EPG_DVB_decode_string: Out of memory allocating decode_buffer.");
	}
	char *dp = &decode_buffer[0];
	size_t obl = decode_buffer_size;
	uint16_t osize = 0;
	iconv_t cd = (iconv_t)(-1);
	int skipiconv = false;
	int x;
	if (size == 0)
	{ // 0 length strings are valid
		decode_buffer[0] = '\0';
		return decode_buffer;
	}

	if (in[0] >= 0x20)
	{
		skipiconv = true;
	}
	else if (in[0] == 0x01)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-5"); // tested
	}
	else if (in[0] == 0x02)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-6");
	}
	else if (in[0] == 0x03)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-7");
	}
	else if (in[0] == 0x04)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-8");
	}
	else if (in[0] == 0x05)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-9");
	}
	else if (in[0] == 0x06)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-10");
	}
	else if (in[0] == 0x07)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-11");
	}
	else if (in[0] == 0x08)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-12"); // This doesn't even exist?
	}
	else if (in[0] == 0x09)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-13");
	}
	else if (in[0] == 0x0a)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-14");
	}
	else if (in[0] == 0x0b)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-15"); // tested, german
	}
	else if (in[0] == 0x10)
	{
		char from[14];
		uint16_t cpn = (in[1] << 8) | in[2];
		size -= 3;
		in += 3;
		snprintf(from, sizeof(from), "ISO8859-%d", cpn);
		cd = iconv_open("UTF-8", from);
	}
	else if (in[0] == 0x11)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO-10646/UTF8");
	}
	else if (in[0] == 0x12)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "KS_C_5601-1987");
	}
	else if (in[0] == 0x13)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "GB2312");
	}
	else if (in[0] == 0x14)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "BIG-5");
	}
	else if (in[0] == 0x15)
	{
		size--;
		in++;
		cd = iconv_open("UTF-8", "UTF-8");
	}
	else
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: EPG_DVB_decode_string(): Reserved encoding detected: %02x.\n", in[0]);
		size--;
		in++;
		cd = iconv_open("UTF-8", "ISO8859-9");
	}

	if ((long)cd != -1 && !skipiconv)
	{
		iconv(cd, (char **)&in, &size, &dp, &obl);
		obl = decode_buffer_size - obl;
		decode_buffer[obl] = 0x00;
	}
	else
	{
		uint16_t newsize = 0;
		if (!skipiconv)
			dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: EPG_DVB_decode_string(): Failed to convert codepage.\n");
		/*
			http://dvbstreamer.sourcearchive.com/documentation/2.1.0-2/dvbtext_8c_source.html
			libiconv doesn't support ISO 6937, but glibc does?!
			so fall back to ISO8859-1 and strip out the non spacing
			diacritical mark/graphical characters etc.
			ALSO: http://lists.gnu.org/archive/html/bug-gnu-libiconv/2009-09/msg00000.html
		*/
		for (x = 0; x < size; x++)
		{
			if (in[x] <= (uint8_t)127)
			{
				decode_buffer[newsize] = in[x];
				newsize++;
			}
		}
		size = newsize;
		decode_buffer[size] = 0x00;
	}
	osize = strlen(decode_buffer);
	out = malloc(osize + 1);
	if (!out)
	{
		free(decode_buffer);
		fatal(EXIT_NOT_ENOUGH_MEMORY, "In EPG_DVB_decode_string: Out of memory allocating out.");
	}
	memcpy(out, decode_buffer, osize);
	out[osize] = 0x00;
	free(decode_buffer);
	if (cd != (iconv_t)-1)
		iconv_close(cd);
	return out;
}

// EN 300 468 V1.3.1 (1998-02)
// 6.2.27 Short event descriptor
void EPG_decode_short_event_descriptor(uint8_t *offset, uint32_t descriptor_length, struct EPG_event *event)
{
	uint8_t text_length;
	uint8_t event_name_length;

	// Layout: language (3), event_name_length (1), name, text_length (1), text.
	// Check every length against descriptor_length before reading what it
	// covers. Leave has_simple false on a bad descriptor: EPG_print_event()
	// prints event_name whenever has_simple is set.
	if (descriptor_length < 5)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid short_event_descriptor size detected.\n");
		return;
	}

	event_name_length = offset[3];
	if (event_name_length + 5 > descriptor_length)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid short_event_descriptor size detected.\n");
		return;
	}

	text_length = offset[4 + event_name_length];
	if (text_length + event_name_length + 5 > descriptor_length)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid short_event_descriptor size detected.\n");
		return;
	}

	event->ISO_639_language_code[0] = offset[0];
	event->ISO_639_language_code[1] = offset[1];
	event->ISO_639_language_code[2] = offset[2];
	event->ISO_639_language_code[3] = 0x00;
	event->event_name = EPG_DVB_decode_string(&offset[4], event_name_length);
	event->text = EPG_DVB_decode_string(&offset[5 + event_name_length], text_length);
	event->has_simple = true;
}

// EN 300 468 V1.3.1 (1998-02)
// 6.2.9 Extended event descriptor
void EPG_decode_extended_event_descriptor(uint8_t *offset, uint32_t descriptor_length, struct EPG_event *event)
{
	uint8_t descriptor_number;
	uint8_t last_descriptor_number;
	uint32_t text_length;
	uint32_t oldlen = 0;
	uint8_t length_of_items;

	/* descriptor_number/last (1) + ISO-639 language (3) + length_of_items (1)
	   are the five fixed header bytes read below. descriptor_length comes
	   from the stream, so anything shorter must be rejected before they are
	   touched -- and the checks that follow subtract from it, which would
	   wrap in this unsigned type. */
	if (descriptor_length < 5)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid extended_event_descriptor size detected.\n");
		return;
	}

	descriptor_number = offset[0] >> 4;
	last_descriptor_number = (offset[0] & 0x0f);
	length_of_items = offset[4];
	event->extended_ISO_639_language_code[0] = offset[1];
	event->extended_ISO_639_language_code[1] = offset[2];
	event->extended_ISO_639_language_code[2] = offset[3];
	event->extended_ISO_639_language_code[3] = 0x00;

	/* The items are followed by a one-byte text_length, so the descriptor
	   has to hold the 5 header bytes, the items, and that byte. Written as
	   an addition to avoid the unsigned underflow the subtraction form had. */
	if ((uint32_t)length_of_items + 6 > descriptor_length)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid extended_event_descriptor size detected.\n");
		return;
	}

	offset = offset + length_of_items + 5;
	text_length = offset[0];
	if ((uint32_t)text_length + length_of_items + 6 > descriptor_length)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid extended_event_text_length size detected.\n");
		return;
	}

	if (descriptor_number > 0 && event->extended_text != NULL)
	{
		// A continuation descriptor may repeat the character-table byte;
		// only strip it when there is text, or text_length underflows.
		if (text_length > 0 && offset[1] < 0x20)
		{
			offset++;
			text_length--;
		}
		oldlen = strlen(event->extended_text);
		uint8_t *net = malloc(oldlen + text_length + 1);
		if (!net)
		{
			fatal(EXIT_NOT_ENOUGH_MEMORY, "In EPG_decode_extended_event_descriptor: Out of memory allocating net.");
		}
		memcpy(net, event->extended_text, oldlen);
		free(event->extended_text);
		event->extended_text = net;
	}
	// descriptor_number 0, or a stray continuation with nothing to continue
	// (extended_text still NULL): start a fresh string rather than
	// dereferencing it.
	else
	{
		event->extended_text = malloc(text_length + 1);
		if (!event->extended_text)
		{
			fatal(EXIT_NOT_ENOUGH_MEMORY, "In EPG_decode_extended_event_descriptor: Out of memory allocating extended_text.");
		}
	}

	memcpy(&event->extended_text[oldlen], &offset[1], text_length);

	event->extended_text[oldlen + text_length] = '\0';

	if (descriptor_number == last_descriptor_number)
	{
		uint8_t *old = event->extended_text;
		event->extended_text = EPG_DVB_decode_string(event->extended_text, strlen(event->extended_text));
		free(old);
	}
}

// decode an ATSC multiple_string
// extremely basic implementation
// only handles single segment, single language ANSI string!
// decode an ATSC multiple_string - FIXED for proper title/subtitle separation
void EPG_ATSC_decode_multiple_string(uint8_t *offset, uint32_t length, struct EPG_event *event)
{
	uint8_t number_strings;
	int i, j;
	char ISO_639_language_code[4];
	uint8_t *offset_end = offset + length;

#define CHECK_OFFSET(val)                \
	if (offset + (val) > offset_end) \
	return

	CHECK_OFFSET(1);
	number_strings = offset[0];
	offset++;

	for (i = 0; i < number_strings && offset < offset_end; i++)
	{
		uint8_t number_segments;
		CHECK_OFFSET(4);
		number_segments = offset[3];
		ISO_639_language_code[0] = offset[0];
		ISO_639_language_code[1] = offset[1];
		ISO_639_language_code[2] = offset[2];
		ISO_639_language_code[3] = 0x00;
		offset += 4;

		for (j = 0; j < number_segments && offset < offset_end; j++)
		{
			uint8_t compression_type, mode, number_bytes;
			CHECK_OFFSET(3);
			compression_type = offset[0];
			mode = offset[1];
			number_bytes = offset[2];
			offset += 3;

			CHECK_OFFSET(number_bytes);

			// ONLY process if compression_type==0x00 AND mode==0x00
			if (compression_type == 0x00 && mode == 0x00 && number_bytes > 0 && number_bytes < 200)
			{
				if (j == 0) // First segment = title
				{
					event->has_simple = true;
					memcpy(event->ISO_639_language_code, ISO_639_language_code, 4);

					if (event->event_name)
						free(event->event_name);
					event->event_name = malloc(number_bytes + 1);
					if (event->event_name)
					{
						memcpy(event->event_name, offset, number_bytes);
						event->event_name[number_bytes] = 0x00;
					}
				}
				else if (j == 1) // Second segment = description
				{
					if (event->text)
						free(event->text);
					event->text = malloc(number_bytes + 1);
					if (event->text)
					{
						memcpy(event->text, offset, number_bytes);
						event->text[number_bytes] = 0x00;
					}
					memcpy(event->extended_ISO_639_language_code, ISO_639_language_code, 4);
				}
			}
			offset += number_bytes;
		}
	}
#undef CHECK_OFFSET
}

// decode ATSC EIT table.
void EPG_ATSC_decode_EIT(struct lib_ccx_ctx *ctx, uint8_t *payload_start, uint32_t size)
{
	struct EPG_event event;
	uint8_t num_events_in_section;
	uint8_t *offset;
	int hasnew = false;
	int i, j;
	uint16_t source_id;
	int32_t pmt_map = -1;

	if (size < 11)
		return;

	source_id = ((payload_start[3]) << 8) | payload_start[4];

	event.has_simple = false;
	event.event_name = NULL;
	event.text = NULL;
	event.extended_text = NULL;
	event.num_ratings = 0;
	event.num_categories = 0;
	event.live_output = false;

	for (i = 0; i < ctx->demux_ctx->nb_program; i++)
	{
		if (ctx->demux_ctx->pinfo[i].program_number == ctx->ATSC_source_pg_map[source_id])
			pmt_map = i;
	}

	// Don't know how to store EPG until we know the programs. Ignore it.
	if (pmt_map == -1)
		pmt_map = TS_PMT_MAP_SIZE;

	num_events_in_section = payload_start[9];

#define CHECK_OFFSET(val)                            \
	if (offset + (val) > (payload_start + size)) \
	return

	offset = &payload_start[10];

	for (j = 0; j < num_events_in_section && offset < payload_start + size; j++)
	{
		memset(&event, 0, sizeof(struct EPG_event));
		event.live_output = false;

		uint16_t descriptors_loop_length;
		uint8_t title_length;
		uint32_t length_in_seconds, start_time, full_id;
		uint16_t event_id;

		CHECK_OFFSET(10);

		event_id = (offset[0] & 0x3F) << 8 | offset[1];
		full_id = (source_id << 16) | (event_id << 2) | 0x02;
		event.id = full_id;
		event.service_id = source_id;

		start_time = (offset[2] << 24) | (offset[3] << 16) | (offset[4] << 8) | (offset[5] << 0);
		EPG_ATSC_calc_time(event.start_time_string, start_time);
		length_in_seconds = (((offset[6] & 0x0F) << 16) | (offset[7] << 8) | (offset[8] << 0));
		EPG_ATSC_calc_time(event.end_time_string, start_time + length_in_seconds);

		title_length = offset[9];
		// XXX cant decode data more then size of payload
		CHECK_OFFSET(12 + title_length);

		EPG_ATSC_decode_multiple_string(&offset[10], title_length, &event);

		descriptors_loop_length = ((offset[10 + title_length] & 0x0f) << 8) | offset[10 + title_length + 1];

		// PARSE DESCRIPTORS TO EXTRACT DESCRIPTION (if present in EIT)
		uint8_t *desc_start = &offset[12 + title_length];
		size_t desc_remaining = (size_t)(payload_start + size - desc_start);
		if (descriptors_loop_length > desc_remaining)
			descriptors_loop_length = (uint16_t)desc_remaining;
		uint8_t *desc_end = desc_start + descriptors_loop_length;
		uint8_t *desc_ptr = desc_start;

		while (desc_end - desc_ptr >= 2)
		{
			uint8_t descriptor_tag = desc_ptr[0];
			uint8_t descriptor_length = desc_ptr[1];

			if (descriptor_length > (size_t)(desc_end - desc_ptr - 2))
				break;

			// Extended Text Descriptor (0xA0) contains additional text
			if (descriptor_tag == 0xA0 && descriptor_length > 0)
			{
				struct EPG_event temp_event;
				temp_event.event_name = NULL;
				temp_event.text = NULL;
				temp_event.extended_text = NULL;

				EPG_ATSC_decode_multiple_string(&desc_ptr[2], descriptor_length, &temp_event);

				// Move the extracted text to event->text (description field)
				if (temp_event.event_name != NULL)
				{
					if (event.text != NULL)
						free(event.text);
					event.text = temp_event.event_name; // Take ownership
					temp_event.event_name = NULL;
				}

				if (temp_event.text != NULL)
					free(temp_event.text);
				if (temp_event.extended_text != NULL)
					free(temp_event.extended_text);
			}

			desc_ptr += 2 + descriptor_length;
		}

		hasnew |= EPG_add_event(ctx, pmt_map, &event);
		offset += 12 + descriptors_loop_length + title_length;
	}

	if ((ccx_options.xmltv == 1 || ccx_options.xmltv == 3) && ccx_options.xmltvoutputinterval == 0 && hasnew)
		EPG_output(ctx);
#undef CHECK_OFFSET
}

// Decode ATSC ETT (Extended Text Table) - Event matching
void EPG_ATSC_decode_ETT(struct lib_ccx_ctx *ctx, uint8_t *payload_start, uint32_t size)
{
	uint32_t ETM_id;
	uint16_t source_id;
	int32_t pmt_map = -1;
	int i, j;
	uint32_t extended_text_offset;

	if (size < 14)
		return;

	// Extract ETM_id from packet (already in proper format: source_id<<16 | event_id<<2 | 0x02)
	ETM_id = (payload_start[9] << 24) | (payload_start[10] << 16) |
		 (payload_start[11] << 8) | payload_start[12];

	source_id = (ETM_id >> 16) & 0xFFFF;

	// Find program mapping from VCT
	for (i = 0; i < ctx->demux_ctx->nb_program; i++)
	{
		if (ctx->demux_ctx->pinfo[i].program_number == ctx->ATSC_source_pg_map[source_id])
		{
			pmt_map = i;
			break;
		}
	}

	if (pmt_map == -1)
		pmt_map = TS_PMT_MAP_SIZE;

	extended_text_offset = 13;
	if (extended_text_offset > size)
		return;

	// Match by exact ETM_id (must match per ATSC A/65)
	int found_match = 0;

	// First try exact match in the mapped program
	if (pmt_map < TS_PMT_MAP_SIZE)
	{
		for (j = 0; j < ctx->eit_programs[pmt_map].array_len; j++)
		{
			struct EPG_event *event = &ctx->eit_programs[pmt_map].epg_events[j];
			if (event->id == ETM_id)
			{
				EPG_ATSC_decode_ETT_text(payload_start + extended_text_offset,
							 size - extended_text_offset, event);
				found_match = 1;
				break;
			}
		}
	}

	// If not found, try fallback storage (TS_PMT_MAP_SIZE)
	if (!found_match)
	{
		for (j = 0; j < ctx->eit_programs[TS_PMT_MAP_SIZE].array_len; j++)
		{
			struct EPG_event *event = &ctx->eit_programs[TS_PMT_MAP_SIZE].epg_events[j];
			if (event->id == ETM_id)
			{
				EPG_ATSC_decode_ETT_text(payload_start + extended_text_offset,
							 size - extended_text_offset, event);
				break;
			}
		}
	}
}

// Converts ATSC VCT short_name (7 UTF-16BE chars) to UTF-8
// ATSC A/65: short_name is 14 bytes (7 UTF-16 characters), typically ASCII
static void atsc_shortname_to_utf8(uint8_t *in, char *out, size_t out_size)
{
	size_t i, o = 0;

	// Process 7 UTF-16BE characters (14 bytes)
	for (i = 0; i < 14 && o + 1 < out_size; i += 2)
	{
		uint16_t ch = (in[i] << 8) | in[i + 1];

		// Stop at NULL or padding (0xFFFF)
		if (ch == 0x0000 || ch == 0xFFFF)
			break;

		// ATSC short_name is typically ASCII-only
		if (ch < 0x80)
			out[o++] = (char)ch;
		// Skip non-ASCII (rare in practice)
	}

	out[o] = '\0';
}

// decode ATSC VCT table.
void EPG_ATSC_decode_VCT(struct lib_ccx_ctx *ctx, uint8_t *payload_start, uint32_t size)
{
	uint8_t num_channels_in_section;
	uint8_t *offset;
	int i, p;

	if (size < 10)
		return;

	num_channels_in_section = payload_start[9];
	offset = &payload_start[10];

	for (i = 0; i < num_channels_in_section && offset < payload_start + size; i++)
	{
		char shortname_raw[14];
		char shortname_utf8[32] = {0};
		uint16_t program_number;
		uint16_t source_id;
		uint16_t descriptors_loop_length;
		uint16_t major_channel_num;
		uint16_t minor_channel_num;

		if (offset + 31 > payload_start + size)
			break;

		// Extract short_name (14 bytes, UTF-16BE)
		memcpy(shortname_raw, &offset[0], 14);

		// Extract major/minor channel numbers (ATSC A/65 Section 6.4)
		major_channel_num = ((offset[14] & 0x0F) << 6) | ((offset[15] & 0xFC) >> 2);
		minor_channel_num = ((offset[15] & 0x03) << 8) | offset[16];

		program_number = (offset[24] << 8) | offset[25];
		source_id = (offset[28] << 8) | offset[29];
		descriptors_loop_length = ((offset[30] & 0x03) << 8) | offset[31];

		offset += 32 + descriptors_loop_length;

		ctx->ATSC_source_pg_map[source_id] = program_number;

		// Convert short_name and store in program info
		atsc_shortname_to_utf8((uint8_t *)shortname_raw, shortname_utf8, sizeof(shortname_utf8));

		// Trim trailing whitespace from VCT short_name
		size_t len = strlen(shortname_utf8);
		while (len > 0 && shortname_utf8[len - 1] == ' ')
		{
			shortname_utf8[--len] = '\0';
		}

		if (shortname_utf8[0] != '\0' || major_channel_num > 0)
		{
			// Find matching program and attach name + virtual channel
			for (p = 0; p < ctx->demux_ctx->nb_program; p++)
			{
				if (ctx->demux_ctx->pinfo[p].program_number == program_number)
				{
					// Store call sign
					if (shortname_utf8[0] != '\0')
					{
						strncpy(ctx->demux_ctx->pinfo[p].name,
							shortname_utf8,
							sizeof(ctx->demux_ctx->pinfo[p].name) - 1);
						ctx->demux_ctx->pinfo[p].name[sizeof(ctx->demux_ctx->pinfo[p].name) - 1] = '\0';
					}

					// Store virtual channel (major.minor format)
					if (major_channel_num > 0)
					{
						snprintf(ctx->demux_ctx->pinfo[p].virtual_channel,
							 sizeof(ctx->demux_ctx->pinfo[p].virtual_channel),
							 "%d.%d", major_channel_num, minor_channel_num);
					}
					break;
				}
			}
		}
	}
}

void EPG_DVB_decode_EIT(struct lib_ccx_ctx *ctx, uint8_t *payload_start, uint32_t size)
{

	uint8_t table_id;
	// uint8_t section_syntax_indicator = (0xf1&0x80)>>7;
	uint16_t section_length;
	uint16_t service_id;
	int32_t pmt_map = -1;
	int i;
	int hasnew = false;
	struct EPG_event event;
	uint8_t section_number;
	uint32_t events_length;
	uint8_t *offset;
	uint32_t remaining;

	// The section header is 14 bytes; the events-length check below
	// computes size - 14.
	if (size < 14)
	{
		return;
	}

	table_id = payload_start[0];
	// section_syntax_indicator 	= (0xf1&0x80)>>7;
	section_length = (payload_start[1] & 0x0F) << 8 | payload_start[2];
	service_id = (payload_start[3] << 8) | payload_start[4];
	section_number = payload_start[6];
	events_length = section_length - 11;
	offset = payload_start;
	remaining = events_length;

	for (i = 0; i < ctx->demux_ctx->nb_program; i++)
	{
		if (ctx->demux_ctx->pinfo[i].program_number == service_id)
			pmt_map = i;
	}

	// For any service we don't have an PMT for (yet), store it in the special last array pos.
	if (pmt_map == -1)
		pmt_map = TS_PMT_MAP_SIZE;

	if (events_length > size - 14)
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid EIT packet size detected.\n");
		// XXX hack to override segfault, we should concat packets instead
		return;
	}

	while (remaining > 4)
	{
		uint16_t descriptors_loop_length;
		uint8_t *descp;
		uint32_t duration;
		uint64_t start_time;

		// An event needs its 12-byte header (offset[14..25]) plus the
		// section's 4-byte CRC after it. Anything shorter is a broken
		// tail: stop instead of reading past the section.
		if (remaining < 16)
		{
			dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid EIT event length detected.\n");
			break;
		}

		event.id = (offset[14] << 8) | offset[15];
		event.has_simple = false;
		event.event_name = NULL;
		event.text = NULL;
		event.extended_text = NULL;
		event.num_ratings = 0;
		event.num_categories = 0;
		event.live_output = false;
		event.service_id = service_id;

		// 40 bits
		start_time = ((uint64_t)offset[16] << 32) | ((uint64_t)offset[17] << 24) | ((uint64_t)offset[18] << 16) | ((uint64_t)offset[19] << 8) | ((uint64_t)offset[20] << 0);
		EPG_DVB_calc_start_time(&event, start_time);
		// 24 bits
		duration = (offset[21] << 16) | (offset[22] << 8) | (offset[23] << 0);
		EPG_DVB_calc_end_time(&event, start_time, duration);
		event.running_status = (offset[24] & 0xE0) >> 5;
		event.free_ca_mode = (offset[24] & 0x10) >> 4;
		// 12 bits
		descriptors_loop_length = ((offset[24] & 0x0f) << 8) | offset[25];
		descp = &offset[26];
		if (descriptors_loop_length > remaining - 16)
		{
			dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid EIT descriptors_loop_length detected.\n");
			return;
		}
		while (descp < &(offset[26]) + descriptors_loop_length)
		{
			if (descp + descp[1] + 2 > payload_start + size)
			{
				dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid EIT descriptor_loop_length detected.\n");
				EPG_free_event(&event);
				return;
			}
			if (descp[0] == 0x4d)
				EPG_decode_short_event_descriptor(descp + 2, descp[1], &event);
			if (descp[0] == 0x4e)
				EPG_decode_extended_event_descriptor(descp + 2, descp[1], &event);
			if (descp[0] == 0x54)
				EPG_decode_content_descriptor(descp + 2, descp[1], &event);
			if (descp[0] == 0x55)
				EPG_decode_parental_rating_descriptor(descp + 2, descp[1], &event);
			if (descp[1] + 2 == 0)
			{
				dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Invalid EIT descriptor_length detected.\n");
				EPG_free_event(&event);
				return;
			}
			descp = descp + (descp[1] + 2);
		}
		remaining = remaining - (descriptors_loop_length + 12);
		offset = offset + descriptors_loop_length + 12;
		hasnew |= EPG_add_event(ctx, pmt_map, &event);

		if (hasnew && section_number == 0 && table_id == 0x4e)
			ctx->eit_current_events[pmt_map] = event.id;
	}

	if ((ccx_options.xmltv == 1 || ccx_options.xmltv == 3) && ccx_options.xmltvoutputinterval == 0 && hasnew)
		EPG_output(ctx);
}
// handle outputting to xml files
void EPG_handle_output(struct lib_ccx_ctx *ctx)
{
	int cur_sec = (int)((ctx->demux_ctx->global_timestamp - ctx->demux_ctx->min_global_timestamp) / 1000);
	if (ccx_options.xmltv == 1 || ccx_options.xmltv == 3)
	{ // full output
		if (ccx_options.xmltvoutputinterval != 0 && cur_sec > ctx->epg_last_output + ccx_options.xmltvliveinterval)
		{
			ctx->epg_last_output = cur_sec;
			EPG_output(ctx);
		}
	}
	if (ccx_options.xmltv == 2 || ccx_options.xmltv == 3 || ccx_options.send_to_srv)
	{ // live output
		if (cur_sec > ctx->epg_last_live_output + ccx_options.xmltvliveinterval)
		{
			ctx->epg_last_live_output = cur_sec;
			if (ccx_options.send_to_srv)
				EPG_output_net(ctx);
			else
				EPG_output_live(ctx);
		}
	}
}

// determine table type and call the correct function to handle it
void EPG_parse_table(struct lib_ccx_ctx *ctx, uint8_t *b, uint32_t size)
{
	uint8_t pointer_field;
	uint8_t *payload_start;
	uint8_t table_id;

	if (!b || size < 2)
		return;

	pointer_field = b[0];
	if ((uint32_t)pointer_field + 1 >= size)
		return;

	payload_start = &b[pointer_field + 1];
	table_id = payload_start[0];
	switch (table_id)
	{
		// ATSC EIT tables
		case 0xCB:
		case 0xCD:
		case 0xCE:
		case 0xCF:
		case 0xD0:
			EPG_ATSC_decode_EIT(ctx, payload_start, size - (payload_start - b));
			break;

		// ATSC ETT (Extended Text Table)
		case 0xCC:
			EPG_ATSC_decode_ETT(ctx, payload_start, size - (payload_start - b));
			break;

		// ATSC VCT (Virtual Channel Table)
		case 0xC8:
		case 0xC9:
			EPG_ATSC_decode_VCT(ctx, payload_start, size - (payload_start - b));
			break;
		default:
			// DVB EIT tables
			if (table_id >= 0x4E && table_id <= 0x6F)
			{
				EPG_DVB_decode_EIT(ctx, payload_start, size - (payload_start - b));
			}
			break;
	}
	EPG_handle_output(ctx);
}

// reconstructs DVB EIT and ATSC tables
void parse_EPG_packet(struct lib_ccx_ctx *ctx)
{
	unsigned char *payload_start = tspacket + 4;
	unsigned payload_length = 188 - 4;
	unsigned payload_start_indicator = (tspacket[1] & 0x40) >> 6;
	// unsigned transport_priority = (tspacket[1]&0x20)>>5;
	unsigned pid = (((tspacket[1] & 0x1F) << 8) | tspacket[2]) & 0x1FFF;
	// unsigned transport_scrambling_control = (tspacket[3]&0xC0)>>6;
	unsigned adaptation_field_control = (tspacket[3] & 0x30) >> 4;
	unsigned ccounter = tspacket[3] & 0xF;
	unsigned adaptation_field_length = 0;
	int buffer_map = 0xfff;

	if (!(adaptation_field_control & 1))
		return;

	if (adaptation_field_control & 2)
	{
		adaptation_field_length = tspacket[4];
		if (adaptation_field_length + 1 >= payload_length)
			return;
		payload_start = payload_start + adaptation_field_length + 1;
		payload_length = tspacket + 188 - payload_start;
	}

	if ((pid != 0x12 && pid != 0x1ffb && pid < 0x1000) || pid == 0x1fff)
		return;

	if (pid != 0x12)
		buffer_map = pid - 0x1000;

	if (payload_start_indicator)
	{
		if (ctx->epg_buffers[buffer_map].ccounter > 0)
		{
			ctx->epg_buffers[buffer_map].ccounter = 0;

			EPG_parse_table(ctx, ctx->epg_buffers[buffer_map].buffer, ctx->epg_buffers[buffer_map].buffer_length);
		}

		ctx->epg_buffers[buffer_map].prev_ccounter = ccounter;

		if (ctx->epg_buffers[buffer_map].buffer != NULL)
			free(ctx->epg_buffers[buffer_map].buffer);
		else
		{
			// must be first EIT packet
		}
		ctx->epg_buffers[buffer_map].buffer = (uint8_t *)malloc(payload_length);
		if (!ctx->epg_buffers[buffer_map].buffer)
		{
			fatal(EXIT_NOT_ENOUGH_MEMORY, "In parse_EPG_packet: Out of memory allocating buffer.");
		}
		memcpy(ctx->epg_buffers[buffer_map].buffer, payload_start, payload_length);
		ctx->epg_buffers[buffer_map].buffer_length = payload_length;
		ctx->epg_buffers[buffer_map].ccounter++;
	}
	else if (ccounter == ctx->epg_buffers[buffer_map].prev_ccounter + 1 || (ctx->epg_buffers[buffer_map].prev_ccounter == 0x0f && ccounter == 0))
	{
		ctx->epg_buffers[buffer_map].prev_ccounter = ccounter;
		uint8_t *new_buffer = (uint8_t *)realloc(ctx->epg_buffers[buffer_map].buffer, ctx->epg_buffers[buffer_map].buffer_length + payload_length);
		if (!new_buffer)
		{
			free(ctx->epg_buffers[buffer_map].buffer);
			fatal(EXIT_NOT_ENOUGH_MEMORY, "In parse_EPG_packet: Out of memory reallocating buffer.");
		}
		ctx->epg_buffers[buffer_map].buffer = new_buffer;
		memcpy(ctx->epg_buffers[buffer_map].buffer + ctx->epg_buffers[buffer_map].buffer_length, payload_start, payload_length);
		ctx->epg_buffers[buffer_map].ccounter++;
		ctx->epg_buffers[buffer_map].buffer_length += payload_length;
	}
	else
	{
		dbg_print(CCX_DMT_GENERIC_NOTICES, "\rWarning: Out of order EPG packets detected.\n");
	}
}

// Free all memory used for EPG parsing
void EPG_free(struct lib_ccx_ctx *ctx)
{
	if (ctx->epg_inited)
	{
		// Flush any pending EIT sections not triggered by a subsequent
		// payload_start_indicator packet (e.g. last section in stream)
		for (int i = 0; i <= 0xfff; i++)
		{
			if (ctx->epg_buffers[i].buffer != NULL && ctx->epg_buffers[i].ccounter > 0)
			{
				if (ctx->epg_buffers[i].buffer_length > 0)
				{
					unsigned char pointer_field = (unsigned char)ctx->epg_buffers[i].buffer[0];
					if ((size_t)pointer_field + 1 < (size_t)ctx->epg_buffers[i].buffer_length)
					{
						EPG_parse_table(ctx, ctx->epg_buffers[i].buffer, ctx->epg_buffers[i].buffer_length);
					}
				}
				free(ctx->epg_buffers[i].buffer);
				ctx->epg_buffers[i].buffer = NULL;
			}
		}
		if (ccx_options.xmltv == 2 || ccx_options.xmltv == 3 || ccx_options.send_to_srv)
		{
			if (ccx_options.send_to_srv)
				EPG_output_net(ctx);
			else
				EPG_output_live(ctx);
		}
	}
	free(ctx->epg_buffers);
	free(ctx->eit_programs);
	free(ctx->eit_current_events);
	free(ctx->ATSC_source_pg_map);
}
