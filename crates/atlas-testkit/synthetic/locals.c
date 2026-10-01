/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module whose locals the decompiler reads apart (ps4-abi ABI-166). Built by
 * tests/support/sce_module.rs::build_locals, never read off a console; its imports come from
 * libSceLibcInternal by NID, memcpy with FreeBSD's page (ps4-abi ABI-162).
 *
 *   sceLocalsBuffer  one 64-byte buffer on the stack, filled through two pointers 32 bytes apart,
 *                    then read from +4: decomp keeps it as several locals.
 *   sceLocalsNull    passes a null pointer: (void *)0x0, or NULL with decomp's nullprinting.
 */
#include <stddef.h>
#include <stdint.h>

struct LocalsModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct LocalsModuleParam locals_module_param = {
	sizeof locals_module_param, 0x3c13f4bf, 1, 0x01000051,
};

extern int sceLocalsFill(void *a, void *b);
extern void *memcpy(void *dst, const void *src, size_t len);
/* Read through the GOT, so .got is not empty (tests/support/sce_module.rs says why). */
extern int32_t gLocalsExternal;

int sceLocalsBuffer(void *dst)
{
	uint8_t buf[64];
	if (sceLocalsFill(buf, buf + 32) != 0)
		return -1;
	memcpy(dst, buf + 4, 60);
	return gLocalsExternal;
}

int sceLocalsNull(void *dst)
{
	return memcpy(dst, NULL, 4) != 0 ? gLocalsExternal : 0;
}

void _init(void) {}
void _fini(void) {}
