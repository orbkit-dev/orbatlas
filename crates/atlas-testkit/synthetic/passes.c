/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * Functions that give their parameters to a system call, and with PASSES_USER a library that calls
 * them: for what a source of a parameter may cite in another image (atl-107.92). Written in
 * assembly, so that each function differs from the first one in one thing; the shapes and the
 * number of the system call are the test's own. Built by src/sce.rs::build_passes and
 * build_passes_user, never read off a console.
 */
#include <stdint.h>

struct PassesModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct PassesModuleParam passes_module_param = {
	sizeof passes_module_param, 0x3c13f4bf, 1, 0x01000051,
};

/* Read through the GOT, so .got is not empty (src/sce.rs says why). */
extern int32_t gPassesExternal;

#define FUNCTION(name, body)                                              \
	__asm__(".text\n.intel_syntax noprefix\n.globl " #name            \
		"\n.p2align 4\n.type " #name ",@function\n" #name         \
		":\n.cfi_startproc\n" body "\n.cfi_endproc\n.size " #name ",.-" #name \
		"\n.att_syntax\n")

#ifndef PASSES_USER

int32_t scePassesReadsExternal(void) { return gPassesExternal; }

#define SYSCALL "mov rax, 0x1f3\n mov r10, rcx\n syscall\n"
#define KEEPS(r) "push rbp\n mov rbp, rsp\n push rbx\n push rax\n mov rbx, " r "\n"
#define STORES                                                            \
	"test eax, eax\n js 1f\n mov [rbx], eax\n xor eax, eax\n"         \
	"1: add rsp, 8\n pop rbx\n pop rbp\n ret"

FUNCTION(passesStub, SYSCALL "jb 1f\n ret\n 1: ud2");
FUNCTION(passesNothing, "ret");

/* The first three unchanged; the fourth is the function's own. */
FUNCTION(scePassesThree, KEEPS("rcx") "call passesStub\n" STORES);
/* The first two, of three. */
FUNCTION(scePassesTwo, KEEPS("rdx") "call passesStub\n" STORES);
/* The second is changed, the third read. */
FUNCTION(scePassesChanges, "xor esi, esi\n test edx, edx\n je 1f\n nop\n 1: jmp passesStub");
/* The first reaches the system call on one of two ways. */
FUNCTION(scePassesSometimes, "test edx, edx\n je 1f\n jmp passesStub\n 1: xor eax, eax\n ret");
/* On both ways, by a jump out of the function on a condition and by a call. */
FUNCTION(scePassesBothWays, "test edx, edx\n jne passesStub\n push rax\n call passesStub\n pop rdx\n ret");
/* Another function is called first, or instead. */
FUNCTION(scePassesLate, "push rax\n call passesNothing\n call passesStub\n pop rdx\n ret");
FUNCTION(scePassesElsewhere, "jmp passesNothing");
/* So is a function of another library, whose PLT entry gives the module its .got.plt. */
FUNCTION(scePassesImports, "jmp scePassesExternal@PLT");
/* The system call is the function's own, with the fourth in r10 and without. */
FUNCTION(scePassesItself, SYSCALL "ret");
FUNCTION(scePassesNotTheFourth, "mov rax, 0x1f3\n syscall\n ret");
FUNCTION(scePassesFourthLost, "mov r10, rcx\n mov r10, rdi\n mov rax, 0x1f3\n syscall\n ret");
/* The first is read once the system call was given it. */
FUNCTION(scePassesReadsAfter, SYSCALL "mov rax, rdi\n ret");
/* Its register holds a value of the function's own once the system call was given it. */
FUNCTION(scePassesReuses, SYSCALL "mov rdi, rax\n mov rax, rdi\n ret");
/* So does the fourth's, after a call: the system call's result. */
FUNCTION(scePassesResult, "push rax\n call passesStub\n mov ecx, eax\n cmp ecx, -1\n pop rdx\n ret");
/* The first is read after the call, which need not have kept it. */
FUNCTION(scePassesReadsLeft, "push rax\n call passesStub\n mov rax, rdi\n pop rdx\n ret");
/* A part of the first is changed after, and all of it read. */
FUNCTION(scePassesPartAfter, SYSCALL "mov dil, 1\n mov rax, rdi\n ret");
/* What the system call kept is found by another function, which reads it, hands it on to one that does,
 * or leaves it alone; after a call it is nobody's argument. */
