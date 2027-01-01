/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * The input abi-core/tests/ingest.rs measures. ⚠ It is built by a compiler on purpose: no console binary
 * enters this repository, and a fixture whose arities and layouts THIS FILE chose proves the driver is
 * right, where one read off a console would only prove it did not crash (CLAUDE.md).
 *
 * Everything the test asserts is visible here:
 *
 *   fnTwoArgs        2 arguments; writes 8, 4 and 8 bytes of *o at 0, 8 and 16, so 4 bytes at offset
 *                    12 are inside the written extent and nothing touches them — a hole, which happens
 *                    to be the compiler's own alignment padding. ⚠ The measured file must still not
 *                    call it padding: nothing in the method can tell padding from a field this call
 *                    had no value for, and the test checks that the word does not appear.
 *   fnNoGapArg       1 argument; writes every byte of *o, so there is NO hole. The control that the
 *                    hole detection is not reporting one whatever the input does.
 *   fnThreeArgs      3 arguments, the third a pointer written through — or 4 under
 *                    -DTINY_FOURTH_ARG, which is the control for the reproducibility test.
 *   fnNoArgs         0 arguments — the case where the run establishes nothing. The measured file must
 *                    carry no arity at all and declare the silence, never a floor of 0.
 *   fnBumps          0 arguments, touches module data.
 *   fnReadsExternal  0 arguments, reads through the GOT — and the GOT entry it forces is what makes
 *                    the link's three segments what the SCE builder (tests/support/sce_module.rs) expects of a PRX.
 *
 *   fnVariadic       1 fixed argument and an ellipsis it actually reads, so clang must emit the
 *                    register save area: testb %al,%al and all eight of xmm0..xmm7. ⚠ Its measured
 *                    arity floor is NOT 1: the run establishes none at all, and the save area stores
 *                    rsi..r9 whether they carry an argument or not, so a floor taken from a variadic
 *                    function bounds nothing about its fixed parameters. The verdict and the floor are
 *                    different facts and neither gives the fixed count.
 *   fnFixedTwoNoVa   2 arguments, no ellipsis: the control that the detector says no.
 *   fnFlagsGate      3 arguments, but a flags word with any bit above the low two is refused before
 *                    the others are touched. The ordinary run plants a flags value with high bits and
 *                    sees nothing; the run that plants 0 there sees all three (ps4-abi ABI-30).
 *
 *   sceTinyTakesPath     1 argument, read as an address: the callee whose parameter a test names.
 *   sceTinyPassesSecond  2 arguments; its second reaches sceTinyTakesPath's first unchanged, so a
 *                        name for that parameter is proposed for it (ps4-abi ABI-53).
 *   sceTinyPassesComputed  the control: the value passed is computed from both arguments, and
 *                        nothing arrives unchanged.
 *
 * The values stored are distinct and non-zero so that no reasonable optimiser can merge two stores
 * into one that covers the gap; the hole has to survive the compiler for the test to mean anything.
 */
#include <stdint.h>

#ifdef TINY_SIGNATURE_THUNKS
/* One measured indirect jump, beside a two-instruction control. No submission claims the shape. */
__asm__(".pushsection .text\n"
        ".globl sceTinyThunk\n.type sceTinyThunk, @function\n"
        "sceTinyThunk:\n.cfi_startproc\n"
        "jmp *gTinyExternal@GOTPCREL(%rip)\n"
        ".cfi_endproc\n.size sceTinyThunk, .-sceTinyThunk\n"
        ".globl sceTinyThunkAlias\n.type sceTinyThunkAlias, @function\n"
        ".set sceTinyThunkAlias, sceTinyThunk\n"
        ".globl sceTinyThunkTwo\n.type sceTinyThunkTwo, @function\n"
        "sceTinyThunkTwo:\n.cfi_startproc\n"
        "nop\njmp *gTinyExternal@GOTPCREL(%rip)\n"
        ".cfi_endproc\n.size sceTinyThunkTwo, .-sceTinyThunkTwo\n"
        ".globl sceTinyThunkTrailing\n.type sceTinyThunkTrailing, @function\n"
        "sceTinyThunkTrailing:\n.cfi_startproc\n"
        "jmp *gTinyExternal@GOTPCREL(%rip)\nnop\n"
        ".cfi_endproc\n.size sceTinyThunkTrailing, .-sceTinyThunkTrailing\n"
        ".popsection\n");
#endif

/* The module parameters a PRX carries, so tests/support/sce_module.rs can build one. The magic is orbsdk's
 * measured constant (runtime/crt/crtlib.c, ps4-abi doc-22 §6); nothing here is Sony's. */
struct TinyModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct TinyModuleParam tiny_module_param = {
	sizeof tiny_module_param, 0x3c13f4bf, 1, 0x01000051,
};

struct WithGap {
	uint64_t a;
	uint32_t b;
	/* 4 bytes of alignment padding here, which nothing writes */
	uint64_t c;
};

struct WithoutGap {
	uint64_t a;
	uint32_t b;
	uint32_t c;
	uint64_t d;
};

extern int32_t sceTinyHelper(int32_t x);
extern int32_t gTinyExternal;
int32_t gTinyCounter = 3;

int32_t fnTwoArgs(const char *p, struct WithGap *o)
{
	o->a = 0x1122334455667788u;
	o->b = 0x99aabbccu;
	o->c = 0xddeeff0011223344u;
	return (int32_t)(uint64_t)p;
}

int32_t fnNoGapArg(struct WithoutGap *o)
{
	o->a = 0x1122334455667788u;
	o->b = 0x99aabbccu;
	o->c = 0xddeeff00u;
	o->d = 0x0102030405060708u;
	return 0;
}

#ifdef TINY_FOURTH_ARG
/* ⚠ The control for the reproducibility test. Built with -DTINY_FOURTH_ARG this function takes one
 * argument more under the same exported name, and the measured floor must move from 3 to 4. Without a
 * second input, "two runs agree" would also be true of a driver that wrote a constant file. */
int32_t fnThreeArgs(int32_t a, int32_t b, int32_t *out, int32_t *also)
{
	*also = a;
	*out = sceTinyHelper(a) + b;
	return 0;
}
#else
int32_t fnThreeArgs(int32_t a, int32_t b, int32_t *out)
{
	*out = sceTinyHelper(a) + b;
	return 0;
}
#endif

#ifdef TINY_VERSIONS
/* ps4-abi ABI-116: two builds as two firmwares of one library. sceTinyGrows takes 3 arguments, or 4 in the
 * newer build (-DTINY_VERSIONS_NEWER), which alone exports sceTinyAddedLater. */
#ifdef TINY_VERSIONS_NEWER
int32_t sceTinyGrows(int32_t a, int32_t b, int32_t *out, int32_t *also)
{
	*also = b;
	*out = a + b;
	return 0;
}

int32_t sceTinyAddedLater(int32_t a, int32_t *out)
{
	*out = a + 1;
	return 0;
}
#else
int32_t sceTinyGrows(int32_t a, int32_t b, int32_t *out)
{
	*out = a + b;
	return 0;
}
#endif
#endif

int32_t fnNoArgs(void)
{
	return 7;
}

int32_t fnBumps(void)
{
	return ++gTinyCounter;
}

int32_t fnReadsExternal(void)
{
	return gTinyExternal;
}

/* ⚠ The variadic pair. The ellipsis is read, not merely declared: a variadic function that never
 * touches its varargs could in principle compile with no save area, which is the limit ps4-abi ABI-6 records
 * about its own method. */
int32_t fnVariadic(int32_t n, ...)
{
	__builtin_va_list ap;
	int32_t total = 0;
	__builtin_va_start(ap, n);
	for (int32_t i = 0; i < n; i++)
		total += __builtin_va_arg(ap, int32_t);
	__builtin_va_end(ap);
	return total;
}

int32_t fnFixedTwoNoVa(int32_t a, int32_t b)
{
	return a * b;
}

int32_t fnFlagsGate(uint32_t flags, int32_t *out, int32_t value)
{
	if (flags & ~3u)
		return -22;
	*out = value;
	return 0;
}

/* ps4-abi ABI-38: a double between two integers. It arrives in xmm0 whatever its place among them, and it
 * only feeds arithmetic, so nothing stores it. fnMixedInt is the same function without the double,
 * the control. */
int32_t fnMixedDouble(int32_t a, double d, int32_t *out)
{
	*out = a + (int32_t)(d * 2.0);
	return 0;
}

int32_t fnMixedInt(int32_t a, int32_t d, int32_t *out)
{
	*out = a + d * 2;
	return 0;
}

/* ps4-abi ABI-31: seven and eight integer arguments, the last one and two on the stack, and six, all in
 * registers, as the control. */
int64_t fnSevenArgs(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f, int64_t g)
{
	return a + b + c + d + e + f + g;
}

int64_t fnEightArgs(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f, int64_t g,
		    int64_t h)
{
	return a + b + c + d + e + f + g + h;
}

int64_t fnSixArgs(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f)
{
	return a + b + c + d + e + f;
}

__attribute__((noinline)) int32_t sceTinyTakesPath(const char *path)
{
	return path[0] + 5;
}

int32_t sceTinyPassesSecond(int32_t a, const char *p)
{
	return sceTinyTakesPath(p) + a;
}

int32_t sceTinyPassesComputed(int32_t a, const char *p)
{
	return sceTinyTakesPath(p + a) + 1;
}

