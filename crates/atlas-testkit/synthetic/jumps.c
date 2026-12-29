/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module whose functions jump through tables that lie one after another (atl-107.76). Built by
 * atlas-testkit's sce::build_jumps; never read off a console. Each case returns a number of its own,
 * so a C that shows another function's code shows its number: 0x7005E00 and up are sceJumpsNext's.
 * They are above every address of the module, so none reads as one.
 *
 *   sceJumpsByte      four cases by the compare of a byte widened before it into the index: decomp
 *                     does not match the two, and reads on into the next table.
 *   sceJumpsNext      the function whose table follows each of the others'.
 *   sceJumpsPlain     four cases by a compare decomp matches (a control: read right as it is).
 *   sceJumpsCold      sceJumpsByte with its last case in jumps_cold, code of its own extent that
 *                     jumps back into the middle of the function.
 *   sceJumpsNear      sceJumpsByte, its table followed by an offset to an address near the module
 *                     and not in it: read past its end, decomp refuses the function.
 *   sceJumpsOpen      no compare: nothing says where its table ends.
 *   sceJumpsTwo       no compare for the first of its two tables, which lie one after another.
 *   sceJumpsHidden    no compare, and the table's address made in two steps: no table is read.
 *   sceJumpsCalls     a tail call through a table of two functions, followed by a third's address.
 *   sceJumpsStep      three cases by a compare of the index before one is taken from it: decomp takes
 *                     zero for a case and reads the word before the table, sceJumpsNext's.
 *   sceJumpsFront     ends in a jump to sceJumpsBack, whose table decomp reads right and is followed
 *                     by a word that leads into sceJumpsFront.
 *   sceJumpsRecords   the same through the second word of each of two records.
 *   sceJumpsMask      four cases by a mask that leaves eight values, and no entry after them: read
 *                     right as it is. sceJumpsMasked: the same, sceJumpsNext's after them.
 *   sceJumpsBoth      three cases by a compare, of an index a mask leaves eight values of.
 *   sceJumpsLower     four by a mask, of an index a compare leaves 201 values of.
 *   sceJumpsShift     four by the shift of a byte.
 *   sceJumpsNearer    three by a compare of the low byte, inside one of the whole index.
 *   sceJumpsSpill     a compare of the index in memory; its second case is a part of its own that
 *                     returns. Read right as it is, as sceJumpsFirst, whose first case is one and
 *                     which has no compare.
 *   sceJumpsRare      sceJumpsByte with its last case in such a part; sceJumpsOpenRare: sceJumpsOpen
 *                     with its second in one.
 *   sceJumpsSigned    three cases, and a compare that does not bound the index: signed; in
 *   sceJumpsAnother   of another register; in sceJumpsBetween, whose register is written before the
 *   sceJumpsStale     branch; of one written after the index was copied from it; in sceJumpsHigh of
 *   sceJumpsPaths     its second byte; on one of two paths.
 *   sceJumpsDead      sceJumpsByte, its table followed by an entry to code of its own that nothing
 *                     else leads to, and a jump to code no function is listed for.
 *   sceJumpsLost      refused as sceJumpsNear, with no compare: nothing makes it read.
 *   sceJumpsMiddle    two tables: read on into the second, the first leads into the middle of
 *                     instructions, and into no other function.
 *   sceJumpsWords     the same of 64-bit entries, which lead to the other's cases.
 *   sceJumpsHoist     the table's address made before a loop, another's in its register
 *                     later, and a jump to a loaded address after that.
 *   sceJumpsSilent    its table is followed by an entry into the middle of a function that nothing
 *                     names, calls or points at.
 *   sceJumpsInside    its table is followed by an entry into the middle of an instruction of its own,
 *                     and a second jump through it is in code nothing leads to;
 *   sceJumpsChill     by one to jumps_cold, the cold part of another.
 *   sceJumpsPassed    by one to a function that nothing but another's branch leads to.
 *   sceJumpsPointed   by one to a function an instruction makes the address of.
 *   sceJumpsRuns      read right: a switch no table is read for, and a call at its end, after which
 *                     decomp reads on into the function that follows.
 *   sceJumpsFar       the same, and a jump to code no function is listed for, which no table leads to.
 *                     sceJumpsApart: so too, its table read.
 *   sceJumpsChosen    its index is zero where a compare that passes three entries too many fails: decomp
 *                     reads its flow and refuses the rest.
 *                     sceJumpsChosenTail: so too, its last entry its first.
 *   sceJumpsTail      its last entries lead where earlier ones do; sceJumpsNext's follow.
 *   sceJumpsKept      so too, ten words between that lead to padding and into the middle of an
 *                     instruction.
 *   sceJumpsWidth     its compare is of the low byte of an index of 32 bits.
 *   sceJumpsLong      its compare passes more entries than are read.
 *   sceJumpsCool      read right: a switch no table is read for, its last case in the extent that
 *                     follows, which nothing else leads to.
 *   sceJumpsGarbled   read on into the middle of an instruction of a function, whose bytes there
 *                     branch to one nothing leads to.
 *   sceJumpsBase      another address is added than its table's.
 *   sceJumpsWild      two switches, one read on into code no function is listed for, and one read
 *                     right that no table is read for.
 *   sceJumpsSingle    read right: a switch no table is read for, and a jump to one function through a
 *                     register. Before it, farther than a function is aligned, one with a call at its
 *                     end.
 *   sceJumpsBesides   two switches, one read on into sceJumpsNext's table, and one read right that no
 *                     table is read for.
 *   sceJumpsEither    one of two tables, by the path taken.
 *   sceJumpsSelf      a branch to itself, before an indexed jump.
 *   sceJumpsDatum     reads a datum as an integer, sceJumpsTyped, whose table follows, as a float.
 *   sceJumpsEarly     what its compare leaves for comes before its cases, and one of these jumps on to an
 *                     end no branch leads to: its branches alone end it before the first case.
 *   sceJumpsVast      so too, its first case longer than a listing.
 *   sceJumpsWithin    as sceJumpsEarly, its table behind its cases among its own instructions, and behind
 *                     the table the end one case jumps on to.
 *   sceJumpsWithout   so too with no compare: a word that is no entry follows the table.
 *   sceJumpsAfter     its table lies in the code behind the function's end.
 *   sceJumpsLoaded    a jump to an address loaded from memory, and no other.
 *   sceJumpsOther     a caller of sceJumpsByte and sceJumpsOpen; sceJumpsCaller of sceJumpsDead and
 *                     sceJumpsOpen.
 */
#include <stdint.h>

struct JumpsModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct JumpsModuleParam jumps_module_param = {
	sizeof jumps_module_param, 0x3c13f4bf, 1, 0x01000051,
};

/* Read through the GOT, and one called through the PLT, so neither is empty (sce.rs says why). */
extern int64_t gJumpsOther;
extern int64_t sceJumpsImported(int64_t a);
extern int64_t sceJumpsByte(int64_t a);
extern int64_t sceJumpsOpen(int64_t a);
int64_t sceJumpsOther(int64_t a)
{
	return sceJumpsImported(gJumpsOther) + sceJumpsByte(a) + sceJumpsOpen(a);
}

