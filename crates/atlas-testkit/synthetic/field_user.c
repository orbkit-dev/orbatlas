/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A library that gives a structure to a function of tiny.c (sceTinyPassesField, whose structure has
 * a 32-bit field at +4) and tests that field, for what a source of a constant may cite in another
 * image (atl-107.96). Written in assembly, so that each test names one instruction whatever the
 * compiler; the shapes are the test's own. Built by src/sce.rs::build_field_user, never read off a
 * console. FIELD_IMPORT is the function it gives the structure to: another one is the control.
 */
#include <stdint.h>

struct FieldUserModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct FieldUserModuleParam field_user_module_param = {
	sizeof field_user_module_param, 0x3c13f4bf, 1, 0x01000051,
};

/* Read through the GOT, so .got is not empty (src/sce.rs says why). */
extern int32_t gFieldExternal;
int32_t sceTinyUserReadsExternal(void) { return gFieldExternal; }

#ifndef FIELD_IMPORT
#define FIELD_IMPORT "sceTinyPassesField"
#endif

#define FUNCTION(name, body)                                              \
	__asm__(".text\n.intel_syntax noprefix\n.globl " #name            \
		"\n.p2align 4\n.type " #name ",@function\n" #name         \
		":\n.cfi_startproc\n" body "\nud2\n.cfi_endproc\n.size " #name ",.-" #name \
		"\n.att_syntax\n")

/* The structure is cleared, filled where the first argument is not 0, and given to two functions,
 * one inside the other. */
FUNCTION(sceTinyUserReads,
	"push rbp\n mov rbp, rsp\n push rbx\n and rsp, -0x20\n sub rsp, 0x40\n"
	"mov rbx, rsp\n xor eax, eax\n mov [rbx+4], eax\n"
	"test edi, edi\n je 1f\n"
	"mov rdi, rbx\n call " FIELD_IMPORT "@PLT\n jmp 2f\n"
	"1: mov dword ptr [rsp+8], 0\n"
	"2: mov rsi, rbx\n lea rdi, [rsp+0x20]\n call sceTinyUserPasses\n"
	"lea rsp, [rbp-8]\n pop rbx\n pop rbp\n ret");
FUNCTION(sceTinyUserPasses,
	"push r14\n mov r14, rsi\n call sceTinyUserNothing\n"
	"mov rsi, r14\n xor edi, edi\n pop r14\n jmp sceTinyUserTests");
FUNCTION(sceTinyUserNothing, "ret");

FUNCTION(sceTinyUserTests,
	"push r14\n mov r14, rsi\n"
	"test byte ptr [rdi+4], 0x11\n je 9f\n"           /* of its first argument */
	"mov ecx, [r14+4]\n"
	"test cl, 8\n je 1f\n"
	"1: test cl, cl\n js 2f\n"                         /* 0x80 */
	"2: test cx, cx\n mov edx, 0x8000\n jns 3f\n"      /* 0x8000 */
	"3: test ecx, ecx\n js 4f\n"                       /* 0x80000000 */
	"4: test ecx, 0x100000\n je 5f\n"
	"5: bt ecx, 9\n jae 6f\n"                          /* 0x200 */
	"6: test byte ptr [r14+6], 0x40\n je 7f\n"         /* 0x400000 */
	"7: cmp ecx, 0x25\n je 8f\n"
	"8: test ecx, ecx\n je 1f\n"                       /* 0 */
	"mov eax, ecx\n and eax, 0x4000\n je 1f\n"
	"cmp ecx, 7\n ja 1f\n"                             /* a range */
	"cmp cl, 5\n je 1f\n"                              /* a part of the field */
	"test byte ptr [r14+8], 0x20\n je 1f\n"            /* another field */
	"mov rax, [r14]\n bt rax, 0x24\n jae 1f\n"         /* 0x10, in a load of two fields */
	"bt rax, 3\n jae 1f\n"                             /* a bit of the other of the two */
	"mov eax, ecx\n shr eax, 4\n test al, 2\n je 1f\n" /* shifted */
	"9: pop r14\n ret");

/* A buffer tested before the call, one that no import is given, the first one after the call, and
 * once the code wrote it; an address that is one of two. */
FUNCTION(sceTinyUserFrame,
	"push rbx\n sub rsp, 0x80\n mov ebx, edi\n"
	"test dword ptr [rsp+4], 0x101\n je 1f\n"
	"1: mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n"
	"test dword ptr [rsp+4], 0x102\n je 1f\n"
	"test dword ptr [rsp+0x44], 0x104\n je 1f\n"
	"mov rax, rsp\n lea rcx, [rsp+0x40]\n test ebx, ebx\n cmove rax, rcx\n"
	"test dword ptr [rax+4], 0x108\n je 1f\n"
	"mov dword ptr [rsp+8], 1\n test dword ptr [rsp+4], 0x110\n je 2f\n"
	"2: mov dword ptr [rsp+4], 1\n test dword ptr [rsp+4], 0x120\n je 3f\n"
	"3: add rsp, 0x80\n pop rbx\n ret");

/* Functions of the image that write another field of it, then the field itself. */
FUNCTION(sceTinyUserClears,
	"push rbx\n sub rsp, 0x40\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n"
	"mov rdi, rsp\n call sceTinyUserWritesOther\n"
	"test dword ptr [rsp+4], 0x201\n je 1f\n"
	"1: mov rdi, rsp\n call sceTinyUserWritesField\n"
	"test dword ptr [rsp+4], 0x202\n je 2f\n"
	"2: add rsp, 0x40\n pop rbx\n ret");
FUNCTION(sceTinyUserWritesOther, "mov dword ptr [rdi+8], 0\n ret");
FUNCTION(sceTinyUserWritesField, "mov qword ptr [rdi], 0\n ret");

/* The structure given to another import after. */
FUNCTION(sceTinyUserGivesOn,
	"push rbx\n sub rsp, 0x40\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n"
	"xor edx, edx\n mov rdi, rsp\n call sceTinyTakesPath@PLT\n"
	"test dword ptr [rsp+4], 0x401\n je 1f\n"
	"1: add rsp, 0x40\n pop rbx\n ret");

/* Given to a function that is called by an address in memory, and to one that calls itself. */
FUNCTION(sceTinyUserIndirect,
	"push rbx\n sub rsp, 0x40\n mov rbx, rsi\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n"
	"xor edi, edi\n xor edx, edx\n call [rbx]\n test dword ptr [rsp+4], 0x1001\n je 1f\n"
	"1: mov rdi, rsp\n call [rbx]\n test dword ptr [rsp+4], 0x1002\n je 2f\n"
	"2: add rsp, 0x40\n pop rbx\n ret");
FUNCTION(sceTinyUserAgain,
	"push rbx\n mov rbx, rdi\n call " FIELD_IMPORT "@PLT\n xor edx, edx\n mov rdi, rbx\n mov esi, 4\n"
	"call sceTinyUserRecurs\n pop rbx\n ret");