/* ps4-abi ABI-46: what the code listing names, each beside a control that nothing names.
 *
 *   sceTinyLogs         passes a string in the module to an import through the PLT: the string is
 *                       named by its text, the call by the import's name.
 *   sceTinySyscalls     syscalls 73 (FreeBSD's munmap), 99 (a compatibility entry in FreeBSD's
 *                       table: a number Sony reused) and 600 (in no table), in that order.
 *   sceTinyErrnoWrapper the errno-wrapper template (ps4-abi ABI-43), written out in assembly because it is
 *                       an exact instruction sequence. Its callee and its errno function are hidden,
 *                       not exported: the calls to them stay addresses, the control for an export,
 *                       or are labelled fn_<addr> where .eh_frame lists them (ps4-abi ABI-74).
 */
extern int32_t sceTinyLog(const char *text);

/* ATL-59.5: -DTINY_LOGS_ITS_NAME logs the function's own name, the only place the image holds it as
 * a string (its export is named in the symbol table, which the search for names leaves out). */
#ifdef TINY_LOGS_ITS_NAME
#define TINY_LOG_TEXT "sceTinyLogs: nothing to open"
#else
#define TINY_LOG_TEXT "tiny: nothing to open"
#endif

/* atl-107.73: read-only tables whose first bytes read as a text and a NUL. -DTINY_LOGS_TABLE=<n>
 * passes one that begins like "F" and holds n after it in place of the text;
 * -DTINY_LOADS_TABLE=<n> loads one that begins like "abcd", whole, its n after the NUL. */
#ifdef TINY_LOGS_TABLE
__attribute__((aligned(16), visibility("hidden"))) const int32_t tiny_logs_table[4] = {
	0x46, TINY_LOGS_TABLE, 7, 9};
#undef TINY_LOG_TEXT
#define TINY_LOG_TEXT ((const char *)tiny_logs_table)
#endif
#ifdef TINY_LOADS_TABLE
__attribute__((aligned(16), visibility("hidden"), used)) const int32_t tiny_loads_table[4] = {
	0x64636261, 0, TINY_LOADS_TABLE, 9};
#endif

int32_t sceTinyLogs(int32_t x)
{
#ifdef TINY_LOADS_TABLE
	__asm__ volatile("movups tiny_loads_table(%%rip), %%xmm0" : : : "xmm0");
#endif
	return sceTinyLog(TINY_LOG_TEXT) + x;
}

static inline int64_t tiny_syscall(int64_t nr, int64_t a, int64_t b)
{
	int64_t r;
	__asm__ volatile("syscall" : "=a"(r) : "a"(nr), "D"(a), "S"(b) : "rcx", "r11", "memory");
	return r;
}

int64_t sceTinySyscalls(void *addr, uint64_t len)
{
	int64_t r = tiny_syscall(73, (int64_t)addr, (int64_t)len);
	r += tiny_syscall(99, r, 0);
	return r + tiny_syscall(600, r, 1);
}

int32_t tiny_errno_value;
__attribute__((visibility("hidden"), noinline, used)) int32_t *tiny_errno_location(void)
{
	return &tiny_errno_value;
}

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_errno_callee(int32_t x)
{
	return x < 0 ? -1 : x;
}

__asm__(".text\n"
	".globl sceTinyErrnoWrapper\n"
	".type sceTinyErrnoWrapper, @function\n"
	"sceTinyErrnoWrapper:\n"
	"	push %rbp\n"
	"	mov %rsp, %rbp\n"
	"	call tiny_errno_callee\n"
	"	test %eax, %eax\n"
	"	js 1f\n"
	"	pop %rbp\n"
	"	ret\n"
	"1:	call tiny_errno_location\n"
	"	mov (%rax), %ecx\n"
	"	lea -0x7ffe0000(%rcx), %eax\n"
	"	test %ecx, %ecx\n"
	"	cmove %ecx, %eax\n"
	"	pop %rbp\n"
	"	ret\n"
	".size sceTinyErrnoWrapper, .-sceTinyErrnoWrapper\n");

/* ps4-abi ABI-85: direct calls to a syscall stub, in assembly because each is an exact sequence. The stubs
 * and the lock are hidden, as libkernel's stub at 0x1cd0 is no export.
 *
 *   sceTinyStubRestores   sceKernelGetModuleListInternal's shape: rdi, rsi and rdx saved in rbx, r15
 *                         and r14, a call, all three restored, a call to the 592 stub. Unchanged:
 *                         rdi, rsi, rdx.
 *   sceTinyStubMoved      the control: rsi restored from r14, which holds rdx. Unchanged: rdi, rdx.
 *   sceTinyStubClobbered  the control: r14 written between its save and the restore, and the stub
 *                         another number, 659. Unchanged: rdi, rsi.
 *   sceTinyStubNotAStub   the control: its callee is `mov eax, 592`, not the stub's exact shape, so
 *                         nothing is read at all.
 */
#define TINY_STUB_BODY(name, restore_rsi, between, stub)                                            \
	".globl " name "\n"                                                                          \
	".type " name ", @function\n" name ":\n"                                                     \
	"	push %rbp\n"                                                                          \
	"	mov %rsp, %rbp\n"                                                                     \
	"	push %r15\n"                                                                          \
	"	push %r14\n"                                                                          \
	"	push %rbx\n"                                                                          \
	"	sub $8, %rsp\n"                                                                       \
	"	mov %rdi, %rbx\n"                                                                     \
	"	mov %rsi, %r15\n"                                                                     \
	"	mov %rdx, %r14\n"                                                                     \
	"	call tiny_lock\n" between                                                             \
	"	mov %rbx, %rdi\n"                                                                     \
	"	mov " restore_rsi ", %rsi\n"                                                          \
	"	mov %r14, %rdx\n"                                                                     \
	"	call " stub "\n"                                                                      \
	"	add $8, %rsp\n"                                                                       \
	"	pop %rbx\n"                                                                           \
	"	pop %r14\n"                                                                           \
	"	pop %r15\n"                                                                           \
	"	pop %rbp\n"                                                                           \
	"	ret\n"                                                                                \
	".size " name ", .-" name "\n"

__asm__(".text\n"
	".hidden tiny_lock\n"
	".type tiny_lock, @function\n"
	"tiny_lock:\n"
	"	xor %eax, %eax\n"
	"	ret\n"
	".hidden tiny_stub_592\n"
	".type tiny_stub_592, @function\n"
	"tiny_stub_592:\n"
	"	mov $0x250, %rax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	ret\n"
	".hidden tiny_stub_659\n"
	".type tiny_stub_659, @function\n"
	"tiny_stub_659:\n"
	"	mov $0x293, %rax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	ret\n"
	".hidden tiny_not_a_stub\n"
	".type tiny_not_a_stub, @function\n"
	"tiny_not_a_stub:\n"
	"	mov $0x250, %eax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	ret\n"
	TINY_STUB_BODY("sceTinyStubRestores", "%r15", "", "tiny_stub_592")
	TINY_STUB_BODY("sceTinyStubMoved", "%r14", "", "tiny_stub_592")
	TINY_STUB_BODY("sceTinyStubClobbered", "%r15", "	add $8, %r14\n", "tiny_stub_659")
	TINY_STUB_BODY("sceTinyStubNotAStub", "%r15", "", "tiny_not_a_stub"));

#ifdef TINY_SYSCALL_STUBS
/* ATL-68: syscall stubs exported, as PS5's libkernel exports them, in assembly because each is an
 * exact sequence.
 *
 *   sceTinySyscallStub     mov rax, 0x14; mov r10, rcx; syscall; jb; ret: the stub of syscall 0x14.
 *   sceTinySyscallMovEax   the control: mov eax, 0x14 in place of mov rax: no stub.
 *   sceTinySyscallLate     the control: the stub after a nop, so not from its first byte: no stub.
 */
__asm__(".text\n"
	".globl sceTinySyscallStub\n"
	".type sceTinySyscallStub, @function\n"
	"sceTinySyscallStub:\n"
	"	mov $0x14, %rax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	jb 1f\n"
	"	ret\n"
	"1:	ret\n"
	".size sceTinySyscallStub, .-sceTinySyscallStub\n"
	".globl sceTinySyscallMovEax\n"
	".type sceTinySyscallMovEax, @function\n"
	"sceTinySyscallMovEax:\n"
	"	mov $0x14, %eax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	ret\n"
	".size sceTinySyscallMovEax, .-sceTinySyscallMovEax\n"
	".globl sceTinySyscallLate\n"
	".type sceTinySyscallLate, @function\n"
	"sceTinySyscallLate:\n"
	"	nop\n"
	"	mov $0x14, %rax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	ret\n"
	".size sceTinySyscallLate, .-sceTinySyscallLate\n");
#endif

/* ps4-abi ABI-112: SDK gates, each an exact sequence. sceKernelGetCompiledSdkVersion is exported here, as
 * libkernel exports it, and called by a local label so the call is direct; run for real it stores
 * 0x01000051.
 *
 *   sceTinySdkGate          sceKernelGetModuleList's shape: the answer read through [rbp-0x14], 0
 *                           stored there when the call fails, cmp with 0x05000000 and jb. At or
 *                           above: reads its second argument and calls the 659 stub; below: the 592
 *                           stub. So the arms differ in floor, syscalls and stub calls.
 *   sceTinySdkGateLoad      the second form: mov eax,[slot]; cmp eax,0x4ffffff; jbe. Threshold
 *                           0x05000000, the arms as above.
 *   sceTinySdkViaCallee     calls sceTinySdkGatedCallee (by its local label tiny_sdk_gated), which
 *                           holds the gate: a gate in a function the run calls counts.
 *   sceTinySdkOtherCallee   the control: the call is to tiny_lock, not the SDK function.
 *   sceTinySdkCmpRegister   the control: the constant compared from a register.
 *   sceTinySdkNoBranch      the control: setae on the compare, so no branch follows it; the
 *                           function still branches later, on what setae left.
 *   sceTinySdkUnreached     calls tiny_sdk_gated only when its first argument is 0, which the
 *                           ordinary run never plants: the gate is read from the code all the same
 *                           (ATL-60.1), and the path that plants 0 tells its arms apart by floor.
 */
