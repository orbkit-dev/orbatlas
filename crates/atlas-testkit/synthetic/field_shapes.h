/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * Shapes made to get a wrong value past the following of a structure's field (atl-107.96), written for
 * its reviews and included by field_user.c: 0x52xx to 0x61xx and 0x70xx in assembly and C, and 0x71xx
 * the C that differs in what decides and shows its number. Read off no console.
 */
#define HIDDEN __attribute__((visibility("hidden")))
#define HID __attribute__((noinline)) HIDDEN
/* a callee that writes where a stack argument is */
FUNCTION(field_shape_Callee7, "mov dword ptr [rsp+0xc], 0\n ret");
FUNCTION(field_shape_StackArg, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n xor eax,eax\n xor edx,edx\n call field_shape_Callee7\n test dword ptr [rsp+4], 0x6004\n je 1f\n 1: add rsp, 0x88\n ret");
/* aligned/frame mixtures: address stored before the alignment */
FUNCTION(field_shape_Align1, "push rbp\n mov rbp, rsp\n lea rax, [rbp-0x100]\n mov [rdi], rax\n and rsp, -0x20\n sub rsp, 0x200\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n xor edi,edi\n xor esi,esi\n xor edx,edx\n xor ecx,ecx\n xor r8d,r8d\n xor r9d,r9d\n call sceTinyTakesPath@PLT\n test dword ptr [rsp+4], 0x6005\n je 1f\n 1: leave\n ret");
/* loop: buffer filled at the end, address given at the start of the next round */
FUNCTION(field_shape_Loop, "push rbx\n sub rsp, 0x80\n 1: mov rdi, rsp\n xor edx,edx\n call sceTinyTakesPath@PLT\n test dword ptr [rsp+4], 0x6006\n je 2f\n 2: mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n dec ebx\n jne 1b\n add rsp, 0x80\n pop rbx\n ret");
/* partial write of one byte of the field, test of the others and of it */
FUNCTION(field_shape_Partial, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov byte ptr [rsp+5], 0\n test dword ptr [rsp+4], 0x500007\n je 1f\n 1: test dword ptr [rsp+4], 0x6008\n je 2f\n 2: add rsp, 0x88\n ret");
/* one of two addresses is filled */
FUNCTION(field_shape_CmovImport, "push rbx\n sub rsp, 0x80\n lea rcx, [rsp+0x40]\n mov rdi, rsp\n test ebx,ebx\n cmove rdi, rcx\n call " FIELD_IMPORT "@PLT\n test dword ptr [rsp+4], 0x6009\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
/* two frames: the struct of the caller, tail call to import that writes */
FUNCTION(field_shape_TailImport, "jmp sceTinyTakesPath@PLT");
FUNCTION(field_shape_Tail, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n xor eax,eax\n xor edx,edx\n mov rdi, rsp\n call field_shape_TailImport\n test dword ptr [rsp+4], 0x600a\n je 1f\n 1: add rsp, 0x88\n ret");
/* conditional tail jump into another function */
FUNCTION(field_shape_CondTail2, "test esi, esi\n je sceTinyUserWritesField\n mov qword ptr [rdi], 0\n ret");
FUNCTION(field_shape_CondTail, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n xor eax,eax\n xor edx,edx\n mov rdi, rsp\n call field_shape_CondTail2\n test dword ptr [rsp+4], 0x600b\n je 1f\n 1: add rsp, 0x88\n ret");
/* instructions that write more than a store does */
FUNCTION(field_shape_Fx, "sub rsp, 0x288\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n fxsave [rsp]\n test dword ptr [rsp+4], 0x600c\n je 1f\n 1: add rsp, 0x288\n ret");
FUNCTION(field_shape_Xsave, "sub rsp, 0x488\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov eax, 7\n xor edx,edx\n xsave [rsp]\n test dword ptr [rsp+4], 0x600d\n je 1f\n 1: add rsp, 0x488\n ret");
FUNCTION(field_shape_Maskmov, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov rdi, rsp\n maskmovdqu xmm0, xmm1\n test dword ptr [rsp+4], 0x600e\n je 1f\n 1: add rsp, 0x88\n ret");
FUNCTION(field_shape_Vmask, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n vmaskmovps [rsp], ymm0, ymm1\n test dword ptr [rsp+4], 0x600f\n je 1f\n 1: add rsp, 0x88\n ret");
FUNCTION(field_shape_Bts, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n bts dword ptr [rsp], ecx\n test dword ptr [rsp+4], 0x6010\n je 1f\n 1: add rsp, 0x88\n ret");
FUNCTION(field_shape_Cx16, "push rbx\n sub rsp, 0x80\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n cmpxchg16b [rsp]\n test dword ptr [rsp+4], 0x6011\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
/* 32-bit addresses */
FUNCTION(field_shape_Addr32, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov dword ptr [esp+4], 0\n test dword ptr [rsp+4], 0x6013\n je 1f\n 1: add rsp, 0x88\n ret");
/* the frame is let go and another function's frame lies there */
FUNCTION(field_shape_Gone, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n add rsp, 0x88\n mov dword ptr [rsp-0x84], 0\n test dword ptr [rsp-0x84], 0x6014\n je 1f\n 1: ret");
/* a bit is set in the loaded value */
FUNCTION(field_shape_Or, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov ecx, [rsp+4]\n or ecx, 0x40\n test ecx, 0x6015\n je 1f\n 1: add rsp, 0x88\n ret");
/* the address is stored at the end of a round and the structure filled again in the next */
FUNCTION(field_shape_LoopStore, "push rbx\n sub rsp, 0x80\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n 1: xor eax,eax\n xor edx,edx\n xor edi,edi\n xor esi,esi\n xor ecx,ecx\n xor r8d,r8d\n xor r9d,r9d\n call sceTinyTakesPath@PLT\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n test dword ptr [rsp+4], 0x6016\n je 2f\n 2: mov [rip+field_user_global+16], rsp\n jmp 1b\n");
/* own argument: address loaded out of the same pointer cell twice */
FUNCTION(field_shape_CellTwice, "push rbx\n push rbp\n push rbp\n mov rbp, rdi\n mov rbx, [rbp]\n mov rdi, rbx\n call " FIELD_IMPORT "@PLT\n xor eax,eax\n test dword ptr [rbx+4], 0x6018\n je 1f\n 1: pop rbp\n pop rbp\n pop rbx\n ret");
/* The same out of the compiler. */
struct FieldShapeObject { uint32_t x; struct FieldUserPad pad; };
HIDDEN struct FieldUserPad *field_shape_Global;
__attribute__((noinline)) static int field_shape_Member(struct FieldShapeObject *o, struct FieldUserPad *p) {
	field_user_import(p); o->pad.buttons = 0; return (p->buttons & 0x6101) != 0; }
int field_shape_CMember(void) { struct FieldShapeObject o; o.x = 1; return field_shape_Member(&o, &o.pad); }
__attribute__((noinline)) static void field_shape_Reset(void) { field_shape_Global->buttons = 0; }
__attribute__((noinline)) static int field_shape_Stored2(struct FieldUserPad *p) {
	field_user_import(p); field_shape_Reset(); return (p->buttons & 0x6103) != 0; }
int field_shape_CStored2(void) { struct FieldUserPad s; field_shape_Global = &s; return field_shape_Stored2(&s); }
/* the same three with the fill in the caller: the controls */
__attribute__((noinline)) static int field_shape_Member3(struct FieldShapeObject *o, struct FieldUserPad *p) {
	o->pad.buttons = 0; return (p->buttons & 0x6104) != 0; }
int field_shape_CMember3(void) { struct FieldShapeObject o; o.x = 1; field_user_import(&o.pad); return field_shape_Member3(&o, &o.pad); }
int field_shape_CStored3(void) { struct FieldUserPad s; field_shape_Global = &s; field_user_import(&s); field_shape_Reset(); return (s.buttons & 0x6105) != 0; }
#define F4(name, body) FUNCTION(name, "push rbx\n push rbp\n push rbp\n mov rbx, rdi\n mov rbp, rsi\n call " FIELD_IMPORT "@PLT\n xor eax,eax\n xor edx,edx\n xor edi,edi\n xor esi,esi\n xor ecx,ecx\n xor r8d,r8d\n xor r9d,r9d\n" body "\n pop rbp\n pop rbp\n pop rbx\n ret")
#define T4(n) "test dword ptr [rbx+4], " n "\n je 1f\n 1:"
/* the structure is the image's own data; the function writes it there by its address */
FUNCTION(field_shape_GlobCaller, "sub rsp, 8\n lea rdi, [rip+field_user_global]\n call field_shape_GlobFills\n add rsp, 8\n ret");
F4(field_shape_GlobFills, "mov dword ptr [rip+field_user_global+4], 0\n" T4("0x5201"));
/* the same, one function further */
FUNCTION(field_shape_GlobFar, "sub rsp, 8\n lea rdi, [rip+field_user_global]\n call field_shape_GlobFills2\n add rsp, 8\n ret");
FUNCTION(field_shape_GlobWrites, "mov dword ptr [rip+field_user_global+4], 0\n ret");
F4(field_shape_GlobFills2, "call field_shape_GlobWrites\n" T4("0x5202"));
/* own marker written on the way where the import failed */
FUNCTION(field_shape_Marker, "push rbx\n sub rsp, 0x80\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n test eax, eax\n jns 1f\n mov dword ptr [rsp+4], 0x5203\n 1: test dword ptr [rsp+4], 0x5203\n je 2f\n 2: add rsp, 0x80\n pop rbx\n ret");
/* the test runs only where the import was not called */
FUNCTION(field_shape_MarkerOnly, "push rbx\n sub rsp, 0x80\n mov ebx, edi\n mov dword ptr [rsp+4], 0x5204\n test ebx, ebx\n je 1f\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n 1: test ebx, ebx\n jne 2f\n test dword ptr [rsp+4], 0x5204\n je 2f\n 2: add rsp, 0x80\n pop rbx\n ret");
/* own flag ored in on one way: a read and a write */
FUNCTION(field_shape_OrIn, "push rbx\n sub rsp, 0x80\n mov ebx, edi\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n test ebx, ebx\n je 1f\n or dword ptr [rsp+4], 0x5205\n 1: test dword ptr [rsp+4], 0x5205\n je 2f\n 2: add rsp, 0x80\n pop rbx\n ret");
/* direction flag set before the fill */
FUNCTION(field_shape_StdBefore, "sub rsp, 0x88\n std\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n lea rdi, [rsp+0x10]\n mov rsi, rsp\n mov ecx, 0x10\n rep movsb\n cld\n test dword ptr [rsp+4], 0x5206\n je 1f\n 1: add rsp, 0x88\n ret");
FUNCTION(field_shape_Std, "std\n ret");
FUNCTION(field_shape_StdCallee, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n xor eax,eax\n xor edx,edx\n xor edi,edi\n call field_shape_Std\n lea rdi, [rsp+0x10]\n mov rsi, rsp\n mov ecx, 0x10\n rep movsb\n cld\n test dword ptr [rsp+4], 0x5207\n je 1f\n 1: add rsp, 0x88\n ret");
/* the caller goes to it by a conditional jump, having stored the address */
FUNCTION(field_shape_CondCaller, "mov [rip+field_user_global+16], rdi\n test esi, esi\n jne field_shape_CondFills\n ret");
F4(field_shape_CondFills, "call [rip+field_user_global+8]\n" T4("0x5208"));
/* the caller calls it by a register that is known */
FUNCTION(field_shape_RegCaller, "sub rsp, 0x88\n mov [rip+field_user_global+16], rsp\n mov rdi, rsp\n lea rax, [rip+field_shape_RegFills]\n call rax\n add rsp, 0x88\n ret");
F4(field_shape_RegFills, "call [rip+field_user_global+8]\n" T4("0x5209"));
/* aligned twice */
FUNCTION(field_shape_Align2, "push rbp\n mov rbp, rsp\n sub rsp, 0x200\n and rsp, -0x20\n mov [rip+field_user_global+16], rsp\n and rsp, -0x20\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n xor eax,eax\n xor edx,edx\n xor edi,edi\n xor esi,esi\n xor ecx,ecx\n xor r8d,r8d\n xor r9d,r9d\n call [rip+field_user_global+8]\n test dword ptr [rsp+4], 0x520a\n je 1f\n 1: leave\n ret");
/* two callers: one keeps the address, the other does not */
FUNCTION(field_shape_Two1, "sub rsp, 0x88\n mov [rip+field_user_global+16], rsp\n mov rdi, rsp\n call field_shape_TwoFills\n add rsp, 0x88\n ret");
FUNCTION(field_shape_Two2, "sub rsp, 0x88\n mov rdi, rsp\n call field_shape_TwoFills\n add rsp, 0x88\n ret");
F4(field_shape_TwoFills, "call [rip+field_user_global+8]\n" T4("0x520b"));
/* own write in a loop: the test only after the write */
FUNCTION(field_shape_After, "push rbx\n sub rsp, 0x80\n mov ebx, edi\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov dword ptr [rsp+4], 0\n test dword ptr [rsp+4], 0x520c\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
/* writes hidden on one way by other means */
FUNCTION(field_shape_Hid1, "test esi, esi\n je 1f\n lock cmpxchg [rdi+4], esi\n 1: ret");
FUNCTION(field_shape_Hid1c, "push rbx\n sub rsp, 0x80\n mov ebx, edi\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov rdi, rsp\n mov esi, ebx\n call field_shape_Hid1\n test dword ptr [rsp+4], 0x520d\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
FUNCTION(field_shape_Hid2, "mov ecx, esi\n xor eax, eax\n rep stosb\n ret");
FUNCTION(field_shape_Hid2c, "push rbx\n sub rsp, 0x80\n mov ebx, edi\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov rdi, rsp\n mov esi, ebx\n call field_shape_Hid2\n test dword ptr [rsp+4], 0x520e\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
FUNCTION(field_shape_Hid3, "test esi, esi\n je sceTinyUserNothing\n jmp sceTinyTakesPath@PLT");
FUNCTION(field_shape_Hid3c, "push rbx\n sub rsp, 0x80\n mov ebx, edi\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov rdi, rsp\n mov esi, ebx\n call field_shape_Hid3\n test dword ptr [rsp+4], 0x520f\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
FUNCTION(field_shape_Hid4, "test esi, esi\n je 1f\n mov dword ptr [rdi+4], 0\n ud2\n 1: ret");
FUNCTION(field_shape_Hid4c, "push rbx\n sub rsp, 0x80\n mov ebx, edi\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov rdi, rsp\n mov esi, ebx\n call field_shape_Hid4\n test dword ptr [rsp+4], 0x5210\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
/* the callee clears, then on one way fills again; and the other order */
FUNCTION(field_shape_Refill, "push rbx\n mov rbx, rdi\n mov dword ptr [rbx+4], 0\n test esi, esi\n je 1f\n call " FIELD_IMPORT "@PLT\n 1: pop rbx\n ret");
FUNCTION(field_shape_Refillc, "push rbx\n sub rsp, 0x80\n mov ebx, edi\n mov rdi, rsp\n mov esi, ebx\n call field_shape_Refill\n xor eax,eax\n xor edx,edx\n test dword ptr [rsp+4], 0x5211\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
/* a callee fills, never writes */
FUNCTION(field_shape_Fills, "sub rsp, 8\n call " FIELD_IMPORT "@PLT\n add rsp, 8\n ret");
FUNCTION(field_shape_Fillsc, "push rbx\n sub rsp, 0x80\n mov rdi, rsp\n call field_shape_Fills\n xor eax,eax\n xor edx,edx\n test dword ptr [rsp+4], 0x5212\n je 1f\n 1: add rsp, 0x80\n pop rbx\n ret");
/* the image's own data and a mark, out of the compiler */
struct FieldUserPad field_shape_pad;
__attribute__((noinline)) int field_shape_poll(struct FieldUserPad *p) { field_user_import(p); field_shape_pad.buttons = 0; return (p->buttons & 0x5301) != 0; }
int field_shape_CPoll(void) { return field_shape_poll(&field_shape_pad); }
int field_shape_CMark(void) { struct FieldUserPad s; if (field_user_import(&s) < 0) s.buttons = 0x5302; return (s.buttons & 0x5302) != 0; }

/* attempts in C: 0x70xx is no value of the import, 0x71xx is one */
typedef struct FieldUserPad P;
struct FieldShapeInner { uint32_t x; P p; uint32_t y; };
HIDDEN P field_shape_pads[8]; HIDDEN P *field_shape_cur; HIDDEN extern const P field_shape_default; const P field_shape_default = {1, 0x7005, {2,3,4,5}};
HID int field_shape_poll2(P *p, int i) { field_user_import(p); field_shape_pads[i].buttons = 0; return (p->buttons & 0x7001) != 0; }
int field_shape_c2(int i, int j) { return field_shape_poll2(&field_shape_pads[j], i); }
HID P *field_shape_get(void) { return &field_shape_pads[0]; }
HID int field_shape_poll3(P *p) { field_user_import(p); field_shape_get()->buttons = 0; return (p->buttons & 0x7002) != 0; }
int field_shape_c3(void) { return field_shape_poll3(&field_shape_pads[0]); }
HID int field_shape_poll4(P *p) { field_user_import(p); field_shape_cur->buttons = 0; return (p->buttons & 0x7003) != 0; }
int field_shape_c4(void) { P s; field_shape_cur = &s; return field_shape_poll4(&s); }
HID int field_shape_poll5(P *p) { field_shape_cur = p; field_user_import(p); field_shape_cur->buttons = 0; return (p->buttons & 0x7004) != 0; }
int field_shape_c5(void) { P s; return field_shape_poll5(&s); }
int field_shape_c6(void) { P s; if (field_user_import(&s) < 0) s = field_shape_default; __asm__ volatile("" : "+m"(s)); return (s.buttons & 0x7005) != 0; }
int field_shape_c7(void) { P s; if (field_user_import(&s) < 0) s.buttons |= 0x7006; return (s.buttons & 0x7006) != 0; }
int field_shape_c8(int n) { P s; field_user_import(&s); for (int i = 0; i < n; i++) { if (s.buttons & 0x7007) return i; s.buttons = i; } return 0; }
HID void field_shape_dflt(P *p) { p->buttons = 0x7008; p->first = 3; }
int field_shape_c9(void) { P s; if (field_user_import(&s) < 0) field_shape_dflt(&s); return (s.buttons & 0x7008) != 0; }
int field_shape_c10(int e) { P s; if (field_user_import(&s) < 0) s.buttons = e ? 0x7009 : 0; return (s.buttons & 0x7009) != 0; }
HID int field_shape_poll11(P *p, P *q) { field_user_import(p); *q = field_shape_default; return (p->buttons & 0x700a) != 0; }
int field_shape_c11(int i) { return field_shape_poll11(&field_shape_pads[1], &field_shape_pads[i]); }
HID void field_shape_wr(P *q) { q->buttons = 0; }
HID int field_shape_poll12(P *p) { field_user_import(p); field_shape_wr(&field_shape_pads[2]); return (p->buttons & 0x700b) != 0; }
int field_shape_c12(void) { return field_shape_poll12(&field_shape_pads[2]); }
HID int field_shape_mid13(P *p) { return field_shape_poll12(p); }
int field_shape_c13(void) { return field_shape_mid13(&field_shape_pads[3]); }
int field_shape_c14(int e) { P s; if (e) { field_user_import(&s); if (s.first) return 1; } else { s.buttons = 0x700c; } __asm__ volatile("" : "+m"(s)); return (s.buttons & 0x700c) != 0; }
HID int field_shape_poll15(struct FieldShapeInner *o) { field_user_import(&o->p); *(volatile uint32_t *)&((uint32_t *)field_shape_pads)[2] = 0; return (o->p.buttons & 0x700d) != 0; }
int field_shape_c15(void) { return field_shape_poll15((struct FieldShapeInner *)field_shape_pads); }
int field_shape_c16(int c) { P s; __builtin_memset(&s, 0, sizeof s); if (c) field_user_import(&s); __asm__ volatile("" : "+m"(s)); return (s.buttons & 0x7101) != 0; }
int field_shape_c17(void) { P s; if (field_user_import(&s) < 0) s.buttons = 0; __asm__ volatile("" : "+m"(s)); return (s.buttons & 0x7102) != 0; }
HID int field_shape_poll18(P *p) { field_user_import(p); return (p->buttons & 0x7103) != 0; }
int field_shape_c18(void) { return field_shape_poll18(&field_shape_pads[4]); }
int field_shape_c19(void) { struct FieldShapeInner s; __builtin_memset(&s, 0, sizeof s); if (field_user_import(&s.p) < 0) __builtin_memset(&s, 0, sizeof s); __asm__ volatile("" : "+m"(s)); return (s.p.buttons & 0x7104) != 0; }
int field_shape_c20(void) { P s; if (field_user_import(&s) < 0) s.buttons = 0; __asm__ volatile("" : "+m"(s)); return s.buttons == 0 ? 0x7200 : 1; }
int field_shape_c21(void) { P s; if (field_user_import(&s) < 0) *(uint8_t *)&s.buttons = 0; __asm__ volatile("" : "+m"(s)); return s.buttons == 0x7300 ? 5 : 1; }
int field_shape_c22(void) { P s; if (field_user_import(&s) < 0) s.buttons = 0; __asm__ volatile("" : "+m"(s)); return s.buttons == 0x7105 ? 5 : 1; }

/* jumps that are not followed: 0x72xx and 0x73xx may stay in the function, 0x74xx surely leave it.
 * The first three are ordinary switches, which clang makes jump tables of. */
HIDDEN volatile int field_shape_seen; HIDDEN int (*field_shape_hook)(int);
#define SWITCH(k, first, third, fifth, other) \
	switch (k) { case 0: first; field_shape_seen = 1; break; case 1: field_shape_seen = 7; break; case 2: third; break; \
	case 3: field_shape_seen = 9; field_shape_seen = 3; break; case 4: fifth; field_shape_seen = 2; break; default: other; }
int field_shape_s1(int k) { P s; field_user_import(&s);
	SWITCH(k, s.buttons = 0x7201, s.buttons = field_shape_seen, s.buttons |= 0x7200, break) return (s.buttons & 0x7201) != 0; }
int field_shape_s2(int k) { volatile P s; field_user_import((P *)&s);
	SWITCH(k, s.buttons = 0x7202, s.buttons = field_shape_seen, s.first = 2, break) return (s.buttons & 0x7202) != 0; }
int field_shape_s3(int k) { volatile P s;
	SWITCH(k, s.buttons = 0x7203, s.buttons = field_shape_seen, s.buttons = 0x40, field_user_import((P *)&s)) return (s.buttons & 0x7203) != 0; }
/* the structure is an argument, and the function opens no frame */
HID int field_shape_s4in(volatile P *p, int k) {
	SWITCH(k, p->buttons = 0x7301, p->buttons = field_shape_seen, p->first = 2, break) return (p->buttons & 0x7301) != 0; }
int field_shape_s4(int k) { P s; field_user_import(&s); return field_shape_s4in(&s, k) + (int)s.first; }
/* the test is in a function that is called behind the table */
HID int field_shape_s5in(volatile P *p) { return (p->buttons & 0x7302) != 0; }
int field_shape_s5(int k) { volatile P s; field_user_import((P *)&s);
	SWITCH(k, s.buttons = 0x7302, s.buttons = field_shape_seen, s.first = 2, break) return field_shape_s5in(&s) + (int)s.first; }
/* no frame, or on one way only; a jump made by a return; a return address that was written */
#define GIVES(name, to) FUNCTION(name, "sub rsp, 0x88\n mov rdi, rsp\n call " FIELD_IMPORT "@PLT\n mov rdi, rsp\n xor esi, esi\n call " #to "\n add rsp, 0x88\n ret")
FUNCTION(field_shape_OneFrame, "test dword ptr [rdi+4], 0x7304\n je 1f\n push rbx\n xor edi, edi\n call sceTinyUserNothing\n pop rbx\n 1: xor edi, edi\n jmp [rip+field_shape_hook]");
GIVES(field_shape_GivesOneFrame, field_shape_OneFrame);
FUNCTION(field_shape_PushRet, "test dword ptr [rdi+4], 0x7305\n je 1f\n push rbx\n ret\n 1: ret");
GIVES(field_shape_GivesPushRet, field_shape_PushRet);
FUNCTION(field_shape_RetWritten, "test dword ptr [rdi+4], 0x7306\n je 1f\n mov [rsp], rbx\n ret\n 1: ret");
GIVES(field_shape_GivesRetWritten, field_shape_RetWritten);
FUNCTION(field_shape_Bare, "test dword ptr [rdi+4], 0x7303\n je 1f\n xor edi, edi\n jmp [rip+field_shape_hook]\n 1: ret");
GIVES(field_shape_GivesBare, field_shape_Bare);
/* the jump with the frame still open */
FUNCTION(field_shape_OpenFrame, "push rbx\n test dword ptr [rdi+4], 0x7307\n je 1f\n jmp [rip+field_shape_hook]\n 1: pop rbx\n ret");
GIVES(field_shape_GivesOpenFrame, field_shape_OpenFrame);
/* a tail call as clang writes it, whose functions all open a frame */
HID int field_shape_s6in(P *p) { return p->buttons & 0x7404 ? field_shape_hook(1) : 0; }
int field_shape_s6(void) { P s; field_user_import(&s); return field_shape_s6in(&s) + (int)s.first; }
/* the frame is closed, or an import is named */
int field_shape_s7(void) { P s; field_user_import(&s); return s.buttons & 0x7401 ? field_shape_hook(1) : 0; }
FUNCTION(field_shape_Closed, "push rbx\n mov ebx, [rdi+4]\n test ebx, 0x7402\n je 1f\n pop rbx\n mov eax, 1\n xor edi, edi\n jmp [rip+field_shape_hook]\n 1: pop rbx\n ret");
GIVES(field_shape_GivesClosed, field_shape_Closed);
FUNCTION(field_shape_Named, "test dword ptr [rdi+4], 0x7403\n je 1f\n xor edi, edi\n jmp qword ptr [rip+sceTinyTakesPath@GOTPCREL]\n 1: ret");
GIVES(field_shape_GivesNamed, field_shape_Named);

/* The frame is closed before the jump on every way. Clang does so before a switch, where a short way out
 * comes first and a scratch array needs the frame; beside it the same with a pointer that is called. */
#define SCRATCH(k, j) { volatile long t[40]; t[j & 31] = j; t[(j + 1) & 31] = 3; k = (int)t[k & 31]; }
HID int field_shape_s8in(P *p, int k, int j) { if (j < 0) return -1; SCRATCH(k, j)
	switch (k) { case 0: field_shape_seen = 1; return 4; case 1: p->buttons = 0x7308; break; case 2: p->buttons = field_shape_seen; break;
	case 3: field_shape_seen = 9; break; case 4: p->first = 2; field_shape_seen = 11; break; default: break; }
	return (p->buttons & 0x7308) != 0; }
int field_shape_s8(int k, int j) { P s; field_user_import(&s); return field_shape_s8in(&s, k, j) + (int)s.first; }
HID int field_shape_s9in(P *p, int k, int j) { if (j < 0) return -1; SCRATCH(k, j)
	return p->buttons & 0x7405 ? field_shape_hook(k) : 0; }
int field_shape_s9(int k, int j) { P s; field_user_import(&s); return field_shape_s9in(&s, k, j) + (int)s.first; }
/* a computed goto to a label that an object keeps, and a call through a pointer of the object */
struct FieldShapeState { const void *to; int (*call)(int); };
HID int field_shape_s10in(P *p, struct FieldShapeState *o, int j) { static const void *const to[] = {&&a, &&b, &&c};
	if (j < 0) { o->to = to[j & 1]; return -1; } int k = j; SCRATCH(k, j) field_shape_seen = k; goto *o->to;
	a: p->buttons = 0x7309; field_shape_seen = 1; goto c; b: field_shape_seen = 2; c: return (p->buttons & 0x7309) != 0; }
int field_shape_s10(struct FieldShapeState *o, int j) { P s; field_user_import(&s); return field_shape_s10in(&s, o, j) + (int)s.first; }
HID int field_shape_s11in(P *p, struct FieldShapeState *o, int j) { if (j < 0) return -1; int k = j; SCRATCH(k, j)
	return p->buttons & 0x7406 ? o->call(k) : 0; }
int field_shape_s11(struct FieldShapeState *o, int j) { P s; field_user_import(&s); return field_shape_s11in(&s, o, j) + (int)s.first; }
/* where the target comes from, all else being shown */
#define FROM(name, number, makes, jump) \
	FUNCTION(field_shape_From##name, "push rbx\n mov rbx, rdi\n call sceTinyUserNothing\n mov rdi, rbx\n pop rbx\n" \
		"test dword ptr [rdi+4], " number "\n je 1f\n" makes "\n jmp " jump "\n 1: ret"); \
	GIVES(field_shape_GivesFrom##name, field_shape_From##name)
#define FROM_HOOK "mov rax, [rip+field_shape_hook]\n"
FROM(Object, "0x7407", "mov rax, [rdi+8]\n mov rcx, [rax+0x10]\n mov rax, rcx", "rax");
FROM(Index, "0x7310", "mov rax, [rdi+rsi*8]", "rax");
FROM(IndexJump, "0x7311", "xor eax, eax", "[rdi+rsi*8]");
FROM(Added, "0x7312", FROM_HOOK "add rax, rdi", "rax");
FROM(Place, "0x7313", "lea rcx, [rdi+rsi*8]\n mov rax, [rcx]", "rax");
FROM(Frame, "0x7314", "mov rax, [rsp-0x10]", "rax");
FROM(OneWay, "0x7315", FROM_HOOK "test edi, edi\n je 2f\n add rax, rdi\n 2:", "rax");
FROM(Returned, "0x7316", FROM_HOOK "push rbx\n call sceTinyUserNothing\n pop rbx", "rax");
FROM(Half, "0x7317", "mov eax, [rip+field_shape_hook]", "rax");
FROM(FrameCopy, "0x7318", "lea rcx, [rsp-0x10]\n mov rax, rcx\n mov rax, [rax]", "rax");
FROM(Table, "0x7319", "lea rcx, [rip+field_shape_hook]\n lea rcx, [rcx+rsi*8]\n mov rax, [rcx]", "rax");