FUNCTION(sceTinyUserRecurs,
	"push rbx\n mov rbx, rdi\n test dword ptr [rbx+4], 0x1004\n je 1f\n"
	"dec esi\n je 1f\n call sceTinyUserRecurs\n test dword ptr [rbx+4], 0x1008\n je 1f\n"
	"1: pop rbx\n ret");

/* The structure is its caller's, and tested here and there; and a function that nothing gives it. */
FUNCTION(sceTinyUserHandsOut,
	"push rbx\n mov rbx, rdi\n call " FIELD_IMPORT "@PLT\n"
	"test dword ptr [rbx+4], 0x801\n je 1f\n"
	"1: pop rbx\n ret");
FUNCTION(sceTinyUserAlone, "test dword ptr [rdi+4], 0x802\n je 1f\n 1: ret");

/* What a write, a call or a jump does to what is known of the structure, one shape a function: each
 * test has its own number, and stands after the one thing that decides it. */
/* HANDED leaves what the import returned in, which may be the structure's address; GIVEN clears it, so
 * that only the body decides. */
#define HANDED(name, body)                                                \
	FUNCTION(name,                                                    \
		"push rbx\n sub rsp, 0x80\n mov rbx, rdi\n mov rdi, rsp\n"   \
		"call " FIELD_IMPORT "@PLT\n" body                         \
		"\n add rsp, 0x80\n pop rbx\n ret")
#define GIVEN(name, body) HANDED(name, "xor eax, eax\n xor edx, edx\n" body)

__attribute__((used, visibility("hidden"))) uint32_t field_user_global[8];

GIVEN(sceTinyUserFills,
	"mov ecx, 0x40\n mov rdi, rsp\n xor eax, eax\n rep stosb\n"
	"test dword ptr [rsp+4], 0x2001\n je 1f\n 1:\n");
GIVEN(sceTinyUserFillsSome,
	"mov rcx, rbx\n mov rdi, rsp\n xor eax, eax\n rep stosb\n"
	"test dword ptr [rsp+4], 0x204f\n je 1f\n 1:\n");
GIVEN(sceTinyUserFillsOther,
	"mov ecx, 8\n lea rdi, [rsp+0x40]\n xor eax, eax\n rep stosb\n"
	"test dword ptr [rsp+4], 0x2002\n je 1f\n 1:\n");
GIVEN(sceTinyUserExchanges,
	"xor eax, eax\n mov ecx, 1\n cmpxchg [rsp+4], ecx\n"
	"test dword ptr [rsp+4], 0x2003\n je 1f\n 1:\n");
GIVEN(sceTinyUserGivesOuter,
	"lea rdi, [rsp+0x40]\n call " FIELD_IMPORT "@PLT\n lea rdi, [rsp+0x60]\n xor edx, edx\n"
	"call sceTinyTakesPath@PLT\n test dword ptr [rsp+0x44], 0x2004\n je 1f\n"
	"1: mov rdi, rsp\n call sceTinyTakesPath@PLT\n"
	"test dword ptr [rsp+0x44], 0x2005\n je 2f\n 2:\n");
GIVEN(sceTinyUserCallsOuter,
	"lea rdi, [rsp+0x40]\n call " FIELD_IMPORT "@PLT\n mov rdi, rsp\n"
	"call sceTinyUserWritesOther\n test dword ptr [rsp+0x44], 0x2006\n je 1f\n"
	"1: mov rdi, rsp\n call sceTinyUserWritesFar\n"
	"test dword ptr [rsp+0x44], 0x2007\n je 2f\n 2:\n");
GIVEN(sceTinyUserJumpsOuter,
	"lea rdi, [rsp+0x40]\n call " FIELD_IMPORT "@PLT\n xor edx, edx\n mov rdi, rsp\n call [rbx]\n"
	"test dword ptr [rsp+0x44], 0x2008\n je 1f\n 1:\n");
GIVEN(sceTinyUserTable,
	"mov rdi, rsp\n call sceTinyUserJumps\n test dword ptr [rsp+4], 0x2009\n"
	"je 1f\n 1:\n");
GIVEN(sceTinyUserStores,
	"lea rax, [rsp+0x20]\n mov [rsp+0x60], rax\n lea rdi, [rsp+0x60]\n"
	"call sceTinyTakesPath@PLT\n test dword ptr [rsp+4], 0x200a\n je 1f\n"
	"1: mov rax, rsp\n mov [rsp+0x60], rax\n lea rdi, [rsp+0x60]\n"
	"call sceTinyTakesPath@PLT\n test dword ptr [rsp+4], 0x200b\n je 2f\n 2:\n");
GIVEN(sceTinyUserStoresAndCalls,
	"mov rax, rsp\n mov [rsp+0x60], rax\n lea rdi, [rsp+0x60]\n"
	"call sceTinyUserWritesThrough\n test dword ptr [rsp+4], 0x200c\n je 1f\n 1:\n");
GIVEN(sceTinyUserGivesTwice,
	"mov rdi, rsp\n mov rsi, rsp\n call sceTinyUserTakesTwo\n");
GIVEN(sceTinyUserIndex,
	"mov dword ptr [rsp+rbx*4], 0\n test dword ptr [rsp+4], 0x200e\n je 1f\n 1:\n");
GIVEN(sceTinyUserMasks,
	"mov ecx, [rsp+4]\n and ecx, 0xffffbfff\n mov [rsp+0x30], ecx\n"
	"mov eax, [rsp+4]\n and eax, 0xffff00\n mov [rsp+0x34], eax\n"
	"and dword ptr [rsp+4], 0x2010\n je 1f\n 1:\n");
GIVEN(sceTinyUserSigns,
	"movsx ecx, byte ptr [rsp+4]\n test rcx, rcx\n js 1f\n 1: test ecx, ecx\n"
	"js 2f\n 2: movsx rdx, byte ptr [rsp+4]\n test rdx, rdx\n js 3f\n"
	"3: movzx eax, byte ptr [rsp+4]\n test eax, eax\n js 4f\n"
	"4: movsx si, byte ptr [rsp+4]\n test si, si\n js 5f\n 5: test esi, esi\n"
	"js 6f\n 6: movsx r8d, word ptr [rsp+4]\n test r8b, r8b\n js 7f\n"
	"7: test r8d, r8d\n js 8f\n 8:\n");
GIVEN(sceTinyUserCompares,
	"movsx ecx, byte ptr [rsp+4]\n cmp rcx, -2\n je 1f\n 1: cmp ecx, -2\n je 2f\n"
	"2: cmp ecx, 0xfe\n je 2f\n"
	"2: movzx edx, byte ptr [rsp+4]\n cmp edx, 0x125\n je 3f\n 3: cmp edx, 0x25\n"
	"je 4f\n 4: cmp byte ptr [rsp+5], 0x26\n je 5f\n 5: mov byte ptr [rsp+5], 0\n"
	"cmp dword ptr [rsp+4], 0x27\n je 6f\n 6: cmp byte ptr [rsp+4], 0x28\n je 7f\n"
	"7:\n");