#define TINY_GATE_BODY(name, callee, read)                                                          \
	name ":\n"                                                                                   \
	"	push %rbp\n"                                                                          \
	"	mov %rsp, %rbp\n"                                                                     \
	"	push %rbx\n"                                                                          \
	"	sub $24, %rsp\n"                                                                      \
	"	mov %rsi, %rbx\n"                                                                     \
	"	lea -0x14(%rbp), %rdi\n"                                                              \
	"	call " callee "\n"                                                                    \
	"	test %eax, %eax\n"                                                                    \
	"	je 3f\n"                                                                              \
	"	movl $0, -0x14(%rbp)\n"                                                               \
	"3:\n" read                                                                                  \
	"	mov (%rbx), %eax\n"                                                                   \
	"	call tiny_stub_659\n"                                                                 \
	"	jmp 2f\n"                                                                             \
	"1:	call tiny_stub_592\n"                                                                 \
	"2:	add $24, %rsp\n"                                                                      \
	"	pop %rbx\n"                                                                           \
	"	pop %rbp\n"                                                                           \
	"	ret\n"

#define TINY_GATE_EXPORT(name, callee, read)                                                        \
	".globl " name "\n"                                                                          \
	".type " name ", @function\n" TINY_GATE_BODY(name, callee, read)                             \
	".size " name ", .-" name "\n"

#define TINY_GATE_CMP "	cmpl $0x5000000, -0x14(%rbp)\n	jb 1f\n"

__asm__(".text\n"
	".globl sceKernelGetCompiledSdkVersion\n"
	".type sceKernelGetCompiledSdkVersion, @function\n"
	"sceKernelGetCompiledSdkVersion:\n"
	"tiny_sdk_version:\n"
	"	movl $0x01000051, (%rdi)\n"
	"	xor %eax, %eax\n"
	"	ret\n"
	".size sceKernelGetCompiledSdkVersion, .-sceKernelGetCompiledSdkVersion\n"
	TINY_GATE_EXPORT("sceTinySdkGate", "tiny_sdk_version", TINY_GATE_CMP)
	TINY_GATE_EXPORT("sceTinySdkGateLoad", "tiny_sdk_version",
		"	mov -0x14(%rbp), %eax\n	cmp $0x4ffffff, %eax\n	jbe 1f\n")
	TINY_GATE_EXPORT("sceTinySdkOtherCallee", "tiny_lock", TINY_GATE_CMP)
	TINY_GATE_EXPORT("sceTinySdkCmpRegister", "tiny_sdk_version",
		"	mov $0x5000000, %ecx\n	cmp %ecx, -0x14(%rbp)\n	jb 1f\n")
	TINY_GATE_EXPORT("sceTinySdkNoBranch", "tiny_sdk_version",
		"	cmpl $0x5000000, -0x14(%rbp)\n	setae %cl\n	test %cl, %cl\n	je 1f\n")
	".globl sceTinySdkGatedCallee\n"
	".type sceTinySdkGatedCallee, @function\n"
	"sceTinySdkGatedCallee:\n"
	TINY_GATE_BODY("tiny_sdk_gated", "tiny_sdk_version", TINY_GATE_CMP)
	".size sceTinySdkGatedCallee, .-sceTinySdkGatedCallee\n"
	".globl sceTinySdkViaCallee\n"
	".type sceTinySdkViaCallee, @function\n"
	"sceTinySdkViaCallee:\n"
	"	push %rbp\n"
	"	mov %rsp, %rbp\n"
	"	call tiny_sdk_gated\n"
	"	pop %rbp\n"
	"	ret\n"
	".size sceTinySdkViaCallee, .-sceTinySdkViaCallee\n"
	".globl sceTinySdkUnreached\n"
	".type sceTinySdkUnreached, @function\n"
	"sceTinySdkUnreached:\n"
	"	push %rbp\n"
	"	mov %rsp, %rbp\n"
	"	test %rdi, %rdi\n"
	"	jne 1f\n"
	"	call tiny_sdk_gated\n"
	"1:	pop %rbp\n"
	"	ret\n"
	".size sceTinySdkUnreached, .-sceTinySdkUnreached\n");

#ifdef TINY_SDK_REACH
/* ATL-60.1: a gate reached through a tail jump and more than one call deep. Built with
 * -fasynchronous-unwind-tables and --eh-frame-hdr, so that the unexported functions below have the
 * extents .eh_frame gives the firmware's. Every tiny_sdk_mid<n> calls tiny_sdk_mid<n-1>, and
 * tiny_sdk_mid1 calls tiny_sdk_gated (sceTinySdkGatedCallee's gate).
 *
 *   sceTinySdkTailJump    jmp tiny_sdk_gated: the gate reached by a tail jump, no call deep.
 *   sceTinySdkCallJump    calls tiny_sdk_jumps, which jumps to tiny_sdk_gated: one call deep, the
 *                         last step a tail jump.
 *   sceTinySdkDeep        calls tiny_sdk_mid1: two calls deep.
 *   sceTinySdkDeepest     calls tiny_sdk_mid5: six calls deep, the deepest read.
 *   sceTinySdkPassThrough calls tiny_sdk_switch, which holds an indirect jump (so its own gates are
 *                         not read) and calls tiny_sdk_gated: two calls deep, passed through.
 *   sceTinySdkTooDeep     the control: calls tiny_sdk_mid6, seven calls deep, so no gate is read.
 *   sceTinySdkIndirect    the control: calls tiny_sdk_gated through a register, so no gate is read,
 *                         though the run reaches it.
 *   sceTinySdkJumpInto    the control: jumps into tiny_sdk_jumps past its start, where no function
 *                         starts, so no gate is read, though the run reaches the same gate.
 */
#define TINY_REACH_FN(name, body)                                                                   \
	".type " name ", @function\n" name ":\n"                                                     \
	"	.cfi_startproc\n" body "	.cfi_endproc\n"                                           \
	".size " name ", .-" name "\n"
#define TINY_REACH_CALLS(name, callee)                                                              \
	TINY_REACH_FN(name, "	push %rbp\n	mov %rsp, %rbp\n	call " callee "\n	pop %rbp\n	ret\n")

__asm__(".text\n"
	TINY_REACH_CALLS("tiny_sdk_mid1", "tiny_sdk_gated")
	TINY_REACH_CALLS("tiny_sdk_mid2", "tiny_sdk_mid1")
	TINY_REACH_CALLS("tiny_sdk_mid3", "tiny_sdk_mid2")
	TINY_REACH_CALLS("tiny_sdk_mid4", "tiny_sdk_mid3")
	TINY_REACH_CALLS("tiny_sdk_mid5", "tiny_sdk_mid4")
	TINY_REACH_CALLS("tiny_sdk_mid6", "tiny_sdk_mid5")
	TINY_REACH_FN("tiny_sdk_switch", "	push %rbp\n	mov %rsp, %rbp\n	lea 1f(%rip), %rax\n"
		"	jmp *%rax\n1:	call tiny_sdk_gated\n	pop %rbp\n	ret\n")
	TINY_REACH_FN("tiny_sdk_jumps", "	nop\ntiny_sdk_jumps_inside:\n	jmp tiny_sdk_gated\n")
	".globl sceTinySdkTailJump\n"
	TINY_REACH_FN("sceTinySdkTailJump", "	jmp tiny_sdk_gated\n")
	".globl sceTinySdkCallJump\n"
	TINY_REACH_CALLS("sceTinySdkCallJump", "tiny_sdk_jumps")
	".globl sceTinySdkDeep\n"
	TINY_REACH_CALLS("sceTinySdkDeep", "tiny_sdk_mid1")
	".globl sceTinySdkDeepest\n"
	TINY_REACH_CALLS("sceTinySdkDeepest", "tiny_sdk_mid5")
	".globl sceTinySdkPassThrough\n"
	TINY_REACH_CALLS("sceTinySdkPassThrough", "tiny_sdk_switch")
	".globl sceTinySdkTooDeep\n"
	TINY_REACH_CALLS("sceTinySdkTooDeep", "tiny_sdk_mid6")
	".globl sceTinySdkIndirect\n"
	TINY_REACH_FN("sceTinySdkIndirect", "	push %rbp\n	mov %rsp, %rbp\n	lea tiny_sdk_gated(%rip), %rax\n"
		"	call *%rax\n	pop %rbp\n	ret\n")
	".globl sceTinySdkJumpInto\n"
	TINY_REACH_FN("sceTinySdkJumpInto", "	jmp tiny_sdk_jumps_inside\n"));
#endif

/* ps4-abi ABI-77: where a field's contents go, each beside a control.
 *
 *   sceTinyTakesMode           1 argument, an integer: the callee a field reaches.
 *   sceTinyTakesBuffer         1 argument, read as an address where it is not NULL: a pointer
 *                              parameter a field reaches, which the probe's 0 does not fault in.
 *   sceTinyPassesField         reads o->mode (+4, 4 bytes) and passes it to sceTinyTakesMode's first
 *                              parameter and, under "mode=%d", to the log import sceTinyLogf; passes
 *                              o->path (+8, 8 bytes) to sceTinyTakesBuffer; writes o->done (+16), so
 *                              the layout has a 24-byte extent to name fields in.
 *   sceTinyPassesFieldComputed the control: passes and logs o->mode + o->kind, and o->path + 1,
 *                              values computed from the fields, which are none of them.
 */
