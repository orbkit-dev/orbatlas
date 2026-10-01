// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-43: the errno-wrapper template, recognised in built code, and not recognised when an argument
//! is written before the call or the error is converted another way.

use atlas_elftest::elf::{build, Seg};
use atlas_measure::wrappers::{
    errno_conversion, errno_function_nid, forwarder, recognise, Forwarder, Shape,
};
use atlas_probe::Module;
use iced_x86::code_asm::*;

const TEXT: u64 = 0x40_1000;

/// A wrapper at TEXT, `before` run ahead of its call, and `lea eax, [rcx + bias]` on the failure
/// path. Returns the module and where its callee and errno function landed.
fn built(before: impl Fn(&mut CodeAssembler), bias: i32) -> (Module, u64, u64) {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut callee = a.create_label();
    let mut errno = a.create_label();
    let mut fail = a.create_label();
    a.push(rbp).unwrap();
    a.mov(rbp, rsp).unwrap();
    before(&mut a);
    a.call(callee).unwrap();
    a.test(eax, eax).unwrap();
    a.js(fail).unwrap();
    a.pop(rbp).unwrap();
    a.ret().unwrap();
    a.set_label(&mut fail).unwrap();
    a.call(errno).unwrap();
    a.mov(ecx, dword_ptr(rax)).unwrap();
    a.lea(eax, dword_ptr(rcx + bias)).unwrap();
    a.test(ecx, ecx).unwrap();
    a.cmove(eax, ecx).unwrap();
    a.pop(rbp).unwrap();
    a.ret().unwrap();
    a.set_label(&mut callee).unwrap();
    a.mov(eax, -1).unwrap();
    a.ret().unwrap();
    a.set_label(&mut errno).unwrap();
    a.lea(rax, qword_ptr(rsp - 8)).unwrap();
    a.ret().unwrap();
    let result = a
        .assemble_options(
            TEXT,
            iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
        )
        .unwrap();
    let (c, e) = (
        result.label_ip(&callee).unwrap(),
        result.label_ip(&errno).unwrap(),
    );
    let elf = build(&[Seg::text(TEXT, result.inner.code_buffer)], false);
    (Module::parse(&elf).unwrap(), c, e)
}

#[test]
fn the_template_is_recognised_with_its_callee_and_errno_function() {
    let (module, callee, errno) = built(|_| {}, -0x7ffe_0000);
    let w = recognise(&module, TEXT).expect("a wrapper");
    assert_eq!((w.callee, w.errno_function), (callee, errno));
    assert_eq!(w.success, atlas_measure::wrappers::Success::CalleeResult);
}

/// The controls: an argument written before the call is not passed through, and an error converted
/// with another base is another convention. Neither is the template.
#[test]
fn a_moved_argument_or_another_error_base_is_not_the_template() {
    let (module, _, _) = built(|a| a.mov(esi, 1).unwrap(), -0x7ffe_0000);
    assert_eq!(None, recognise(&module, TEXT));
    let (module, _, _) = built(|_| {}, -0x7ffd_0000);
    assert_eq!(None, recognise(&module, TEXT));
}

/// The second form: any result but 0 is the failure, handled inline, and a success returns 0.
#[test]
fn the_zero_on_success_form_is_recognised_too() {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut callee = a.create_label();
    let mut errno = a.create_label();
    let mut ok = a.create_label();
    a.push(rbp).unwrap();
    a.mov(rbp, rsp).unwrap();
    a.call(callee).unwrap();
    a.test(eax, eax).unwrap();
    a.je(ok).unwrap();
    a.call(errno).unwrap();
    a.mov(ecx, dword_ptr(rax)).unwrap();
    a.lea(eax, dword_ptr(rcx - 0x7ffe_0000)).unwrap();
    a.test(ecx, ecx).unwrap();
    a.cmove(eax, ecx).unwrap();
    a.pop(rbp).unwrap();
    a.ret().unwrap();
    a.set_label(&mut ok).unwrap();
    a.xor(eax, eax).unwrap();
    a.pop(rbp).unwrap();
    a.ret().unwrap();
    a.set_label(&mut callee).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();
    a.set_label(&mut errno).unwrap();
    a.lea(rax, qword_ptr(rsp - 8)).unwrap();
    a.ret().unwrap();
    let result = a
        .assemble_options(
            TEXT,
            iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
        )
        .unwrap();
    let c = result.label_ip(&callee).unwrap();
    let elf = build(&[Seg::text(TEXT, result.inner.code_buffer)], false);
    let w = recognise(&Module::parse(&elf).unwrap(), TEXT).expect("a wrapper");
    assert_eq!(w.callee, c);
    assert_eq!(w.success, atlas_measure::wrappers::Success::Zero);
}