GIVEN(sceTinyUserReuses,
	"mov ecx, [rsp+4]\n mov ebx, ecx\n call sceTinyUserNothing\n"
	"test ecx, 0x2011\n je 1f\n 1: test ebx, 0x2012\n je 2f\n 2:\n");
GIVEN(sceTinyUserWays,
	"mov ecx, [rsp+4]\n mov edx, [rsp+4]\n mov rax, rsp\n test ebx, ebx\n je 1f\n"
	"mov ecx, [rsp+8]\n mov edx, [rsp+4]\n lea rax, [rsp+0x20]\n"
	"1: test ecx, 0x2013\n je 2f\n 2: test edx, 0x2014\n je 3f\n"
	"3: test dword ptr [rax+4], 0x2015\n je 4f\n 4:\n");
GIVEN(sceTinyUserMoves,
	"mov ecx, [rsp+4]\n mov edx, [rsp+4]\n mov esi, [rsp+4]\n mov eax, [rsp+8]\n"
	"test ebx, ebx\n cmove ecx, esi\n cmove edx, eax\n test ecx, 0x2016\n je 1f\n"
	"1: test edx, 0x2017\n je 2f\n 2:\n");
GIVEN(sceTinyUserOthers,
	"mov ecx, [rsp+4]\n mov edx, ebx\n test ecx, edx\n je 1f\n 1: test ecx, ecx\n"
	"inc edx\n js 2f\n 2:\n");
GIVEN(sceTinyUserBytes,
	"mov eax, [rsp+4]\n test ah, 0x20\n je 1f\n 1: mov ah, 1\n test eax, 0x2018\n"
	"je 2f\n 2: mov ecx, [rsp+4]\n mov cl, 1\n test ecx, 0x2019\n je 3f\n 3:\n");
GIVEN(sceTinyUserThread,
	"mov dword ptr fs:[rsp+4], 0\n test dword ptr fs:[rsp+4], 0x201a\n je 1f\n"
	"1: test dword ptr [rsp+4], 0x201b\n je 2f\n 2:\n");
GIVEN(sceTinyUserTails,
	"mov rdi, rsp\n call sceTinyUserTailOther\n test dword ptr [rsp+4], 0x201c\n"
	"je 1f\n 1: mov rdi, rsp\n call sceTinyUserTailField\n"
	"test dword ptr [rsp+4], 0x201d\n je 2f\n 2:\n");
GIVEN(sceTinyUserTailsPart,
	"mov rdi, rsp\n call sceTinyUserTailPart\n test dword ptr [rsp+4], 0x201e\n"
	"je 1f\n 1:\n");
GIVEN(sceTinyUserReturned,
	"mov rdi, rsp\n call sceTinyUserReturns\n test dword ptr [rsp+4], 0x201f\n"
	"je 1f\n 1: mov dword ptr [rax+4], 0\n test dword ptr [rsp+4], 0x2020\n"
	"je 2f\n 2:\n");
GIVEN(sceTinyUserLeftOver,
	"mov rdi, rsp\n call sceTinyUserNothing\n mov dword ptr [rdi+4], 0\n"
	"test dword ptr [rsp+4], 0x2021\n je 1f\n 1:\n");
GIVEN(sceTinyUserLeftIn,
	"call sceTinyTakesPath@PLT\n test dword ptr [rsp+4], 0x2022\n je 1f\n"
	"1: mov rdi, rsp\n call sceTinyUserNothing\n call sceTinyTakesPath@PLT\n"
	"test dword ptr [rsp+4], 0x2023\n je 2f\n 2:\n");
GIVEN(sceTinyUserSystem,
	"mov eax, 20\n xor edi, edi\n syscall\n test dword ptr [rsp+4], 0x2024\n"
	"je 1f\n 1: mov eax, 20\n mov rdi, rsp\n syscall\n"
	"test dword ptr [rsp+4], 0x2025\n je 2f\n 2:\n");
GIVEN(sceTinyUserGlobal,
	"lea rdi, [rip+field_user_global]\n call " FIELD_IMPORT "@PLT\n"
	"test dword ptr [rip+field_user_global+4], 0x2026\n je 1f\n 1:\n");
GIVEN(sceTinyUserBelow,
	"sub rsp, 0x40\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n add rsp, 0x40\n"
	"xor eax, eax\n xor edx, edx\n"
	"test dword ptr [rsp-0x3c], 0x2027\n je 1f\n 1: xor edi, edi\n"
	"call sceTinyTakesPath@PLT\n test dword ptr [rsp-0x3c], 0x2028\n je 2f\n 2:\n");
GIVEN(sceTinyUserPushes,
	"push rbx\n push rbx\n call sceTinyUserWritesStack\n add rsp, 0x10\n"
	"test dword ptr [rsp+4], 0x2030\n je 1f\n"
	"1: mov rax, rsp\n push rax\n push rax\n call sceTinyUserWritesStack\n add rsp, 0x10\n"
	"test dword ptr [rsp+4], 0x2031\n je 2f\n 2:\n");
GIVEN(sceTinyUserLeaves,
	"mov rsi, rsp\n xor edi, edi\n call sceTinyTakesPath@PLT\n"
	"test dword ptr [rsp+4], 0x2032\n je 1f\n 1:\n");
GIVEN(sceTinyUserLoosens,
	"test ebx, ebx\n je 1f\n mov [rbx], rsp\n 1: xor edi, edi\n"
	"call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x2040\n je 2f\n 2:\n");
GIVEN(sceTinyUserGivesInside,
	"lea rdi, [rsp+0x10]\n call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x2041\n je 1f\n 1:\n");
GIVEN(sceTinyUserStoresFirst,
	"call sceTinyUserCallsPath\n" "test dword ptr [rsp+4], 0x2042\n je 1f\n 1:\n"
	"mov [rbx], rsp\n xor edi, edi\n xor esi, esi\n xor edx, edx\n xor ecx, ecx\n"
	"xor r8d, r8d\n xor r9d, r9d\n call sceTinyUserCallsPath\n" "test dword ptr [rsp+4], 0x2043\n je 2f\n 2:\n");
GIVEN(sceTinyUserGivesNear,
	"lea rdi, [rsp+rbx*4]\n call sceTinyUserWritesFirst\n" "test dword ptr [rsp+4], 0x2044\n je 1f\n 1:\n");
GIVEN(sceTinyUserLoadsBack,
	"mov [rbx], rsp\n mov rdi, [rbx+8]\n call sceTinyUserWritesFirst\n" "test dword ptr [rsp+4], 0x2045\n je 1f\n 1:\n");
GIVEN(sceTinyUserLeftTo,
	"mov rdi, rsp\n call sceTinyUserNothing\n call sceTinyUserWritesFirst\n" "test dword ptr [rsp+4], 0x2046\n je 1f\n 1:\n");
GIVEN(sceTinyUserLetsStore,
	"mov rdi, rsp\n call sceTinyUserStoresIt\n xor edi, edi\n"
	"call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x2047\n je 1f\n 1:\n");
GIVEN(sceTinyUserJumpsBack,
	"mov rdi, rsp\n call sceTinyUserPushed\n" "test dword ptr [rsp+4], 0x204b\n je 1f\n 1:\n");
