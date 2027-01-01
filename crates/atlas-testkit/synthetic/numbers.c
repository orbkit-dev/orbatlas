/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A library whose functions name numbers in each way that a value of a set of constants may cite
 * (atl-107.93), and beside each a shape that names none. Written in assembly, so that each
 * instruction is there whatever the compiler; the shapes are the test's own. Built by
 * src/sce.rs::build_numbers, never read off a console.
 */
#include <stdint.h>

struct NumbersModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct NumbersModuleParam numbers_module_param = {
	sizeof numbers_module_param, 0x3c13f4bf, 1, 0x01000051,
};

/* Read through the GOT, so .got is not empty (src/sce.rs says why). */
extern int32_t gNumbersExternal;
int32_t sceNumbersReadsExternal(void) { return gNumbersExternal; }
/* A call of an import, so there is a .got.plt. */
extern int32_t sceNumbersImported(int32_t value);
int32_t sceNumbersCallsImport(int32_t value) { return sceNumbersImported(value) + 1; }

#define FUNCTION(name, body)                                              \
	__asm__(".text\n.intel_syntax noprefix\n.globl " #name            \
		"\n.p2align 4\n.type " #name ",@function\n" #name         \
		":\n.cfi_startproc\n" body "\nud2\n.cfi_endproc\n.size " #name ",.-" #name \
		"\n.att_syntax\n")

/* The first argument compared, kept in another register, and the second. */
FUNCTION(sceNumbersCompares,
	"push r15\n mov r15d, edi\n"
	"cmp r15d, 0xff\n je 9f\n"
	"test r15d, r15d\n je 9f\n"
	"cmp r15d, -2\n je 9f\n"
	"cmp dil, 0x21\n je 9f\n"
	"cmp esi, 9\n je 9f\n"                             /* the second */
	"cmp dword ptr [rdx+0x38], 2\n ja 9f\n"            /* a range of a field */
	"cmp dword ptr [rdx+0x38], 1\n je 9f\n"
	"cmp dword ptr [rdx+0x3c], 1\n je 9f\n"            /* another field */
	"cmp r15d, 6\n jg 9f\n je 9f\n"                    /* a range, and its bound */
	"cmp r15d, 1\n jb 9f\n"                            /* below 1 is 0 */
	"lea eax, [r15-3]\n cmp eax, 1\n jbe 9f\n"         /* 3 and 4 */
	"cmp eax, 0x10\n je 9f\n"                          /* 0x13 */
	"sub r15d, 0x30\n je 9f\n"                         /* 0x30 */
	"dec r15d\n je 9f\n"                               /* 0x31 */
	"cmp ecx, 0x77\n mov eax, 0\n je 9f\n"
	"cmp r15d, 0x44\n mov r8d, 1\n"                    /* nothing asks about it */
	"9: pop r15\n ret");

/* Bits of the first argument. */
FUNCTION(sceNumbersBits,
	"test edi, 0x100\n je 9f\n"
	"test dil, dil\n js 9f\n"                          /* 0x80 */
	"bt edi, 9\n jb 9f\n"                              /* 0x200 */
	"test edi, 0xfffefffe\n jne 9f\n"                  /* any but 1 and 0x10000 */
	"mov eax, edi\n shr edi, 5\n and edi, 0x800\n"     /* 0x10000 */
	"and eax, 1\n add eax, edi\n"
	"9: ret");

/* The first argument is the number of a bit of a constant; then one more than it; then a copy
 * that has no bound in a mask of 64 bits. */
FUNCTION(sceNumbersMember,
	"cmp edi, 0x10\n ja 9f\n"
	"mov eax, 0x10005\n bt eax, edi\n jae 9f\n"
	"lea ecx, [rdi+1]\n bt eax, ecx\n jae 9f\n"
	"mov ecx, 0x44\n bt ecx, esi\n jae 9f\n"           /* the second argument */
	"9: ret");

/* The first argument whole on one way, and its low seven bits on the other. */
FUNCTION(sceNumbersTwoWays,
	"test esi, esi\n je 1f\n and edi, 0x7f\n"
	"1: cmp edi, 0x1f\n ja 9f\n mov eax, 0x441f\n bt rax, rdi\n jae 9f\n"
	"cmp edi, 0x85\n je 9f\n"                         /* not on the other way */
	"9: ret");

