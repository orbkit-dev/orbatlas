/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * The code identity_a.c and identity_b.c share (ATL-100.1, decision-31): each function a template,
 * so one image can hold a copy that differs from another in one reference alone. Never read off a
 * console; every name, string and constant is invented. Both files instantiate the templates with
 * the same text, so clang compiles each instance to the same instructions; only what an address
 * makes different (a branch's displacement, a rip-relative one) and what a reference names differ.
 *
 *   IDENTITY_MIX       a loop over a buffer, about thirty instructions, no reference outside it.
 *   IDENTITY_TWIN      another body with no reference: exported twice by identity_a.c (an
 *                      ambiguous class, two NID sets).
 *   IDENTITY_MEASURE   calls an import twice (strlen, or identity_len in the copy that differs).
 *   IDENTITY_COUNT     reads and writes a writable global (data, never the same across images).
 *   IDENTITY_GREET     passes a read-only string to an import (a string, compared by content).
 *   IDENTITY_HELPER    an internal function, never exported, `noinline`; IDENTITY_OUTER calls one
 *                      twice (the fixed point follows it).
 *   IDENTITY_VIA       calls an exported function twice (a reference to an export, by NID).
 *   IDENTITY_ZERO      returns 0: three bytes, under the floor.
 *
 * The floor's edges and the jump-only shapes are assembly, so their bytes are exact: see
 * IDENTITY_ASM below.
 */
#ifndef IDENTITY_SHARED_H
#define IDENTITY_SHARED_H

#include <stddef.h>
#include <stdint.h>

#define IDENTITY_NOINLINE __attribute__((noinline))
#define IDENTITY_HIDDEN __attribute__((visibility("hidden")))

/* What both images import from libkernel by NID of these names. */
extern size_t strlen(const char *s);
extern size_t identity_len(const char *s);
extern int identity_show(const char *text, int value);
/* Read through the GOT, so .got is not empty (sce.rs says why). */
extern int32_t gIdentityExternal;

#define IDENTITY_MIX(name)                                                                         \
	IDENTITY_NOINLINE uint32_t name(const uint8_t *p, uint32_t n)                               \
	{                                                                                          \
		uint32_t h = 0x811c9dc5u;                                                          \
		for (uint32_t i = 0; i < n; i++) {                                                 \
			h ^= p[i];                                                                 \
			h *= 0x01000193u;                                                          \
			h ^= h >> 13;                                                              \
			if (h & 0x40)                                                              \
				h += 0x9e3779b9u;                                                  \
		}                                                                                  \
		return h ^ (h >> 16);                                                              \
	}

#define IDENTITY_TWIN(name)                                                                        \
	IDENTITY_NOINLINE int64_t name(int64_t a, int64_t b)                                        \
	{                                                                                          \
		int64_t x = a * 0x12345 + b;                                                       \
		x ^= x >> 7;                                                                       \
		return x * 0x6b43a9b5 - (b >> 3);                                                  \
	}

#define IDENTITY_MEASURE(name, len)                                                                \
	IDENTITY_NOINLINE size_t name(const char *s)                                                \
	{                                                                                          \
		size_t a = len(s);                                                                 \
		return a * 3 + len(s + a / 2);                                                     \
	}

#define IDENTITY_COUNT(name, global)                                                               \
	IDENTITY_NOINLINE int name(int by)                                                          \
	{                                                                                          \
		global += by;                                                                      \
		return global * 2 + by;                                                            \
	}

#define IDENTITY_GREET(name, text)                                                                 \
	IDENTITY_NOINLINE int name(int v)                                                           \
	{                                                                                          \
		return identity_show(text, v * 5) + 3;                                             \
	}

#define IDENTITY_HELPER(name, k)                                                                   \
	IDENTITY_NOINLINE int name(int x)                                                           \
	{                                                                                          \
		return ((x * (k)) ^ (x >> 3)) + 0x2b;                                              \
	}

#define IDENTITY_OUTER(name, helper)                                                               \
	IDENTITY_NOINLINE int name(int x)                                                           \
	{                                                                                          \
		int a = helper(x);                                                                 \
		return a * 5 + helper(x + a);                                                      \
	}

#define IDENTITY_VIA(name, callee)                                                                 \
	IDENTITY_NOINLINE int name(int x)                                                           \
	{                                                                                          \
		int a = callee(x + 1);                                                             \
		return a * 3 + callee(x ^ a);                                                      \
	}

#define IDENTITY_ZERO(name)                                                                        \
	IDENTITY_NOINLINE int name(void)                                                            \
	{                                                                                          \
		return 0;                                                                          \
	}

/* Each function's own CFI, so .eh_frame bounds it as it bounds the compiled ones. */
#define IDENTITY_FN(name, body)                                                                    \
	".globl " name "\n.type " name ", @function\n" name ":\n"                                  \
	"	.cfi_startproc\n" body "	.cfi_endproc\n.size " name ", .-" name "\n"

/* The floor's edges, the same in both images:
 *   identity_floor16  imul, imul, lea, ret: 16 bytes, 4 instructions: at the floor, listed.
 *   identity_floor15  imul, imul, add, ret: 15 bytes, 4 instructions: one byte short.
 *   identity_floor3   movabs, imul, ret: 18 bytes, 3 instructions: one instruction short. */
#define IDENTITY_FLOOR_ASM                                                                         \
	IDENTITY_FN("identity_floor16", "	imul $0x1234567, %edi, %eax\n"                             \
					"	imul $0x7654321, %esi, %ecx\n"                     \
					"	lea (%rax,%rcx), %eax\n"                           \
					"	ret\n")                                            \
	IDENTITY_FN("identity_floor15", "	imul $0x1234567, %edi, %eax\n"                             \
					"	imul $0x7654321, %esi, %ecx\n"                     \
					"	add %ecx, %eax\n"                                  \
					"	ret\n")                                            \
	IDENTITY_FN("identity_floor3", "	movabs $0x123456789abcdef, %rax\n"                         \
				       "	imul $0x1234567, %rdi, %rax\n"                      \
				       "	ret\n")

#endif
