/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module whose calls pass constants to libc's open and ioctl, imported by NID as a console module
 * imports them from libSceLibcInternal, and a function returning constants (ps4-abi ABI-165). Built by
 * tests/support/sce_module.rs::build_libc_calls, never read off a console.
 *
 *   sceLibcCallsOpen      open(path, 0): O_RDONLY where a set is bound to open's flags.
 *   sceLibcCallsOpenOr    open(path, 0x201): O_WRONLY | O_CREAT, OR'd.
 *   sceLibcCallsIoctl     ioctl(fd, 0x40445302, buf), then the same constant to another import,
 *                         which is no ioctl and is not decoded: the control.
 *   sceLibcCallsStatus    returns one of three constants.
 */
#include <stdint.h>

struct LibcCallsModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct LibcCallsModuleParam libc_calls_module_param = {
	sizeof libc_calls_module_param, 0x3c13f4bf, 1, 0x01000051,
};

extern int open(const char *path, int flags, ...);
extern int ioctl(int fd, unsigned long request, ...);
extern int sceLibcCallsElsewhere(int fd, unsigned long request, void *buf);
/* Read through the GOT, so .got is not empty (tests/support/sce_module.rs says why). */
extern int32_t gLibcExternal;

int sceLibcCallsOpen(const char *path)
{
	return open(path, 0) + gLibcExternal; /* not a tail call */
}

int sceLibcCallsOpenOr(const char *path)
{
	return open(path, 0x201) + gLibcExternal;
}

int sceLibcCallsIoctl(int fd, void *buf)
{
	int r = ioctl(fd, 0x40445302, buf);
	return r + sceLibcCallsElsewhere(fd, 0x40445302, buf) + gLibcExternal;
}

__attribute__((noinline)) int32_t sceLibcCallsStatus(int32_t x)
{
	if (x == 1)
		return -0x7e83ffea;
	if (x == 2)
		return 0x16;
	return 0;
}

void _init(void) {}
void _fini(void) {}
