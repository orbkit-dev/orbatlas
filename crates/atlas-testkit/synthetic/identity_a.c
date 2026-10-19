/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * The first of two images sharing code (ATL-100.1, decision-31): identity_shared.h's templates
 * instantiated as exports, the known functions identity_b.c copies. Built by atlas-testkit's
 * sce::build_identity as libSceIdentityA, its imports from libkernel by NID; never read off a
 * console, every value invented.
 *
 *   identity_mix, identity_measure, identity_count, identity_greet, identity_outer, identity_via,
 *   identity_callee, identity_zero    each an export of its template.
 *   identity_twin_one, identity_twin_two
 *                       one body exported under two names: an ambiguous class.
 *   identity_count_alias (not exported) identity_count's body on the same global: an internal
 *                       alias, the same code target for target.
 *   identity_helper     (not exported) identity_outer's helper.
 *   identity_floor16, identity_floor15, identity_floor3
 *                       the floor's edges (identity_shared.h).
 *   identity_jumps_internal  jmp identity_helper: only a jump, to a function nothing exports.
 *   identity_jumps_export    jmp identity_mix: only a jump, to an export.
 *   identity_jumps_plt       jmp identity_show@PLT: only a jump, to an import's PLT entry.
 *   identity_jumps_slot      jmp *identity_show@GOTPCREL(%rip): only a jump, through an import's
 *                            GOT slot (decision-29).
 *   identity_jumps_register  jmp *%rdi: one instruction, an indirect jump: not only a jump (control).
 *   identity_calls           call identity_helper; ret: a call, not a jump (control).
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

IDENTITY_HIDDEN int identity_counter = 1;

int identity_external(void)
{
	return gIdentityExternal + 1;
}

IDENTITY_MIX(identity_mix)
IDENTITY_TWIN(identity_twin_one)
IDENTITY_TWIN(identity_twin_two)
IDENTITY_MEASURE(identity_measure, strlen)
IDENTITY_COUNT(identity_count, identity_counter)
IDENTITY_COUNT(identity_count_alias, identity_counter)
IDENTITY_GREET(identity_greet, "identity says hello")
IDENTITY_HELPER(identity_helper, 7)
IDENTITY_OUTER(identity_outer, identity_helper)
IDENTITY_HELPER(identity_callee, 11)
IDENTITY_VIA(identity_via, identity_callee)
IDENTITY_ZERO(identity_zero)

__asm__(".text\n"
	IDENTITY_FLOOR_ASM
	IDENTITY_FN("identity_jumps_internal", "	jmp identity_helper\n")
	IDENTITY_FN("identity_jumps_export", "	jmp identity_mix\n")
	IDENTITY_FN("identity_jumps_plt", "	jmp identity_show@PLT\n")
	IDENTITY_FN("identity_jumps_slot", "	jmp *identity_show@GOTPCREL(%rip)\n")
	IDENTITY_FN("identity_jumps_register", "	jmp *%rdi\n")
	IDENTITY_FN("identity_calls", "	call identity_helper\n"
				      "	ret\n"));

void _init(void) {}
void _fini(void) {}