/* atl-107.93: -DTINY_RETURNS_ONE gives sceTinyPassesField and sceTinyStoresPair a way that returns the
 * constant 1, which a value of a set of their returns can cite. Without it they name no number. */
#ifdef TINY_RETURNS_ONE
#define TINY_RETURN(r)                                                                              \
	do {                                                                                        \
		int32_t tiny_returned = (r);                                                        \
		__asm__ volatile("" : "+r"(tiny_returned)); /* so the compiler keeps the way */     \
		if (tiny_returned == 5) {                                                           \
			__asm__ volatile("");                                                       \
			return 1;                                                                   \
		}                                                                                   \
		return tiny_returned;                                                               \
	} while (0)
#else
#define TINY_RETURN(r) return (r)
#endif
struct TinyObject {
	int32_t kind;
	int32_t mode;
	const char *path;
	int64_t done;
};
extern int32_t sceTinyLogf(const char *format, ...);

__attribute__((noinline)) int32_t sceTinyTakesMode(int32_t mode)
{
	return mode * 3 + 1;
}

__attribute__((noinline)) int32_t sceTinyTakesBuffer(const char *buffer)
{
	if (!buffer)
		return -1;
	return buffer[0];
}

int32_t sceTinyPassesField(struct TinyObject *o)
{
	int32_t mode = o->mode;
	sceTinyLogf("tiny: open failed, mode=%d", mode);
	int32_t r = sceTinyTakesMode(mode) + sceTinyTakesBuffer(o->path);
	o->done = 0x1122334455667788;
	TINY_RETURN(r);
}

/* atl-107.73: -DTINY_OTHER_CALLEE calls another export with the same instructions. */
#ifdef TINY_OTHER_CALLEE
#define TINY_BUFFER_CALLEE sceTinyTakesPath
#else
#define TINY_BUFFER_CALLEE sceTinyTakesBuffer
#endif

int32_t sceTinyPassesFieldComputed(struct TinyObject *o)
{
	int32_t sum = o->mode + o->kind;
	sceTinyLogf("tiny: open failed, mode=%d", sum);
	int32_t r = sceTinyTakesMode(sum) + TINY_BUFFER_CALLEE(o->path + 1);
	o->done = 0x1122334455667788;
	return r;
}

#ifdef TINY_SHARED_CALLER
/* ps4-abi ABI-48: a caller passing one object to two imports, and the control passing two. The imports are
 * named `<nid>#A#A` by the test (-DTINY_INIT_SYM, -DTINY_OPEN_SYM), so they are this module's own
 * library's, as a console image names what it imports. */
struct TinyParam {
	int32_t size;
	int32_t mode;
	int64_t more[4];
};
extern int32_t tiny_param_init(struct TinyParam *p) __asm__(TINY_INIT_SYM);
extern int32_t tiny_open(int32_t user, struct TinyParam *p) __asm__(TINY_OPEN_SYM);

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_opens_one(int32_t user)
{
	struct TinyParam p;
	tiny_param_init(&p);
	return tiny_open(user, &p);
}

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_opens_two(int32_t user)
{
	struct TinyParam a, b;
	tiny_param_init(&a);
	return tiny_open(user, &b) + a.mode;
}
#endif

#ifdef TINY_RELOC_CALLER
/* ps4-abi ABI-95: two callers, each reading its own relocated pointer and passing it to one import, so a
 * test that leaves one pointer's relocation unapplied taints one caller's run and not the other's.
 * The test names both imports `<nid>#A#A` (-DTINY_RELOC_A_SYM, -DTINY_RELOC_B_SYM). */
extern int32_t tiny_reloc_a(const int32_t *p) __asm__(TINY_RELOC_A_SYM);
extern int32_t tiny_reloc_b(const int32_t *p) __asm__(TINY_RELOC_B_SYM);
static int32_t tiny_reloc_ga, tiny_reloc_gb;
static const int32_t *volatile tiny_reloc_pa = &tiny_reloc_ga;
static const int32_t *volatile tiny_reloc_pb = &tiny_reloc_gb;

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_calls_a(void)
{
	return tiny_reloc_a(tiny_reloc_pa) * 3;
}

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_calls_b(void)
{
	return tiny_reloc_b(tiny_reloc_pb) * 5;
}
#endif

#ifdef TINY_ORDER_CALLER
/* ps4-abi ABI-54: a caller calling three imports A, B, C in that order, or C, B, A with
 * -DTINY_ORDER_REVERSED, the control. The test names them `<nid>#A#A` (-DTINY_A_SYM, -DTINY_B_SYM,
 * -DTINY_C_SYM): this module's own exports, imported by NID as a console module imports them. */
extern int32_t tiny_order_a(void) __asm__(TINY_A_SYM);
extern int32_t tiny_order_b(void) __asm__(TINY_B_SYM);
extern int32_t tiny_order_c(void) __asm__(TINY_C_SYM);

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_uses_in_order(void)
{
	int32_t r = 0;
#ifdef TINY_ORDER_REVERSED
	r += tiny_order_c();
	r += tiny_order_b();
	r += tiny_order_a();
#else
	r += tiny_order_a();
	r += tiny_order_b();
	r += tiny_order_c();
#endif
	return r;
}
#endif

#ifdef TINY_REWRITE_CALLER
/* ps4-abi ABI-100: a call made after another import's, whose caller writes all six argument registers
 * again, so none holds the clobber marker; and the control, the same call made first. The test
 * names both imports `<nid>#A#A` (-DTINY_BEFORE_SYM, -DTINY_SIX_SYM). */
extern int32_t tiny_rewrite_before(const char *p, void *o) __asm__(TINY_BEFORE_SYM);
extern int64_t tiny_rewrite_six(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f)
	__asm__(TINY_SIX_SYM);

__attribute__((visibility("hidden"), noinline, used)) int64_t tiny_six_after_a_call(void)
{
	int64_t r = tiny_rewrite_before(0, 0);
	return r + tiny_rewrite_six(1, 2, 3, 4, 5, 6);
}

__attribute__((visibility("hidden"), noinline, used)) int64_t tiny_six_first(void)
{
	return tiny_rewrite_six(1, 2, 3, 4, 5, 6) * 3; /* not a tail call */
}
#endif

#ifdef TINY_FORWARDER
/* ps4-abi ABI-111: a forwarder whose own run cannot see its second argument, and a caller of it.
 *
 *   sceTinyLateSecond   2 arguments: reads through rdi, then, ten instructions later, stores esi
 *                       through it.
 *   sceTinyForwards     the forwarder shape `push rbp; mov rbp,rsp; call F; pop rbp; ret` over
 *                       sceTinyLateSecond. The test's budget stops its run before the callee's
 *                       store of esi, so its own floor is 1, and 2 only through the forwarder. With
 *                       -DTINY_FORWARDS_CHANGED it changes the result after the call and is no
 *                       forwarder: the control.
 *   tiny_calls_forwards passes an address and 5, written at 32 bits, to sceTinyForwards imported by
 *                       NID (-DTINY_FORWARDS_SYM, `<nid>#A#A`).
 */
#ifdef TINY_FORWARDS_CHANGED
#define TINY_FORWARDS_AFTER "	add $1, %eax\n"
#else
#define TINY_FORWARDS_AFTER ""
#endif
__asm__(".text\n"
	".globl sceTinyLateSecond\n"
	".type sceTinyLateSecond, @function\n"
	"sceTinyLateSecond:\n"
	"	mov (%rdi), %eax\n"
	"	add $1, %eax\n"
	"	add $1, %eax\n"
	"	add $1, %eax\n"
	"	add $1, %eax\n"
	"	add $1, %eax\n"
	"	add $1, %eax\n"
	"	add $1, %eax\n"
	"	add $1, %eax\n"
	"	add $1, %eax\n"
	"	add $1, %eax\n"
	"	mov %esi, 4(%rdi)\n"
	"	ret\n"
	".size sceTinyLateSecond, .-sceTinyLateSecond\n"
	".globl sceTinyForwards\n"
	".type sceTinyForwards, @function\n"
	"sceTinyForwards:\n"
	"	push %rbp\n"
	"	mov %rsp, %rbp\n"
	"	call sceTinyLateSecond\n" TINY_FORWARDS_AFTER
	"	pop %rbp\n"
	"	ret\n"
	".size sceTinyForwards, .-sceTinyForwards\n");

extern int32_t tiny_forwards_import(int32_t *o, int32_t b) __asm__(TINY_FORWARDS_SYM);
static int32_t tiny_forwards_object[2];

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_calls_forwards(void)
{
	return tiny_forwards_import(tiny_forwards_object, 5) * 3; /* not a tail call */
}
#endif

/* ps4-abi ABI-130: an argument used only in arithmetic, beside the control that computes the same from a
 * constant; and SCE's errno conversion outside the two shapes that already say so, beside its
 * controls.
 *
 *   sceTinyScales            divides its first argument into a pair stored to module data, as
 *                            sceKernelUsleep does into a timespec: floor 1, a 32-bit read.
 *   sceTinyScalesConstant    the control: the same arithmetic on a constant it loads, no argument.
 *   __error                  the errno function, exported under its own name so its NID is __error's.
 *   sceTinyConvertsErrno     retries a hidden call while errno is EINTR, then returns
 *                            0x80020000 | errno: a conversion.
 *   sceTinyErrnoUnconverted  the control: returns errno as it is.
 *   sceTinyErrnoConstant     the control: calls __error and returns 0x80020000, made of no errno.
 */