GIVEN(sceTinyUserMovesBack,
	"mov rdi, rsp\n call sceTinyUserMoved\n" "test dword ptr [rsp+4], 0x204c\n je 1f\n 1:\n");
GIVEN(sceTinyUserTailsOff,
	"mov rdi, rsp\n call sceTinyUserTailOff\n" "test dword ptr [rsp+4], 0x204d\n je 1f\n 1:\n");
GIVEN(sceTinyUserLeftNot,
	"mov rdi, rsp\n call sceTinyUserNothing\n xor edi, edi\n"
	"call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x204e\n je 1f\n 1:\n");
GIVEN(sceTinyUserHigh,
	"mov ah, [rsp+4]\n test al, 0x49\n je 1f\n 1:\n");
GIVEN(sceTinyUserWidens,
	"mov ecx, [rsp+4]\n test ebx, ebx\n je 1f\n movzx ecx, byte ptr [rsp+4]\n"
	"1: test ecx, 0x204a\n je 2f\n 2:\n");
FUNCTION(sceTinyUserRealigns,
	"push rbp\n mov rbp, rsp\n and rsp, -0x20\n sub rsp, 0x40\n"
	"mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n lea rsp, [rbp-0x100]\n"
	"and rsp, -0x20\n sub rsp, 0x40\n" "test dword ptr [rsp+4], 0x2048\n je 1f\n 1:\n" "leave\n ret");

HANDED(sceTinyUserBackWrites,
	"mov dword ptr [rax+4], 0\n" "test dword ptr [rsp+4], 0x3001\n je 1f\n 1:\n");
HANDED(sceTinyUserBackWritesOn,
	"mov dword ptr [rax+8], 0\n" "test dword ptr [rsp+4], 0x3002\n je 1f\n 1:\n");
HANDED(sceTinyUserBackIndexes,
	"xor ecx, ecx\n mov dword ptr [rcx+rax], 0\n" "test dword ptr [rsp+4], 0x3003\n je 1f\n 1:\n");
HANDED(sceTinyUserBackMade,
	"lea rcx, [rax+4]\n add rcx, 0\n mov dword ptr [rcx], 0\n" "test dword ptr [rsp+4], 0x3004\n je 1f\n 1:\n");
HANDED(sceTinyUserBackKept,
	"mov r12, rax\n lea rdi, [rsp]\n call " FIELD_IMPORT "@PLT\n" "test dword ptr [rsp+4], 0x3005\n je 1f\n 1:\n" "mov dword ptr [r12+4], 0\n" "test dword ptr [rsp+4], 0x3006\n je 2f\n 2:\n");
HANDED(sceTinyUserBackSpilled,
	"mov [rsp+0x60], rax\n lea rdi, [rsp]\n call " FIELD_IMPORT "@PLT\n mov rcx, [rsp+0x60]\n" "test dword ptr [rsp+4], 0x3007\n je 1f\n 1:\n" "mov dword ptr [rcx+4], 0\n" "test dword ptr [rsp+4], 0x3008\n je 2f\n 2:\n");
HANDED(sceTinyUserBackGiven,
	"mov rdi, rax\n xor edx, edx\n call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x3009\n je 1f\n 1:\n");
HANDED(sceTinyUserBackSecond,
	"xor edi, edi\n call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x300a\n je 1f\n 1:\n");
HANDED(sceTinyUserBackUnused,
	"xor edi, edi\n xor edx, edx\n call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x300b\n je 1f\n 1:\n" "mov eax, 0\n mov dword ptr [rax], 0\n" "test dword ptr [rsp+4], 0x300c\n je 2f\n 2:\n");
HANDED(sceTinyUserBackTested,
	"test eax, eax\n js 3f\n" "test dword ptr [rsp+4], 0x300d\n je 1f\n 1:\n" "3:\n");
HANDED(sceTinyUserBackToRead,
	"mov rdi, rax\n call sceTinyUserWritesFirst\n" "test dword ptr [rsp+4], 0x300e\n je 1f\n 1:\n");
HANDED(sceTinyUserBackToNone,
	"mov rdi, rax\n xor edx, edx\n call sceTinyUserNothing\n" "test dword ptr [rsp+4], 0x300f\n je 1f\n 1:\n");
HANDED(sceTinyUserBackSpillsThere,
	"mov rdi, rax\n call sceTinyUserSpills\n" "test dword ptr [rsp+4], 0x3010\n je 1f\n 1:\n");
HANDED(sceTinyUserBackOfRead,
	"mov rdi, rsp\n call sceTinyUserReturns\n mov r12, rax\n lea rdi, [rsp]\n call " FIELD_IMPORT "@PLT\n" "test dword ptr [rsp+4], 0x3011\n je 1f\n 1:\n" "mov dword ptr [r12+4], 0\n" "test dword ptr [rsp+4], 0x3012\n je 2f\n 2:\n");
HANDED(sceTinyUserBackOfTable,
	"mov rdi, rsp\n call sceTinyUserJumps\n mov r12, rax\n lea rdi, [rsp]\n call " FIELD_IMPORT "@PLT\n" "test dword ptr [rsp+4], 0x3013\n je 1f\n 1:\n" "mov dword ptr [r12+4], 0\n" "test dword ptr [rsp+4], 0x3014\n je 2f\n 2:\n");
HANDED(sceTinyUserBackVector,
	"movq xmm0, rax\n xor edx, edx\n xor edi, edi\n call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x3015\n je 1f\n 1:\n");
HANDED(sceTinyUserBackSystem,
	"mov rdi, rax\n mov eax, 20\n syscall\n" "test dword ptr [rsp+4], 0x3016\n je 1f\n 1:\n");
HANDED(sceTinyUserBackPart,
	"mov al, 1\n mov byte ptr [rax], 0\n" "test dword ptr [rsp+4], 0x3017\n je 1f\n 1:\n");
HANDED(sceTinyUserBackPasses,
	"mov rdi, rax\n call sceTinyUserSame\n mov r12, rax\n" "test dword ptr [rsp+4], 0x3018\n je 1f\n 1:\n" "mov dword ptr [r12], 0\n" "test dword ptr [rsp+4], 0x3019\n je 2f\n 2:\n");
HANDED(sceTinyUserBackOneWay,
	"mov rcx, rbx\n test ebx, ebx\n je 1f\n mov rcx, rax\n 1: mov dword ptr [rcx], 0\n" "test dword ptr [rsp+4], 0x301a\n je 2f\n 2:\n");
GIVEN(sceTinyUserNearTakes,
	"lea rdi, [rsp+0x60]\n lea rsi, [rsp+rbx*4]\n call sceTinyUserWritesSecond\n" "test dword ptr [rsp+4], 0x301b\n je 1f\n 1:\n");
GIVEN(sceTinyUserInsideNear,
	"mov rdi, rsp\n lea rsi, [rsp+rbx*4]\n call sceTinyUserTestsNear\n");
GIVEN(sceTinyUserPair,
	"mov rsi, rsp\n xor edi, edi\n xor edx, edx\n call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x301e\n je 1f\n 1:\n");
