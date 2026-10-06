/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module with one sysctl MIB cache (ATL-42), as libkernel's fn_16ff0 fills one: a pointer to its
 * name, the length of its MIB and the MIB itself, the name read, the length written, the MIB
 * passed by its address to an internal function whose second parameter is `int32_t *mibp`. Built
 * by atlas-testkit's sce::build_structures, never read off a console.
 *
 *   gStructuresCache  a cache whose name points at "vm.layout.total".
 *
 *   sceStructuresInit  fills it by structures_lookup, a function the image does not export.
 *   sceStructuresLength  reads its length.
 */
#include <stdint.h>

struct StructuresModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct StructuresModuleParam structures_module_param = {
	sizeof structures_module_param, 0x3c13f4bf, 1, 0x01000051,
};

/* Read through the GOT, so .got is not empty (sce.rs says why). */
extern int32_t gStructuresExternal;
/* Called through the PLT, so the image has one. */
extern int32_t sceStructuresLookup(const char *name, int32_t *mibp, int32_t count);

struct Cache {
	const char *name;
	int32_t len;
	int32_t mib[11];
};

__attribute__((visibility("hidden"))) struct Cache gStructuresCache = { "vm.layout.total", 0, { 0 } };

__attribute__((noinline, visibility("hidden"))) int32_t structures_lookup(const char *name, int32_t *mibp)
{
	return sceStructuresLookup(name, mibp, 11) + gStructuresExternal;
}

int sceStructuresInit(void)
{
	gStructuresCache.len = structures_lookup(gStructuresCache.name, gStructuresCache.mib);
	return gStructuresCache.len;
}

int sceStructuresLength(void)
{
	return gStructuresCache.len;
}

void _init(void) {}
void _fini(void) {}