/* The first argument, or on other ways what a call returned, what lies elsewhere, or the second
 * argument, in which case it may be either. */
FUNCTION(sceNumbersOtherWays,
	"push rbx\n push r14\n push r15\n mov ebx, edi\n mov r14d, edi\n mov r15d, edi\n"
	"test edx, edx\n je 1f\n mov r15d, esi\n"
	"call sceNumbersNothing\n mov ebx, eax\n mov r14d, [rip+numbers_kept]\n"
	"1: cmp ebx, 0xb1\n je 9f\n cmp r14d, 0xb2\n je 9f\n cmp r15d, 0xb3\n je 9f\n"
	"9: pop r15\n pop r14\n pop rbx\n ret");

/* A switch whose table lies in the data: 2 goes where any other number goes. */
FUNCTION(sceNumbersSwitch,
	"cmp edi, 4\n ja 9f\n mov eax, edi\n"
	"lea rcx, [rip+numbers_switch]\n movsxd rax, dword ptr [rcx+rax*4]\n"
	"add rax, rcx\n jmp rax\n"
	"1: mov eax, 0x101\n ret\n 2: mov eax, 0x102\n ret\n 3: mov eax, 0x103\n ret\n"
	"4: mov eax, 0x104\n ret\n"
	".section .rodata\n.p2align 2\nnumbers_switch:\n"
	".long 1b-numbers_switch, 2b-numbers_switch, 9f-numbers_switch, 3b-numbers_switch, "
	"4b-numbers_switch\n.text\n"
	"9: xor eax, eax\n ret");

/* The same where the table lies among the code. */
FUNCTION(sceNumbersSwitchInCode,
	"cmp edi, 2\n ja 9f\n mov eax, edi\n"
	"lea rcx, [rip+5f]\n movsxd rax, dword ptr [rcx+rax*4]\n"
	"add rax, rcx\n jmp rax\n"
	"1: mov eax, 0x111\n ret\n 2: mov eax, 0x112\n ret\n 3: mov eax, 0x113\n ret\n"
	".p2align 2\n5: .long 1b-5b, 2b-5b, 3b-5b\n"
	"9: xor eax, eax\n ret");

/* The first argument is the index of a table of addresses; the bound is asked of another copy. */
FUNCTION(sceNumbersIndex,
	"mov r8d, edi\n cmp edi, 3\n jae 9f\n"
	"lea rcx, [rip+numbers_speeds]\n mov eax, [rcx+r8*4]\n mov [rip+numbers_kept], eax\n"
	"9: ret");

/* What is returned comes from a table, by an index that is none of the arguments. */
FUNCTION(sceNumbersReturnsFromTable,
	"push rbx\n xor ebx, ebx\n call sceNumbersNothing\n"
	"dec al\n cmp al, 2\n ja 9f\n movzx eax, al\n"
	"lea rcx, [rip+numbers_speeds]\n mov ebx, [rcx+rax*4]\n"
	"9: mov eax, ebx\n pop rbx\n ret");
FUNCTION(sceNumbersNothing, "ret");
__asm__(".section .rodata\n.p2align 2\nnumbers_speeds:\n .long 0x21, 0x22, 0x23, 0x24\n"
	"numbers_rows:\n .long 0x51, 0, 0x52, 0, 0x53, 0, 0x54, 0\n"
	".local numbers_kept\n.comm numbers_kept,4,4\n.text\n");

/* Three rows of 8 bytes are searched for the first argument; a fourth follows them. */
FUNCTION(sceNumbersSearches,
	"lea rax, [rip+numbers_rows]\n xor ecx, ecx\n"
	"1: cmp dword ptr [rax], edi\n je 9f\n"
	"inc rcx\n add rax, 8\n cmp rcx, 3\n jne 1b\n"
	"lea rax, [rip+numbers_rows]\n"                    /* searched for nothing */
	"9: ret");

