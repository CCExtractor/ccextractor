#ifndef CCX_ENCODERS_SPLITBYSENTENCE_H
#define CCX_ENCODERS_SPLITBYSENTENCE_H

#include "ccx_common_platform.h"

typedef struct sbs_context sbs_context_t;
struct cc_subtitle;

void sbs_reset_context(void);
sbs_context_t *sbs_init_context(void);
struct cc_subtitle *sbs_append_string(unsigned char *str, LLONG time_from, LLONG time_trim,
				      sbs_context_t *context);

#endif