uint32_t tiny_scaled[2];

void sceTinyScales(uint32_t us)
{
	tiny_scaled[0] = us / 1000000;
	tiny_scaled[1] = (us % 1000000) * 1000;
}

void sceTinyScalesConstant(void)
{
	volatile uint32_t constant = 1234567;
	uint32_t us = constant;
	tiny_scaled[0] = us / 1000000;
	tiny_scaled[1] = (us % 1000000) * 1000;
}

int32_t tiny_errno_slot;

/* In assembly, so the compiler cannot see what it returns and read errno without calling it. */
__asm__(".text\n"
	".globl __error\n"
	".type __error, @function\n"
	"__error:\n"
	"	lea tiny_errno_slot(%rip), %rax\n"
	"	ret\n"
	".size __error, .-__error\n");
extern int32_t *__error(void);

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_fails(uint32_t us)
{
	tiny_errno_slot = us > 7 ? 4 : 22;
	return us ? -1 : 0;
}

int32_t sceTinyConvertsErrno(uint32_t us)
{
	int32_t r;
	while ((r = tiny_fails(us)) != 0 && *__error() == 4)
		us >>= 1;
	if (r == 0)
		return 0;
	int32_t e = *__error();
	return e ? (int32_t)(0x80020000u | (uint32_t)e) : 0;
}

int32_t sceTinyErrnoUnconverted(uint32_t us)
{
	if (tiny_fails(us) == 0)
		return 0;
	return *__error();
}

int32_t sceTinyErrnoConstant(uint32_t us)
{
	if (tiny_fails(us) == 0)
		return 0;
	return *__error() ? (int32_t)0x80020000u : 0;
}

#ifdef TINY_MERGED_VALUES
/* ps4-abi ABI-156: one register holds two values one after the other, rename's result and then an SCE
 * error code, and decomp merges them into one variable, as sceKernelRename's: a person's name for
 * one of them splits it out. Built only with -DTINY_MERGED_VALUES, which exports it. */
int32_t sceTinyMergedValues(int32_t x)
{
	int32_t r = tiny_errno_callee(x) * 3;
	if (r >= 0)
		return r;
	int32_t e = *__error();
	return e ? e + (int32_t)0x80020000u : 0;
}
#endif

#ifdef TINY_CLOCK_GETTIME
/* ATL-15: an export under a libc name whose page's first parameter is a typedef, clockid_t, the
 * constants view's own case: callers pass it constants a FreeBSD family names in part. Built only
 * with -DTINY_CLOCK_GETTIME, which exports it; what it is declared with comes from a page. */
struct tiny_timespec {
	int64_t sec;
	int64_t nsec;
};

int32_t clock_gettime(int32_t clock_id, struct tiny_timespec *tp)
{
	tp->sec = clock_id;
	tp->nsec = 0;
	return 0;
}
#endif

/* ps4-abi ABI-151: writes 8 bytes at +0 and then reads 8 at +8, as libSceCommonDialog's +UyKxWAnqIU does:
 * the write extent is 8 and the access extent 16, recorded apart. */
struct ReadsPast {
	uint64_t out;
	uint64_t in;
};

uint64_t sceTinyReadsPastWrite(struct ReadsPast *p)
{
	p->out = 0x5a;
	__asm__ volatile("" ::: "memory");
	return p->in;
}

/* ps4-abi ABI-152: module state. tiny_state is one structure two functions access (a 4-byte write at +0 and
 * an 8-byte write at +8 by sceTinyStateSet, 4-byte reads at +0 and +4 by sceTinyStateGet), so its
 * accesses are one candidate range. tiny_lone holds two words side by side (one array, so the
 * compiler cannot move them apart), each used by a function of its own: the control, never one range. */
struct TinyState {
	int32_t a;
	int32_t b;
	int64_t c;
};

__attribute__((visibility("hidden"))) struct TinyState tiny_state;
__attribute__((visibility("hidden"))) int32_t tiny_lone[2];

#ifdef TINY_NUMBERS
/* atl-107.93: each number that the sets of the test have, compared with `v` by one instruction and
 * returned by another. */
#define TINY_NUMBER(n) "cmpl $" #n ", %1\n\tmovl $" #n ", %0\n\tje 1f\n\t"
#define TINY_NAMED(v, out)                                                                \
	__asm__ volatile(TINY_NUMBER(0x0) TINY_NUMBER(0x3) TINY_NUMBER(0x5) TINY_NUMBER(0x7) \
		TINY_NUMBER(0x8) TINY_NUMBER(0x9) TINY_NUMBER(0x25) TINY_NUMBER(0x7fffffff)   \
		TINY_NUMBER(0x80000000) TINY_NUMBER(0x1ff) TINY_NUMBER(0x80002200)          \
		TINY_NUMBER(0xffffffff) "1:" : "=&r"(out) : "r"(v) : "cc")
#endif

int32_t sceTinyStateSet(int32_t v)
{
	tiny_state.a = v;
	tiny_state.c = v;
#ifdef TINY_NUMBERS
	int32_t out;
	TINY_NAMED(v, out);
	return out;
#else
	return 0;
#endif
}

int32_t sceTinyStateGet(void)
{
	return tiny_state.a + tiny_state.b;
}

int32_t sceTinyLoneA(void)
{
	return tiny_lone[0];
}

int32_t sceTinyLoneB(int32_t v)
{
	tiny_lone[1] = v;
	return 0;
}

#ifdef TINY_LIBC
/* ps4-abi ABI-159: an export under a name libc declares, and a caller of it. The type is tiny's own: what
 * the decompiler is told of it comes from a manual page and the pinned headers, never from here. */
struct tiny_once {
	int32_t state;
};

__attribute__((noinline)) int32_t pthread_once(struct tiny_once *once, void (*init)(void))
{
	if (once->state == 0) {
		once->state = 1;
		init();
	}
	return 0;
}

__attribute__((visibility("hidden"))) struct tiny_once tiny_once_control;

__attribute__((noinline, visibility("hidden"))) void tiny_once_init(void)
{
	tiny_state.b = 7;
}

int32_t sceTinyCallsOnce(void)
{
	return pthread_once(&tiny_once_control, tiny_once_init) + 1; /* not a tail call */
}

/* A libc name whose page's type is a typedef the pinned headers resolve to a scalar. */
int32_t getpid(void)
{
	return tiny_state.b;
}
#endif

#ifdef TINY_CONSTANT_CALLER
/* ps4-abi ABI-160: constants passed at call sites, the owner's case in miniature. sceTinyProcessTime calls
 * sceTinyClockGet(15, ts) directly, as libkernel's sceKernelGetProcessTime calls clock_gettime; the
 * control, sceTinyClockAfter, passes a value it computed. Through an import (-DTINY_CLOCK_SYM, the
 * test names it `<nid>#A#A`), tiny_passes_fifteen passes 15 and tiny_passes_computed a computed
 * value, so the sweep of the module as its own caller sees both too. The test exports the three. */
struct TinyTime {
	int64_t sec;
	int64_t nsec;
};

__attribute__((noinline)) int32_t sceTinyClockGet(int32_t clock, struct TinyTime *ts)
{
	ts->sec = clock;
	return 0;
}

int32_t sceTinyProcessTime(struct TinyTime *ts)
{
	return sceTinyClockGet(15, ts) + 1; /* not a tail call */
}

int32_t sceTinyClockAfter(int32_t clock, struct TinyTime *ts)
{
	return sceTinyClockGet(clock * 3, ts) + 1;
}

extern int32_t tiny_clock_import(int32_t clock, struct TinyTime *ts) __asm__(TINY_CLOCK_SYM);

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_passes_fifteen(struct TinyTime *ts)
{
	return tiny_clock_import(15, ts) + 1;
}

__attribute__((visibility("hidden"), noinline, used)) int32_t tiny_passes_computed(int32_t c, struct TinyTime *ts)
{
	return tiny_clock_import(c * 3, ts) + 1;
}
#endif

/* ps4-abi ABI-144: arguments kept across a call in callee-saved registers, then used.
 *
 *   sceTinyKeepsAcross       keeps both arguments across a call to tiny_counts, then computes with
 *                            them: floor 2, each a read as an operand of the register it was moved to.
 *   sceTinyKeepsAcrossTrap   keeps both across a call to tiny_checks, which traps while tiny_ready is
 *                            0 (as the probe finds it), then stores them into a pair whose address it
 *                            passes to sceTinyTakesPair: the ordinary run ends inside tiny_checks, and
 *                            the floor, 2, comes from the run that answers that call.
 *   sceTinyKeepsUnused       the control: keeps its argument across tiny_counts and never uses it.
 *   sceTinyKeepsUnusedTrap   the control: the same across tiny_checks. Neither gets a floor.
 */
struct TinyPair {
	uint64_t first;
	uint64_t second;
};
int32_t tiny_ready;
int32_t tiny_count;

__attribute__((visibility("hidden"), noinline, used)) void tiny_counts(void)
{
	tiny_count++;
}

__attribute__((visibility("hidden"), noinline, used)) void tiny_checks(void)
{
	if (!tiny_ready)
		__builtin_trap();
	tiny_count++;
}

__attribute__((noinline)) int32_t sceTinyTakesPair(struct TinyPair *p)
{
	return p->first == p->second;
}

