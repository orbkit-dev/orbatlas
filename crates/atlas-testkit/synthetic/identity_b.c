/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * The second of two images sharing code (ATL-100.1, decision-31): identity_a.c's exports copied
 * in, unexported, after a padding function that moves every address, and beside each copy one that
 * differs from it in one reference. Built by atlas-testkit's sce::build_identity as
 * libSceIdentityB, its imports from libkernel by NID; never read off a console, every value
 * invented.
 *
 *   identity_padding    (exported) first in the text, so nothing lies where identity_a.c has it.
 *   identity_mix, identity_measure, identity_greet, identity_outer (with identity_helper),
 *   identity_via, identity_zero, the floor's edges
 *                       copies of identity_a.c's, every reference naming the same thing.
 *   identity_twin       one copy of the body identity_a.c exports under two names.
 *   identity_count      the copy on this image's own global: data, never the same across images.
 *   identity_measure_other  calls identity_len where the copy calls strlen: another import.
 *   identity_greet_other    passes "identity says other": another string.
 *   identity_outer_other    calls identity_helper_other, an internal function of other code.
 *   identity_via_other      calls identity_callee_other, another export.
 *   identity_callee, identity_callee_other  (exported) identity_a.c's identity_callee, and
 *                       another body.
 */
#include "identity_shared.h"

struct IdentityModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct IdentityModuleParam identity_module_param = {
	sizeof identity_module_param, 0x3c13f4bf, 1, 0x01000051,
};

IDENTITY_HIDDEN int identity_counter = 2;

int identity_padding(int a, int b, int c)
{
	int x = a * 3 + b * 5 + c * 7 + gIdentityExternal;
	for (int i = 0; i < b; i++)
		x = (x << 1) ^ (x >> 3) ^ i;
	return x;
}

IDENTITY_MIX(identity_mix)
IDENTITY_TWIN(identity_twin)
IDENTITY_MEASURE(identity_measure, strlen)
IDENTITY_MEASURE(identity_measure_other, identity_len)
IDENTITY_COUNT(identity_count, identity_counter)
IDENTITY_GREET(identity_greet, "identity says hello")
IDENTITY_GREET(identity_greet_other, "identity says other")
IDENTITY_HELPER(identity_helper, 7)
IDENTITY_OUTER(identity_outer, identity_helper)
IDENTITY_HELPER(identity_helper_other, 9)
IDENTITY_OUTER(identity_outer_other, identity_helper_other)
IDENTITY_HELPER(identity_callee, 11)
IDENTITY_VIA(identity_via, identity_callee)
IDENTITY_HELPER(identity_callee_other, 13)
IDENTITY_VIA(identity_via_other, identity_callee_other)
IDENTITY_ZERO(identity_zero)

__asm__(".text\n" IDENTITY_FLOOR_ASM);

void _init(void) {}
void _fini(void) {}