// --- ps4-abi ABI-71: forwarders ---------------------------------------------------------------------------

/// A function at TEXT whose body `body` writes, given the label of a callee placed after it that
/// returns 7. Returns the module and where the callee landed.
fn forwarding(body: impl Fn(&mut CodeAssembler, CodeLabel)) -> (Module, u64) {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut callee = a.create_label();
    body(&mut a, callee);
    a.set_label(&mut callee).unwrap();
    a.mov(eax, 7).unwrap();
    a.ret().unwrap();
    let result = a
        .assemble_options(
            TEXT,
            iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
        )
        .unwrap();
    let c = result.label_ip(&callee).unwrap();
    let elf = build(&[Seg::text(TEXT, result.inner.code_buffer)], false);
    (Module::parse(&elf).unwrap(), c)
}

/// scePthreadExit's shape: `push rbp; mov rbp,rsp; call F; ud2`.
fn call_ud2(before: impl Fn(&mut CodeAssembler)) -> (Module, u64) {
    forwarding(|a, callee| {
        a.push(rbp).unwrap();
        a.mov(rbp, rsp).unwrap();
        before(a);
        a.call(callee).unwrap();
        a.ud2().unwrap();
    })
}

/// `push rbp; mov rbp,rsp; push rbx; sub rsp,8; call F; <after>; add rsp,8; pop rbx; pop rbp; ret`.
fn call_return(after: impl Fn(&mut CodeAssembler)) -> (Module, u64) {
    forwarding(|a, callee| {
        a.push(rbp).unwrap();
        a.mov(rbp, rsp).unwrap();
        a.push(rbx).unwrap();
        a.sub(rsp, 8).unwrap();
        a.call(callee).unwrap();
        after(a);
        a.add(rsp, 8).unwrap();
        a.pop(rbx).unwrap();
        a.pop(rbp).unwrap();
        a.ret().unwrap();
    })
}

#[test]
fn the_three_forwarder_shapes_are_recognised_with_their_callee() {
    let (m, c) = call_ud2(|_| {});
    assert_eq!(
        Some(Forwarder {
            callee: c,
            shape: Shape::CallUd2
        }),
        forwarder(&m, TEXT)
    );
    let (m, c) = call_return(|_| {});
    assert_eq!(
        Some(Forwarder {
            callee: c,
            shape: Shape::CallReturn
        }),
        forwarder(&m, TEXT)
    );
    // `leave` undoes the frame as well as the pops do.
    let (m, c) = forwarding(|a, callee| {
        a.push(rbp).unwrap();
        a.mov(rbp, rsp).unwrap();
        a.sub(rsp, 16).unwrap();
        a.call(callee).unwrap();
        a.leave().unwrap();
        a.ret().unwrap();
    });
    assert_eq!(
        Some(Forwarder {
            callee: c,
            shape: Shape::CallReturn
        }),
        forwarder(&m, TEXT)
    );
    let (m, c) = forwarding(|a, callee| a.jmp(callee).unwrap());
    assert_eq!(
        Some(Forwarder {
            callee: c,
            shape: Shape::TailJmp
        }),
        forwarder(&m, TEXT)
    );
    let (m, c) = forwarding(|a, callee| {
        a.push(rbp).unwrap();
        a.mov(rbp, rsp).unwrap();
        a.pop(rbp).unwrap();
        a.jmp(callee).unwrap();
    });
    assert_eq!(
        Some(Forwarder {
            callee: c,
            shape: Shape::TailJmp
        }),
        forwarder(&m, TEXT)
    );
}

