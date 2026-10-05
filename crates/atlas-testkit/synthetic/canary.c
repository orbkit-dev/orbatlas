/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module the compiler puts a stack protector in (ATL-24). Built by atlas-testkit's
 * sce::build_canary with -fstack-protector-strong, and with -mllvm -trap-unreachable, so a call
 * that does not return is followed by ud2 as in a console's module; never read off a console. Its
 * imports come from libkernel by NID: clock_gettime, the guard __stack_chk_guard and
 * __stack_chk_fail, and gCanaryOther, a word that is no guard.
 *
 *   sceCanaryTime           a local whose address escapes: the compiler's canary, its compare
 *                           before the return, __stack_chk_fail and ud2.
 *   sceCanaryPlain          no array, no address taken: no canary (the control).
 *   sceCanaryExact          the compiler's canary of sceCanaryTime written out, so the two
 *                           near misses below differ from it in one thing each.
 *   sceCanaryOtherGlobal    as sceCanaryExact, reading and comparing gCanaryOther (a control).
 *   sceCanaryUnchecked      as sceCanaryExact, with a second return that compares nothing (a
 *                           control).
 *   sceCanaryScheduled      as sceCanaryExact, an instruction of its own scheduled between the
 *                           guard's read and the compare: still the pattern, that instruction no
 *                           part of it.
 */
#include <stdint.h>

struct CanaryModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct CanaryModuleParam canary_module_param = {
	sizeof canary_module_param, 0x3c13f4bf, 1, 0x01000051,
};

struct CanaryTime {
	int64_t sec;
	int64_t nsec;
};
extern int clock_gettime(int clock, struct CanaryTime *t);
/* Read through the GOT, so .got is not empty (sce.rs says why). */
extern int64_t gCanaryOther;

int64_t sceCanaryTime(void)
{
	struct CanaryTime t;
	clock_gettime(15, &t);
	return t.nsec / 1000 + t.sec * 1000000;
}

int64_t sceCanaryPlain(int64_t a)
{
	return a * 3 + gCanaryOther;
}

/* The entry of sceCanaryTime as the compiler writes it: the guard's address through its GOT slot,
 * the guard stored at rbp-0x10. */
#define CANARY_ENTRY(guard)                                                                  \
	"pushq %rbp\n"                                                                       \
	"movq %rsp, %rbp\n"                                                                  \
	"pushq %rbx\n"                                                                       \
	"subq $0x18, %rsp\n"                                                                 \
	"movq " guard "@GOTPCREL(%rip), %rbx\n"                                              \
	"movq (%rbx), %rax\n"                                                                \
	"movq %rax, -0x10(%rbp)\n"
/* Its compare before the return, and the return. */
#define CANARY_RETURN                                                                        \
	"movq (%rbx), %rcx\n"                                                                \
	"cmpq -0x10(%rbp), %rcx\n"                                                           \
	"jne 1f\n"                                                                           \
	"addq $0x18, %rsp\n"                                                                 \
	"popq %rbx\n"                                                                        \
	"popq %rbp\n"                                                                        \
	"retq\n"
/* Its failing call. */
#define CANARY_FAIL                                                                          \
	"1:\n"                                                                               \
	"callq __stack_chk_fail@PLT\n"                                                       \
	"ud2\n"
#define CANARY_CALL                                                                          \
	"leaq -0x20(%rbp), %rsi\n"                                                           \
	"movl $0xf, %edi\n"                                                                  \
	"callq clock_gettime@PLT\n"                                                          \
	"movq -0x18(%rbp), %rax\n"

__attribute__((naked)) int64_t sceCanaryExact(void)
{
	__asm__(CANARY_ENTRY("__stack_chk_guard") CANARY_CALL CANARY_RETURN CANARY_FAIL);
}

__attribute__((naked)) int64_t sceCanaryOtherGlobal(void)
{
	__asm__(CANARY_ENTRY("gCanaryOther") CANARY_CALL CANARY_RETURN CANARY_FAIL);
}

__attribute__((naked)) int64_t sceCanaryScheduled(void)
{
	__asm__(CANARY_ENTRY("__stack_chk_guard")
		"leaq -0x20(%rbp), %rsi\n"
		"movl $0xf, %edi\n"
		"callq clock_gettime@PLT\n"
		"movq (%rbx), %rcx\n"
		"movq -0x18(%rbp), %rax\n"
		"cmpq -0x10(%rbp), %rcx\n"
		"jne 1f\n"
		"addq $0x18, %rsp\n"
		"popq %rbx\n"
		"popq %rbp\n"
		"retq\n" CANARY_FAIL);
}

__attribute__((naked)) int64_t sceCanaryUnchecked(int32_t now)
{
	__asm__(CANARY_ENTRY("__stack_chk_guard")
		"testl %edi, %edi\n"
		"jne 2f\n"
		"xorl %eax, %eax\n"
		"addq $0x18, %rsp\n"
		"popq %rbx\n"
		"popq %rbp\n"
		"retq\n"
		"2:\n" CANARY_CALL CANARY_RETURN CANARY_FAIL);
}

void _init(void) {}
void _fini(void) {}