FUNCTION(passesReads, "mov eax, dword ptr [rdi]\n ret");
FUNCTION(passesHandsOn, "xor esi, esi\n jmp passesReads");
FUNCTION(scePassesJumpsToReader, SYSCALL "jmp passesReads");
FUNCTION(scePassesCallsReader, SYSCALL "push rax\n call passesReads\n pop rdx\n ret");
FUNCTION(scePassesCallsFar, SYSCALL "push rax\n call passesHandsOn\n pop rdx\n ret");
FUNCTION(scePassesJumpsToNothing, SYSCALL "jmp passesNothing");
FUNCTION(scePassesCallsNothing, SYSCALL "push rax\n call passesNothing\n pop rdx\n ret");
FUNCTION(scePassesCallsImport, SYSCALL "push rax\n call scePassesExternal@PLT\n pop rdx\n ret");
FUNCTION(scePassesCallsLater, "push rax\n call passesStub\n call passesReads\n pop rdx\n ret");
FUNCTION(scePassesCallsTwice,
	SYSCALL "push rax\n call passesNothing\n call passesReads\n pop rdx\n ret");
/* The way of a stub to what sets errno, and by another register. */
FUNCTION(scePassesToErrno, SYSCALL "jb 1f\n ret\n 1: lea rcx, [rip+passesNothing]\n jmp rcx");
FUNCTION(scePassesToOther, SYSCALL "jb 1f\n ret\n 1: lea rax, [rip+passesNothing]\n jmp rax");
/* A stub that goes to what sets errno, which calls a function too: a stub in every instruction. */
FUNCTION(passesSetsErrno, "push rax\n call passesNothing\n pop rcx\n mov rax, -1\n ret");
FUNCTION(passesStubErrno, SYSCALL "jb 1f\n ret\n 1: lea rcx, [rip+passesSetsErrno]\n jmp rcx");
FUNCTION(scePassesJumpsToErrno, "jmp passesStubErrno");
FUNCTION(scePassesCallsErrno, "push rax\n call passesStubErrno\n pop rdx\n ret");
/* One that only begins like a stub, and reads the first: jumped to, called, and called after another. */
FUNCTION(passesStubReads, SYSCALL "mov eax, dword ptr [rdi]\n ret");
FUNCTION(scePassesJumpsToHalfStub, "jmp passesStubReads");
FUNCTION(scePassesCallsHalfStub, "push rax\n call passesStubReads\n pop rdx\n ret");
FUNCTION(scePassesThenHalfStub, SYSCALL "push rax\n call passesStubReads\n pop rdx\n ret");
FUNCTION(scePassesThenStub, SYSCALL "jmp passesStub");
/* `jmp rcx` as a stub has it: to a function that reads the first, to one out of memory, and to an
 * address that is calculated. */
FUNCTION(scePassesErrnoReads, SYSCALL "lea rcx, [rip+passesReads]\n jmp rcx");
FUNCTION(scePassesErrnoHook,
	SYSCALL "mov rcx, [rip+gPassesExternal@GOTPCREL]\n mov rcx, [rcx]\n jmp rcx");
FUNCTION(scePassesErrnoTable,
	SYSCALL "lea rcx, [rip+passesNothing]\n lea rcx, [rcx+rax*8]\n jmp rcx");
/* A jump out of memory: where a frame was closed before it, on one way only, not yet, or never; and one
 * to an import. */