/// The controls: an integer or a vector argument register written before the call, the result
/// changed after it, a jump with the frame still on the stack, and a frame not undone before `ret`.
/// None is a forwarder.
#[test]
fn a_moved_argument_or_a_changed_result_is_not_a_forwarder() {
    assert_eq!(
        None,
        forwarder(&call_ud2(|a| a.mov(esi, 1).unwrap()).0, TEXT)
    );
    assert_eq!(
        None,
        forwarder(&call_ud2(|a| a.xor(edi, edi).unwrap()).0, TEXT)
    );
    assert_eq!(
        None,
        forwarder(&call_ud2(|a| a.pxor(xmm0, xmm0).unwrap()).0, TEXT)
    );
    assert_eq!(
        None,
        forwarder(&call_return(|a| a.add(eax, 1).unwrap()).0, TEXT)
    );
    assert_eq!(
        None,
        forwarder(&call_return(|a| a.mov(eax, 0).unwrap()).0, TEXT)
    );
    let (m, _) = forwarding(|a, callee| {
        a.push(rbp).unwrap();
        a.mov(rbp, rsp).unwrap();
        a.jmp(callee).unwrap();
    });
    assert_eq!(None, forwarder(&m, TEXT));
    let (m, _) = forwarding(|a, callee| {
        a.push(rbp).unwrap();
        a.push(rbx).unwrap();
        a.call(callee).unwrap();
        a.pop(rbp).unwrap();
        a.pop(rbx).unwrap();
        a.ret().unwrap();
    });
    assert_eq!(None, forwarder(&m, TEXT));
}

/// The errno template is a wrapper and not a forwarder: it tests and converts the callee's result.
#[test]
fn the_errno_template_is_not_counted_as_a_forwarder() {
    let (module, _, _) = built(|_| {}, -0x7ffe_0000);
    assert!(recognise(&module, TEXT).is_some());
    assert_eq!(None, forwarder(&module, TEXT));
}

/// scePthreadMutexDestroy's shape: `push rbp; mov rbp,rsp; <before>; call F; lea ecx,[rax+bias];
/// test eax,eax; <cmov> eax,ecx; pop rbp; ret`.
fn errno_return(
    before: impl Fn(&mut CodeAssembler),
    bias: i32,
    cmov: impl Fn(&mut CodeAssembler),
) -> (Module, u64) {
    forwarding(|a, callee| {
        a.push(rbp).unwrap();
        a.mov(rbp, rsp).unwrap();
        before(a);
        a.call(callee).unwrap();
        a.lea(ecx, dword_ptr(rax + bias)).unwrap();
        a.test(eax, eax).unwrap();
        cmov(a);
        a.pop(rbp).unwrap();
        a.ret().unwrap();
    })
}

/// SCE's errno return is recognised as its own shape. The controls: another constant, `cmove` in
/// place of `cmovne`, no conditional move at all, and an argument written before the call.
#[test]
fn the_errno_return_shape_is_recognised_and_its_perturbations_are_not() {
    let cmovne = |a: &mut CodeAssembler| a.cmovne(eax, ecx).unwrap();
    let (m, c) = errno_return(|_| {}, -0x7ffe_0000, cmovne);
    assert_eq!(
        Some(Forwarder {
            callee: c,
            shape: Shape::ErrnoReturn
        }),
        forwarder(&m, TEXT)
    );
    assert_eq!(None, recognise(&m, TEXT));
    let (m, _) = errno_return(|_| {}, -0x7ffd_0000, cmovne);
    assert_eq!(None, forwarder(&m, TEXT));
    let (m, _) = errno_return(|_| {}, -0x7ffe_0000, |a| a.cmove(eax, ecx).unwrap());
    assert_eq!(None, forwarder(&m, TEXT));
    let (m, _) = errno_return(|_| {}, -0x7ffe_0000, |_| {});
    assert_eq!(None, forwarder(&m, TEXT));
    let (m, _) = errno_return(|a| a.mov(edi, 3).unwrap(), -0x7ffe_0000, cmovne);
    assert_eq!(None, forwarder(&m, TEXT));
}