extern int64_t sceJumpsDead(int64_t a);
int64_t sceJumpsCaller(int64_t a)
{
	return sceJumpsImported(a) + sceJumpsDead(a) + sceJumpsOpen(a);
}

#define BEGIN(name) ".p2align 4, 0xcc\n.globl " name "\n.type " name ", @function\n" name ":\n.cfi_startproc\n"
#define END(name) ".cfi_endproc\n.size " name ", . - " name "\n"
#define CASE(label, value) label ":\n movl $" value ", %eax\n retq\n"
#define THROUGH(table) \
	" leaq " table "(%rip), %rcx\n movslq (%rcx,%rax,4), %rax\n addq %rcx, %rax\n jmpq *%rax\n"
/* The byte widened in its register, then compared, as a console's compiler writes them. */
#define BYTE(table, other) \
	" movl %edi, %eax\n shrl $16, %eax\n movzbl %al, %eax\n cmpb $3, %al\n ja " other "\n" THROUGH(table)
#define ENTRY(table, label) " .long " label " - " table "\n"

__asm__(".text\n"
	BEGIN("sceJumpsByte")
	BYTE("jumps_byte_table", ".Lbyte_other")
	CASE(".Lbyte0", "0x7000B00") CASE(".Lbyte1", "0x7000B01") CASE(".Lbyte2", "0x7000B02")
	CASE(".Lbyte3", "0x7000B03") CASE(".Lbyte_other", "0x7000BFF")
	END("sceJumpsByte")

	BEGIN("sceJumpsNext")
	" cmpl $3, %edi\n ja .Lnext_other\n movl %edi, %eax\n" THROUGH("jumps_next_table")
	CASE(".Lnext0", "0x7005E00") CASE(".Lnext1", "0x7005E01") CASE(".Lnext2", "0x7005E02")
	CASE(".Lnext3", "0x7005E03") CASE(".Lnext_other", "0x7005EFF")
	END("sceJumpsNext")

	BEGIN("sceJumpsPlain")
	" cmpl $3, %edi\n ja .Lplain_other\n movl %edi, %eax\n" THROUGH("jumps_plain_table")
	CASE(".Lplain0", "0x7000A00") CASE(".Lplain1", "0x7000A01") CASE(".Lplain2", "0x7000A02")
	CASE(".Lplain3", "0x7000A03") CASE(".Lplain_other", "0x7000AFF")
	END("sceJumpsPlain")

	BEGIN("sceJumpsCold")
	BYTE("jumps_cold_table", ".Lcold_other")
	CASE(".Lcold0", "0x7000C00") CASE(".Lcold1", "0x7000C01") CASE(".Lcold2", "0x7000C02")
	".Lcold_back:\n addl $0xC0, %eax\n retq\n" CASE(".Lcold_other", "0x7000CFF")
	END("sceJumpsCold")

	BEGIN("sceJumpsNear")
	BYTE("jumps_near_table", ".Lnear_other")
	CASE(".Lnear0", "0x7000900") CASE(".Lnear1", "0x7000901") CASE(".Lnear2", "0x7000902")
	CASE(".Lnear3", "0x7000903") CASE(".Lnear_other", "0x70009FF")
	END("sceJumpsNear")

	BEGIN("sceJumpsOpen")
	" movzbl %dil, %eax\n" THROUGH("jumps_open_table")
	CASE(".Lopen0", "0x7000D00") CASE(".Lopen1", "0x7000D01") CASE(".Lopen2", "0x7000D02")
	END("sceJumpsOpen")

	BEGIN("sceJumpsTwo")
	" testl %esi, %esi\n jne .Ltwo_second\n movzbl %dil, %eax\n" THROUGH("jumps_two_table")
	".Ltwo_second:\n cmpl $1, %edi\n ja .Ltwo3\n movl %edi, %eax\n" THROUGH("jumps_two_second")
	CASE(".Ltwo0", "0x7000800") CASE(".Ltwo1", "0x7000801") CASE(".Ltwo2", "0x7000802")
	CASE(".Ltwo3", "0x7000803")
	END("sceJumpsTwo")

	BEGIN("sceJumpsHidden")
	" movzbl %dil, %eax\n leaq jumps_hidden_table-8(%rip), %rcx\n addq $8, %rcx\n"
	" movslq (%rcx,%rax,4), %rax\n addq %rcx, %rax\n jmpq *%rax\n"
	CASE(".Lhidden0", "0x7000E00") CASE(".Lhidden1", "0x7000E01")
	END("sceJumpsHidden")

	BEGIN("sceJumpsCalls")
	" cmpb $1, %dil\n ja .Lcalls_other\n movzbl %dil, %eax\n"
	" leaq jumps_calls_table(%rip), %rcx\n jmpq *(%rcx,%rax,8)\n"
	CASE(".Lcalls_other", "0x7000FFF")
	END("sceJumpsCalls")

	BEGIN("sceJumpsStep")
	" cmpq $4, %rdi\n jae .Lstep_other\n leaq -1(%rdi), %rax\n" THROUGH("jumps_step_table")
	CASE(".Lstep1", "0x7000601") CASE(".Lstep2", "0x7000602") CASE(".Lstep3", "0x7000603")
	CASE(".Lstep_other", "0x70006FF")
	END("sceJumpsStep")

	BEGIN("sceJumpsFront")
	" testl %esi, %esi\n je sceJumpsBack\n"
	CASE(".Lfront", "0x7000700")
	END("sceJumpsFront")
	BEGIN("sceJumpsBack")
	" cmpl $1, %edi\n ja .Lback1\n movl %edi, %eax\n" THROUGH("jumps_back_table")
	CASE(".Lback0", "0x7000710") CASE(".Lback1", "0x7000711")
	END("sceJumpsBack")

	BEGIN("sceJumpsRecords")
	" cmpl $1, %edi\n ja .Lrecords_other\n movl %edi, %eax\n shlq $4, %rax\n"
	" leaq jumps_records(%rip), %rcx\n jmpq *8(%rcx,%rax)\n"
	CASE(".Lrecords_other", "0x7000FFE")
	END("sceJumpsRecords")

	BEGIN("sceJumpsMask")
	" movl %edi, %eax\n andl $7, %eax\n"
	THROUGH("jumps_mask_table")
	CASE(".Lmask0", "0x7001000")
	CASE(".Lmask1", "0x7001001")
	CASE(".Lmask2", "0x7001002")
	CASE(".Lmask3", "0x7001003")
	END("sceJumpsMask")

	BEGIN("sceJumpsMasked")
	" movl %edi, %eax\n andl $7, %eax\n"
	THROUGH("jumps_masked_table")
	CASE(".Lmasked0", "0x7001100")
	CASE(".Lmasked1", "0x7001101")
	CASE(".Lmasked2", "0x7001102")
	CASE(".Lmasked3", "0x7001103")
	END("sceJumpsMasked")

	BEGIN("sceJumpsBoth")
	" movl %edi, %eax\n cmpb $2, %al\n ja .Lboth_other\n andl $7, %eax\n"
	THROUGH("jumps_both_table")
	CASE(".Lboth0", "0x7001200")
	CASE(".Lboth1", "0x7001201")
	CASE(".Lboth2", "0x7001202")
	CASE(".Lboth_other", "0x70012FF")
	END("sceJumpsBoth")

	BEGIN("sceJumpsLower")
	" movl %edi, %eax\n cmpl $200, %eax\n ja .Llower_other\n andl $3, %eax\n"
	THROUGH("jumps_lower_table")
	CASE(".Llower0", "0x7001300")
	CASE(".Llower1", "0x7001301")
	CASE(".Llower2", "0x7001302")
	CASE(".Llower3", "0x7001303")
	CASE(".Llower_other", "0x70013FF")
	END("sceJumpsLower")

	BEGIN("sceJumpsShift")
	" movzbl %dil, %eax\n shrl $6, %eax\n"
	THROUGH("jumps_shift_table")
	CASE(".Lshift0", "0x7001400")
	CASE(".Lshift1", "0x7001401")
	CASE(".Lshift2", "0x7001402")
	CASE(".Lshift3", "0x7001403")
	END("sceJumpsShift")

	BEGIN("sceJumpsNearer")
	" cmpl $0x100, %edi\n jae .Lnearer_other\n cmpb $2, %dil\n ja .Lnearer_other\n movl %edi, %eax\n"
	THROUGH("jumps_nearer_table")
	CASE(".Lnearer0", "0x7001500")
	CASE(".Lnearer1", "0x7001501")
	CASE(".Lnearer2", "0x7001502")
	CASE(".Lnearer_other", "0x70015FF")
	END("sceJumpsNearer")

	BEGIN("sceJumpsSpill")
	" movl %edi, -4(%rsp)\n cmpl $3, -4(%rsp)\n ja .Lspill_other\n movl -4(%rsp), %eax\n"
	THROUGH("jumps_spill_table")
	CASE(".Lspill0", "0x7001600")
	CASE(".Lspill1", "0x7001601")
	CASE(".Lspill2", "0x7001602")
	CASE(".Lspill_other", "0x70016FF")
	END("sceJumpsSpill")

	BEGIN("sceJumpsFirst")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_first_table")
	CASE(".Lfirst0", "0x7001700")
	CASE(".Lfirst1", "0x7001701")
	END("sceJumpsFirst")

	BEGIN("sceJumpsRare")
	" movl %edi, %eax\n shrl $16, %eax\n movzbl %al, %eax\n cmpb $3, %al\n ja .Lrare_other\n"
	THROUGH("jumps_rare_table")
	CASE(".Lrare0", "0x7001800")
	CASE(".Lrare1", "0x7001801")
	CASE(".Lrare2", "0x7001802")
	CASE(".Lrare_other", "0x70018FF")
	END("sceJumpsRare")

	BEGIN("sceJumpsOpenRare")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_open_rare_table")
	CASE(".Lopen_rare0", "0x7001900")
	CASE(".Lopen_rare1", "0x7001901")
	END("sceJumpsOpenRare")

	BEGIN("sceJumpsSigned")
	" cmpl $1, %edi\n jg .Lsigned_other\n movl %edi, %eax\n"
	THROUGH("jumps_signed_table")
	CASE(".Lsigned0", "0x7001A00")
	CASE(".Lsigned1", "0x7001A01")
	CASE(".Lsigned2", "0x7001A02")
	CASE(".Lsigned_other", "0x7001AFF")
	END("sceJumpsSigned")

	BEGIN("sceJumpsAnother")
	" cmpl $1, %esi\n ja .Lanother_other\n movl %edi, %eax\n"
	THROUGH("jumps_another_table")
	CASE(".Lanother0", "0x7001B00")
	CASE(".Lanother1", "0x7001B01")
	CASE(".Lanother2", "0x7001B02")
	CASE(".Lanother_other", "0x7001BFF")
	END("sceJumpsAnother")

	BEGIN("sceJumpsBetween")
	" movl %edi, %eax\n cmpl $1, %eax\n movl %esi, %eax\n ja .Lbetween_other\n"
	THROUGH("jumps_between_table")
	CASE(".Lbetween0", "0x7001C00")
	CASE(".Lbetween1", "0x7001C01")
	CASE(".Lbetween2", "0x7001C02")
	CASE(".Lbetween_other", "0x7001CFF")
	END("sceJumpsBetween")

	BEGIN("sceJumpsStale")
	" movl %edi, %eax\n movl (%rsi), %edi\n cmpl $1, %edi\n ja .Lstale_other\n"
	THROUGH("jumps_stale_table")
	CASE(".Lstale0", "0x7001D00")
	CASE(".Lstale1", "0x7001D01")
	CASE(".Lstale2", "0x7001D02")
	CASE(".Lstale_other", "0x7001DFF")
	END("sceJumpsStale")

	BEGIN("sceJumpsHigh")
	" movl %edi, %eax\n cmpb $1, %ah\n ja .Lhigh_other\n movzbl %al, %eax\n"
	THROUGH("jumps_high_table")
	CASE(".Lhigh0", "0x7001E00")
	CASE(".Lhigh1", "0x7001E01")
	CASE(".Lhigh2", "0x7001E02")
	CASE(".Lhigh_other", "0x7001EFF")
	END("sceJumpsHigh")

	BEGIN("sceJumpsPaths")
	" testl %esi, %esi\n jne .Lpaths_in\n cmpl $1, %edi\n ja .Lpaths_other\n.Lpaths_in:\n movl %edi, %eax\n"
	THROUGH("jumps_paths_table")
	CASE(".Lpaths0", "0x7001F00")
	CASE(".Lpaths1", "0x7001F01")
	CASE(".Lpaths2", "0x7001F02")
	CASE(".Lpaths_other", "0x7001FFF")
	END("sceJumpsPaths")

	BEGIN("sceJumpsDead")
	" movl %edi, %eax\n shrl $16, %eax\n movzbl %al, %eax\n cmpb $3, %al\n ja .Ldead_other\n"
	THROUGH("jumps_dead_table")
	CASE(".Ldead0", "0x7002000")
	CASE(".Ldead1", "0x7002001")
	CASE(".Ldead2", "0x7002002")
	CASE(".Ldead3", "0x7002003")
	CASE(".Ldead4", "0x7002004")
	".Ldead_other:\n jmp jumps_bare\n"
	END("sceJumpsDead")

	BEGIN("sceJumpsLost")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_lost_table")
	CASE(".Llost0", "0x7002100")
	CASE(".Llost1", "0x7002101")
	END("sceJumpsLost")

	BEGIN("sceJumpsSilent")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_silent_table")
	CASE(".Lsilent0", "0x7002700")
	CASE(".Lsilent1", "0x7002701")
	END("sceJumpsSilent")

	BEGIN("sceJumpsInside")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_inside_table")
	CASE(".Linside0", "0x7002800")
	CASE(".Linside1", "0x7002801")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_inside_table")
	END("sceJumpsInside")

	BEGIN("sceJumpsChill")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_chill_table")
	CASE(".Lchill0", "0x7002900")
	CASE(".Lchill1", "0x7002901")
	END("sceJumpsChill")

	BEGIN("sceJumpsPassed")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_passed_table")
	CASE(".Lpassed0", "0x7002A00")
	CASE(".Lpassed1", "0x7002A01")
	END("sceJumpsPassed")

	BEGIN("sceJumpsPointed")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_pointed_table")
	CASE(".Lpointed0", "0x7002D00")
	CASE(".Lpointed1", "0x7002D01")
	END("sceJumpsPointed")

	BEGIN("sceJumpsRuns")
	" testl %esi, %esi\n je .Lruns_out\n"
	" movzbl %dil, %eax\n leaq jumps_runs_table-8(%rip), %rcx\n addq $8, %rcx\n"
	" movslq (%rcx,%rax,4), %rax\n addq %rcx, %rax\n jmpq *%rax\n"
	CASE(".Lruns0", "0x7002E00")
	CASE(".Lruns1", "0x7002E01")
	".Lruns_out:\n callq jumps_called_b\n"
	END("sceJumpsRuns")
	".type jumps_after, @function\njumps_after:\n.cfi_startproc\n movl $0x7002EFF, %eax\n retq\n"
	END("jumps_after")

	BEGIN("sceJumpsFar")
	" testl %esi, %esi\n je .Lfar_out\n"
	" movzbl %dil, %eax\n leaq jumps_far_table-8(%rip), %rcx\n addq $8, %rcx\n"
	" movslq (%rcx,%rax,4), %rax\n addq %rcx, %rax\n jmpq *%rax\n"
	CASE(".Lfar0", "0x7003000")
	CASE(".Lfar1", "0x7003001")
	".Lfar_out:\n jmp jumps_bare\n"
	END("sceJumpsFar")
	BEGIN("sceJumpsApart")
	" testl %esi, %esi\n je .Lapart_out\n movzbl %dil, %eax\n"
	THROUGH("jumps_apart_table")
	CASE(".Lapart0", "0x7003100")
	CASE(".Lapart1", "0x7003101")
	".Lapart_out:\n jmp jumps_bare\n"
	END("sceJumpsApart")

	BEGIN("sceJumpsChosen")
	" xorl %eax, %eax\n cmpb $4, %dil\n ja .Lchosen_in\n movzbl %dil, %eax\n incl %eax\n.Lchosen_in:\n"
	THROUGH("jumps_chosen_table")
	CASE(".Lchosen0", "0x7003300")
	CASE(".Lchosen1", "0x7003301")
	CASE(".Lchosen2", "0x7003302")
	END("sceJumpsChosen")

	BEGIN("sceJumpsChosenTail")
	" xorl %eax, %eax\n cmpb $4, %dil\n ja .Lpicked_in\n movzbl %dil, %eax\n incl %eax\n.Lpicked_in:\n"
	THROUGH("jumps_picked_table")
	CASE(".Lpicked0", "0x7003D00") CASE(".Lpicked1", "0x7003D01")
	END("sceJumpsChosenTail")

	BEGIN("sceJumpsTail")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_tail_table")
	CASE(".Ltail0", "0x7003400") CASE(".Ltail1", "0x7003401") CASE(".Ltail2", "0x7003402")
	END("sceJumpsTail")
	".Ltail_end:\n"

	BEGIN("sceJumpsKept")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_kept_table")
	CASE(".Lkept0", "0x7003600") CASE(".Lkept1", "0x7003601")
	END("sceJumpsKept")

	BEGIN("sceJumpsWidth")
	" movl %edi, %eax\n cmpb $1, %al\n ja .Lwidth2\n"
	THROUGH("jumps_width_table")
	CASE(".Lwidth0", "0x7003700") CASE(".Lwidth1", "0x7003701") CASE(".Lwidth2", "0x7003702")
	END("sceJumpsWidth")

	BEGIN("sceJumpsLong")
	" movl %edi, %eax\n cmpl $1099, %eax\n ja .Llong1\n"
	THROUGH("jumps_long_table")
	CASE(".Llong0", "0x7003900") CASE(".Llong1", "0x7003901")
	END("sceJumpsLong")

	BEGIN("sceJumpsCool")
	" movzbl %dil, %eax\n leaq jumps_cool_table-8(%rip), %rcx\n addq $8, %rcx\n"
	" movslq (%rcx,%rax,4), %rax\n addq %rcx, %rax\n jmpq *%rax\n"
	CASE(".Lcool0", "0x7003A00") CASE(".Lcool1", "0x7003A01")
	END("sceJumpsCool")
	".type jumps_cool, @function\njumps_cool:\n.cfi_startproc\n movl $0x7003A02, %eax\n retq\n"
	END("jumps_cool")

	BEGIN("sceJumpsGarbled")
	" movzbl %dil, %eax\n"
	THROUGH("jumps_garbled_table")
	CASE(".Lgarbled0", "0x7003C00") CASE(".Lgarbled1", "0x7003C01")
	END("sceJumpsGarbled")
	".type jumps_garbled, @function\njumps_garbled:\n.cfi_startproc\n"
	" .byte 0xb8\n.Lgarbled_in:\n jmp jumps_garbled_to\n nop\n nop\n retq\n"
	END("jumps_garbled")
	".type jumps_garbled_to, @function\njumps_garbled_to:\n.cfi_startproc\n movl $0x7003C0F, %eax\n retq\n"
	END("jumps_garbled_to")

	BEGIN("sceJumpsBase")
	" movzbl %dil, %eax\n leaq jumps_base_table(%rip), %rcx\n leaq jumps_wild_table(%rip), %rdx\n"
	" movslq (%rcx,%rax,4), %rax\n addq %rdx, %rax\n jmpq *%rax\n"
	CASE(".Lbase0", "0x7003B00") CASE(".Lbase1", "0x7003B01")
	END("sceJumpsBase")

	BEGIN("sceJumpsWild")
	" testl %esi, %esi\n jne .Lwild_second\n movzbl %dil, %eax\n"
	THROUGH("jumps_wild_table")
	".Lwild_second:\n movzbl %dil, %eax\n leaq jumps_wild_second-8(%rip), %rcx\n addq $8, %rcx\n"
	" movslq (%rcx,%rax,4), %rax\n addq %rcx, %rax\n jmpq *%rax\n"
	CASE(".Lwild0", "0x7003800") CASE(".Lwild1", "0x7003801")
	CASE(".Lwild2", "0x7003802") CASE(".Lwild3", "0x7003803")
	END("sceJumpsWild")

	".type jumps_apart_end, @function\njumps_apart_end:\n.cfi_startproc\n pushq %rax\n callq jumps_called_b\n"
	END("jumps_apart_end")
	".skip 40, 0x90\n"

	BEGIN("sceJumpsSingle")
	" testl %esi, %esi\n je .Lsingle_in\n leaq jumps_called_b(%rip), %rax\n jmpq *%rax\n.Lsingle_in:\n"
	" movzbl %dil, %eax\n leaq jumps_single_table-8(%rip), %rcx\n addq $8, %rcx\n"
	" movslq (%rcx,%rax,4), %rax\n addq %rcx, %rax\n jmpq *%rax\n"
	CASE(".Lsingle0", "0x7002B00")
	CASE(".Lsingle1", "0x7002B01")
	END("sceJumpsSingle")

	BEGIN("sceJumpsBesides")
	" testl %esi, %esi\n jne .Lbesides_second\n movzbl %dil, %eax\n"
	THROUGH("jumps_besides_table")
	".Lbesides_second:\n"
	" movzbl %dil, %eax\n leaq jumps_besides_second-8(%rip), %rcx\n addq $8, %rcx\n"
	" movslq (%rcx,%rax,4), %rax\n addq %rcx, %rax\n jmpq *%rax\n"
	CASE(".Lbesides0", "0x7002C00")
	CASE(".Lbesides1", "0x7002C01")
	CASE(".Lbesides2", "0x7002C02")
	CASE(".Lbesides3", "0x7002C03")
	END("sceJumpsBesides")

	BEGIN("sceJumpsEither")
	" movzbl %dil, %eax\n leaq jumps_either_table(%rip), %rcx\n testl %esi, %esi\n je .Leither\n"
	" leaq jumps_either_second(%rip), %rcx\n.Leither:\n jmpq *(%rcx,%rax,8)\n"
	CASE(".Leither0", "0x7003200")
	CASE(".Leither1", "0x7003201")
	END("sceJumpsEither")

	BEGIN("sceJumpsMiddle")
	" testl %esi, %esi\n jne .Lmiddle_second\n movzbl %dil, %eax\n"
	THROUGH("jumps_middle_table")
	".Lmiddle_second:\n cmpl $1, %edi\n ja .Lmiddle3\n movl %edi, %eax\n"
	THROUGH("jumps_middle_second")
	CASE(".Lmiddle0", "0x7002200")
	CASE(".Lmiddle1", "0x7002201")
	CASE(".Lmiddle2", "0x7002202")
	CASE(".Lmiddle3", "0x7002203")
	END("sceJumpsMiddle")

	BEGIN("sceJumpsWords")
	" testl %esi, %esi\n jne .Lwords_second\n movzbl %dil, %eax\n"
	" leaq jumps_words(%rip), %rcx\n jmpq *(%rcx,%rax,8)\n"
	".Lwords_second:\n cmpl $1, %edi\n ja .Lwords3\n movl %edi, %eax\n"
	" leaq jumps_words_second(%rip), %rcx\n jmpq *(%rcx,%rax,8)\n"
	CASE(".Lwords0", "0x7002300")
	CASE(".Lwords1", "0x7002301")
	CASE(".Lwords2", "0x7002302")
	CASE(".Lwords3", "0x7002303")
	END("sceJumpsWords")

	BEGIN("sceJumpsHoist")
	" pushq %rbx\n leaq jumps_hoist_table(%rip), %rbx\n jmp .Lhoist_loop\n nop\n"
	".Lhoist_loop:\n movzbl (%rdi), %eax\n incq %rdi\n shrl $6, %eax\n movslq (%rbx,%rax,4), %rax\n"
	" addq %rbx, %rax\n jmpq *%rax\n"
	".Lhoist0:\n addl $0x7002400, %esi\n jmp .Lhoist_loop\n"
	".Lhoist1:\n xorl $0x7002401, %esi\n jmp .Lhoist_loop\n"
	".Lhoist2:\n leaq jumps_hoist_second(%rip), %rbx\n movl %esi, %eax\n andl $1, %eax\n"
	" movslq (%rbx,%rax,4), %rax\n addq %rbx, %rax\n jmpq *%rax\n"
	".Lhoist4:\n movq (%rdi), %rcx\n movl $0x7002402, jumps_datum(%rip)\n popq %rbx\n jmpq *%rcx\n"
	".Lhoist3:\n movl $0x7002403, %eax\n popq %rbx\n retq\n"
	END("sceJumpsHoist")

	BEGIN("sceJumpsSelf")
	".Lself:\n jbe .Lself\n leaq jumps_words(%rip), %rcx\n jmpq *(%rcx,%rdi,8)\n"
	END("sceJumpsSelf")

	BEGIN("sceJumpsDatum")
	" movl %edi, %eax\n shrl $16, %eax\n movzbl %al, %eax\n cmpb $3, %al\n ja .Ldatum_other\n"
	THROUGH("jumps_datum_table")
	".Ldatum0:\n movl jumps_datum(%rip), %eax\n retq\n"
	CASE(".Ldatum1", "0x7002501")
	CASE(".Ldatum2", "0x7002502")
	CASE(".Ldatum3", "0x7002503")
	CASE(".Ldatum_other", "0x70025FF")
	END("sceJumpsDatum")

	BEGIN("sceJumpsTyped")
	" cmpl $1, %edi\n ja .Ltyped1\n movl %edi, %eax\n"
	THROUGH("jumps_typed_table")
	".Ltyped0:\n movss jumps_datum(%rip), %xmm0\n addss %xmm0, %xmm0\n movss %xmm0, (%rsi)\n retq\n"
	CASE(".Ltyped1", "0x7002601")
	END("sceJumpsTyped")

	".p2align 4, 0xcc\n.type jumps_spill_part, @function\njumps_spill_part:\n.cfi_startproc\n"
	" movl $0x70016CC, %eax\n retq\n"
	END("jumps_spill_part")
	".p2align 4, 0xcc\n.type jumps_first_part, @function\njumps_first_part:\n.cfi_startproc\n"
	" movl $0x70017CC, %eax\n retq\n"
	END("jumps_first_part")
	".p2align 4, 0xcc\n.type jumps_rare_part, @function\njumps_rare_part:\n.cfi_startproc\n"
	" movl $0x70018CC, %eax\n retq\n"
	END("jumps_rare_part")
	".p2align 4, 0xcc\n.type jumps_open_rare_part, @function\njumps_open_rare_part:\n.cfi_startproc\n"
	" movl $0x70019CC, %eax\n retq\n"
	END("jumps_open_rare_part")
	".p2align 4, 0xcc\n.type jumps_pointed, @function\njumps_pointed:\n.cfi_startproc\n"
	" movl $0x7005E0B, %eax\n retq\n"
	END("jumps_pointed")
	".p2align 4, 0xcc\n.type jumps_passed, @function\njumps_passed:\n.cfi_startproc\n"
	" movl $0x7005E0A, %eax\n retq\n"
	END("jumps_passed")
	"jumps_bare:\n movl $0x70030EE, %eax\n retq\n"
	".p2align 4, 0xcc\n.type jumps_silent, @function\njumps_silent:\n.cfi_startproc\n"
	" leaq jumps_pointed(%rip), %rdx\n leaq jumps_after(%rip), %rdx\n testl %edi, %edi\n je .Lsilent_in\n jns jumps_passed\n"
	CASE(".Lsilent_first", "0x7005E08") CASE(".Lsilent_in", "0x7005E09")
	END("jumps_silent")
	".p2align 4, 0xcc\n.type jumps_cold, @function\njumps_cold:\n.cfi_startproc\n"
	" movl $0x7000C03, %eax\n jmp .Lcold_back\n"
	END("jumps_cold")
	".p2align 4, 0xcc\n.type jumps_called_a, @function\njumps_called_a:\n.cfi_startproc\n"
	" movl $0x7000F0A, %eax\n retq\n"
	END("jumps_called_a")
	".p2align 4, 0xcc\n.type jumps_called_b, @function\njumps_called_b:\n.cfi_startproc\n"
	" movl $0x7000F0B, %eax\n retq\n"
	END("jumps_called_b")

	".section .rodata\n.p2align 2\n"
/* sceJumpsNext's entries, then one far from the module, where decomp cuts a table. */
#define NEXT(table) \
	ENTRY(table, ".Lnext0") ENTRY(table, ".Lnext1") ENTRY(table, ".Lnext2") ENTRY(table, ".Lnext3") \
	" .long 0x1000000\n"
	"jumps_byte_table:\n"
	ENTRY("jumps_byte_table", ".Lbyte0") ENTRY("jumps_byte_table", ".Lbyte1")
	ENTRY("jumps_byte_table", ".Lbyte2") ENTRY("jumps_byte_table", ".Lbyte3")
	NEXT("jumps_byte_table")
	"jumps_next_table:\n" NEXT("jumps_next_table")
	"jumps_plain_table:\n"
	ENTRY("jumps_plain_table", ".Lplain0") ENTRY("jumps_plain_table", ".Lplain1")
	ENTRY("jumps_plain_table", ".Lplain2") ENTRY("jumps_plain_table", ".Lplain3")
	NEXT("jumps_plain_table")
	"jumps_cold_table:\n"
	ENTRY("jumps_cold_table", ".Lcold0") ENTRY("jumps_cold_table", ".Lcold1")
	ENTRY("jumps_cold_table", ".Lcold2") ENTRY("jumps_cold_table", "jumps_cold")
	NEXT("jumps_cold_table")
	"jumps_near_table:\n"
	ENTRY("jumps_near_table", ".Lnear0") ENTRY("jumps_near_table", ".Lnear1")
	ENTRY("jumps_near_table", ".Lnear2") ENTRY("jumps_near_table", ".Lnear3")
	" .long 0xE000\n"
	"jumps_open_table:\n"
	ENTRY("jumps_open_table", ".Lopen0") ENTRY("jumps_open_table", ".Lopen1")
	ENTRY("jumps_open_table", ".Lopen2") NEXT("jumps_open_table")
	"jumps_two_table:\n" ENTRY("jumps_two_table", ".Ltwo0") ENTRY("jumps_two_table", ".Ltwo1")
	"jumps_two_second:\n" ENTRY("jumps_two_second", ".Ltwo2") ENTRY("jumps_two_second", ".Ltwo3")
	NEXT("jumps_two_second")
	"jumps_back_table:\n" ENTRY("jumps_back_table", ".Lback0") ENTRY("jumps_back_table", ".Lback1")
	ENTRY("jumps_back_table", ".Lfront") " .long 0x1000000\n"
	"jumps_hidden_table:\n"
	ENTRY("jumps_hidden_table", ".Lhidden0") ENTRY("jumps_hidden_table", ".Lhidden1")
	NEXT("jumps_hidden_table")
	"jumps_mask_table:\n"
	ENTRY("jumps_mask_table", ".Lmask0")
	ENTRY("jumps_mask_table", ".Lmask1")
	ENTRY("jumps_mask_table", ".Lmask2")
	ENTRY("jumps_mask_table", ".Lmask3")
	" .long 0x1000000\n"
	"jumps_masked_table:\n"
	ENTRY("jumps_masked_table", ".Lmasked0")
	ENTRY("jumps_masked_table", ".Lmasked1")
	ENTRY("jumps_masked_table", ".Lmasked2")
	ENTRY("jumps_masked_table", ".Lmasked3")
	NEXT("jumps_masked_table")
	"jumps_both_table:\n"
	ENTRY("jumps_both_table", ".Lboth0")
	ENTRY("jumps_both_table", ".Lboth1")
	ENTRY("jumps_both_table", ".Lboth2")
	NEXT("jumps_both_table")
	"jumps_lower_table:\n"
	ENTRY("jumps_lower_table", ".Llower0")
	ENTRY("jumps_lower_table", ".Llower1")
	ENTRY("jumps_lower_table", ".Llower2")
	ENTRY("jumps_lower_table", ".Llower3")
	NEXT("jumps_lower_table")
	"jumps_shift_table:\n"
	ENTRY("jumps_shift_table", ".Lshift0")
	ENTRY("jumps_shift_table", ".Lshift1")
	ENTRY("jumps_shift_table", ".Lshift2")
	ENTRY("jumps_shift_table", ".Lshift3")
	NEXT("jumps_shift_table")
	"jumps_nearer_table:\n"
	ENTRY("jumps_nearer_table", ".Lnearer0")
	ENTRY("jumps_nearer_table", ".Lnearer1")
	ENTRY("jumps_nearer_table", ".Lnearer2")
	NEXT("jumps_nearer_table")
	"jumps_spill_table:\n"
	ENTRY("jumps_spill_table", ".Lspill0")
	ENTRY("jumps_spill_table", "jumps_spill_part")
	ENTRY("jumps_spill_table", ".Lspill1")
	ENTRY("jumps_spill_table", ".Lspill2")
	" .long 0x1000000\n"
	"jumps_first_table:\n"
	ENTRY("jumps_first_table", "jumps_first_part")
	ENTRY("jumps_first_table", ".Lfirst0")
	ENTRY("jumps_first_table", ".Lfirst1")
	" .long 0x1000000\n"
	"jumps_rare_table:\n"
	ENTRY("jumps_rare_table", ".Lrare0")
	ENTRY("jumps_rare_table", ".Lrare1")
	ENTRY("jumps_rare_table", ".Lrare2")
	ENTRY("jumps_rare_table", "jumps_rare_part")
	NEXT("jumps_rare_table")
	"jumps_open_rare_table:\n"
	ENTRY("jumps_open_rare_table", ".Lopen_rare0")
	ENTRY("jumps_open_rare_table", "jumps_open_rare_part")
	ENTRY("jumps_open_rare_table", ".Lopen_rare1")
	NEXT("jumps_open_rare_table")
	"jumps_signed_table:\n"
	ENTRY("jumps_signed_table", ".Lsigned0")
	ENTRY("jumps_signed_table", ".Lsigned1")
	ENTRY("jumps_signed_table", ".Lsigned2")
	NEXT("jumps_signed_table")
	"jumps_another_table:\n"
	ENTRY("jumps_another_table", ".Lanother0")
	ENTRY("jumps_another_table", ".Lanother1")
	ENTRY("jumps_another_table", ".Lanother2")
	NEXT("jumps_another_table")
	"jumps_between_table:\n"
	ENTRY("jumps_between_table", ".Lbetween0")
	ENTRY("jumps_between_table", ".Lbetween1")
	ENTRY("jumps_between_table", ".Lbetween2")
	NEXT("jumps_between_table")
	"jumps_stale_table:\n"
	ENTRY("jumps_stale_table", ".Lstale0")
	ENTRY("jumps_stale_table", ".Lstale1")
	ENTRY("jumps_stale_table", ".Lstale2")
	NEXT("jumps_stale_table")
	"jumps_high_table:\n"
	ENTRY("jumps_high_table", ".Lhigh0")
	ENTRY("jumps_high_table", ".Lhigh1")
	ENTRY("jumps_high_table", ".Lhigh2")
	NEXT("jumps_high_table")
	"jumps_paths_table:\n"
	ENTRY("jumps_paths_table", ".Lpaths0")
	ENTRY("jumps_paths_table", ".Lpaths1")
	ENTRY("jumps_paths_table", ".Lpaths2")
	NEXT("jumps_paths_table")
	"jumps_dead_table:\n"
	ENTRY("jumps_dead_table", ".Ldead0")
	ENTRY("jumps_dead_table", ".Ldead1")
	ENTRY("jumps_dead_table", ".Ldead2")
	ENTRY("jumps_dead_table", ".Ldead3")
	ENTRY("jumps_dead_table", ".Ldead4")
	NEXT("jumps_dead_table")
	"jumps_lost_table:\n"
	ENTRY("jumps_lost_table", ".Llost0")
	ENTRY("jumps_lost_table", ".Llost1")
	" .long 0xE000\n"
	"jumps_hoist_second:\n"
	ENTRY("jumps_hoist_second", ".Lhoist3")
	ENTRY("jumps_hoist_second", ".Lhoist4")
	" .long 0x1000000\n"
	"jumps_passed_table:\n"
	ENTRY("jumps_passed_table", ".Lpassed0")
	ENTRY("jumps_passed_table", ".Lpassed1")
	ENTRY("jumps_passed_table", "jumps_passed")
	" .long 0x1000000\n"
	"jumps_pointed_table:\n"
	ENTRY("jumps_pointed_table", ".Lpointed0")
	ENTRY("jumps_pointed_table", ".Lpointed1")
	ENTRY("jumps_pointed_table", "jumps_pointed")
	" .long 0x1000000\n"
	"jumps_runs_table:\n"
	ENTRY("jumps_runs_table", ".Lruns0")
	ENTRY("jumps_runs_table", ".Lruns1")
	" .long 0x1000000\n"
	"jumps_far_table:\n"
	ENTRY("jumps_far_table", ".Lfar0")
	ENTRY("jumps_far_table", ".Lfar1")
	" .long 0x1000000\n"
	"jumps_apart_table:\n"
	ENTRY("jumps_apart_table", ".Lapart0")
	ENTRY("jumps_apart_table", ".Lapart1")
	" .long 0x1000000\n"
	"jumps_chosen_table:\n"
	ENTRY("jumps_chosen_table", ".Lchosen0")
	ENTRY("jumps_chosen_table", ".Lchosen1")
	ENTRY("jumps_chosen_table", ".Lchosen2")
	NEXT("jumps_chosen_table")
	"jumps_picked_table:\n"
	ENTRY("jumps_picked_table", ".Lpicked0") ENTRY("jumps_picked_table", ".Lpicked1")
	ENTRY("jumps_picked_table", ".Lpicked0")
	NEXT("jumps_picked_table")
	"jumps_tail_table:\n"
	ENTRY("jumps_tail_table", ".Ltail0") ENTRY("jumps_tail_table", ".Ltail1")
	ENTRY("jumps_tail_table", ".Ltail2") ENTRY("jumps_tail_table", ".Ltail2")
	ENTRY("jumps_tail_table", ".Ltail1") ENTRY("jumps_tail_table", ".Ltail0")
	ENTRY("jumps_tail_table", ".Ltail0")
	NEXT("jumps_tail_table")
	"jumps_kept_table:\n"
	ENTRY("jumps_kept_table", ".Lkept0") ENTRY("jumps_kept_table", ".Lkept1")
	ENTRY("jumps_kept_table", ".Lkept0")
	ENTRY("jumps_kept_table", ".Ltail_end")
	" .rept 9\n .long .Lkept0 + 2 - jumps_kept_table\n .endr\n"
	NEXT("jumps_kept_table")
	"jumps_width_table:\n"
	ENTRY("jumps_width_table", ".Lwidth0") ENTRY("jumps_width_table", ".Lwidth1")
	ENTRY("jumps_width_table", ".Lwidth2")
	NEXT("jumps_width_table")
	"jumps_long_table:\n .rept 1100\n .long .Llong0 - jumps_long_table\n .endr\n"
	NEXT("jumps_long_table")
	"jumps_cool_table:\n"
	ENTRY("jumps_cool_table", ".Lcool0") ENTRY("jumps_cool_table", ".Lcool1")
	ENTRY("jumps_cool_table", "jumps_cool")
	" .long 0x1000000\n"
	"jumps_garbled_table:\n"
	ENTRY("jumps_garbled_table", ".Lgarbled0") ENTRY("jumps_garbled_table", ".Lgarbled1")
	ENTRY("jumps_garbled_table", ".Lgarbled_in")
	" .long 0x1000000\n"
	"jumps_base_table:\n"
	ENTRY("jumps_base_table", ".Lbase0") ENTRY("jumps_base_table", ".Lbase1")
	NEXT("jumps_base_table")
	"jumps_wild_table:\n"
	ENTRY("jumps_wild_table", ".Lwild0") ENTRY("jumps_wild_table", ".Lwild1")
	ENTRY("jumps_wild_table", "jumps_bare")
	" .long 0x1000000\n"
	"jumps_wild_second:\n"
	ENTRY("jumps_wild_second", ".Lwild2") ENTRY("jumps_wild_second", ".Lwild3")
	" .long 0x1000000\n"
	"jumps_single_table:\n"
	ENTRY("jumps_single_table", ".Lsingle0")
	ENTRY("jumps_single_table", ".Lsingle1")
	" .long 0x1000000\n"
	"jumps_besides_table:\n"
	ENTRY("jumps_besides_table", ".Lbesides0")
	ENTRY("jumps_besides_table", ".Lbesides1")
	NEXT("jumps_besides_table")
	"jumps_besides_second:\n"
	ENTRY("jumps_besides_second", ".Lbesides2")
	ENTRY("jumps_besides_second", ".Lbesides3")
	" .long 0x1000000\n"
	"jumps_silent_table:\n"
	ENTRY("jumps_silent_table", ".Lsilent0")
	ENTRY("jumps_silent_table", ".Lsilent1")
	ENTRY("jumps_silent_table", ".Lsilent_in")
	" .long 0x1000000\n"
	"jumps_middle_table:\n"
	ENTRY("jumps_middle_table", ".Lmiddle0")
	ENTRY("jumps_middle_table", ".Lmiddle1")
	"jumps_middle_second:\n"
	ENTRY("jumps_middle_second", ".Lmiddle2")
	ENTRY("jumps_middle_second", ".Lmiddle3")
	" .long 0x1000000\n"
	"jumps_hoist_table:\n"
	ENTRY("jumps_hoist_table", ".Lhoist0")
	ENTRY("jumps_hoist_table", ".Lhoist1")
	ENTRY("jumps_hoist_table", ".Lhoist2")
	ENTRY("jumps_hoist_table", ".Lhoist3")
	NEXT("jumps_hoist_table")
	"jumps_datum_table:\n"
	ENTRY("jumps_datum_table", ".Ldatum0")
	ENTRY("jumps_datum_table", ".Ldatum1")
	ENTRY("jumps_datum_table", ".Ldatum2")
	ENTRY("jumps_datum_table", ".Ldatum3")
	ENTRY("jumps_datum_table", ".Ltyped0")
	ENTRY("jumps_datum_table", ".Ltyped1")
	" .long 0x1000000\n"
	"jumps_typed_table:\n"
	ENTRY("jumps_typed_table", ".Ltyped0")
	ENTRY("jumps_typed_table", ".Ltyped1")
	" .long 0x1000000\n"
	"jumps_inside_table:\n"
	ENTRY("jumps_inside_table", ".Linside0")
	ENTRY("jumps_inside_table", ".Linside1")
	ENTRY("jumps_inside_table", ".Linside0 + 2")
	" .long 0x1000000\n"
	"jumps_chill_table:\n"
	ENTRY("jumps_chill_table", ".Lchill0")
	ENTRY("jumps_chill_table", ".Lchill1")
	ENTRY("jumps_chill_table", "jumps_cold")
	" .long 0x1000000\n"
/* The last, so that no word after it leads into sceJumpsNext. */
	ENTRY("jumps_step_table", ".Lnext0")
	"jumps_step_table:\n" ENTRY("jumps_step_table", ".Lstep1") ENTRY("jumps_step_table", ".Lstep2")
	ENTRY("jumps_step_table", ".Lstep3") " .skip 1024\n"
	".section .data.rel.ro,\"aw\"\n.p2align 3\njumps_calls_table:\n"
	" .quad jumps_called_a\n .quad jumps_called_b\n .quad sceJumpsNext\n"
	"jumps_records:\n .quad 1\n .quad jumps_called_a\n .quad 2\n .quad jumps_called_b\n"
	"jumps_words:\n .quad .Lwords0\n .quad .Lwords1\n"
	"jumps_words_second:\n .quad .Lwords2\n .quad .Lwords3\n .quad 0\n"
	"jumps_either_table:\n .quad .Leither0\n .quad .Leither1\n .quad 0\n"
	"jumps_either_second:\n .quad .Leither1\n .quad .Leither0\n .quad 0\n"
	".section .data\n.p2align 2\njumps_datum:\n .long 0\n"
	".text\n"
	BEGIN("sceJumpsEarly")
	" cmpl $2, %edi\n ja .Learly_other\n movl %edi, %eax\n" THROUGH("jumps_early_table")
	CASE(".Learly_other", "0x70035FF")
	".Learly0:\n movl $0x7003500, %eax\n jmp .Learly_end\n"
	CASE(".Learly1", "0x7003501")
	".Learly2:\n movl $0x7003502, %eax\n retq\n"
	".Learly_end:\n addl $0x10, %eax\n retq\n"
	END("sceJumpsEarly")

	BEGIN("sceJumpsVast")
	" cmpl $1, %edi\n ja .Lvast_other\n movl %edi, %eax\n" THROUGH("jumps_vast_table")
	CASE(".Lvast_other", "0x70039FF")
	".Lvast0:\n .rept 4000\n incl %eax\n .endr\n retq\n"
	CASE(".Lvast1", "0x7003901")
	END("sceJumpsVast")
	".section .rodata\n"
	"jumps_early_table:\n"
	ENTRY("jumps_early_table", ".Learly0") ENTRY("jumps_early_table", ".Learly1")
	ENTRY("jumps_early_table", ".Learly2")
	NEXT("jumps_early_table")
	"jumps_vast_table:\n"
	ENTRY("jumps_vast_table", ".Lvast0") ENTRY("jumps_vast_table", ".Lvast1")
	NEXT("jumps_vast_table")
	".text\n"
	BEGIN("sceJumpsWithin")
	" cmpl $2, %edi\n ja .Lwithin_other\n movl %edi, %eax\n" THROUGH("jumps_within_table")
	CASE(".Lwithin_other", "0x7003CFF")
	".Lwithin0:\n movl $0x7003C00, %eax\n jmp .Lwithin_end\n"
	CASE(".Lwithin1", "0x7003C01") CASE(".Lwithin2", "0x7003C02")
	"jumps_within_table:\n"
	ENTRY("jumps_within_table", ".Lwithin0") ENTRY("jumps_within_table", ".Lwithin1")
	ENTRY("jumps_within_table", ".Lwithin2")
	".Lwithin_end:\n addl $0x7003C10, %eax\n retq\n"
	END("sceJumpsWithin")

	BEGIN("sceJumpsWithout")
	" movl %edi, %eax\n" THROUGH("jumps_without_table")
	".Lwithout0:\n movl $0x7003D00, %eax\n addl $0x7003D20, %eax\n addl $0x7003D30, %eax\n jmp .Lwithout_end\n"
	CASE(".Lwithout1", "0x7003D01")
	"jumps_without_table:\n"
	ENTRY("jumps_without_table", ".Lwithout0") ENTRY("jumps_without_table", ".Lwithout1")
	" .long 0x1000000\n"
	".Lwithout_end:\n addl $0x7003D10, %eax\n retq\n"
	END("sceJumpsWithout")

	BEGIN("sceJumpsAfter")
	" cmpl $1, %edi\n ja .Lafter_other\n movl %edi, %eax\n" THROUGH("jumps_after_table")
	CASE(".Lafter_other", "0x7003EFF") CASE(".Lafter0", "0x7003E00") CASE(".Lafter1", "0x7003E01")
	END("sceJumpsAfter")
	"jumps_after_table:\n"
	ENTRY("jumps_after_table", ".Lafter0") ENTRY("jumps_after_table", ".Lafter1")
	BEGIN("sceJumpsLoaded")
	" movq (%rdi), %rcx\n movl $0x7003F00, %eax\n jmpq *%rcx\n"
	END("sceJumpsLoaded")
	".text\n");