int32_t sceTinyKeepsAcross(uint64_t a, uint64_t b)
{
	tiny_counts();
	return (int32_t)(a * 3 + b);
}

int32_t sceTinyKeepsAcrossTrap(uint64_t a, uint64_t b)
{
	struct TinyPair p;
	tiny_checks();
	p.first = a;
	p.second = b;
	return sceTinyTakesPair(&p) + 1; /* not a tail call */
}

void sceTinyKeepsUnused(uint64_t a)
{
	uint64_t kept = a;
	tiny_counts();
	__asm__ volatile("" : : "r"(kept));
}

void sceTinyKeepsUnusedTrap(uint64_t a)
{
	uint64_t kept = a;
	tiny_checks();
	__asm__ volatile("" : : "r"(kept));
}

/* ps4-abi ABI-144: arguments stored into the structure an ioctl passes.
 *
 *   sceTinyIoctlPair   stores both arguments into a pair whose address it passes to a stub of
 *                      FreeBSD's ioctl (54), with the command _IOW(0x80, 2, 16): two fields of a
 *                      16-byte structure the kernel reads, at 0 and 8.
 *   sceTinyStoresPair  the control: the same pair, passed to sceTinyTakesPair, which is no ioctl.
 */
__asm__(".text\n"
	".hidden tiny_stub_ioctl\n"
	".type tiny_stub_ioctl, @function\n"
	"tiny_stub_ioctl:\n"
	"	mov $0x36, %rax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	ret\n");
extern int32_t tiny_stub_ioctl(int32_t fd, uint64_t command, void *arg);

int32_t sceTinyIoctlPair(uint64_t a, uint64_t b)
{
	struct TinyPair p;
	p.first = a;
	p.second = b;
	return tiny_stub_ioctl(3, 0x80108002u, &p) + 1; /* not a tail call */
}

int32_t sceTinyStoresPair(uint64_t a, uint64_t b)
{
	struct TinyPair p;
	p.first = a;
	p.second = b;
	TINY_RETURN(sceTinyTakesPair(&p) + 1); /* not a tail call */
}

#if defined(TINY_CANARY) && defined(TINY_CLOCK_GETTIME)
/* ATL-24: the stack protector as libkernel's sceKernelGetProcessTime has it, which the C folds
 * into one line. The module exports its guard __stack_chk_guard and __stack_chk_fail, as libkernel
 * does, and sceTinyCanary is written out as the compiler writes a protected function (atlas-testkit's
 * canary.c is the compiler's own), so the rest of tiny.c is built without one: the guard stored at
 * rbp-0x10 at entry, compared before the return, __stack_chk_fail and ud2. Built only with
 * -DTINY_CANARY, which exports the three. */
uint64_t __stack_chk_guard;

__attribute__((noreturn)) void __stack_chk_fail(void)
{
	__builtin_trap();
}

__attribute__((naked)) int64_t sceTinyCanary(void)
{
	__asm__("pushq %rbp\n"
		"movq %rsp, %rbp\n"
		"pushq %rbx\n"
		"subq $0x18, %rsp\n"
		"leaq __stack_chk_guard(%rip), %rbx\n"
		"leaq -0x20(%rbp), %rsi\n"
		"movl $0xf, %edi\n"
		"movq (%rbx), %rax\n"
		"movq %rax, -0x10(%rbp)\n"
		"callq clock_gettime\n"
		"movq -0x18(%rbp), %rax\n"
		"movq (%rbx), %rcx\n"
		"cmpq -0x10(%rbp), %rcx\n"
		"jne 1f\n"
		"addq $0x18, %rsp\n"
		"popq %rbx\n"
		"popq %rbp\n"
		"retq\n"
		"1:\n"
		"callq __stack_chk_fail\n"
		"ud2\n");
}
#endif

#ifdef TINY_PASSES_FUNCTION
/* ATL-25: a function passed by its address, as libkernel's sceKernelGetDirectMemorySize passes
 * fn_16ff0 to pthread_once. tiny_passed and tiny_runs are hidden, so the C names each fn_<addr>
 * where .eh_frame lists it: sceTinyPassesFunction stores tiny_passed's address in the structure it
 * is given and calls it through there, then gives it to tiny_runs, which calls it. Built only with -DTINY_PASSES_FUNCTION,
 * which exports sceTinyPassesFunction. */
__attribute__((noinline, visibility("hidden"))) void tiny_passed(void)
{
	/* Nothing of tiny's data: the accesses other views count stay theirs. */
	__asm__ volatile("");
}

__attribute__((noinline, visibility("hidden"))) int32_t tiny_runs(void (*f)(void), int32_t x)
{
	f();
	return x + 1;
}

struct tiny_ops {
	void (*volatile run)(void);
};

int32_t sceTinyPassesFunction(struct tiny_ops *ops, int32_t x)
{
	ops->run = tiny_passed;
	ops->run();
	return tiny_runs(tiny_passed, x) + 1; /* not a tail call */
}
#endif

#ifdef TINY_DEVICE
/* ATL-29, ATL-30: an init function as libkernel's fn_16ff0 is, which sceKernelGetDirectMemorySize
 * passes to pthread_once. tiny_device_init is hidden, so the C names it fn_<addr>: it writes each
 * of three paths from "/dev/tiny%d" with snprintf and opens it, keeps each descriptor in its cell of
 * tiny_device_fds and in tiny_device_fd (set to -1 first, so its writes are not all open's), asks
 * the last for its size by ioctl _IOR(0x80, 10, 8) and keeps it in tiny_device_size, writes the
 * constant 7 to tiny_device_mode (the control: no name is proposed for it), and exits where one
 * fails, ud2 after. sceTinyDeviceSize runs it once by pthread_once and returns tiny_device_size.
 * open, snprintf, ioctl, exit and pthread_once are exported under libc's names, so the code calls
 * them by name, never inlined. Built only with -DTINY_DEVICE, which exports the six. */
__attribute__((visibility("hidden"))) int32_t tiny_device_fd;
__attribute__((visibility("hidden"))) uint64_t tiny_device_size;
__attribute__((visibility("hidden"))) int32_t tiny_device_fds[3];
__attribute__((visibility("hidden"))) int32_t tiny_device_mode;
__attribute__((visibility("hidden"))) int32_t tiny_device_once;

__attribute__((noinline)) int32_t open(const char *path, int32_t flags)
{
	return path[0] + flags;
}

__attribute__((noinline)) int32_t snprintf(char *buffer, uint64_t size, const char *format, int32_t n)
{
	buffer[0] = format[0];
	buffer[size - 1] = (char)n;
	return 1;
}

__attribute__((noinline)) int32_t ioctl(int32_t fd, uint64_t command, void *arg)
{
	return tiny_stub_ioctl(fd, command, arg);
}

__attribute__((noinline)) void exit(int32_t status)
{
	tiny_device_mode = status;
	/* Not inferred noreturn, so its caller puts its own ud2 after the call, as libkernel's does. */
	if (status)
		__builtin_trap();
}

__attribute__((noinline)) int32_t pthread_once(int32_t *once, void (*init)(void))
{
	if (*once == 0) {
		*once = 1;
		init();
	}
	return 0;
}

/* One device opened: its path written, opened, its descriptor kept in cell k. */
#define TINY_OPEN_ONE(k)                               \
	snprintf(path, sizeof path, "/dev/tiny%d", k); \
	fd = open(path, 2);                            \
	if (fd == -1)                                  \
		goto fail;                             \
	tiny_device_fd = fd;                           \
	tiny_device_fds[k] = fd;

__attribute__((noinline, visibility("hidden"))) void tiny_device_init(void)
{
	char path[32];
	int32_t fd;
	uint64_t size = 0;
	tiny_device_fd = -1;
	TINY_OPEN_ONE(0)
	TINY_OPEN_ONE(1)
	TINY_OPEN_ONE(2)
	if (ioctl(tiny_device_fd, 0x4008800au, &size) == -1)
		goto fail;
	tiny_device_size = size;
	tiny_device_mode = 7;
	return;
fail:
	exit(1);
	__builtin_trap();
}

uint64_t sceTinyDeviceSize(void)
{
	pthread_once(&tiny_device_once, tiny_device_init);
	return tiny_device_size;
}
#endif

#ifdef TINY_SPLIT
/* ATL-45: a register holding two values one after the other, as libkernel's dmem_init keeps a sysctl
 * name and then _getprogname()'s result in one: tiny_split_handle's result is kept in a callee-saved
 * register across two calls, then tiny_split_count's in the same register across two more, and
 * decomp merges the two into one variable a person splits. And a stack slot used for two purposes,
 * its address passed to calls, as dmem_init's asStack_48: a size ioctl writes (_IOR, 8 bytes) and
 * then a mode of 4 bytes tiny_split_mode is given (in tiny_split_slot, which sceTinySplitsSlot
 * calls). Each callee reads what it is given, so decomp
 * recovers its parameters (ABI-131); none is given a constant, so the constants view lists no new
 * argument. Built only with -DTINY_SPLIT (and -DTINY_DEVICE, for ioctl),
 * which exports sceTinySplitsRegister and sceTinySplitsSlot. */
__attribute__((noinline, visibility("hidden"))) int64_t tiny_split_handle(int32_t x)
{
	return (int64_t)x * 7 + 3;
}

__attribute__((noinline, visibility("hidden"))) int64_t tiny_split_count(int32_t x)
{
	return (int64_t)x * 11 + 5;
}