#define HOOK "xor edi, edi\n xor esi, esi\n xor edx, edx\n mov rax, [rip+gPassesExternal@GOTPCREL]\n "
FUNCTION(scePassesClosed, SYSCALL "push rbx\n " HOOK "pop rbx\n jmp [rax]");
FUNCTION(scePassesClosedSome, SYSCALL "test eax, eax\n je 1f\n push rbx\n pop rbx\n 1: " HOOK "jmp [rax]");
FUNCTION(scePassesOpen, SYSCALL "push rbx\n " HOOK "jmp [rax]");
FUNCTION(scePassesBare, SYSCALL HOOK "jmp [rax]");
FUNCTION(scePassesNamed, SYSCALL HOOK "jmp qword ptr [rip+scePassesExternal@GOTPCREL]");
/* The fourth is read in r10 too, after the system call and before; or r10 is another value then. */
FUNCTION(scePassesReadsCopy, SYSCALL "mov eax, dword ptr [r10]\n ret");
FUNCTION(scePassesReadsCopyFirst,
	"mov r10, rcx\n mov r11, [r10]\n mov rax, 0x1f3\n syscall\n ret");
FUNCTION(scePassesGivesCopy, SYSCALL "push rax\n mov rdi, r10\n call passesReads\n pop rdx\n ret");
FUNCTION(passesReadsCopy, "mov rax, r10\n ret");
FUNCTION(scePassesCopyInside, SYSCALL "jmp passesReadsCopy");
FUNCTION(scePassesReusesCopy, SYSCALL "mov r10, rax\n mov rax, r10\n ret");
/* Other ways to the first after the system call. */
FUNCTION(passesDeeper, "test eax, eax\n jne passesReads\n ret");
FUNCTION(passesDeep, "push rax\n call passesDeeper\n pop rdx\n ret");
FUNCTION(scePassesConditional, SYSCALL "jb passesReads\n ret");
FUNCTION(scePassesCallsRegister, SYSCALL "push rax\n lea rax, [rip+passesReads]\n call rax\n pop rdx\n ret");
FUNCTION(scePassesCallsSystem, SYSCALL "push rax\n call scePassesItself\n pop rdx\n ret");
FUNCTION(scePassesDeep, SYSCALL "jmp passesDeep");
FUNCTION(scePassesMiddle, SYSCALL "jmp passesReads+2");
FUNCTION(scePassesAgain, "test eax, eax\n je 1f\n 1: " SYSCALL "jmp scePassesAgain");
FUNCTION(scePassesPushes, SYSCALL "push rdi\n pop rax\n ret");
FUNCTION(scePassesHalf, SYSCALL "mov eax, edi\n ret");
FUNCTION(scePassesStores, SYSCALL "stosb\n ret");
FUNCTION(scePassesThroughFirst, SYSCALL "jmp qword ptr [rdi]");
/* Code that no list of functions has, for it has no unwind information: what a target is read as. Each
 * RAW is followed by a FUNCTION, whose start ends it. */
