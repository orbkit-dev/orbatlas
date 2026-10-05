/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module whose calls pass constants a reader reads by the parameter they go to (ATL-27). Built
 * by atlas-testkit's sce::build_readings, never read off a console; its imports come from
 * libkernel by NID, as libkernel's fn_16ff0 calls its strchr and open, so nothing declares them.
 *
 *   sceReadingsDots   counts the dots of a name with strchr(p, '.'): a character.
 *   sceReadingsFlags  sceReadingsOpen(path, 2) and (path, 0x1202), whose flags a set may name,
 *                     and sceReadingsOther(path, 0x2e), whose parameter nothing reads (a control).
 *   sceReadingsMode   sceReadingsSetMode(path, 2) and (path, 7), an enum's value and one no
 *                     name covers (a control).
 */
#include <stdint.h>

struct ReadingsModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct ReadingsModuleParam readings_module_param = {
	sizeof readings_module_param, 0x3c13f4bf, 1, 0x01000051,
};

extern char *strchr(const char *p, int ch);
extern int sceReadingsOpen(const char *path, int flags);
extern int sceReadingsOther(const char *path, int value);
extern int sceReadingsSetMode(const char *path, int mode);
/* Read through the GOT, so .got is not empty (sce.rs says why). */
extern int32_t gReadingsExternal;

int sceReadingsDots(const char *name)
{
	int n = 0;
	for (const char *p = strchr(name, '.'); p != 0; p = strchr(p + 1, '.'))
		n++;
	return n + gReadingsExternal;
}

int sceReadingsFlags(const char *path)
{
	int a = sceReadingsOpen(path, 2);
	int b = sceReadingsOpen(path, 0x1202);
	return a + b + sceReadingsOther(path, 0x2e) + gReadingsExternal;
}

int sceReadingsMode(const char *path)
{
	return sceReadingsSetMode(path, 2) + sceReadingsSetMode(path, 7) + gReadingsExternal;
}

void _init(void) {}
void _fini(void) {}
