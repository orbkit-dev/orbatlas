/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * ATL-102: an invented syscall stub and two internal callers reached from an export.
 * REMOVE_CALL is the control: the first caller keeps its frame but no longer calls the stub.
 */
extern long gSyscallExternal;
extern long syscall_external(void);
struct SyscallModuleParam {
    unsigned long size;
    unsigned int magic, version, sdk;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct SyscallModuleParam syscall_module_param = {
    sizeof syscall_module_param, 0x3c13f4bf, 1, 0x01000051,
};
long syscall_data = 1;
long syscall_read(void) { return syscall_external() + gSyscallExternal + syscall_data; }
#ifdef PROVIDER
__asm__(".text\n"
        ".globl syscallStub\n"
        ".type syscallStub,@function\n"
        "syscallStub:\n.cfi_startproc\n"
        "mov $612,%rax\nmov %rcx,%r10\nsyscall\nret\n"
        ".cfi_endproc\n.size syscallStub,.-syscallStub\n");
#else
extern long syscallStub(long);
__attribute__((noinline)) static long first(long n) {
#ifdef REMOVE_CALL
    return n + 1;
#else
    return syscallStub(n) + 1;
#endif
}
__attribute__((noinline)) static long second(long n) { return syscallStub(n) + 2; }
long syscallEntry(long n) { return first(n) + second(n); }
#endif