// --- ps4-abi ABI-92: the errno function is __error ------------------------------------------------------

/// The failure path's function is taken for the template only when an export at its address carries
/// __error's NID, and that NID is the one external/ names __error for libkernel, where every name is
/// held to its hash (ps4-abi decision-8).
#[test]
fn the_errno_function_is_error_by_its_nid() {
    // ps4-abi's external/ps4libdoc at b2e04c4.
    let root = atlas_testkit::reference::root();
    let known = atlas_external::ps4libdoc::known_names(
        "libkernel",
        "/system/common/lib/libkernel.sprx",
        &root.join("external/ps4libdoc"),
    )
    .expect("external/ps4libdoc");
    let error = atlas_shared::nid("__error");
    assert_eq!(
        Some("__error"),
        known.get(&error).map(|k| k.name.as_str()),
        "{error}"
    );
    let alias = atlas_shared::nid("sceKernelError");
    assert_eq!(
        Some(error.clone()),
        errno_function_nid(&[alias.as_str(), error.as_str()])
    );
}

/// The controls: an export of another name at that address, and no export at all, are not it.
#[test]
fn another_function_or_no_export_is_not_the_errno_function() {
    let other = atlas_shared::nid("__errno");
    assert_eq!(None, errno_function_nid(&[other.as_str()]));
    assert_eq!(None, errno_function_nid(&[]));
}

// --- ps4-abi ABI-130: the errno conversion wherever it is -------------------------------------------------

/// sceKernelUsleep's shape (libkernel 0x14be0, firmware 11.00): a call retried while errno is
/// EINTR, then errno read a second time and converted, the stack protector checked, and `ret`. The
/// failure path is `tail`, run after the second call to the errno function. Returns the module and
/// where the errno function landed.
fn usleep_shape(tail: impl Fn(&mut CodeAssembler)) -> (Module, u64, u64) {
    let mut a = CodeAssembler::new(64).unwrap();
    let (mut callee, mut errno, mut retry, mut ok, mut out, mut smashed) = (
        a.create_label(),
        a.create_label(),
        a.create_label(),
        a.create_label(),
        a.create_label(),
        a.create_label(),
    );
    a.push(rbp).unwrap();
    a.mov(rbp, rsp).unwrap();
    a.push(rbx).unwrap();
    a.sub(rsp, 0x18).unwrap();
    a.mov(eax, edi).unwrap();
    a.mov(qword_ptr(rsp), rax).unwrap();
    a.set_label(&mut retry).unwrap();
    a.mov(rdi, rsp).unwrap();
    a.call(callee).unwrap();
    a.test(eax, eax).unwrap();
    a.je(ok).unwrap();
    a.call(errno).unwrap();
    a.cmp(dword_ptr(rax), 4).unwrap();
    a.je(retry).unwrap();
    a.call(errno).unwrap();
    tail(&mut a);
    a.jmp(out).unwrap();
    a.set_label(&mut ok).unwrap();
    a.xor(eax, eax).unwrap();
    a.set_label(&mut out).unwrap();
    a.mov(rcx, qword_ptr(rsp)).unwrap();
    a.cmp(rcx, qword_ptr(rsp + 8)).unwrap();
    a.jne(smashed).unwrap();
    a.add(rsp, 0x18).unwrap();
    a.pop(rbx).unwrap();
    a.pop(rbp).unwrap();
    a.ret().unwrap();
    a.set_label(&mut smashed).unwrap();
    a.ud2().unwrap();
    a.set_label(&mut callee).unwrap();
    a.mov(eax, -1).unwrap();
    a.ret().unwrap();
    a.set_label(&mut errno).unwrap();
    a.lea(rax, qword_ptr(rsp - 8)).unwrap();
    a.ret().unwrap();
    let result = a
        .assemble_options(
            TEXT,
            iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
        )
        .unwrap();
    let (c, e) = (
        result.label_ip(&callee).unwrap(),
        result.label_ip(&errno).unwrap(),
    );
    let elf = build(&[Seg::text(TEXT, result.inner.code_buffer)], false);
    (Module::parse(&elf).unwrap(), c - TEXT, e)
}

