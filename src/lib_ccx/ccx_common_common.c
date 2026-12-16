#include "ccx_common_common.h"
#include "ccx_common_option.h"

int cc608_parity_table[256];

/* printf() for fd instead of FILE*, since dprintf is not portable */
int fdprintf(int fd, const char *fmt, ...)
{
	FILE *file;

	if ((file = fdopen(dup(fd), "w")) == NULL)
	{
		return -1;
	}

	va_list ap;

	va_start(ap, fmt);
	int ret = vfprintf(file, fmt, ap);
	fclose(file);
	va_end(ap);

	return ret;
}

/* Converts the given milli to separate hours,minutes,seconds and ms variables */
void millis_to_time(LLONG milli, unsigned *hours, unsigned *minutes,
		    unsigned *seconds, unsigned *ms)
{
	return ccxr_millis_to_time(milli, hours, minutes, seconds, ms);
}

/* Frees the given pointer */
void freep(void *arg)
{
	void **ptr = arg;
	if (ptr && *ptr)
	{
		free(*ptr);
		*ptr = NULL;
	}
}

int add_cc_sub_text(struct cc_subtitle *sub, char *str, LLONG start_time,
		    LLONG end_time, char *info, char *mode, enum ccx_encoding_type e_type)
{
	if (str == NULL || strlen(str) == 0)
		return 0;
	if (sub->nb_data)
	{
		for (; sub->next; sub = sub->next)
			;
		sub->next = malloc(sizeof(struct cc_subtitle));
		if (!sub->next)
			return -1;
		sub->next->prev = sub;
		sub = sub->next;
	}

	sub->type = CC_TEXT;
	sub->enc_type = e_type;
	sub->data = strdup(str);
	if (sub->data == NULL)
	{
		ccx_common_logging.fatal_ftn(EXIT_NOT_ENOUGH_MEMORY,
					     "In add_cc_sub_text: Not enough memory for subtitle data.\n");
	}
	sub->datatype = CC_DATATYPE_GENERIC;
	sub->nb_data = str ? strlen(str) : 0;
	sub->start_time = start_time;
	sub->end_time = end_time;
	if (info)
	{
		strncpy(sub->info, info, sizeof(sub->info) - 1);
		sub->info[sizeof(sub->info) - 1] = '\0';
	}
	if (mode)
	{
		strncpy(sub->mode, mode, sizeof(sub->mode) - 1);
		sub->mode[sizeof(sub->mode) - 1] = '\0';
	}
	sub->got_output = 1;
	sub->next = NULL;

	return 0;
}

// returns 1 if odd parity and 0 if even parity
// Same api interface as GNU extension __builtin_parity
int cc608_parity(unsigned int byte)
{
	unsigned int ones = 0;

	for (int i = 0; i < 7; i++)
	{
		if (byte & (1 << i))
			ones++;
	}

	return ones & 1; // same as `ones % 2` for positive integers
}

void cc608_build_parity_table(int *parity_table)
{
	unsigned int byte;
	int parity_v;
	for (byte = 0; byte <= 127; byte++)
	{
		parity_v = cc608_parity(byte);
		/* CC uses odd parity (i.e., # of 1's in byte is odd.) */
		parity_table[byte] = parity_v;
		parity_table[byte | 0x80] = !parity_v;
	}
}

void build_parity_table(void)
{
	cc608_build_parity_table(cc608_parity_table);
}

/* True when a subtitle that starts at start_time (ms, before --delay is
   applied) falls inside the --startat/--endat window. Both bounds are
   inclusive, so a cue that starts exactly at --endat is kept. */
int ccx_sub_time_in_extraction_window(LLONG start_time)
{
	if (ccx_options.extraction_start.set && start_time < ccx_options.extraction_start.time_in_ms)
		return 0;
	if (ccx_options.extraction_end.set && start_time > ccx_options.extraction_end.time_in_ms)
		return 0;
	return 1;
}
