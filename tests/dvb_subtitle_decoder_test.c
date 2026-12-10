#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "../src/lib_ccx/lib_ccx.h"
#include "../src/lib_ccx/dvb_subtitle_decoder.h"

#ifdef DVB_STANDALONE_TEST
int MPEG_CLOCK_FREQ = 90000;
struct ccx_s_options ccx_options;
struct ccx_common_timing_settings_t ccx_common_timing_settings;
const char *language[NB_LANGUAGE] = {"eng"};

void freep(void *arg)
{
	void **ptr = (void **)arg;
	if (ptr && *ptr)
	{
		free(*ptr);
		*ptr = NULL;
	}
}

void mprint(const char *fmt, ...)
{
	(void)fmt;
}

void dbg_print(LLONG mask, const char *fmt, ...)
{
	(void)mask;
	(void)fmt;
}

void fatal(int exit_code, const char *fmt, ...)
{
	(void)fmt;
	exit(exit_code);
}

unsigned char cctolower(unsigned char c)
{
	return (c >= 'A' && c <= 'Z') ? (unsigned char)(c + ('a' - 'A')) : c;
}

void ccx_common_timing_init(LLONG *file_position, int no_sync)
{
	ccx_common_timing_settings.disable_sync_check = 0;
	ccx_common_timing_settings.is_elementary_stream = 0;
	ccx_common_timing_settings.file_position = file_position;
	ccx_common_timing_settings.no_sync = no_sync;
}

struct ccx_common_timing_ctx *init_timing_ctx(struct ccx_common_timing_settings_t *cfg)
{
	(void)cfg;
	struct ccx_common_timing_ctx *ctx = calloc(1, sizeof(struct ccx_common_timing_ctx));
	return ctx;
}

void dinit_timing_ctx(struct ccx_common_timing_ctx **arg)
{
	freep(arg);
}

int set_fts(struct ccx_common_timing_ctx *ctx)
{
	(void)ctx;
	return 0;
}

LLONG get_fts(struct ccx_common_timing_ctx *ctx, int current_field)
{
	(void)ctx;
	(void)current_field;
	return 0;
}

LLONG get_fts_max(struct ccx_common_timing_ctx *ctx)
{
	(void)ctx;
	return 0;
}

struct lib_cc_decode *copy_decoder_context(struct lib_cc_decode *ctx)
{
	(void)ctx;
	return NULL;
}

void free_decoder_context(struct lib_cc_decode *ctx)
{
	(void)ctx;
}

struct encoder_ctx *copy_encoder_context(struct encoder_ctx *ctx)
{
	(void)ctx;
	return NULL;
}

void free_encoder_context(struct encoder_ctx *ctx)
{
	(void)ctx;
}

struct cc_subtitle *copy_subtitle(struct cc_subtitle *sub)
{
	(void)sub;
	return NULL;
}

void free_subtitle(struct cc_subtitle *sub)
{
	(void)sub;
}

int encode_sub(struct encoder_ctx *context, struct cc_subtitle *sub)
{
	(void)context;
	(void)sub;
	return 0;
}
#else
struct ccx_s_options ccx_options;
volatile int terminate_asap = 0;
#endif