FUNCTION(sceTinyUserStoresBefore,
	"push rbx\n sub rsp, 0x80\n mov [rdi], rsp\n mov rdi, rsp\n"
	"call " FIELD_IMPORT "@PLT\n xor edi, edi\n xor edx, edx\n"
	"call sceTinyTakesPath@PLT\n test dword ptr [rsp+4], 0x301f\n je 1f\n 1:\n"
	"add rsp, 0x80\n pop rbx\n ret");
FUNCTION(sceTinyUserBackBefore,
	"push r12\n sub rsp, 0x80\n mov rdi, rsp\n call sceTinyTakesPath@PLT\n"
	"mov r12, rax\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n"
	"test dword ptr [rsp+4], 0x3020\n je 1f\n 1: mov dword ptr [r12+4], 0\n"
	"test dword ptr [rsp+4], 0x3021\n je 2f\n 2:\n add rsp, 0x80\n pop r12\n ret");

GIVEN(sceTinyUserBackTailsPart,
	"mov rdi, rsp\n call sceTinyUserFillsTailPart\n test dword ptr [rsp+4], 0x302c\n"
	"je 1f\n 1:\n");
HANDED(sceTinyUserBackLeft,
	"mov rdi, rax\n xor edx, edx\n xor eax, eax\n call sceTinyUserNothing\n"
	"mov dword ptr [rdi+4], 0\n test dword ptr [rsp+4], 0x3030\n je 1f\n 1:\n");
HANDED(sceTinyUserBackAgain,
	"xor edx, edx\n xor edi, edi\n call sceTinyTakesPath@PLT\n mov dword ptr [rax], 0\n" "test dword ptr [rsp+4], 0x3022\n je 1f\n 1:\n");
HANDED(sceTinyUserBackStoresThere,
	"mov rdi, rax\n xor edx, edx\n mov rsi, rbx\n call sceTinyUserStoresArgument\n xor eax, eax\n"
	"xor edi, edi\n xor esi, esi\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n xor edx, edx\n xor edi, edi\n"
	"call sceTinyTakesPath@PLT\n" "test dword ptr [rsp+4], 0x3023\n je 1f\n 1:\n");
HANDED(sceTinyUserBackDeep,
	"mov rdi, rax\n xor edx, edx\n call sceTinyUserGoesOn\n" "test dword ptr [rsp+4], 0x3024\n je 1f\n 1:\n");
HANDED(sceTinyUserBackMaybe,
	"xor edx, edx\n test ebx, ebx\n cmovne rax, rbx\n mov dword ptr [rax], 0\n" "test dword ptr [rsp+4], 0x3025\n je 1f\n 1:\n");
HANDED(sceTinyUserBackSystemFourth,
	"mov r10, rax\n xor edx, edx\n xor edi, edi\n mov eax, 20\n syscall\n" "test dword ptr [rsp+4], 0x3026\n je 1f\n 1:\n");
HANDED(sceTinyUserBackThrough,
	"xor edx, edx\n call sceTinyUserNothing\n" "test dword ptr [rsp+4], 0x3027\n je 1f\n 1:\n" "mov dword ptr [rax+4], 0\n" "test dword ptr [rsp+4], 0x3028\n je 2f\n 2:\n");
HANDED(sceTinyUserBackNew,
	"xor edx, edx\n call sceTinyUserNumber\n mov dword ptr [rax], 0\n" "test dword ptr [rsp+4], 0x3029\n je 1f\n 1:\n");
FUNCTION(sceTinyUserBackOwn,
	"push rbx\n push r12\n sub rsp, 0x88\n mov rbx, rdi\n mov rdi, rsp\n"
	"call sceTinyUserBackOwn\n mov r12, rax\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n"
	"test dword ptr [rsp+4], 0x302d\n je 1f\n 1: mov dword ptr [r12+4], 0\n"
	"test dword ptr [rsp+4], 0x302e\n je 2f\n 2: mov rax, rbx\n add rsp, 0x88\n"
	"pop r12\n pop rbx\n ret");