/// The conversion as sceKernelUsleep writes it, and as `or` writes it, are found past a retry loop and
/// a stack-protector check; the first call to the errno function, whose path calls again, is not the
/// one recorded.
#[test]
fn the_errno_conversion_is_found_wherever_it_is() {
    let lea = |a: &mut CodeAssembler| {
        a.mov(ecx, dword_ptr(rax)).unwrap();
        a.lea(eax, dword_ptr(rcx - 0x7ffe_0000)).unwrap();
        a.test(ecx, ecx).unwrap();
        a.cmove(eax, ecx).unwrap();
    };
    let (m, size, errno) = usleep_shape(lea);
    let c = errno_conversion(&m, TEXT, size, |t| t == errno).expect("a conversion");
    assert_eq!(c.errno_function, errno);
    assert!(c.call_at < c.read_at && c.read_at < c.convert_at && c.convert_at < c.ret_at);
    // Neither shape that already says so matches this one.
    assert_eq!(None, recognise(&m, TEXT));
    assert_eq!(None, forwarder(&m, TEXT));
    let or = |a: &mut CodeAssembler| {
        a.mov(edx, dword_ptr(rax)).unwrap();
        a.mov(eax, edx).unwrap();
        a.or(eax, 0x8002_0000u32 as i32).unwrap();
    };
    let (m, size, errno) = usleep_shape(or);
    assert!(errno_conversion(&m, TEXT, size, |t| t == errno).is_some());
}

/// The controls: errno returned unconverted, a constant 0x80020000 not made of errno, the conversion
/// of another value, the conversion overwritten before the ret, and a function that is not the errno
/// function.
#[test]
fn errno_unconverted_or_a_constant_is_no_conversion() {
    let found = |tail: fn(&mut CodeAssembler)| {
        let (m, size, errno) = usleep_shape(tail);
        errno_conversion(&m, TEXT, size, |t| t == errno)
    };
    assert_eq!(
        None,
        found(|a| a.mov(eax, dword_ptr(rax)).unwrap()),
        "errno unconverted"
    );
    assert_eq!(
        None,
        found(|a| a.mov(eax, 0x8002_0000u32).unwrap()),
        "a constant"
    );
    assert_eq!(
        None,
        found(|a| {
            a.mov(ecx, dword_ptr(rax + 4)).unwrap();
            a.lea(eax, dword_ptr(rcx - 0x7ffe_0000)).unwrap();
        }),
        "a value beside errno"
    );
    assert_eq!(
        None,
        found(|a| {
            a.mov(ecx, dword_ptr(rax)).unwrap();
            a.lea(eax, dword_ptr(rcx - 0x7ffe_0000)).unwrap();
            a.mov(eax, ecx).unwrap();
        }),
        "overwritten"
    );
    let (m, size, _) = usleep_shape(|a| {
        a.mov(ecx, dword_ptr(rax)).unwrap();
        a.lea(eax, dword_ptr(rcx - 0x7ffe_0000)).unwrap();
    });
    assert_eq!(
        None,
        errno_conversion(&m, TEXT, size, |_| false),
        "no errno function"
    );
}
