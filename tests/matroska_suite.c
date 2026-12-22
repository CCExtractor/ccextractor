#include <check.h>
#include <stdio.h>
#include <string.h>

#include "../src/lib_ccx/lib_ccx.h"
#include "../src/lib_ccx/matroska.h"
#include "matroska_suite.h"

static void write_buffer(FILE *file, const UBYTE *data, size_t len)
{
	rewind(file);
	ck_assert_uint_eq(fwrite(data, 1, len, file), len);
	rewind(file);
}

static struct matroska_ctx make_ctx(FILE *file, struct matroska_sub_track *track, struct matroska_sub_track **tracks)
{
	struct matroska_ctx mkv_ctx;
	memset(&mkv_ctx, 0, sizeof(mkv_ctx));
	tracks[0] = track;
	tracks[1] = track;
	mkv_ctx.sub_tracks = tracks;
	mkv_ctx.sub_tracks_count = 2;
	mkv_ctx.file = file;
	return mkv_ctx;
}

START_TEST(test_block_header_past_declared_length_rejected)
{
	struct lib_ccx_ctx ctx;
	struct matroska_sub_track track;
	struct matroska_sub_track *tracks[2];
	struct matroska_ctx mkv_ctx;
	FILE *file = tmpfile();

	ck_assert_ptr_nonnull(file);
	memset(&ctx, 0, sizeof(ctx));
	ctx.inputsize = 64;
	memset(&track, 0, sizeof(track));
	track.track_number = 1;
	track.codec_id_string = "S_TEXT/UTF8";

	memset(tracks, 0, sizeof(tracks));
	mkv_ctx = make_ctx(file, &track, tracks);
	mkv_ctx.ctx = &ctx;

	// Block with declared payload length 3, but the track number, timestamp and
	// flags header alone needs 4 bytes. 0xAA is the byte at the declared end of
	// the Block, which belongs to the following element.
	const UBYTE data[] = {0x83, 0x81, 0x00, 0x00, 0xAA, 0xBB};
	write_buffer(file, data, sizeof(data));

	ck_assert_ptr_null(parse_segment_cluster_block_group_block(&mkv_ctx, 0));
	ck_assert_int_eq(ftell(file), 4);
	ck_assert_int_eq(fgetc(file), 0xAA);

	fclose(file);
}
END_TEST

START_TEST(test_valid_block_still_parsed)
{
	struct lib_ccx_ctx ctx;
	struct matroska_sub_track track;
	struct matroska_sub_track *tracks[2];
	struct matroska_ctx mkv_ctx;
	struct matroska_sub_sentence *sentence;
	FILE *file = tmpfile();

	ck_assert_ptr_nonnull(file);
	memset(&ctx, 0, sizeof(ctx));
	ctx.inputsize = 64;
	memset(&track, 0, sizeof(track));
	track.track_number = 1;
	track.codec_id_string = "S_TEXT/UTF8";

	memset(tracks, 0, sizeof(tracks));
	mkv_ctx = make_ctx(file, &track, tracks);
	mkv_ctx.ctx = &ctx;

	// Declared payload length 6: 4 header bytes plus the text "hi".
	const UBYTE data[] = {0x86, 0x81, 0x00, 0x00, 0x00, 'h', 'i'};
	write_buffer(file, data, sizeof(data));

	sentence = parse_segment_cluster_block_group_block(&mkv_ctx, 0);
	ck_assert_ptr_nonnull(sentence);
	ck_assert_uint_eq(sentence->text_size, 2);
	ck_assert_int_eq(memcmp(sentence->text, "hi", 2), 0);
	ck_assert_int_eq(ftell(file), 7);
	ck_assert_int_eq(track.sentence_count, 1);

	free(sentence->text);
	free(sentence);
	free(track.sentences);
	fclose(file);
}
END_TEST

START_TEST(test_block_additions_header_past_declared_length_rejected)
{
	struct lib_ccx_ctx ctx;
	struct matroska_sub_track track;
	struct matroska_sub_track *tracks[2];
	struct matroska_sub_sentence sentence;
	struct matroska_sub_sentence *sentences[1];
	struct matroska_ctx mkv_ctx;
	FILE *file = tmpfile();

	ck_assert_ptr_nonnull(file);
	memset(&ctx, 0, sizeof(ctx));
	ctx.inputsize = 64;
	memset(&track, 0, sizeof(track));
	track.track_number = 1;
	track.codec_id_string = "S_TEXT/UTF8";
	memset(&sentence, 0, sizeof(sentence));
	sentences[0] = &sentence;
	track.sentences = sentences;
	track.sentence_count = 1;

	memset(tracks, 0, sizeof(tracks));
	mkv_ctx = make_ctx(file, &track, tracks);
	mkv_ctx.ctx = &ctx;
	mkv_ctx.block_index = 1;

	// Declared payload length 3, but BlockAdditions always skips 4 header bytes.
	// 0xAA is the byte at the declared end of the element.
	const UBYTE data[] = {0x83, 0x00, 0x00, 0x00, 0xAA, 0xBB};
	write_buffer(file, data, sizeof(data));

	ck_assert_ptr_null(parse_segment_cluster_block_group_block_additions(&mkv_ctx, 0));
	ck_assert_int_eq(ftell(file), 4);
	ck_assert_ptr_null(sentence.blockaddition);
	ck_assert_int_eq(fgetc(file), 0xAA);

	fclose(file);
}
END_TEST

Suite * matroska_suite(void)
{
	Suite *s;
	TCase *tc_blocks;

	s = suite_create("matroska");
	tc_blocks = tcase_create("blocks");
	tcase_add_test(tc_blocks, test_block_header_past_declared_length_rejected);
	tcase_add_test(tc_blocks, test_valid_block_still_parsed);
	tcase_add_test(tc_blocks, test_block_additions_header_past_declared_length_rejected);
	suite_add_tcase(s, tc_blocks);
	return s;
}