FUNCTION(sceTinyUserBackStack,
	"push rbx\n sub rsp, 0x80\n mov rbx, rsp\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n"
	"mov rsp, rax\n mov dword ptr [rsp+4], 0\n mov rsp, rbx\n"
	"test dword ptr [rsp+4], 0x302f\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
FUNCTION(sceTinyUserBackRecurs,
	"push rbx\n push r12\n sub rsp, 8\n mov rbx, rdi\n dec esi\n je 1f\n"
	"call sceTinyUserBackRecurs\n mov r12, rax\n mov rdi, rbx\n call " FIELD_IMPORT "@PLT\n"
	"test dword ptr [rbx+4], 0x302a\n je 1f\n mov dword ptr [r12+4], 0\n"
	"test dword ptr [rbx+4], 0x302b\n je 1f\n"
	"1: add rsp, 8\n pop r12\n pop rbx\n ret");

/* The functions they call. */
FUNCTION(sceTinyUserStoresArgument, "mov [rsi], rdi\n ret");
FUNCTION(sceTinyUserGoesOn, "sub rsp, 8\n call sceTinyUserWritesFirst\n add rsp, 8\n ret");
FUNCTION(sceTinyUserFillsTailPart,
	"sub rsp, 8\n call " FIELD_IMPORT "@PLT\n add rsp, 8\n mov rbx, rax\n"
	"xor edi, edi\n xor edx, edx\n xor eax, eax\n jmp sceTinyUserPart");
FUNCTION(sceTinyUserNumber, "mov eax, 0x4000\n ret");
FUNCTION(sceTinyUserSpills,
	"push rdi\n sub rsp, 8\n mov rax, [rsp+8]\n mov dword ptr [rax+4], 0\n"
	"add rsp, 0x10\n ret");
FUNCTION(sceTinyUserSame, "mov rax, rdi\n ret");
FUNCTION(sceTinyUserWritesSecond, "mov qword ptr [rsi], 0\n ret");
FUNCTION(sceTinyUserTestsNear,
	"test dword ptr [rdi+4], 0x301c\n je 1f\n 1: mov dword ptr [rsi], 0\n"
	"test dword ptr [rdi+4], 0x301d\n je 2f\n 2: ret");
FUNCTION(sceTinyUserWritesFirst, "mov qword ptr [rdi], 0\n ret");
FUNCTION(sceTinyUserPushed, "push rbx\n ret");
FUNCTION(sceTinyUserMoved, "mov [rsp], rbx\n ret");
FUNCTION(sceTinyUserTailOff, "push rbx\n jmp sceTinyUserNothing");
FUNCTION(sceTinyUserStoresIt, "mov [rip+field_user_global], rdi\n ret");
FUNCTION(sceTinyUserCallsPath,
	"push rbx\n xor edi, edi\n call sceTinyTakesPath@PLT\n pop rbx\n ret");
FUNCTION(sceTinyUserWritesStack, "mov rax, [rsp+8]\n mov dword ptr [rax+4], 0\n ret");
FUNCTION(sceTinyUserWritesFar,
	"mov dword ptr [rdi+0x44], 0\n ret");
FUNCTION(sceTinyUserJumps,
	"mov rax, rdi\n lea rcx, [rip+1f]\n xor edi, edi\n jmp rcx\n"
	"1: mov dword ptr [rax+4], 0\n ret");
FUNCTION(sceTinyUserWritesThrough,
	"mov rax, [rdi]\n mov dword ptr [rax+4], 0\n ret");
FUNCTION(sceTinyUserTakesTwo,
	"test dword ptr [rsi+4], 0x200d\n je 1f\n 1: mov dword ptr [rdi+4], 0\n"
	"test dword ptr [rsi+4], 0x200f\n je 2f\n 2: ret");
FUNCTION(sceTinyUserTailOther,
	"jmp sceTinyUserWritesOther");
FUNCTION(sceTinyUserTailField,
	"jmp sceTinyUserWritesField");
FUNCTION(sceTinyUserTailPart,
	"mov rbx, rdi\n xor edi, edi\n jmp sceTinyUserPart");
FUNCTION(sceTinyUserPart,
	"mov dword ptr [rbx+4], 0\n ret");
FUNCTION(sceTinyUserReturns,
	"mov rax, rdi\n ret");

/* A structure in a frame that is aligned, and the same place once it is aligned again. */
FUNCTION(sceTinyUserAligns,
	"push rbp\n mov rbp, rsp\n and rsp, -0x20\n sub rsp, 0x40\n"
	"mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n"
	"test dword ptr [rsp+4], 0x2029\n je 1f\n"
	"1: mov dword ptr [rbp-0x10], 0\n mov dword ptr [rbp-0x200], 0\n"
	"test dword ptr [rsp+4], 0x202a\n je 2f\n"
	"2: mov dword ptr [rbp-0x40], 0\n test dword ptr [rsp+4], 0x202b\n je 3f\n"
	"3: mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n and rsp, -0x100\n"
	"test dword ptr [rsp+4], 0x202c\n je 4f\n"
	"4: leave\n ret");

/* A function that has the structure of its argument filled, read as its callers call it. FILLS_ARGUMENT
 * leaves no address in a register after the fill; the second argument is in rbp. */
#define FILLS_ARGUMENT(name, body)                                        \
	FUNCTION(name,                                                    \
		"push rbx\n push rbp\n push rbp\n mov rbx, rdi\n mov rbp, rsi\n"  \
		"call " FIELD_IMPORT "@PLT\n xor eax, eax\n xor edx, edx\n"  \
		"xor edi, edi\n xor esi, esi\n xor ecx, ecx\n xor r8d, r8d\n xor r9d, r9d\n" \
		body "\n pop rbp\n pop rbp\n pop rbx\n ret")
#define CALLS(name, body)                                                 \
	FUNCTION(name, "sub rsp, 0x88\n" body "\n add rsp, 0x88\n ret")

/* Its caller stored the address, or did not; or is two calls away; or has the pointer out of memory. */
#define TESTS(number) "test dword ptr [rbx+4], " number "\n je 1f\n 1:"
#define CALLS_MEMORY(number) "call [rip+field_user_global+8]\n" TESTS(number)
CALLS(sceTinyUserStoresOuter,
	"mov [rip+field_user_global+16], rsp\n mov rdi, rsp\n call sceTinyUserFillsStored");
FILLS_ARGUMENT(sceTinyUserFillsStored, CALLS_MEMORY("0x5001"));
CALLS(sceTinyUserKeepsOuter, "mov rdi, rsp\n call sceTinyUserFillsKept");
FILLS_ARGUMENT(sceTinyUserFillsKept, CALLS_MEMORY("0x5006"));
CALLS(sceTinyUserStoresFar,
	"mov [rip+field_user_global+16], rsp\n mov rdi, rsp\n call sceTinyUserBetweenStored");
FUNCTION(sceTinyUserBetweenStored, "add rdi, 8\n jmp sceTinyUserFillsFar");
FILLS_ARGUMENT(sceTinyUserFillsFar, CALLS_MEMORY("0x500a"));
CALLS(sceTinyUserKeepsFar, "mov rdi, rsp\n call sceTinyUserBetweenKept");
FUNCTION(sceTinyUserBetweenKept, "add rdi, 8\n jmp sceTinyUserFillsNear");
FILLS_ARGUMENT(sceTinyUserFillsNear, CALLS_MEMORY("0x500b"));
CALLS(sceTinyUserLoadsOuter, "mov rdi, [rdi]\n call sceTinyUserFillsLoaded");
FILLS_ARGUMENT(sceTinyUserFillsLoaded, CALLS_MEMORY("0x500c"));

/* The second argument is the structure too, another one, or a place that holds its address. */
#define WRITES_SECOND(number)                                             \
	"mov dword ptr [rbp+4], 0\n test dword ptr [rbx+4], " number "\n je 1f\n 1:"
CALLS(sceTinyUserGivesBoth, "mov rdi, rsp\n mov rsi, rsp\n call sceTinyUserFillsBoth");
FILLS_ARGUMENT(sceTinyUserFillsBoth, WRITES_SECOND("0x5002"));
CALLS(sceTinyUserGivesOther, "mov rdi, rsp\n lea rsi, [rsp+0x40]\n call sceTinyUserFillsOne");
FILLS_ARGUMENT(sceTinyUserFillsOne, WRITES_SECOND("0x5007"));
CALLS(sceTinyUserGivesCell,
	"mov [rsp+0x60], rsp\n mov rdi, rsp\n lea rsi, [rsp+0x60]\n call sceTinyUserFillsCell");
FILLS_ARGUMENT(sceTinyUserFillsCell,
	"mov rax, [rbp]\n mov dword ptr [rax+4], 0\n test dword ptr [rbx+4], 0x5017\n je 1f\n 1:");

/* Nothing in the image calls these. */
FILLS_ARGUMENT(sceTinyUserFillsExported, WRITES_SECOND("0x5008"));
FILLS_ARGUMENT(sceTinyUserFillsAlone,
	"mov [rip+field_user_global], ebp\n test dword ptr [rbx+4], 0x5009\n je 1f\n 1:");

/* Only the function itself calls this one, which is no caller that knows more. */
FILLS_ARGUMENT(sceTinyUserFillsAgain,
	TESTS("0x502e") "lea rdi, [rbx+0x20]\n call sceTinyUserFillsAgain");

/* The structure of the argument is in the image's own data, which any code may write. */
CALLS(sceTinyUserGivesGlobal,
	"lea rdi, [rip+field_user_global]\n call sceTinyUserFillsGlobal\n"
	"test dword ptr [rip+field_user_global+4], 0x502d\n je 1f\n 1:");
FILLS_ARGUMENT(sceTinyUserFillsGlobal, "");

/* The function, or one that it calls, writes the image's data by name, or a thread's: its caller gives
 * it that data, or a structure in the caller's frame. */
#define WRITES_DATA "mov dword ptr [rip+field_user_global+4], 0\n"
#define WRITES_THREAD "mov dword ptr fs:[0x10], 0\n"
#define GIVES_DATA(name, to) CALLS(name, "lea rdi, [rip+field_user_global]\n call " #to)
#define GIVES_FRAME(name, to) CALLS(name, "mov rdi, rsp\n call " #to)
GIVES_DATA(sceTinyUserGivesData, sceTinyUserFillsData);
FILLS_ARGUMENT(sceTinyUserFillsData, WRITES_DATA TESTS("0x5030"));
GIVES_FRAME(sceTinyUserGivesFrame, sceTinyUserFillsFrame);
FILLS_ARGUMENT(sceTinyUserFillsFrame, WRITES_DATA TESTS("0x5031"));
FUNCTION(sceTinyUserWritesData, WRITES_DATA "ret");
GIVES_DATA(sceTinyUserGivesDataOn, sceTinyUserFillsDataOn);
FILLS_ARGUMENT(sceTinyUserFillsDataOn, "call sceTinyUserWritesData\n" TESTS("0x5032"));
GIVES_DATA(sceTinyUserGivesThread, sceTinyUserFillsThread);
FILLS_ARGUMENT(sceTinyUserFillsThread, WRITES_THREAD TESTS("0x5033"));
GIVES_FRAME(sceTinyUserGivesNoThread, sceTinyUserFillsNoThread);
FILLS_ARGUMENT(sceTinyUserFillsNoThread, WRITES_THREAD TESTS("0x5034"));
/* The function hands the data's address to one that writes through it. */
FUNCTION(sceTinyUserWritesAt, "mov dword ptr [rdi+4], 0\n ret");
GIVES_DATA(sceTinyUserGivesDataFar, sceTinyUserFillsDataFar);
FILLS_ARGUMENT(sceTinyUserFillsDataFar,
	"lea rdi, [rip+field_user_global]\n call sceTinyUserWritesAt\n" TESTS("0x5043"));
GIVES_FRAME(sceTinyUserGivesFrameFar, sceTinyUserFillsFrameFar);
FILLS_ARGUMENT(sceTinyUserFillsFrameFar,
	"lea rdi, [rip+field_user_global]\n call sceTinyUserWritesAt\n" TESTS("0x5044"));

/* A write at a multiple of a number out of memory, where the caller stored the address and where not. */
#define WRITES_SCALED(number)                                             \
	"mov rax, [rip+field_user_global+8]\n mov dword ptr [rax*8+4], 0\n" TESTS(number)
CALLS(sceTinyUserStoresScaled,
	"mov [rip+field_user_global+16], rsp\n mov rdi, rsp\n call sceTinyUserFillsScaled");
FILLS_ARGUMENT(sceTinyUserFillsScaled, WRITES_SCALED("0x5041"));
GIVES_FRAME(sceTinyUserKeepsScaled, sceTinyUserFillsUnscaled);
FILLS_ARGUMENT(sceTinyUserFillsUnscaled, WRITES_SCALED("0x5042"));

/* Two functions that call each other, each time with another address. */
#define GROWS(name, other, body)                                          \
	FUNCTION(name,                                                    \
		"push rbx\n mov rbx, rdi\n call sceTinyTakesPath@PLT\n" body \
		"lea rdi, [rbx+0x20]\n call " #other "\n pop rbx\n ret")
GROWS(sceTinyUserGrows, sceTinyUserGrowsBack, "test dword ptr [rbx+4], 0x502f\n je 1f\n 1: ");
GROWS(sceTinyUserGrowsBack, sceTinyUserGrows, "");

/* The direction of a string instruction. */
#define COPIES(name, before, number)                                      \
	GIVEN(name, "lea rdi, [rsp+0x10]\n mov rsi, rsp\n mov ecx, 0x10\n" before \
		"rep movsb\n cld\n test dword ptr [rsp+4], " number "\n je 1f\n 1:\n")
COPIES(sceTinyUserCopiesDown, "std\n", "0x5012");
COPIES(sceTinyUserCopiesUp, "", "0x5013");
COPIES(sceTinyUserCopiesEither, "push rbx\n popfq\n", "0x5014");

/* A write that one way alone makes: in a function that is called, and in the one that has the structure. */
#define HELPED(name, helper, number)                                      \
	GIVEN(name, "mov rdi, rsp\n mov esi, ebx\n call " #helper "\n"     \
		"test dword ptr [rsp+4], " number "\n je 1f\n 1:\n")
HELPED(sceTinyUserResets, sceTinyUserResetsField, "0x5020");
FUNCTION(sceTinyUserResetsField, "test rdi, rdi\n je 1f\n mov dword ptr [rdi+4], 0\n 1: ret");
HELPED(sceTinyUserResetsNext, sceTinyUserResetsOther, "0x5021");
FUNCTION(sceTinyUserResetsOther, "test rdi, rdi\n je 1f\n mov dword ptr [rdi+8], 0\n 1: ret");
HELPED(sceTinyUserCallsMaybe, sceTinyUserMaybeWrites, "0x5028");
FUNCTION(sceTinyUserMaybeWrites,
	"test esi, esi\n je 1f\n mov dword ptr [rdi+4], 0\n"
	"1: test dword ptr [rdi+4], 0x5023\n je 2f\n 2: ret");
HELPED(sceTinyUserCallsAway, sceTinyUserGoesAway, "0x502b");
FUNCTION(sceTinyUserGoesAway, "test esi, esi\n je 1f\n push rsi\n ret\n 1: ret");
HELPED(sceTinyUserCallsInside, sceTinyUserCallsItself, "0x502c");
FUNCTION(sceTinyUserCallsItself,
	"test esi, esi\n je 1f\n sub rsp, 8\n dec esi\n call sceTinyUserCallsItself\n"
	"add rsp, 8\n 1: ret");
GIVEN(sceTinyUserWritesOwn,
	"test ebx, ebx\n je 1f\n mov dword ptr [rsp+4], 0\n"
	"1: test dword ptr [rsp+4], 0x5024\n je 2f\n 2:\n");
GIVEN(sceTinyUserIndexesOwn,
	"test ebx, ebx\n je 1f\n mov dword ptr [rsp+rbx*4], 0\n"
	"1: test dword ptr [rsp+4], 0x5025\n je 2f\n 2:\n");

/* What the function that has the structure in its frame writes on one way: zero, by the ways a compiler
 * has for it, another value, or a zero over a part of the field. */
#define ONE_WAY(name, writes, number)                                     \
	GIVEN(name, "test ebx, ebx\n je 1f\n" writes "\n"                 \
		"1: test dword ptr [rsp+4], " number "\n je 2f\n 2:\n")
#define ZERO "vxorps xmm0, xmm0, xmm0\n"
#define STORE "vmovups [rsp], ymm0"
ONE_WAY(sceTinyUserMarks, "mov dword ptr [rsp+4], 0x5035", "0x5035");
ONE_WAY(sceTinyUserAddsBits, "or dword ptr [rsp+4], 0x5036", "0x5036");
ONE_WAY(sceTinyUserZeroVector, ZERO STORE, "0x5037");
ONE_WAY(sceTinyUserZeroOld, "xorps xmm0, xmm0\n movups [rsp], xmm0", "0x5038");
ONE_WAY(sceTinyUserZeroHalf, "xorps xmm0, xmm0\n" STORE, "0x5039");
ONE_WAY(sceTinyUserLoadsVector, ZERO "vmovups xmm0, [rsp+0x20]\n" STORE, "0x503a");
ONE_WAY(sceTinyUserZeroRegister, "xor ecx, ecx\n mov [rsp+4], ecx", "0x503b");
ONE_WAY(sceTinyUserOtherRegister, "mov [rsp+4], ebx", "0x503c");
ONE_WAY(sceTinyUserNumberRegister, "mov ecx, 0x503c\n mov [rsp+4], ecx", "0x5048");
ONE_WAY(sceTinyUserHighByte, "mov eax, 0x5200\n mov [rsp+4], ah", "0x52");
ONE_WAY(sceTinyUserLowByte, "mov eax, 0x5300\n mov [rsp+4], al", "0x53");
ONE_WAY(sceTinyUserZeroPart, "mov word ptr [rsp+4], 0", "0x503d");
ONE_WAY(sceTinyUserZeroMasked, ZERO "vmovups zmmword ptr [rsp] {k1}, zmm0", "0x503e");
ONE_WAY(sceTinyUserZeroThenCall, ZERO "call sceTinyUserNothing\n" STORE, "0x503f");
ONE_WAY(sceTinyUserZeroOneWay, "cmp ebx, 5\n je 3f\n" ZERO "3: " STORE, "0x5040");
ONE_WAY(sceTinyUserOtherVector, "vxorps xmm0, xmm0, xmm1\n" STORE, "0x5045");
ONE_WAY(sceTinyUserZeroThenSystem, ZERO "xor edi, edi\n syscall\n" STORE, "0x5046");
GIVEN(sceTinyUserComparesFirst, "cmp dword ptr [rsp+4], 0\n je 1f\n 1:\n");
GIVEN(sceTinyUserComparesZero,
	"test ebx, ebx\n je 1f\n mov dword ptr [rsp+4], 0\n"
	"1: cmp dword ptr [rsp+4], 0\n je 2f\n"
	"2: cmp dword ptr [rsp+4], 0x5047\n je 3f\n 3:\n");

/* The import is called on one way, and something else has the structure on the other: the code itself,
 * another import, or another import before the code clears it. */
#define EITHER(name, other, after, number)                                \
	FUNCTION(name,                                                    \
		"push rbx\n sub rsp, 0x80\n mov ebx, edi\n test ebx, ebx\n je 1f\n" \
		"mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov ecx, [rsp+4]\n jmp 2f\n" \
		"1: " other "\n mov ecx, [rsp+4]\n 2: " after                  \
		"test ebx, ebx\n jne 3f\n test dword ptr [rsp+4], " number "\n je 3f\n" \
		"3: add rsp, 0x80\n pop rbx\n ret")
#define TAKES_IT "mov rdi, rsp\n call sceTinyTakesPath@PLT\n"
EITHER(sceTinyUserOtherFills, TAKES_IT, "", "0x5003");
EITHER(sceTinyUserOtherLoaded, TAKES_IT, "test ecx, 0x5027\n je 4f\n 4: ", "0x5029");
EITHER(sceTinyUserOtherClears, "mov dword ptr [rsp+4], 0", "", "0x5022");
EITHER(sceTinyUserOtherThenClears, TAKES_IT "mov dword ptr [rsp+4], 0", "", "0x5026");
EITHER(sceTinyUserOtherMayClear, TAKES_IT "xor eax, eax\n cmpxchg [rsp+4], ebx", "", "0x502a");

/* The compiler's own code for a function that has the structure of its argument filled. */
struct FieldUserPad {
	uint32_t first, buttons, more[4];
};
struct FieldUserOwner {
	uint32_t first;
	struct FieldUserPad pad;
};
extern int32_t field_user_import(struct FieldUserPad *) __asm__(FIELD_IMPORT);
__attribute__((visibility("hidden"))) struct FieldUserPad *field_user_kept;

__attribute__((noinline)) static int fills_member(struct FieldUserOwner *o, struct FieldUserPad *p) {
	field_user_import(p);
	o->pad.buttons = 0;
	return (p->buttons & 0x5101) != 0;
}
int sceTinyUserMember(void) {
	struct FieldUserOwner o;
	o.first = 1;
	return fills_member(&o, &o.pad);
}
__attribute__((noinline)) static void resets_kept(void) { field_user_kept->buttons = 0; }
__attribute__((noinline)) static int fills_kept(struct FieldUserPad *p) {
	field_user_import(p);
	resets_kept();
	return (p->buttons & 0x5103) != 0;
}
int sceTinyUserKeeps(void) {
	struct FieldUserPad s;
	field_user_kept = &s;
	return fills_kept(&s);
}
__attribute__((noinline)) static void resets(struct FieldUserPad *p) {
	if (!p)
		return;
	p->buttons = 0;
	__asm__ volatile("" ::: "memory");
}
int sceTinyUserChecks(void) {
	struct FieldUserPad s;
	field_user_import(&s);
	resets(&s);
	return (s.buttons & 0x5104) != 0;
}
/* The structure is the image's own, and the function writes it by its name; or it is its caller's. */
__attribute__((visibility("hidden"))) struct FieldUserPad field_user_pad;
__attribute__((noinline, visibility("hidden"))) int field_user_polls(struct FieldUserPad *p) {
	field_user_import(p);
	field_user_pad.buttons = 0;
	return (p->buttons & 0x5107) != 0;
}
int sceTinyUserPolls(void) { return field_user_polls(&field_user_pad); }
__attribute__((noinline)) static int polls_frame(struct FieldUserPad *p) {
	field_user_import(p);
	field_user_pad.buttons = 0;
	return (p->buttons & 0x5109) != 0;
}
int sceTinyUserPollsFrame(void) {
	struct FieldUserPad s;
	return polls_frame(&s) + (int)s.first;
}
/* A mark of its own where the import failed, and a structure that is cleared there. */
int sceTinyUserFails(void) {
	struct FieldUserPad s;
	if (field_user_import(&s) < 0)
		s.buttons = 0x5108;
	return (s.buttons & 0x5108) != 0;
}
int sceTinyUserFailsClear(void) {
	struct FieldUserPad s;
	if (field_user_import(&s) < 0)
		__builtin_memset(&s, 0, sizeof s);
	__asm__ volatile("" : "+m"(s));
	return (s.buttons & 0x510a) != 0;
}
/* Its two arguments are two structures, and what it calls has neither. */
__attribute__((noinline)) static int fills_one(struct FieldUserPad *p, struct FieldUserPad *other) {
	field_user_import(p);
	other->buttons = 0;
	return (p->buttons & 0x5106) != 0;
}
int sceTinyUserTwo(void) {
	struct FieldUserPad s, other;
	return fills_one(&s, &other) + (int)other.buttons;
}

#include "field_shapes.h"