__attribute__((noinline, visibility("hidden"))) int64_t tiny_split_use(int64_t v, int32_t k)
{
	return v * 3 + k;
}

int64_t sceTinySplitsRegister(int32_t x)
{
	int64_t handle = tiny_split_handle(x);
	int64_t s = tiny_split_use(handle, x);
	s += tiny_split_use(handle, x + 1);
	int64_t count = tiny_split_count(x);
	s += tiny_split_use(count, x + 2);
	s += tiny_split_use(count, x + 3);
	return s;
}

__attribute__((noinline, visibility("hidden"))) int32_t tiny_split_mode(int32_t *mode)
{
	return *mode + 1;
}

__attribute__((noinline, visibility("hidden"))) int32_t tiny_split_slot(int32_t fd)
{
	union {
		uint64_t size;
		int32_t mode;
	} u;
	u.size = 0;
	if (ioctl(fd, 0x4008800au, &u.size) == -1)
		return -1;
	int32_t got = (int32_t)u.size;
	u.mode = got * 3;
	return tiny_split_mode(&u.mode);
}

/* The slot's function is hidden, so the constant it gives ioctl is no export's argument. */
int32_t sceTinySplitsSlot(int32_t fd)
{
	return tiny_split_slot(fd) + 1; /* not a tail call */
}
#endif

#ifdef TINY_SDK_SAME
/* decision-23 (owner, 2026-10-12): sceTinySdkSame holds an exact gate (cmp with 0x05000000, jb)
 * whose two sides do the same, so its arms differ in no measured fact and it keeps its callers. */
__asm__(".text\n"
	".globl sceTinySdkSame\n"
	".type sceTinySdkSame, @function\n"
	"sceTinySdkSame:\n"
	"	push %rbp\n"
	"	mov %rsp, %rbp\n"
	"	sub $16, %rsp\n"
	"	lea -0x4(%rbp), %rdi\n"
	"	call tiny_sdk_version\n"
	"	cmpl $0x5000000, -0x4(%rbp)\n"
	"	jb 1f\n"
	"	nop\n"
	"1:	xor %eax, %eax\n"
	"	add $16, %rsp\n"
	"	pop %rbp\n"
	"	ret\n"
	".size sceTinySdkSame, .-sceTinySdkSame\n");
#endif

#ifdef TINY_LARGE_DATA
/* ATL-84: a large zero-filled array, as a title's eboot.bin holds tens of megabytes of data past
 * its code, and sceTinyLarge, which takes the address of 64 places in it (a lea each), keeping
 * each in tiny_large_sink. Built only with -DTINY_LARGE_DATA, which exports sceTinyLarge. */
__attribute__((visibility("hidden"))) char tiny_large[32 << 20];
__attribute__((visibility("hidden"))) char *volatile tiny_large_sink;
#define TINY_LARGE_1(k) tiny_large_sink = &tiny_large[(k) << 18];
#define TINY_LARGE_8(k)                                                                        \
	TINY_LARGE_1(k) TINY_LARGE_1(k + 1) TINY_LARGE_1(k + 2) TINY_LARGE_1(k + 3)               \
	TINY_LARGE_1(k + 4) TINY_LARGE_1(k + 5) TINY_LARGE_1(k + 6) TINY_LARGE_1(k + 7)
void sceTinyLarge(void)
{
	TINY_LARGE_8(0) TINY_LARGE_8(8) TINY_LARGE_8(16) TINY_LARGE_8(24)
	TINY_LARGE_8(32) TINY_LARGE_8(40) TINY_LARGE_8(48) TINY_LARGE_8(56)
}
#endif

#if defined(TINY_COPY) && defined(TINY_DEVICE)
/* ATL-100.7 (decision-31): tiny.c's code copied into another image (atlas_app::tiny's
 * libSceTinyCopy), which exports two functions tiny keeps to itself under names of its own:
 * tiny_errno_callee as sceTinyErrnoCallee and tiny_device_init as sceTinyDeviceInit. Each name is
 * a symbol at the function's start, so nothing of the code moves. Built only with -DTINY_COPY. */
__asm__(".globl sceTinyErrnoCallee\n"
	".set sceTinyErrnoCallee, tiny_errno_callee\n"
	".globl sceTinyDeviceInit\n"
	".set sceTinyDeviceInit, tiny_device_init\n");
#endif

#ifdef TINY_LIBC_PARAMS
/* ATL-107.35: wholly synthetic code. The page, rather than this C spelling, names scp. */
int32_t sigreturn(void *context)
{
	return *(volatile int32_t *)context;
}
#endif

/* DT_INIT and DT_FINI: the loader calls these, and the SCE builder expects them to exist. */
void _init(void) {}
void _fini(void) {}

#ifdef TINY_OUTSIDE_CODE
/* A register-indirect tail to shared code with no unwind function of its own.
 * The marker is deliberately ours, so tests locate it without any console address. */
__asm__(
    ".text\n"
    ".p2align 4\n"
    ".type tiny_outside_wrapper,@function\n"
    "tiny_outside_wrapper:\n"
    ".cfi_startproc\n"
    "leaq .Ltiny_outside_stub(%rip), %rdx\n"
    "jmp *%rdx\n"
    ".cfi_endproc\n"
    ".size tiny_outside_wrapper, .-tiny_outside_wrapper\n"
    ".Ltiny_outside_stub:\n"
    "movl $0x13572468, %eax\n"
    "ret\n"
    "testl %eax, %eax\n"
    "jne .Ltiny_outside_exit\n"
    ".rept 1040\n"
    "nop\n"
    ".endr\n"
    ".Ltiny_outside_exit:\n"
    "ret\n"
    ".type tiny_after_stub,@function\n"
    "tiny_after_stub:\n"
    ".cfi_startproc\n"
    "xorl %eax, %eax\n"
    "ret\n"
    ".cfi_endproc\n"
    ".size tiny_after_stub, .-tiny_after_stub\n"
);
#endif

#ifdef TINY_CONDITIONAL_TAIL
/* ATL-107.66: a function whose conditional jumps lead inside itself, to another function's start,
 * into the middle of a third and back to its own start. The callee calls a function nothing else
 * reaches. They lie before it: an export's listing reads on to the furthest jump ahead.
 * With TINY_CONDITIONAL_PLAIN no unwind table lists any of them. */
#ifdef TINY_CONDITIONAL_PLAIN
#define TINY_BEGIN(name) ".type " name ",@function\n" name ":\n"
#define TINY_END(name) ".size " name ", .-" name "\n"
#else
#define TINY_BEGIN(name) ".type " name ",@function\n" name ":\n.cfi_startproc\n"
#define TINY_END(name) ".cfi_endproc\n.size " name ", .-" name "\n"
#endif
__asm__(
    ".pushsection .text\n"
    ".p2align 4\n"
    TINY_BEGIN("tiny_conditional_callee")
    "call tiny_conditional_second\n"
    "addl $7, %eax\n"
    "ret\n"
    TINY_END("tiny_conditional_callee")
    ".p2align 4\n"
    TINY_BEGIN("tiny_conditional_second")
    "movl $9, %eax\n"
    "ret\n"
    TINY_END("tiny_conditional_second")
    ".p2align 4\n"
    TINY_BEGIN("tiny_conditional_third")
    "movl $11, %eax\n"
    ".Ltiny_conditional_middle:\n"
    "addl $13, %eax\n"
    "ret\n"
    TINY_END("tiny_conditional_third")
    ".p2align 4\n"
    ".globl sceTinyConditionalTail\n"
    TINY_BEGIN("sceTinyConditionalTail")
    ".Ltiny_conditional_start:\n"
    "testl %edi, %edi\n"
    "je .Ltiny_conditional_inside\n"
    "cmpl $1, %edi\n"
    "je tiny_conditional_callee\n"
    "cmpl $2, %edi\n"
    "jl .Ltiny_conditional_middle\n"
    "decl %edi\n"
    "jne .Ltiny_conditional_start\n"
    ".Ltiny_conditional_inside:\n"
    "xorl %eax, %eax\n"
    "ret\n"
    TINY_END("sceTinyConditionalTail")
    /* Names to export the callee under where no unwind table lists its start. */
    ".globl sceTinyConditionalCallee\n"
    ".type sceTinyConditionalCallee,@function\n"
    ".set sceTinyConditionalCallee, tiny_conditional_callee\n"
    ".popsection\n"
);
#endif

#ifdef TINY_READONLY_GLOBAL
/* A RIP-relative load from read-only data, absent from the writable-global scan.
 * Inline assembly prevents constant folding without making the data writable. */
typedef int64_t tiny_readonly_vector __attribute__((vector_size(16)));
static const tiny_readonly_vector tiny_readonly_value = {0x13572468, 0x24681357};
extern void sceTinyTouchReadonlyInput(int32_t *input);
static __attribute__((noinline)) int32_t tiny_readonly_worker(int32_t input)
{
	int32_t local = input;
	sceTinyTouchReadonlyInput(&local);
	tiny_readonly_vector value = {local, local};
	__asm__ volatile("vpaddq %1, %0, %0" : "+x"(value) : "m"(tiny_readonly_value));
	return sceTinyHelper((int32_t)(value[0] ^ value[1]));
}
int32_t sceTinyReadsReadonly(int32_t input)
{
#ifdef TINY_NUMBERS
	if (input < 0) {
		int32_t out;
		TINY_NAMED(tiny_state.a, out);
		return out;
	}
#endif
#ifdef TINY_NUMBERS_TABLE
	if (input > 0x1000) {
		/* `input` is searched in the first column of a table, which lies in no code. */
		static int32_t tiny_modes[2][2] = {{0x1025, 0x72d1}, {0x1026, 0x72d2}};
		int32_t out;
		__asm__ volatile("leaq %2, %%rdx\n\txorl %0, %0\n"
			"1:\tcmpl %1, (%%rdx)\n\tje 2f\n\tincl %0\n\taddq $8, %%rdx\n\t"
			"cmpl $2, %0\n\tjne 1b\n2:"
			: "=&r"(out) : "r"(input), "m"(tiny_modes) : "rdx", "cc");
		return out;
	}
#endif
	return tiny_readonly_worker(input);
}
#endif

