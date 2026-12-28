/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module whose functions end in jumps to its imports (atl-107.80). Built by atlas-testkit's
 * sce::build_tail; never read off a console. With TAIL_LARGE it holds 128 KiB more data, so that its
 * imports are far from its code; nothing else changes.
 *
 *   sceTailKnown      a jump to the import sceTailImported, with its second argument set.
 *   sceTailUnknown    the same to sceTailNameless, which the tests give no name.
 *   sceTailOnly       nothing but a jump to it.
 *   sceTailOrdinary   sceTailKnown with a call and a return (a control: an ordinary call).
 *   sceTailMaybe      a conditional jump to the import, else a return of a number of its own.
 *   sceTailTwice      a jump to the import on each of two paths, with an argument of its own.
 *   sceTailSlot       a jump through a word the loader fills with the import, with no stub between.
 *   sceTailBare       the same of an import with no stub at all.
 *   sceTailVariable   a jump through a variable of the module that holds the import at first.
 *   sceTailStops      a jump to an import the tests say does not return.
 *   sceTailOwn        a jump into sceTailOther, another function of the module.
 *   sceTailCaller     calls tail_inside, which the module does not export and which ends in a jump to
 *                     the import.
 */
#include <stdint.h>

struct TailModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct TailModuleParam tail_module_param = {
	sizeof tail_module_param, 0x3c13f4bf, 1, 0x01000051,
};

/* Read through the GOT, so that it is not empty (sce.rs says why). */
extern int64_t gTailOther;
int64_t sceTailDatum(void)
{
	return gTailOther;
}

extern int64_t sceTailImported(int64_t a);
__attribute__((used)) static int64_t (*volatile tail_variable)(int64_t a) = sceTailImported;

#ifdef TAIL_LARGE
__attribute__((used)) static char tail_large[0x20000];
#endif

#define BEGIN(name) ".p2align 4, 0xcc\n.type " name ", @function\n" name ":\n.cfi_startproc\n"
#define EXPORT(name) ".globl " name "\n" BEGIN(name)
#define END(name) ".cfi_endproc\n.size " name ", . - " name "\n"

__asm__(".text\n"
	/* The least a module of three segments takes leaves its first 8 KiB more than 64 KiB from its
	 * imports: the functions come after them. */
	".fill 0x2800, 1, 0xcc\n"
	EXPORT("sceTailKnown")
	" movl $0x7001001, %esi\n jmp sceTailImported@PLT\n"
	END("sceTailKnown")

	EXPORT("sceTailUnknown")
	" movl $0x7001002, %esi\n jmp sceTailNameless@PLT\n"
	END("sceTailUnknown")

	EXPORT("sceTailOnly")
	" jmp sceTailNameless@PLT\n"
	END("sceTailOnly")

	EXPORT("sceTailOrdinary")
	" pushq %rax\n movl $0x7001001, %esi\n callq sceTailImported@PLT\n popq %rcx\n retq\n"
	END("sceTailOrdinary")

	EXPORT("sceTailMaybe")
	" movl $0x7001003, %esi\n testl %edi, %edi\n je sceTailImported@PLT\n movl $0x70010FF, %eax\n retq\n"
	END("sceTailMaybe")

	EXPORT("sceTailTwice")
	" testl %edi, %edi\n je 1f\n movl $0x7001004, %esi\n jmp sceTailImported@PLT\n"
	"1: movl $0x7001005, %esi\n jmp sceTailImported@PLT\n"
	END("sceTailTwice")

	EXPORT("sceTailSlot")
	" movl $0x7001006, %esi\n jmpq *sceTailImported@GOTPCREL(%rip)\n"
	END("sceTailSlot")

	EXPORT("sceTailBare")
	" movl $0x700100A, %esi\n jmpq *sceTailStubless@GOTPCREL(%rip)\n"
	END("sceTailBare")

	EXPORT("sceTailVariable")
	" jmpq *tail_variable(%rip)\n"
	END("sceTailVariable")

	EXPORT("sceTailStops")
	" movl $0x7001007, %edi\n jmp sceTailNever@PLT\n"
	END("sceTailStops")

	EXPORT("sceTailOther")
	" leal 0x7001008(%rdi), %eax\n retq\n"
	END("sceTailOther")

	EXPORT("sceTailOwn")
	" addl %edi, %edi\n jmp sceTailOther\n"
	END("sceTailOwn")

	BEGIN("tail_inside")
	" addl $1, %edi\n movl $0x7001009, %esi\n jmp sceTailImported@PLT\n"
	END("tail_inside")

	EXPORT("sceTailCaller")
	" pushq %rax\n callq tail_inside\n addl $1, %eax\n popq %rcx\n retq\n"
	END("sceTailCaller")
);
