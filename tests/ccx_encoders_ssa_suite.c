#include <check.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include "../src/lib_ccx/lib_ccx.h"
#include "../src/lib_ccx/ccx_encoders_common.h"
#include "../src/lib_ccx/ccx_encoders_helpers.h"
#include "ccx_encoders_ssa_suite.h"

static struct encoder_ctx ssa_ctx;
static struct ccx_s_write ssa_out;
static unsigned char ssa_buf[4096];
static unsigned char ssa_subline[4096];
static char tmp_path[64];

static void setup_ssa(void)
{
	memset(&ssa_ctx, 0, sizeof(ssa_ctx));
	memset(&ssa_out, 0, sizeof(ssa_out));
	strcpy(tmp_path, "/tmp/ccx_ssa_test_XXXXXX");
	ssa_out.fh = mkstemp(tmp_path);
	ck_assert_int_ge(ssa_out.fh, 0);

	ssa_ctx.out = &ssa_out;
	ssa_ctx.buffer = ssa_buf;
	ssa_ctx.subline = ssa_subline;
}

static void teardown_ssa(void)
{
	if (ssa_out.fh >= 0)
	{
		close(ssa_out.fh);
		ssa_out.fh = -1;
	}
	unlink(tmp_path);
}

static void set_encoding(enum ccx_encoding_type enc)
{
	ssa_ctx.encoding = enc;
	if (enc == CCX_ENC_UNICODE)
	{
		ssa_ctx.encoded_crlf[0] = '\r';
		ssa_ctx.encoded_crlf[1] = 0;
		ssa_ctx.encoded_crlf[2] = '\n';
		ssa_ctx.encoded_crlf[3] = 0;
		ssa_ctx.encoded_crlf_length = 4;
	}
	else
	{
		ssa_ctx.encoded_crlf[0] = '\r';
		ssa_ctx.encoded_crlf[1] = '\n';
		ssa_ctx.encoded_crlf_length = 2;
	}
}

static size_t encode_utf16le(const char *s, unsigned char *out)
{
	size_t n = 0;
	for (; *s; s++)
	{
		out[n++] = (unsigned char)*s;
		out[n++] = 0x00;
	}
	return n;
}

static size_t read_output(unsigned char *out, size_t max_len)
{
	off_t pos = lseek(ssa_out.fh, 0, SEEK_SET);
	ck_assert_int_eq(pos, 0);
	ssize_t n = read(ssa_out.fh, out, max_len);
	ck_assert_int_ge(n, 0);
	return (size_t)n;
}

START_TEST(test_ssa_unicode_tag_expansion)
{
	unsigned char actual[4096];
	unsigned char expected[4096];

	set_encoding(CCX_ENC_UNICODE);
	write_stringz_as_ssa("<i><b><u>A", &ssa_ctx, 3050, 5070);

	size_t exp_len = encode_utf16le(
	    "Dialogue: 0,0:00:03.05,0:00:05.06,Default,,0000,0000,0000,,{\\i1}{\\b1}{\\u1}A\\N\r\n",
	    expected);
	size_t act_len = read_output(actual, sizeof(actual));

	ck_assert_uint_eq(act_len, exp_len);
	ck_assert_mem_eq(actual, expected, exp_len);
}
END_TEST

START_TEST(test_ssa_unicode_multiline_separator)
{
	unsigned char actual[4096];
	unsigned char expected[4096];
	const unsigned char sep_a_b[] = {0x41, 0x00, 0x5C, 0x00, 0x4E, 0x00, 0x42, 0x00};

	set_encoding(CCX_ENC_UNICODE);
	write_stringz_as_ssa("<i><b><u>A\\nB", &ssa_ctx, 0, 12070);

	size_t exp_len = encode_utf16le(
	    "Dialogue: 0,0:00:00.00,0:00:12.06,Default,,0000,0000,0000,,{\\i1}{\\b1}{\\u1}A\\NB\\N\r\n",
	    expected);
	size_t act_len = read_output(actual, sizeof(actual));

	ck_assert_uint_eq(act_len, exp_len);
	ck_assert_mem_eq(actual, expected, exp_len);

	int found = 0;
	for (size_t i = 0; i + sizeof(sep_a_b) <= act_len; i++)
	{
		if (memcmp(actual + i, sep_a_b, sizeof(sep_a_b)) == 0)
		{
			found = 1;
			break;
		}
	}
	ck_assert_int_eq(found, 1);
}
END_TEST

Suite *ccx_encoders_ssa_suite(void)
{
	Suite *s = suite_create("SSA Encoder");
	TCase *tc = tcase_create("write_stringz_as_ssa");

	tcase_add_checked_fixture(tc, setup_ssa, teardown_ssa);
	tcase_add_test(tc, test_ssa_unicode_tag_expansion);
	tcase_add_test(tc, test_ssa_unicode_multiline_separator);
	suite_add_tcase(s, tc);

	return s;
}