#ifdef TINY_LOCAL_LOOPS
/* ATL-107.40: two LEB loops deliberately reuse their pointer, shift and value
 * registers. Naming one isolates its merge groups and exposes the other copies.
 * Kept behind a flag so the standard module and recordings do not change. */
__asm__(".pushsection .text\n"
        ".globl sceTinyLocalLoops\n"
        ".type sceTinyLocalLoops, @function\n"
        "sceTinyLocalLoops:\n"
        ".cfi_startproc\n"
        "mov %rdx, %r9\n"
        "mov %rsi, %r10\n"
        "lea 1(%rdi), %rsi\n"
        "xor %ecx, %ecx\n"
        "xor %edx, %edx\n"
        "1:\n"
        "movzbl -1(%rsi), %r8d\n"
        "inc %rsi\n"
        "mov %r8d, %eax\n"
        "and $127, %eax\n"
        "shl %cl, %rax\n"
        "or %rax, %rdx\n"
        "add $7, %ecx\n"
        "test %r8b, %r8b\n"
        "js 1b\n"
        "mov %rdx, (%r9)\n"
        "sub %rdi, %rsi\n"
        "mov %rsi, 8(%r9)\n"
        "lea 1(%r10), %rsi\n"
        "xor %ecx, %ecx\n"
        "xor %edx, %edx\n"
        "2:\n"
        "movzbl -1(%rsi), %r8d\n"
        "inc %rsi\n"
        "mov %r8d, %eax\n"
        "and $127, %eax\n"
        "shl %cl, %rax\n"
        "or %rax, %rdx\n"
        "add $7, %ecx\n"
        "test %r8b, %r8b\n"
        "js 2b\n"
        "test $64, %r8b\n"
        "jz 3f\n"
        "cmp $64, %ecx\n"
        "jae 3f\n"
        "mov $-1, %rax\n"
        "shl %cl, %rax\n"
        "or %rax, %rdx\n"
        "3:\n"
        "mov %rdx, 16(%r9)\n"
        "sub %r10, %rsi\n"
        "mov %rsi, 24(%r9)\n"
        "mov %rdx, %rax\n"
        "ret\n"
        ".cfi_endproc\n"
        ".size sceTinyLocalLoops, .-sceTinyLocalLoops\n"
        ".popsection\n");
#endif

#ifdef TINY_VARIADIC
/* fnVariadic under a name the console's rules take, with one fixed argument (atl-107.83). */
int32_t sceTinyAddsList(int32_t count, ...)
{
	__builtin_va_list ap;
	int32_t total = 0;
	__builtin_va_start(ap, count);
	for (int32_t i = 0; i < count; i++)
		total += __builtin_va_arg(ap, int32_t);
	__builtin_va_end(ap);
	return total;
}
#endif

#ifdef TINY_LOCAL_DIVISOR
/* One signed global load, used at both widths. Ghidra merges the rounded result
 * with the divisor; naming that result requires a split before naming R11.
 * Assembly preserves this shape; the standard module excludes this fixture. */
static int32_t tiny_local_divisor __attribute__((used)) = 4096;
__asm__(".pushsection .text\n"
        ".globl sceTinyLocalDivisor\n"
        ".type sceTinyLocalDivisor, @function\n"
        "sceTinyLocalDivisor:\n"
        ".cfi_startproc\n"
        "mov %rsi, %r10\n"
        "movslq tiny_local_divisor(%rip), %r11\n"
        "mov %rdi, %rax\n"
        "or %r11, %rax\n"
        "shr $32, %rax\n"
        "jnz 1f\n"
        "mov %edi, %eax\n"
        "xor %edx, %edx\n"
        "div %r11d\n"
        "jmp 2f\n"
        "1:\n"
        "mov %rdi, %rax\n"
        "xor %edx, %edx\n"
        "div %r11\n"
        "2:\n"
        "mov %rax, %rsi\n"
        "inc %rsi\n"
        "imul %r11, %rsi\n"
        "test %rdx, %rdx\n"
        "cmovz %rdi, %rsi\n"
        "mov %rsi, (%r10)\n"
        "mov %rsi, %rax\n"
        "ret\n"
        ".cfi_endproc\n"
        ".size sceTinyLocalDivisor, .-sceTinyLocalDivisor\n"
        ".popsection\n");
#endif

#ifdef TINY_ARRAY_GLOBAL
/* ATL-107.45: only the array regression fixture builds this byte-reading function. */
__attribute__((visibility("hidden"))) volatile uint8_t tiny_array_bytes[152];
int32_t sceTinyArrayBytes(void)
{
	return tiny_array_bytes[0] + tiny_array_bytes[32] + tiny_array_bytes[151];
}
#endif

#ifdef TINY_PROTOTYPE_TYPES
/* Prototype propagation fixtures. The normal module and recordings keep their layout. */
struct TinyPrototypeInfo { uint64_t value; };
static struct TinyPrototypeInfo tiny_prototype_info = {37};
static __attribute__((noinline)) int32_t tiny_prototype_pid(void)
{
	int32_t value = 37;
	__asm__ volatile("" : "+r"(value));
	return value;
}
static __attribute__((noinline)) int64_t tiny_prototype_offset(int64_t offset)
{
	__asm__ volatile("" : "+r"(offset));
	return offset;
}
static __attribute__((noinline)) struct TinyPrototypeInfo *tiny_prototype_get_info(void)
{
	struct TinyPrototypeInfo *info = &tiny_prototype_info;
	__asm__ volatile("" : "+r"(info)); /* preserve the returned address in this function */
	return info;
}
#ifdef TINY_NUMBERS
int32_t sceTinyPrototypePid(void)
{
	int32_t out;
	__asm__ volatile("nop"); /* the first instruction names no number */
	if (tiny_state.b) {
		out = tiny_prototype_pid();
		__asm__ volatile("" : "+r"(out)); /* a call, and no jump */
		return out;
	}
	TINY_NAMED(tiny_state.a, out);
	return out;
}
#else
int32_t sceTinyPrototypePid(void) { return tiny_prototype_pid() + 1; }
#endif
int64_t sceTinyPrototypeOffset(int64_t offset) { return tiny_prototype_offset(offset) + 1; }
struct TinyPrototypeInfo *sceTinyPrototypeInfo(void)
{
	struct TinyPrototypeInfo *info = tiny_prototype_get_info();
	__asm__ volatile("" : "+r"(info)); /* keep a call the test can follow */
	return info;
}
#endif

#ifdef TINY_DIRECT_CALLS
/* ATL-107.63: what makes tiny_direct_callee a direct callee, one function for each case.
 *
 *   sceTinyDirectTail     jumps to it, and that jump is its last instruction.
 *   sceTinyDirectAddress  the control: takes its address and calls nothing.
 *   sceTinyDirectOperand  the control: a constant of its holds the bytes of a call to it. The byte
 *                         of data before it takes its first four bytes into one instruction of a
 *                         linear decode, which then reads the constant as code.
 *   sceTinyDirectOver     the control: no unwind table lists it, and it jumps into the function
 *                         after it, so an export's listing reads on over tiny_direct_next's call.
 */
#define TINY_DIRECT_FN(name, body)                                                                  \
	".type " name ", @function\n" name ":\n"                                                     \
	"	.cfi_startproc\n" body "	.cfi_endproc\n"                                           \
	".size " name ", .-" name "\n"
__asm__(
    ".pushsection .text\n"
    ".p2align 4\n"
    TINY_DIRECT_FN("tiny_direct_callee", "movl $9, %eax\nret\n")
    ".p2align 4\n"
    ".globl sceTinyDirectTail\n"
    TINY_DIRECT_FN("sceTinyDirectTail", "xorl %edi, %edi\njmp tiny_direct_callee\n")
    ".p2align 4\n"
    ".globl sceTinyDirectAddress\n"
    TINY_DIRECT_FN("sceTinyDirectAddress", "leaq tiny_direct_callee(%rip), %rax\nret\n")
    ".p2align 4\n"
    ".byte 0xb8\n"
    ".globl sceTinyDirectOperand\n"
    TINY_DIRECT_FN("sceTinyDirectOperand",
        "xorl %eax, %eax\n"
        ".byte 0x48, 0xb8, 0xe8\n"
        ".long tiny_direct_callee - . - 4\n"
        ".byte 0x90, 0x90, 0x90\n"
        "ret\n")
    ".p2align 4\n"
    ".globl sceTinyDirectOver\n"
    ".type sceTinyDirectOver, @function\n"
    "sceTinyDirectOver:\n"
    "testl %edi, %edi\n"
    "jne .Ltiny_direct_inside\n"
    "ret\n"
    ".size sceTinyDirectOver, .-sceTinyDirectOver\n"
    TINY_DIRECT_FN("tiny_direct_next",
        "call tiny_direct_callee\n"
        ".Ltiny_direct_inside:\n"
        "ret\n")
    ".popsection\n"
);
#endif