/* Numbers that meet in a register before the return, and one that goes nowhere. */
FUNCTION(sceNumbersReturns,
	"push rbx\n test edi, edi\n je 1f\n"
	"mov ebx, 0x31\n test esi, esi\n jne 2f\n"
	"mov ecx, 0x32\n"
	"sete bl\n movzx ebx, bl\n or ebx, 2\n jmp 2f\n"   /* 2 or 3 */
	"1: xor ebx, ebx\n"
	"2: mov eax, ebx\n pop rbx\n ret");

/* What a function returns that is called here is returned. */
FUNCTION(sceNumbersReturnsCalled, "push rax\n call sceNumbersMakes\n pop rcx\n ret");
FUNCTION(sceNumbersDropsCalled, "push rax\n call sceNumbersMakes\n xor eax, eax\n pop rcx\n ret");
FUNCTION(sceNumbersMakes, "mov eax, 0x61\n ret");

/* A number stored through the first argument, and one beside it. */
FUNCTION(sceNumbersStores,
	"mov dword ptr [rdi], 0x71\n mov dword ptr [rdi+8], 0x72\n xor eax, eax\n ret");

/* The first argument handed on: in the register, on the stack, and to a jump; and then the second
 * in its place. */
FUNCTION(sceNumbersHands,
	"push rbp\n mov rbp, rsp\n sub rsp, 0x10\n mov [rbp-4], edi\n"
	"call sceNumbersNothing\n mov esi, [rbp-4]\n xor edi, edi\n call sceNumbersTaken\n"
	"mov esi, [rbp-4]\n leave\n jmp sceNumbersTakenByJump");
FUNCTION(sceNumbersHandsOther, "mov edi, 1\n jmp sceNumbersTaken");
FUNCTION(sceNumbersTaken, "cmp esi, 0x81\n je 1f\n xor eax, eax\n 1: ret");
FUNCTION(sceNumbersTakenByJump, "cmp esi, 0x82\n je 1f\n xor eax, eax\n 1: ret");

/* A number given to a function that takes the set. */
FUNCTION(sceNumbersGives,
	"mov edi, 0x91\n mov esi, 0x92\n jmp sceNumbersCompares");

/* The seventh argument, on the stack. */
FUNCTION(sceNumbersSeventh,
	"push rbp\n mov rbp, rsp\n mov eax, [rbp+0x10]\n cmp eax, 0xa1\n je 1f\n xor eax, eax\n"
	"1: pop rbp\n ret");

/* A switch that was made a table of values: 2 has the value of every other number. The two ways
 * meet; or each returns; or the values are bytes with a sign, and 1 has none. */
__asm__(".section .rodata\n.p2align 3\nnumbers_values:\n .long 50, 61, -1, 99, 12, 77\n"
	"numbers_bytes:\n .byte 5, -1, 7, 0\n.text\n");
FUNCTION(sceNumbersValues,
	"mov eax, -1\n cmp edi, 5\n ja 9f\n mov eax, edi\n"
	"lea rcx, [rip+numbers_values]\n mov eax, [rcx+rax*4]\n"
	"9: ret");
FUNCTION(sceNumbersValuesApart,
	"cmp edi, 5\n ja 1f\n mov edx, edi\n"
	"lea rcx, [rip+numbers_values]\n mov eax, [rcx+rdx*4]\n ret\n"
	"1: mov eax, -1\n ret");
FUNCTION(sceNumbersValuesSigned,
	"cmp edi, 2\n ja 1f\n mov edx, edi\n"
	"lea rcx, [rip+numbers_bytes]\n movsx eax, byte ptr [rcx+rdx]\n ret\n"
	"1: mov eax, -1\n ret");
/* The values are addresses that the loader fills in, and 1 has the one of every other number; or
 * every other number has none. The third table has a word that another module fills. */
__asm__(".section .data.rel.ro,\"aw\"\n.p2align 3\nnumbers_texts:\n"
	" .quad numbers_rows, numbers_bytes, numbers_values\nnumbers_mixed:\n"
	" .quad numbers_rows, gNumbersExternal, numbers_values\n.text\n");