#define RAW(name, body) \
	__asm__(".text\n.intel_syntax noprefix\n.p2align 4\n" #name ":\n" body "\n.att_syntax\n")
RAW(passesRawPlace, "mov rcx, fs:[16]\n lea rax, [rcx+0x188]\n lea rsi, [rax-1]\n cmp rsi, rcx\n ret");
RAW(passesRawErrno, "push rax\n call passesRawPlace\n pop rcx\n mov [rax], ecx\n mov rax, -1\n ret");
RAW(passesRawReads, "test eax, eax\n je 1f\n mov eax, dword ptr [rdi]\n 1: ret");
RAW(passesRawDeep, "push rax\n call passesRawReads\n pop rcx\n ret");
RAW(passesRawStub, SYSCALL "jb 1f\n ret\n 1: lea rcx, [rip+passesRawErrno]\n jmp rcx");
RAW(passesRawNothing, "ret\n .byte 6");
RAW(passesRawBad, "xor eax, eax\n .byte 6\n ret");
RAW(passesRawUnknown, "jmp rax");
RAW(passesRawSome, ".rept 9\n call 1f\n 1: nop\n .endr\n ret");
RAW(passesRawMany, ".rept 70\n call 1f\n 1: nop\n .endr\n ret");
/* These run into the function that follows. */
RAW(passesRawRuns, "xor eax, eax");
FUNCTION(passesReadsNext, "mov eax, dword ptr [rdi]\n ret");
RAW(passesRawRunsToNothing, "xor eax, eax");
FUNCTION(passesNothingNext, "ret");
RAW(passesRawRunsPushed, "push rax");
FUNCTION(passesPopsNext, "pop rax\n ret");
/* Listed, and its end is no return: what follows is nobody's. */
FUNCTION(passesFallsOff, "nop\n xor eax, eax");
FUNCTION(passesNothingAfter, "ret");
FUNCTION(scePassesRawRunsPushed, SYSCALL "jmp passesRawRunsPushed");
FUNCTION(scePassesInsideFallsOff, SYSCALL "jmp passesFallsOff+1");
FUNCTION(scePassesRaw, SYSCALL "jb 1f\n ret\n 1: lea rcx, [rip+passesRawErrno]\n jmp rcx");
FUNCTION(scePassesRawReads, SYSCALL "jb 1f\n ret\n 1: lea rcx, [rip+passesRawReads]\n jmp rcx");
FUNCTION(scePassesRawDeep, SYSCALL "jb 1f\n ret\n 1: lea rcx, [rip+passesRawDeep]\n jmp rcx");
FUNCTION(scePassesRawCalls, SYSCALL "push rax\n call passesRawErrno\n pop rdx\n ret");
FUNCTION(scePassesRawCallsReader, SYSCALL "push rax\n call passesRawReads\n pop rdx\n ret");
FUNCTION(scePassesRawConditional, SYSCALL "jb passesRawReads\n ret");
FUNCTION(scePassesRawStub, "jmp passesRawStub");
FUNCTION(scePassesRawCallsStub, "push rax\n call passesRawStub\n pop rdx\n ret");
FUNCTION(scePassesRawElsewhere, "jmp passesRawNothing");
FUNCTION(scePassesRawRuns, SYSCALL "jmp passesRawRuns");
FUNCTION(scePassesRawRunsToNothing, SYSCALL "jmp passesRawRunsToNothing");
FUNCTION(scePassesRawBad, SYSCALL "jmp passesRawBad");
FUNCTION(scePassesRawBadAfter, SYSCALL "jmp passesRawNothing");
FUNCTION(scePassesRawData, SYSCALL "lea rcx, [rip+passes_hook]\n jmp rcx");
FUNCTION(scePassesRawImport, SYSCALL "jmp scePassesExternal@PLT");
FUNCTION(scePassesRawUnknown, SYSCALL "jmp passesRawUnknown");
FUNCTION(scePassesInside, SYSCALL "jmp passesReads+1");
FUNCTION(scePassesInsideReads, SYSCALL "jmp passesHandsOn+2");
FUNCTION(scePassesRawSome, SYSCALL "jmp passesRawSome");
FUNCTION(scePassesRawMany, SYSCALL "jmp passesRawMany");
FUNCTION(scePassesReturnsElsewhere, SYSCALL "lea rax, [rip+passesReads]\n push rax\n ret");
FUNCTION(scePassesReturnsHome, SYSCALL "lea rax, [rip+passesReads]\n push rax\n pop rax\n ret");
/* A far return takes more than the address. */
FUNCTION(scePassesReturnsFar, SYSCALL ".byte 0x48, 0xcb");
FUNCTION(scePassesReturnWritten, SYSCALL "lea rax, [rip+passesReads]\n mov [rsp], rax\n ret");
FUNCTION(scePassesJumpsPushed, SYSCALL "lea rax, [rip+passesReads]\n push rax\n jmp passesNothing");
FUNCTION(scePassesStubPushed, "lea rax, [rip+passesReads]\n push rax\n jmp passesStub");
/* An interrupt is no system call. */
FUNCTION(scePassesInterrupts, "mov eax, 0x1f3\n mov r10, rcx\n int 0x41\n ret");
/* The compiler's own code for the fourth, and for the first given on to a function out of memory. */
__attribute__((always_inline)) static inline long passes_system(long a, long b, long c, long d) {
	register long fourth __asm__("r10") = d;
	long out;
	__asm__ volatile("syscall" : "=a"(out) : "a"(0x1f3), "D"(a), "S"(b), "d"(c), "r"(fourth)
			 : "rcx", "r11", "memory");
	return out;
}
int scePassesFourthUsed(long a, long b, long c, int *d) {
	return passes_system(a, b, c, (long)d) ? -1 : *d;
}
int scePassesFourthOnly(long a, long b, long c, int *d) {
	return passes_system(a, b, c, (long)d) ? -1 : 0;
}
__attribute__((visibility("hidden"))) int (*passes_hook)(long);
int scePassesHook(long a, long b, long c, int *d) {
	return passes_system(a, b, c, (long)d) ? -1 : passes_hook(a);
}
__attribute__((noinline, visibility("hidden"))) void passes_logs(long a) { *(volatile long *)&passes_hook = a; }
__attribute__((noinline, visibility("hidden"))) void passes_counts(void) { ++*(volatile long *)&passes_hook; }
int scePassesLogs(long a, long b, long c, int *d) {
	if (!passes_system(a, b, c, (long)d))
		return 0;
	passes_logs(a);
	return -1;
}
int scePassesCounts(long a, long b, long c, int *d) {
	if (!passes_system(a, b, c, (long)d))
		return 0;
	passes_counts();
	return -1;
}
/* A switch over the result, by a jump table whose cases read the fourth in r10, or the first. */
#define SWITCH(name, first, fourth, from)                                                \
	int name(int *a, long b, long c, int *d) {                                       \
		switch (passes_system((long)first, b, c, (long)fourth)) {                \
		case 0: return *from; case 1: return from[1] + 7; case 2: from[3] = 2; return 9; \
		case 3: return from[5] * 3; case 4: *from = 0; return 1; default: return -1; } }
SWITCH(scePassesSwitch, a, d, d)
SWITCH(scePassesSwitchFirst, a, 0, a)
/* The same where clang closes the frame before the table: a short way out comes first, and only the other
 * needs the frame. Beside it a call of what a pointer holds in the table's place. */
#define SCRATCH(b) volatile long t[40]; t[b & 31] = b
int scePassesScratch(long a, long b, long c, int *d) {
	if (!b) return (int)passes_system(a, b, c, (long)d);
	SCRATCH(b);
	switch (passes_system(a, b, c, (long)d) + t[b & 31]) {
	case 0: return *d; case 1: return d[1] + 7; case 2: d[3] = 2; return 9;
	case 3: return d[5] * 3; case 4: *d = 0; return 1; default: return -1; }
}
int scePassesScratchHook(long a, long b, long c, int *d) {
	if (!b) return (int)passes_system(a, b, c, (long)d);
	SCRATCH(b);
	long out = passes_system(a, b, c, (long)d) + t[b & 31];
	return (*(int (*volatile *)(long))&passes_hook)(out);
}
/* A jump that is not followed. */
FUNCTION(scePassesJumps, "jmp rax");
/* The registers are only looked at in part, or in an address. */
FUNCTION(scePassesPart, "test dil, 1\n lea rax, [rsi+rdx*2]\n jmp passesStub");

#else

int32_t scePassesUserReadsExternal(void) { return gPassesExternal; }

/* Calls of two functions of the library, with the arguments set in between. */
FUNCTION(scePassesUserCalls,
	"push rbx\n sub rsp, 0x10\n"
	"lea rdi, [rip+passesUserName]\n lea rcx, [rsp]\n mov esi, 0x4000\n mov edx, 5\n"
	"call scePassesThree@PLT\n"
	"mov edi, [rsp]\n lea rdx, [rsp+4]\n mov esi, 5\n"
	"call scePassesTwo@PLT\n"
	"add rsp, 0x10\n pop rbx\n ret");
/* Its last call is a jump. */
FUNCTION(scePassesUserJumps, "mov edx, 5\n jmp scePassesThree@PLT");
FUNCTION(scePassesUserOthers,
	"push rax\n call scePassesChanges@PLT\n call scePassesSometimes@PLT\n"
	"call scePassesItself@PLT\n pop rdx\n ret");
__asm__(".section .rodata\npassesUserName: .asciz \"synthetic\"\n.text\n");

#endif
