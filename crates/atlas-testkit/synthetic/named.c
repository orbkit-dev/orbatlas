/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module whose constants a reader shows by their names (ATL-90). Built by atlas-testkit's
 * sce::build_named, never read off a console; every name and value is invented.
 *
 *   sceNamedGetStatus  returns 0, 1, 2 or 3 of a status a set may name (3 none of it names).
 *   sceNamedWait       compares what sceNamedGetStatus returns with 2.
 *   sceNamedFlags      returns 3, two flags OR'd, of a set of flags.
 *   sceNamedFail       returns an error code (0x80ff0001) or one no table names (0x80ff0099),
 *                      keeps a code in a local and passes one to an import (sceNamedReport).
 */
#include <stdint.h>

struct NamedModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct NamedModuleParam named_module_param = {
	sizeof named_module_param, 0x3c13f4bf, 1, 0x01000051,
};

extern int32_t sceNamedReport(int32_t code);
/* Read through the GOT, so .got is not empty (sce.rs says why). */
extern int32_t gNamedExternal;
volatile int32_t gNamedState;
volatile uint32_t gNamedLast;

__attribute__((noinline)) int32_t sceNamedGetStatus(void)
{
	if (gNamedState > 5)
		return 2;
	if (gNamedState == 3)
		return 1;
	if (gNamedState == 4)
		return 3;
	return 0;
}

int32_t sceNamedWait(void)
{
	int32_t n = 0;
	while (sceNamedGetStatus() != 2)
		n++;
	return n + gNamedExternal;
}

uint32_t sceNamedFlags(void)
{
	if (gNamedState > 5)
		return 3u;
	gNamedLast = 7;
	return 1u;
}

int32_t sceNamedFail(int32_t a)
{
	int32_t code;
	if (a == 0)
		return (int32_t)0x80ff0001u;
	if (a == 1)
		return (int32_t)0x80ff0099u;
	if (a == 2)
		code = (int32_t)0x80ff0002u;
	else
		code = sceNamedReport(a);
	gNamedLast = (uint32_t)code;
	return sceNamedReport((int32_t)0x80ff0001u) + code + gNamedExternal;
}

void _init(void) {}
void _fini(void) {}
