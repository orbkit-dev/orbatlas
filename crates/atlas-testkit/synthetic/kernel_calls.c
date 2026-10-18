/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module of kernel interface facts (ATL-88.8, the plan's KT): syscall stubs and calls to them,
 * inline syscalls, and calls to the functions stage 3 watches (open, ioctl, sysctl, sysctlbyname,
 * mmap, sem_open, sceKernelCreateSema), each given a value the reading establishes or one it must
 * report as not established. Built by atlas-testkit's sce::build_kernel_calls, never read off a
 * console; every path, number and name in it is invented. Its imports come from libkernel by NID of
 * their plain names. Where a case needs an exact instruction sequence it is in assembly; the rest is
 * C, as clang compiles it at -O1.
 *
 * Stubs and stub calls (stage 2):
 *   sceKernelCallsStub54       mov rax, 54; mov r10, rcx; syscall; ret: an exported stub of 54.
 *   kernel_calls_stub_4        the same with 4, not exported: found by its .eh_frame start alone.
 *   sceKernelCallsNotAStub     the control: mov rax, imm32 with imm32 0x80000001 (sign-extended,
 *                              so rax is negative): the stub's shape, no stub.
 *   sceKernelCallsCallStub     mov rsi, rdx; call kernel_calls_stub_4: a stub call of 4,
 *                              unchanged rdi, rdx, rcx, r8, r9 (rsi moved: the control).
 *   sceKernelCallsCallStub54   call sceKernelCallsStub54 with nothing written: a stub call of 54,
 *                              all six unchanged.
 *   sceKernelCallsCallNotAStub the control: calls sceKernelCallsNotAStub: no stub call.
 *   sceKernelCallsStubLoop     calls kernel_calls_stub_4 in a loop: not read (backward branch).
 *   sceKernelCallsInline20     mov eax, 20; syscall: an inline syscall of 20.
 *   sceKernelCallsInlineLoad   the control: mov eax, [rdi]; syscall: its number a load.
 *
 * Imports (stage 2): every import listed with its sites by class. ioctl is called once through its
 * GOT slot (indirect, sceKernelCallsIndirect); sysctlbyname is tail-called (sceKernelCallsByNameTail
 * and the switch); sem_open's address is taken (ref, sceKernelCallsAddress); shm_unlink is named
 * only by a data word (kernel_calls_unused): listed with no site at all, the control.
 *
 * Arguments (stage 3), what the reading of each position gives:
 *   sceKernelCallsOpenLiteral   open("/dev/tinydev0", 2): string, integer 0x2.
 *   sceKernelCallsOpenCopy      lea rax, path; mov rdi, rax; open: string through a copy.
 *   sceKernelCallsOpenPassed    open(path passed in, 2): entry.
 *   sceKernelCallsOpenWritable  open of "/dev/tinydev2" in a writable global: writable.
 *   sceKernelCallsOpenStack     open of a path snprintf builds on the stack: stack.
 *   sceKernelCallsOpenLoaded    open(paths[1], 2): load.
 *   sceKernelCallsOpenIoctl     fd = open("/dev/tinydev0", 2), a branch away when fd < 0, then
 *                               ioctl(fd, 0xc0084401, buf): from-call (that open), ioctl-command
 *                               in_out, size 8, group 'D', number 1.
 *   sceKernelCallsIoctlPassed   ioctl(fd passed in, 0xc0084402, buf): entry.
 *   sceKernelCallsIoctlGlobal   ioctl(an fd read from a global, 0x40044403, buf): load.
 *   sceKernelCallsIoctlEither   one of two opens, chosen by a branch, then ioctl(fd, 0xc0084404):
 *                               two from-call values, one path each.
 *   sceKernelCallsIoctlLoop     fd = open(...), then ioctl(fd, 0xc0084405, buf) in a loop: from-call;
 *                               the back edge is not taken.
 *   sceKernelCallsIndirect      ioctl(fd passed in, 0x20004406) through the GOT slot: an indirect
 *                               site, command void, size 0, group 'D', number 6.
 *   sceKernelCallsSwitch        a switch clang lays out as a jump table: not read (indirect jump).
 *   sceKernelCallsSysctlStack   MIB {1, 14} stored as two dwords on the stack, namelen 2: int-array
 *                               [1, 14] from the stack.
 *   sceKernelCallsSysctlMerged  the same MIB in C: clang stores it as one qword, split into its
 *                               entries [1, 14] (decision-27 D9).
 *   sceKernelCallsSysctlCount   the same MIB, namelen passed in: count-not-constant.
 *   sceKernelCallsSysctlWritable a MIB {1, 6} in a writable global: writable.
 *   sceKernelCallsByName        sysctlbyname("kern.tinyname", ...): string.
 *   sceKernelCallsByNameTail    sysctlbyname("kern.tinytail", ...) as a tail call: string, at a tail.
 *   sceKernelCallsMmap          mmap(0, 0x4000, 3, 0x1002, -1, 0): constants, fd -1.
 *   sceKernelCallsSemOpen       sem_open("/tinysem", 0x200, 0644, 1): string, integer 0x200.
 *   sceKernelCallsCreateSema    sceKernelCreateSema(sem passed in, "TinySema", 1, 0, 4, 0): entry,
 *                               then a string and constants (positions read as any).
 *   sceKernelCallsSevenBranches seven branches over a nop before open: 128 paths, more than the 64
 *                               paths the scan once enumerated, all in one state (decision-30).
 *   sceKernelCallsSixBranches   six, 64 paths, every one the literal path.
 *   sceKernelCallsTenMarks      ten branches each over a store of its own frame byte before open:
 *                               1024 distinct states, too many (limit 512, decision-30).
 *   sceKernelCallsNineMarks     the control: nine, 512 states and 512 paths, read.
 *   sceKernelCallsAddress       returns sem_open's address (a ref site).
 *
 * Strings with /dev/ in read-only data: "/dev/tinydev0" (referenced by several leas), "/dev/tinydev1"
 * (referenced only by a data word of kernel_calls_table, no code), "/dev/tinydev3" (a lea), and the
 * format "/dev/tinydev%d" (a lea, passed to snprintf). "/dev/tinydev2" is in writable data.
 */
#include <stddef.h>
#include <stdint.h>

struct KernelCallsModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct KernelCallsModuleParam kernel_calls_module_param = {
	sizeof kernel_calls_module_param, 0x3c13f4bf, 1, 0x01000051,
};

#define HIDDEN __attribute__((visibility("hidden")))

extern int open(const char *path, int flags, ...);
extern int ioctl(int fd, unsigned long request, ...);
extern int sysctl(const int *name, unsigned int namelen, void *oldp, size_t *oldlenp,
		  const void *newp, size_t newlen);
extern int sysctlbyname(const char *name, void *oldp, size_t *oldlenp, const void *newp,
			size_t newlen);
extern void *mmap(void *addr, size_t len, int prot, int flags, int fd, int64_t offset);
extern void *sem_open(const char *name, int oflag, ...);
extern int shm_unlink(const char *path);
extern int snprintf(char *buf, size_t size, const char *format, ...);
extern int sceKernelCreateSema(void *sem, const char *name, uint32_t attr, int init, int max,
			       void *opt);
/* Read through the GOT, so .got is not empty (sce.rs says why). */
extern int32_t gKernelCallsExternal;

HIDDEN const char kernel_calls_dev0[] = "/dev/tinydev0";
HIDDEN const char kernel_calls_dev3[] = "/dev/tinydev3";
/* The only reference to "/dev/tinydev1": a data word. */
HIDDEN __attribute__((used)) const char *const kernel_calls_table[] = { "/dev/tinydev1" };
/* The only reference to shm_unlink: a data word the loader fills. */
HIDDEN __attribute__((used)) int (*const kernel_calls_unused[])(const char *) = { shm_unlink };
HIDDEN char kernel_calls_writable_path[] = "/dev/tinydev2";
HIDDEN int kernel_calls_fd = 3;
HIDDEN int kernel_calls_mib[2] = { 1, 6 };

/* Each function's own CFI, so .eh_frame bounds it as it bounds the compiled ones. */
#define ASM_BEGIN(name, global)                                                                    \
	global ".type " name ", @function\n" name ":\n"                                              \
	"	.cfi_startproc\n"
#define ASM_END(name)                                                                              \
	"	.cfi_endproc\n"                                                                       \
	".size " name ", .-" name "\n"
#define GLOBAL(name) ".globl " name "\n"
#define LOCAL(name) ".hidden " name "\n"
/* Seven or six of these give 2^n paths: a branch over one instruction. */
#define DIAMOND(bit)                                                                               \
	"	test $" bit ", %edi\n"                                                                \
	"	je 1f\n"                                                                              \
	"	nop\n"                                                                                \
	"1:\n"
/* Ten or nine of these give 2^n distinct states: a branch over a store to the frame byte `off`. */
#define MARK(bit, off)                                                                             \
	"	test $" bit ", %edi\n"                                                                \
	"	je 1f\n"                                                                              \
	"	movb $1, " off "(%rsp)\n"                                                             \
	"1:\n"

__asm__(".text\n"
	ASM_BEGIN("sceKernelCallsStub54", GLOBAL("sceKernelCallsStub54"))
	".Lkernel_calls_stub_54:\n"
	"	mov $54, %rax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	ret\n"
	ASM_END("sceKernelCallsStub54")

	ASM_BEGIN("kernel_calls_stub_4", LOCAL("kernel_calls_stub_4"))
	"	mov $4, %rax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	ret\n"
	ASM_END("kernel_calls_stub_4")

	ASM_BEGIN("sceKernelCallsNotAStub", GLOBAL("sceKernelCallsNotAStub"))
	".Lkernel_calls_not_a_stub:\n"
	/* 48 c7 c0 01 00 00 80: the imm32 0x80000001. */
	"	mov $-0x7fffffff, %rax\n"
	"	mov %rcx, %r10\n"
	"	syscall\n"
	"	ret\n"
	ASM_END("sceKernelCallsNotAStub")

	ASM_BEGIN("sceKernelCallsCallStub", GLOBAL("sceKernelCallsCallStub"))
	"	push %rbx\n"
	"	.cfi_adjust_cfa_offset 8\n"
	"	mov %rdx, %rsi\n"
	"	call kernel_calls_stub_4\n"
	"	pop %rbx\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	ret\n"
	ASM_END("sceKernelCallsCallStub")

	ASM_BEGIN("sceKernelCallsCallStub54", GLOBAL("sceKernelCallsCallStub54"))
	"	push %rbx\n"
	"	.cfi_adjust_cfa_offset 8\n"
	"	call .Lkernel_calls_stub_54\n"
	"	pop %rbx\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	ret\n"
	ASM_END("sceKernelCallsCallStub54")

	ASM_BEGIN("sceKernelCallsCallNotAStub", GLOBAL("sceKernelCallsCallNotAStub"))
	"	push %rbx\n"
	"	.cfi_adjust_cfa_offset 8\n"
	"	call .Lkernel_calls_not_a_stub\n"
	"	pop %rbx\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	ret\n"
	ASM_END("sceKernelCallsCallNotAStub")

	ASM_BEGIN("sceKernelCallsStubLoop", GLOBAL("sceKernelCallsStubLoop"))
	"	push %rbx\n"
	"	.cfi_adjust_cfa_offset 8\n"
	"	mov %edi, %ebx\n"
	"1:	call kernel_calls_stub_4\n"
	"	dec %ebx\n"
	"	jnz 1b\n"
	"	pop %rbx\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	ret\n"
	ASM_END("sceKernelCallsStubLoop")

	ASM_BEGIN("sceKernelCallsInline20", GLOBAL("sceKernelCallsInline20"))
	"	mov $20, %eax\n"
	"	syscall\n"
	"	ret\n"
	ASM_END("sceKernelCallsInline20")

	ASM_BEGIN("sceKernelCallsInlineLoad", GLOBAL("sceKernelCallsInlineLoad"))
	"	mov (%rdi), %eax\n"
	"	syscall\n"
	"	ret\n"
	ASM_END("sceKernelCallsInlineLoad")

	ASM_BEGIN("sceKernelCallsOpenCopy", GLOBAL("sceKernelCallsOpenCopy"))
	"	push %rbx\n"
	"	.cfi_adjust_cfa_offset 8\n"
	"	lea kernel_calls_dev0(%rip), %rax\n"
	"	mov %rax, %rdi\n"
	"	mov $2, %esi\n"
	"	xor %eax, %eax\n"
	"	call open@PLT\n"
	"	pop %rbx\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	ret\n"
	ASM_END("sceKernelCallsOpenCopy")

	ASM_BEGIN("sceKernelCallsIoctlEither", GLOBAL("sceKernelCallsIoctlEither"))
	"	push %rbx\n"
	"	.cfi_adjust_cfa_offset 8\n"
	"	push %r14\n"
	"	.cfi_adjust_cfa_offset 8\n"
	"	push %rax\n"
	"	.cfi_adjust_cfa_offset 8\n"
	"	mov %rsi, %r14\n"
	"	test %edi, %edi\n"
	"	je 1f\n"
	"	lea kernel_calls_dev0(%rip), %rdi\n"
	"	mov $2, %esi\n"
	"	xor %eax, %eax\n"
	"	call open@PLT\n"
	"	jmp 2f\n"
	"1:	lea kernel_calls_dev3(%rip), %rdi\n"
	"	xor %esi, %esi\n"
	"	xor %eax, %eax\n"
	"	call open@PLT\n"
	"2:	mov %eax, %edi\n"
	"	mov $0xc0084404, %esi\n"
	"	mov %r14, %rdx\n"
	"	xor %eax, %eax\n"
	"	call ioctl@PLT\n"
	"	add $8, %rsp\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	pop %r14\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	pop %rbx\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	ret\n"
	ASM_END("sceKernelCallsIoctlEither")

	ASM_BEGIN("sceKernelCallsIndirect", GLOBAL("sceKernelCallsIndirect"))
	"	push %rbx\n"
	"	.cfi_adjust_cfa_offset 8\n"
	"	mov $0x20004406, %esi\n"
	"	xor %eax, %eax\n"
	"	call *ioctl@GOTPCREL(%rip)\n"
	"	pop %rbx\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	ret\n"
	ASM_END("sceKernelCallsIndirect")

	ASM_BEGIN("sceKernelCallsSysctlStack", GLOBAL("sceKernelCallsSysctlStack"))
	"	sub $0x18, %rsp\n"
	"	.cfi_adjust_cfa_offset 0x18\n"
	"	movl $1, 0x8(%rsp)\n"
	"	movl $14, 0xc(%rsp)\n"
	"	mov %rsi, %rcx\n"
	"	mov %rdi, %rdx\n"
	"	lea 0x8(%rsp), %rdi\n"
	"	mov $2, %esi\n"
	"	xor %r8d, %r8d\n"
	"	xor %r9d, %r9d\n"
	"	call sysctl@PLT\n"
	"	add $0x18, %rsp\n"
	"	.cfi_adjust_cfa_offset -0x18\n"
	"	ret\n"
	ASM_END("sceKernelCallsSysctlStack")

	ASM_BEGIN("sceKernelCallsSevenBranches", GLOBAL("sceKernelCallsSevenBranches"))
	"	push %rbx\n"
	"	.cfi_adjust_cfa_offset 8\n"
	DIAMOND("1") DIAMOND("2") DIAMOND("4") DIAMOND("8") DIAMOND("16") DIAMOND("32") DIAMOND("64")
	"	lea kernel_calls_dev0(%rip), %rdi\n"
	"	mov $2, %esi\n"
	"	xor %eax, %eax\n"
	"	call open@PLT\n"
	"	pop %rbx\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	ret\n"
	ASM_END("sceKernelCallsSevenBranches")

	ASM_BEGIN("sceKernelCallsSixBranches", GLOBAL("sceKernelCallsSixBranches"))
	"	push %rbx\n"
	"	.cfi_adjust_cfa_offset 8\n"
	DIAMOND("1") DIAMOND("2") DIAMOND("4") DIAMOND("8") DIAMOND("16") DIAMOND("32")
	"	lea kernel_calls_dev0(%rip), %rdi\n"
	"	mov $2, %esi\n"
	"	xor %eax, %eax\n"
	"	call open@PLT\n"
	"	pop %rbx\n"
	"	.cfi_adjust_cfa_offset -8\n"
	"	ret\n"
	ASM_END("sceKernelCallsSixBranches")

	ASM_BEGIN("sceKernelCallsTenMarks", GLOBAL("sceKernelCallsTenMarks"))
	"	sub $0x18, %rsp\n"
	"	.cfi_adjust_cfa_offset 0x18\n"
	MARK("1", "0") MARK("2", "1") MARK("4", "2") MARK("8", "3") MARK("16", "4")
	MARK("32", "5") MARK("64", "6") MARK("128", "7") MARK("256", "8") MARK("512", "9")
	"	lea kernel_calls_dev0(%rip), %rdi\n"
	"	mov $2, %esi\n"
	"	xor %eax, %eax\n"
	"	call open@PLT\n"
	"	add $0x18, %rsp\n"
	"	.cfi_adjust_cfa_offset -0x18\n"
	"	ret\n"
	ASM_END("sceKernelCallsTenMarks")

	ASM_BEGIN("sceKernelCallsNineMarks", GLOBAL("sceKernelCallsNineMarks"))
	"	sub $0x18, %rsp\n"
	"	.cfi_adjust_cfa_offset 0x18\n"
	MARK("1", "0") MARK("2", "1") MARK("4", "2") MARK("8", "3") MARK("16", "4")
	MARK("32", "5") MARK("64", "6") MARK("128", "7") MARK("256", "8")
	"	lea kernel_calls_dev0(%rip), %rdi\n"
	"	mov $2, %esi\n"
	"	xor %eax, %eax\n"
	"	call open@PLT\n"
	"	add $0x18, %rsp\n"
	"	.cfi_adjust_cfa_offset -0x18\n"
	"	ret\n"
	ASM_END("sceKernelCallsNineMarks"));

int sceKernelCallsOpenLiteral(void)
{
	return open(kernel_calls_dev0, 2) + gKernelCallsExternal; /* not a tail call */
}

int sceKernelCallsOpenPassed(const char *path)
{
	return open(path, 2) + gKernelCallsExternal;
}

int sceKernelCallsOpenWritable(void)
{
	return open(kernel_calls_writable_path, 2) + gKernelCallsExternal;
}

int sceKernelCallsOpenStack(int unit)
{
	char path[32];
	snprintf(path, sizeof path, "/dev/tinydev%d", unit);
	return open(path, 2) + gKernelCallsExternal;
}

int sceKernelCallsOpenLoaded(const char **paths)
{
	return open(paths[1], 2) + gKernelCallsExternal;
}

int sceKernelCallsOpenIoctl(void *buf)
{
	int fd = open(kernel_calls_dev0, 2);
	if (fd < 0)
		return fd;
	return ioctl(fd, 0xc0084401, buf) + gKernelCallsExternal;
}

int sceKernelCallsIoctlPassed(int fd, void *buf)
{
	return ioctl(fd, 0xc0084402, buf) + gKernelCallsExternal;
}

int sceKernelCallsIoctlGlobal(void *buf)
{
	return ioctl(kernel_calls_fd, 0x40044403, buf) + gKernelCallsExternal;
}

int sceKernelCallsIoctlLoop(void *buf, int n)
{
	int fd = open(kernel_calls_dev0, 2);
	int r = 0;
	for (int i = 0; i < n; i++)
		r += ioctl(fd, 0xc0084405, buf);
	return r + gKernelCallsExternal;
}

int sceKernelCallsSwitch(int k, void *buf)
{
	switch (k) {
	case 0:
		return open(kernel_calls_dev0, 2);
	case 1:
		return ioctl(3, 0xc0084407, buf);
	case 2:
		return sysctlbyname("kern.tinyswitch", buf, 0, 0, 0);
	case 3:
		return (int)(intptr_t)mmap(buf, 0x1000, 1, 0x1000, -1, 0);
	case 4:
		return sem_open("/tinyswitch", 0) != 0;
	case 5:
		return snprintf(buf, 8, "%d", k);
	default:
		return -1;
	}
}

int sceKernelCallsSysctlMerged(void *old, size_t *len)
{
	int mib[2] = { 1, 14 };
	return sysctl(mib, 2, old, len, 0, 0) + gKernelCallsExternal;
}

int sceKernelCallsSysctlCount(unsigned int n, void *old, size_t *len)
{
	int mib[2] = { 1, 14 };
	return sysctl(mib, n, old, len, 0, 0) + gKernelCallsExternal;
}

int sceKernelCallsSysctlWritable(void *old, size_t *len)
{
	return sysctl(kernel_calls_mib, 2, old, len, 0, 0) + gKernelCallsExternal;
}

int sceKernelCallsByName(void *old, size_t *len)
{
	return sysctlbyname("kern.tinyname", old, len, 0, 0) + gKernelCallsExternal;
}

int sceKernelCallsByNameTail(void *old, size_t *len)
{
	return sysctlbyname("kern.tinytail", old, len, 0, 0);
}

void *sceKernelCallsMmap(void)
{
	return (char *)mmap(0, 0x4000, 3, 0x1002, -1, 0) + gKernelCallsExternal;
}

intptr_t sceKernelCallsSemOpen(void)
{
	return (intptr_t)sem_open("/tinysem", 0x200, 0644, 1) + gKernelCallsExternal;
}

int sceKernelCallsCreateSema(void *sem)
{
	return sceKernelCreateSema(sem, "TinySema", 1, 0, 4, 0) + gKernelCallsExternal;
}

void *sceKernelCallsAddress(void)
{
	return (void *)sem_open;
}

void _init(void) {}
void _fini(void) {}
