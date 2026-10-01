/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module that imports memcpy by NID, as a console module imports libc's from libSceLibcInternal
 * (ps4-abi ABI-162, ABI-163). Built by tests/support/sce_module.rs::build_libc_caller, never read off a
 * console; the library it imports from is the test's choice, so the same import from another
 * library is the control.
 *
 *   sceLibcCallerCopy  passes its three arguments to memcpy unmoved.
 *   sceLibcCallerSwap  passes its second argument as memcpy's first, moved to another register.
 *   sceLibcCallerNarrow, sceLibcCallerExtra  the controls below.
 */
#include <stddef.h>
#include <stdint.h>

struct LibcCallerModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct LibcCallerModuleParam libc_caller_module_param = {
	sizeof libc_caller_module_param, 0x3c13f4bf, 1, 0x01000051,
};

extern void *memcpy(void *dst, const void *src, size_t len);
/* Read through the GOT, so .got is not empty (tests/support/sce_module.rs says why). */
extern int32_t gLibcExternal;

void *sceLibcCallerCopy(void *dst, const void *src, size_t len)
{
	if (!dst || !src || !len) /* each argument read, so each is one below the floor */
		return 0;
	void *r = memcpy(dst, src, len);
	return (char *)r + gLibcExternal; /* not a tail call */
}

void *sceLibcCallerSwap(const void *src, void *dst, size_t len)
{
	if (!dst || !src || !len)
		return 0;
	void *r = memcpy(dst, src, len);
	return (char *)r + gLibcExternal;
}

/* ps4-abi ABI-163's controls: len arrives narrowed to its low 32 bits, and a fourth argument reaches a
 * position memcpy's page does not have. */
void *sceLibcCallerNarrow(void *dst, const void *src, uint64_t len)
{
	if (!dst || !src || !len)
		return 0;
	void *r = memcpy(dst, src, (uint32_t)len);
	return (char *)r + gLibcExternal;
}

void *sceLibcCallerExtra(void *dst, const void *src, size_t len, long extra)
{
	if (!dst || !src || !len || !extra)
		return 0;
	void *r = ((void *(*)(void *, const void *, size_t, long))memcpy)(dst, src, len, extra);
	return (char *)r + gLibcExternal;
}

/* ps4-abi ABI-163: libc functions linked into the module itself, called inside it: memmove, and ioctl with
 * a command that encodes 68 bytes the kernel writes, and one (_IO) that encodes none: the control. */
__attribute__((noinline)) void *memmove(void *dst, const void *src, size_t len)
{
	char *d = dst;
	const char *s = src;
	while (len--)
		*d++ = *s++;
	return dst;
}

void *sceLibcCallerMove(void *dst, const void *src, size_t len)
{
	if (!dst || !src || !len)
		return 0;
	void *r = memmove(dst, src, len);
	return (char *)r + gLibcExternal;
}

__attribute__((noinline)) int ioctl(int fd, unsigned long request, ...)
{
	return fd + (int)request;
}

int sceLibcCallerIoctl(int fd, void *buf)
{
	if (!buf)
		return 0;
	return ioctl(fd, 0x40445302, buf) + gLibcExternal;
}

int sceLibcCallerIoctlVoid(int fd, void *buf)
{
	if (!buf)
		return 0;
	return ioctl(fd, 0x2000740d, buf) + gLibcExternal;
}

void _init(void) {}
void _fini(void) {}