static int run_dvb_map_test(const uint8_t *top_data, size_t top_len)
{
	const size_t region_seg_len = 22;
	const size_t obj_payload_len = 7 + top_len;
	const size_t obj_seg_len = 6 + obj_payload_len;
	const size_t pkt_len = region_seg_len + obj_seg_len;

	uint8_t *pkt = malloc(pkt_len);
	assert(pkt != NULL);

	/* Segment 1: DVBSUB_REGION_SEGMENT (0x11), page_id = 1, len = 16 */
	const uint8_t region_seg[22] = {
	    0x0f, 0x11, 0x00, 0x01, 0x00, 0x10,
	    0x00,	/* region_id = 0 */
	    0x00,	/* version = 0, fill = 0 */
	    0x00, 0x10, /* width = 16 */
	    0x00, 0x10, /* height = 16 */
	    0x0c,	/* depth = 8-bit */
	    0x00,	/* clut_id = 0 */
	    0x00,	/* 8-bit bgcolor = 0 */
	    0x00,	/* 4-bit/2-bit pixel code = 0 */
	    0x00, 0x01, /* object_id = 1 */
	    0x00, 0x00, /* object_type = 0, x_pos = 0 */
	    0x00, 0x00	/* y_pos = 0 */
	};
	memcpy(pkt, region_seg, region_seg_len);

	/* Segment 2: DVBSUB_OBJECT_SEGMENT (0x13), page_id = 1 */
	uint8_t *obj = pkt + region_seg_len;
	obj[0] = 0x0f;
	obj[1] = 0x13;
	obj[2] = 0x00;
	obj[3] = 0x01;
	obj[4] = (uint8_t)((obj_payload_len >> 8) & 0xff);
	obj[5] = (uint8_t)(obj_payload_len & 0xff);
	obj[6] = 0x00;
	obj[7] = 0x01; /* object_id = 1 */
	obj[8] = 0x00; /* coding_method = 0, non_modifying_color = 0 */
	obj[9] = (uint8_t)((top_len >> 8) & 0xff);
	obj[10] = (uint8_t)(top_len & 0xff);
	obj[11] = 0x00;
	obj[12] = 0x00; /* bottom_field_len = 0 */
	memcpy(obj + 13, top_data, top_len);

	struct lib_cc_decode dec_ctx;
	memset(&dec_ctx, 0, sizeof(dec_ctx));
	dec_ctx.timing = init_timing_ctx(&ccx_common_timing_settings);
	assert(dec_ctx.timing != NULL);
	dec_ctx.private_data = dvbsub_init_decoder(NULL);
	assert(dec_ctx.private_data != NULL);

	struct cc_subtitle sub;
	memset(&sub, 0, sizeof(sub));

	int ret = dvbsub_decode(NULL, &dec_ctx, pkt, (int)pkt_len, &sub);

	free(pkt);
	dvbsub_close_decoder(&dec_ctx.private_data);
	dinit_timing_ctx(&dec_ctx.timing);

	return ret;
}

int main(void)
{
	LLONG file_pos = 0;
	ccx_common_timing_init(&file_pos, 1);

	/* 0x20: 2-to-4-bit map table (requires 2 bytes) */
	const uint8_t map2to4_trunc0[] = {0x20};
	const uint8_t map2to4_trunc1[] = {0x20, 0x12};
	const uint8_t map2to4_valid[] = {0x20, 0x12, 0x34};
	assert(run_dvb_map_test(map2to4_trunc0, sizeof(map2to4_trunc0)) == -1);
	assert(run_dvb_map_test(map2to4_trunc1, sizeof(map2to4_trunc1)) == -1);
	assert(run_dvb_map_test(map2to4_valid, sizeof(map2to4_valid)) == 38);

	/* 0x21: 2-to-8-bit map table (requires 4 bytes) */
	const uint8_t map2to8_trunc0[] = {0x21};
	const uint8_t map2to8_trunc3[] = {0x21, 0x01, 0x02, 0x03};
	const uint8_t map2to8_valid[] = {0x21, 0x01, 0x02, 0x03, 0x04};
	assert(run_dvb_map_test(map2to8_trunc0, sizeof(map2to8_trunc0)) == -1);
	assert(run_dvb_map_test(map2to8_trunc3, sizeof(map2to8_trunc3)) == -1);
	assert(run_dvb_map_test(map2to8_valid, sizeof(map2to8_valid)) == 40);

	/* 0x22: 4-to-8-bit map table (requires 16 bytes) */
	const uint8_t map4to8_trunc0[] = {0x22};
	const uint8_t map4to8_trunc15[] = {
	    0x22, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06,
	    0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e};
	const uint8_t map4to8_valid[] = {
	    0x22, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06,
	    0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f};
	assert(run_dvb_map_test(map4to8_trunc0, sizeof(map4to8_trunc0)) == -1);
	assert(run_dvb_map_test(map4to8_trunc15, sizeof(map4to8_trunc15)) == -1);
	assert(run_dvb_map_test(map4to8_valid, sizeof(map4to8_valid)) == 52);

	printf("All DVB map-table bounds tests passed.\n");
	return 0;
}
