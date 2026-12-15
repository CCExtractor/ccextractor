#include <check.h>
#include "../src/lib_ccx/lib_ccx.h"
#include "../src/lib_ccx/ccx_encoders_mcc.h"
#include "ccx_encoders_mcc_suite.h"

static void check_rollover(unsigned rate, int dropframe, unsigned minute, unsigned expected_frame)
{
#ifdef _WIN32
	FILE *file = fopen("NUL", "wb");
#else
	FILE *file = fopen("/dev/null", "wb");
#endif
	ck_assert_ptr_ne(file, NULL);

	// Start on the last frame before the requested minute.
	struct ccx_common_timing_ctx timing = {.fts_now = minute * 60000 - 1};
	struct ccx_s_write out = {.fh = fileno(file)};
	struct encoder_ctx enc = {.out = &out, .timing = &timing, .force_dropframe = dropframe};
	struct lib_cc_decode dec = {.current_frame_rate = rate};
	unsigned char data[] = {0x04, 0x80, 0x80};

	mcc_encode_cc_data(&enc, &dec, data, 1);
	fclose(file);

	ck_assert_int_eq(enc.next_caption_time.hour, minute / 60);
	ck_assert_int_eq(enc.next_caption_time.minute, minute % 60);
	ck_assert_int_eq(enc.next_caption_time.second, 0);
	ck_assert_int_eq(enc.next_caption_time.frame, expected_frame);
}

START_TEST(test_mcc_minute_rollover)
{
	check_rollover(CDP_FRAME_RATE_29_97, CCX_TRUE, 1, 2);
	check_rollover(CDP_FRAME_RATE_59_94, CCX_TRUE, 1, 4);
	check_rollover(CDP_FRAME_RATE_29_97, CCX_TRUE, 10, 0);
	check_rollover(CDP_FRAME_RATE_59_94, CCX_TRUE, 10, 0);
	check_rollover(CDP_FRAME_RATE_29_97, CCX_TRUE, 11, 2);
	check_rollover(CDP_FRAME_RATE_59_94, CCX_TRUE, 60, 0);
	check_rollover(CDP_FRAME_RATE_29_97, CCX_FALSE, 1, 0);
	check_rollover(CDP_FRAME_RATE_59_94, CCX_FALSE, 1, 0);
	check_rollover(CDP_FRAME_RATE_25, CCX_TRUE, 1, 0);
}
END_TEST

Suite *ccx_encoders_mcc_suite(void)
{
	Suite *suite = suite_create("MCC");
	TCase *timing = tcase_create("Timing");
	tcase_add_test(timing, test_mcc_minute_rollover);
	suite_add_tcase(suite, timing);
	return suite;
}
