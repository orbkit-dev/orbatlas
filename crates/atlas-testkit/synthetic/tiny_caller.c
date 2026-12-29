/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module that imports tiny.c's exports from libSceTiny by NID, as a console module imports
 * Sony's: the caller abi-core/tests/xrefs.rs finds cross-references in (ps4-abi ABI-65). Built by
 * tests/support/sce_module.rs::build_caller, never read off a console.
 *
 *   sceTinyCallerOne  calls sceTinyTakesPath once.
 *   sceTinyCallerTwo  calls sceTinyPassesSecond, then sceTinyTakesPath, then tinyCallerCounter,
 *                     a function of the module it does not export (ATL-84: a call followed in
 *                     the image's own code, as a title's eboot.bin calls its own functions).
 *   sceTinyCallerGated  calls sceTinySdkGate, gated on the caller's SDK (ps4-abi ABI-121), and
 *                       sceTinySdkSame, whose arms differ in nothing measured.
 *   sceTinyCallerNone  calls sceTinyStateGet twice with no argument: at the second, every
 *                     argument register still holds what the first call clobbered, so it is
 *                     measured with exactly 0 arguments (ATL-76).
 *   sceTinyCallerRetries  calls fnFlagsGate again while it returns -22 (ATL-86): a caller
 *                     comparing the result with a constant.
 *
 * So sceTinyTakesPath has two sites here, sceTinyPassesSecond one, and fnNoArgs none: the control,
 * an export nothing in either module calls.
 */
#include <stdint.h>

struct TinyModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct TinyModuleParam caller_module_param = {
	sizeof caller_module_param, 0x3c13f4bf, 1, 0x01000051,
};

extern int32_t sceTinyTakesPath(const char *path);
extern int32_t sceTinyPassesSecond(int32_t a, const char *p);
/* Read through the GOT, so .got is not empty (tests/support/sce_module.rs says why). */
extern int32_t gTinyExternal;
int32_t gCallerCounter = 5;

int32_t sceTinyCallerOne(const char *p)
{
	return sceTinyTakesPath(p) + gTinyExternal;
}

/* Not exported, and not inlined: a function start of the module's own that .eh_frame lists. */
__attribute__((noinline)) int32_t tinyCallerCounter(void)
{
	return gCallerCounter;
}

int32_t sceTinyCallerTwo(int32_t a, const char *p)
{
	int32_t r = sceTinyPassesSecond(a, p);
	return r + sceTinyTakesPath(p) + tinyCallerCounter();
}

/* ps4-abi ABI-121: a call to sceTinySdkGate, which branches on the calling process's SDK, and one to
 * sceTinySdkSame, whose gate's arms differ in nothing measured (decision-23). */
extern int32_t sceTinySdkGate(int32_t a, int32_t *p);
extern int32_t sceTinySdkSame(void);

int32_t sceTinyCallerGated(int32_t *p)
{
	return sceTinySdkGate(1, p) + sceTinySdkSame() + gCallerCounter; /* not a tail call */
}

/* ATL-76: a call passing nothing after a call, so sceTinyStateGet is measured with exactly 0
 * arguments: a first call proves no ceiling (decision-7). */
extern int32_t sceTinyStateGet(void);

int32_t sceTinyCallerNone(void)
{
	int32_t first = sceTinyStateGet();
	return first + sceTinyStateGet() + gCallerCounter; /* not a tail call */
}

/* ATL-86: a caller that asks again while fnFlagsGate's result is -22, each time with the flags
 * shifted: the constant it compares the result with, and the jump that reads the compare. */
extern int32_t fnFlagsGate(uint32_t flags, int32_t *out, int32_t value);

int32_t sceTinyCallerRetries(uint32_t flags, int32_t *out)
{
	while (fnFlagsGate(flags, out, 1) == -22)
		flags >>= 1;
	return *out + gCallerCounter;
}

void _init(void) {}
void _fini(void) {}

#ifdef TINY_SIGNATURE_THUNKS
extern int32_t sceTinyThunk(int32_t *out);
extern int32_t sceTinyThunkTwo(int32_t *out);
extern int32_t sceTinyThunkTrailing(int32_t *out);
extern int32_t sceTinyThunkAlias(int32_t *out);

int32_t sceTinyThunkCaller(int32_t *out)
{
	int32_t result = sceTinyThunk(out);
	return result < 0 ? result : out[0] + out[1];
}

int32_t sceTinyThunkTwoCaller(int32_t *out)
{
	int32_t result = sceTinyThunkTwo(out);
	return result < 0 ? result : out[0] + out[1];
}

int32_t sceTinyThunkTrailingCaller(int32_t *out)
{
	return sceTinyThunkTrailing(out) + out[0];
}

int32_t sceTinyThunkAliasCaller(int32_t *out)
{
	return sceTinyThunkAlias(out) + out[0];
}

/* ATL-107.66: its only way to the thunk is a conditional jump to the import's PLT entry. */
__asm__(".pushsection .text\n"
        ".globl sceTinyThunkConditionalCaller\n"
        ".type sceTinyThunkConditionalCaller, @function\n"
        "sceTinyThunkConditionalCaller:\n.cfi_startproc\n"
        "testq %rdi, %rdi\n"
        "jne sceTinyThunk@PLT\n"
        "xorl %eax, %eax\n"
        "ret\n"
        ".cfi_endproc\n"
        ".size sceTinyThunkConditionalCaller, .-sceTinyThunkConditionalCaller\n"
        ".popsection\n");
#endif

#ifdef TINY_LEFTOVER
/* atl-107.87: at the call rsi still holds out, which sceTinyTakesPath does not take. */
int32_t sceTinyCallerKeeps(int32_t first, int32_t *out)
{
	out[0] = first;
	return sceTinyTakesPath((const char *)&gCallerCounter) + out[1];
}
#endif