FUNCTION(sceNumbersTexts,
	"lea rax, [rip+numbers_bytes]\n cmp edi, 2\n ja 9f\n mov eax, edi\n"
	"lea rcx, [rip+numbers_texts]\n mov rax, [rcx+rax*8]\n"
	"jmp 8f\n 9: nop\n 8: ret");
FUNCTION(sceNumbersTextsOrNone,
	"cmp edi, 2\n ja 9f\n mov edx, edi\n"
	"lea rcx, [rip+numbers_texts]\n mov rax, [rcx+rdx*8]\n ret\n"
	"9: xor eax, eax\n ret");
FUNCTION(sceNumbersTextsElsewhere,
	"cmp edi, 2\n ja 9f\n mov esi, edi\n"
	"lea rcx, [rip+numbers_mixed]\n mov rax, [rcx+rsi*8]\n ret\n"
	"9: xor eax, eax\n ret");
/* The value is tested behind the load, and every other number goes to the error at once. */
FUNCTION(sceNumbersValuesTested,
	"cmp edi, 5\n ja 9f\n mov esi, edi\n"
	"lea rcx, [rip+numbers_values]\n mov eax, [rcx+rsi*4]\n test eax, eax\n js 9f\n ret\n"
	"9: mov eax, -22\n ret");

/* One bit of the first argument, its low byte, or that byte with its sign, handed to a function that
 * compares and searches more than it can be. */
FUNCTION(sceNumbersHandsBit, "and edi, 1\n jmp sceNumbersTakesPart");
FUNCTION(sceNumbersHandsByte, "movzx edi, dil\n jmp sceNumbersTakesPart");
FUNCTION(sceNumbersHandsSigned, "movsx edi, dil\n jmp sceNumbersTakesPart");
FUNCTION(sceNumbersTakesPart,
	"cmp edi, 0xe01\n je 9f\n cmp edi, 0x35\n je 9f\n cmp edi, -2\n je 9f\n"
	"lea rdx, [rip+numbers_wide]\n xor ecx, ecx\n"
	"1: cmp dword ptr [rdx+rcx*4], edi\n je 9f\n inc rcx\n cmp rcx, 2\n jne 1b\n"
	"9: ret");
__asm__(".section .rodata\n.p2align 2\nnumbers_wide:\n .long 0xe01, 0x36\n.text\n");

/* Bits of the first argument held to a number, and bits that nothing is asked of. */
FUNCTION(sceNumbersMasks,
	"mov eax, edi\n and eax, 0x30\n cmp eax, 0x20\n je 9f\n"
	"mov ecx, edi\n and ecx, 0xc\n cmp ecx, 0\n je 9f\n"
	"test dil, 0xf\n jne 9f\n"
	"mov edx, edi\n and edx, 7\n lea eax, [rdx+rdx*2]\n"
	"9: ret");

/* What is returned is what was made, or that after a sum or a cut. */
FUNCTION(sceNumbersChanges,
	"cmp esi, 0xd1\n je 1f\n cmp esi, 0xd2\n je 2f\n cmp esi, 0xd3\n je 3f\n"
	"cmp esi, 0xd4\n je 4f\n cmp esi, 0xd5\n je 5f\n cmp esi, 0xd6\n je 6f\n"
	"mov eax, 0x62\n add eax, edi\n ret\n"
	"1: mov eax, 0x163\n movzx eax, al\n ret\n"
	"2: mov eax, 0x64\n movzx eax, al\n ret\n"
	"3: mov cl, -2\n movsx eax, cl\n ret\n"
	"4: mov cl, -3\n movzx eax, cl\n ret\n"
	"5: xor eax, eax\n mov al, 0x65\n ret\n"
	"6: mov eax, edi\n mov al, 0x66\n ret");

/* Two bytes of what the first argument points to. */
FUNCTION(sceNumbersStoresBytes,
	"mov byte ptr [rdi], 0x74\n mov byte ptr [rdi+1], 0x75\n xor eax, eax\n ret");

FUNCTION(sceNumbersCallsSearch, "push rax\n call sceNumbersSearches\n pop rcx\n ret");
FUNCTION(sceNumbersCallsTwice, "push rax\n call sceNumbersCallsSearch\n pop rcx\n ret");
