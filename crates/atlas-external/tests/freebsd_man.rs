// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-44: the prototypes in a manual page's SYNOPSIS, in both of mdoc's spellings, and nothing
//! from outside it.

mod support;

use atlas_external::freebsd_man::{parse_page, split_param, Param};

const PAGE: &str = r#".Dd today
.Dt TEST 2
.Sh NAME
.Nm open ,
.Nm pipe
.Nd a page built for this test
.Sh SYNOPSIS
.In fcntl.h
.Ft int
.Fn open "const char *path" "int flags" "..."
.Ft int
.Fn pipe "int fildes[2]"
.Ft int
.Fo pthread_create
.Fa "pthread_t *thread"
.Fa "const pthread_attr_t *attr"
.Fa "void *(*start_routine)(void *)"
.Fa "void *arg"
.Fc
.Ft pid_t
.Fn getpid void
.Sh DESCRIPTION
The
.Fn open
system call opens
.Fa path .
"#;

fn p(ty: &str, name: &str) -> Param {
    Param {
        ty: ty.to_string(),
        name: Some(name.to_string()),
    }
}

#[test]
fn each_prototype_of_the_synopsis_is_read_in_either_spelling() {
    let got = parse_page(PAGE, "lib/libc/sys/test.2");
    let names: Vec<&str> = got.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["open", "pipe", "pthread_create", "getpid"]);
    assert_eq!(
        got[0].params,
        [p("const char *", "path"), p("int", "flags")]
    );
    assert!(got[0].variadic);
    assert_eq!(got[0].returns.as_deref(), Some("int"));
    assert_eq!(got[1].params, [p("int[2]", "fildes")]);
    assert_eq!(
        got[2].params,
        [
            p("pthread_t *", "thread"),
            p("const pthread_attr_t *", "attr"),
            p("void *(*)(void *)", "start_routine"),
            p("void *", "arg"),
        ]
    );
    assert!(got[3].params.is_empty() && !got[3].variadic);
    assert_eq!(got[3].returns.as_deref(), Some("pid_t"));
    assert_eq!(got[0].line, 10);
}

/// The control: the same macros outside a SYNOPSIS are references, and give nothing.
#[test]
fn a_page_without_a_synopsis_gives_no_prototype() {
    let page = PAGE.replace(".Sh SYNOPSIS", ".Sh SEE ALSO");
    assert!(parse_page(&page, "x.2").is_empty());
}

/// ps4-abi ABI-147: FreeBSD 9's signal(3) spells its prototype with mdoc's `\*(lp` and `\*(rp`; decoded,
/// its parameter is the function pointer it is, named `func`, and `Ns` is no word of the return
/// type. The control: an escape this parser does not decode is left as the page wrote it.
#[test]
fn roff_parentheses_are_decoded_in_a_prototype() {
    let page = ".Sh SYNOPSIS\n.Ft \"void \\*(lp*\" Ns\n.Fo signal\n.Fa \"int sig\"\n\
                .Fa \"void \\*(lp*func\\*(rp\\*(lpint\\*(rp\"\n.Fc Ns\n";
    let got = &parse_page(page, "x.3")[0];
    assert_eq!("signal", got.name);
    assert_eq!(
        got.params,
        [p("int", "sig"), p("void (*)(int)", "func")],
        "{got:?}"
    );
    assert_eq!(Some("void (*"), got.returns.as_deref());
    let other = page.replace("\\*(lp*func\\*(rp", "\\*(lq*func\\*(rq");
    let got = &parse_page(&other, "x.3")[0];
    assert!(got.params[1].ty.contains("\\*(lq"), "{got:?}");
}

#[test]
fn a_parameter_without_a_name_keeps_its_whole_type() {
    assert_eq!(
        split_param("const char *"),
        Param {
            ty: "const char *".into(),
            name: None
        }
    );
    assert_eq!(split_param("int").name, None);
}

/// A page agrees with a measurement that fits it, and each fact it contradicts is named: the
/// sceKernelGettimeofday shape (one argument where gettimeofday takes two), a pointer measured
/// where the page has an integer, and variadic disagreeing.
#[test]
fn a_page_is_held_to_every_fact_measured() {
    use atlas_external::freebsd_compare::disagreements;
    use serde_json::json;
    let open = &parse_page(PAGE, "x.2")[0];
    let fits = json!({"arity": {"floor": {"value": 2}, "ceiling": {"value": 3}},
                      "variadic": {"value": true},
                      "classes": [{"position": 0, "class": "pointer"}, {"position": 1, "class": "int"}]});
    assert!(
        disagreements(open, &fits).is_empty(),
        "{:?}",
        disagreements(open, &fits)
    );
    let fewer = json!({"arity": {"ceiling": {"value": 1}}});
    assert!(disagreements(open, &fewer)[0].contains("above the measured ceiling of 1"));
    let wrong = json!({"caller_classes": [{"position": 1, "class": "pointer"}]});
    let found = disagreements(open, &wrong);
    assert_eq!(1, found.len(), "{found:?}");
    assert!(found.iter().any(|d| d.contains("parameter 1 is `int`")));
    // A callee measured variadic contradicts a page that is not.
    let pipe = &parse_page(PAGE, "x.2")[1];
    let found = disagreements(pipe, &json!({"variadic": {"value": true}}));
    assert_eq!(
        vec!["the page is not variadic and the measurement says it is".to_string()],
        found
    );
}

/// ps4-abi ABI-147: a bare syscall stub for a variadic page (`_open`: `mov rax,5; mov r10,rcx; syscall`)
/// reads the `...`'s integer argument from the register a fixed one takes, so a floor above the
/// named parameters and no save area agree with the page, and a remark says how. The controls: the
/// same page without `...` disagrees with the floor, a ceiling below the named parameters still
/// disagrees, and a page that agrees for another reason has no remark.
#[test]
fn a_variadic_page_over_a_fixed_register_stub_agrees_and_says_how() {
    use atlas_external::freebsd_compare::{disagreements, remarks};
    use serde_json::json;
    let open = &parse_page(PAGE, "x.2")[0];
    let stub = json!({"arity": {"floor": {"value": 3}}, "variadic": {"value": false},
                      "float_arity": {"ceiling": {"value": 0}},
                      "stack_arity": {"floor": {"value": 0}}});
    assert!(
        disagreements(open, &stub).is_empty(),
        "{:?}",
        disagreements(open, &stub)
    );
    let said = remarks(open, &stub);
    assert_eq!(1, said.len(), "{said:?}");
    assert!(
        said[0].contains("1 integer argument(s) past the page's 2 named"),
        "{said:?}"
    );

    let fixed = PAGE.replace(" \"int flags\" \"...\"", " \"int flags\"");
    let fixed = &parse_page(&fixed, "x.2")[0];
    assert!(!fixed.variadic);
    assert_eq!(
        vec!["2 integer parameter(s), below the measured floor of 3".to_string()],
        disagreements(fixed, &stub)
    );
    assert!(remarks(fixed, &stub).is_empty());
    let below = json!({"arity": {"ceiling": {"value": 1}}, "variadic": {"value": false}});
    assert!(disagreements(open, &below)[0].contains("above the measured ceiling of 1"));
    assert!(remarks(open, &json!({"variadic": {"value": true}})).is_empty());
}

/// ps4-abi ABI-147: `sig_t` is `__sighandler_t *`, so signal(3)'s second parameter is a pointer and a use
/// showing one agrees. The control: a typedef the comparison does not know stays an integer, and
/// disagrees with the same use.
#[test]
fn sig_t_is_a_pointer_and_an_unknown_typedef_is_not() {
    use atlas_external::freebsd_compare::disagreements;
    use serde_json::json;
    let page = ".Sh SYNOPSIS\n.Ft sig_t\n.Fn signal \"int sig\" \"sig_t func\"\n";
    let used = json!({"arity": {"floor": {"value": 2}},
                      "classes": [{"position": 0, "class": "int"}, {"position": 1, "class": "pointer"}]});
    assert!(disagreements(&parse_page(page, "x.3")[0], &used).is_empty());
    let other = page.replace("sig_t func", "sigh_t func");
    let found = disagreements(&parse_page(&other, "x.3")[0], &used);
    assert_eq!(
        vec!["parameter 1 is `sigh_t`, and a use showed a pointer".to_string()],
        found
    );
}

/// ps4-abi ABI-147: `union sigval` passed by value is one eightbyte of INTEGER class, one integer register,
/// so sigqueue(2) has three integer parameters and agrees with a floor and a ceiling of 3, whichever
/// class a use of the union showed. The controls: a union the comparison does not know is not
/// worked out, and a floor of 4 disagrees, so the union counts one register and not two.
#[test]
fn union_sigval_by_value_is_one_integer_register() {
    use atlas_external::freebsd_compare::disagreements;
    use serde_json::json;
    let page = ".Sh SYNOPSIS\n.Ft int\n.Fn sigqueue \"pid_t pid\" \"int signo\" \
                \"const union sigval value\"\n";
    let proto = &parse_page(page, "x.2")[0];
    for class in ["int", "pointer"] {
        let three = json!({"arity": {"floor": {"value": 3}, "ceiling": {"value": 3}},
                           "classes": [{"position": 2, "class": class}]});
        assert!(
            disagreements(proto, &three).is_empty(),
            "{class}: {:?}",
            disagreements(proto, &three)
        );
    }
    let four = json!({"arity": {"floor": {"value": 4}}});
    assert_eq!(
        vec!["3 integer parameter(s), below the measured floor of 4".to_string()],
        disagreements(proto, &four)
    );
    let other = page.replace("union sigval", "union sigval32");
    let found = disagreements(&parse_page(&other, "x.2")[0], &four);
    assert_eq!(1, found.len(), "{found:?}");
    assert!(found[0].contains("is not worked out here"), "{found:?}");
}

/// A seventh integer argument goes on the stack: a page with six parameters disagrees with a
/// measured stack floor of 1 (sceKernelMmap's shape against mmap(2), ps4-abi ABI-75), and a page with seven
/// agrees with it, the control.
#[test]
fn a_page_is_held_to_the_measured_stack_arguments() {
    use atlas_external::freebsd_compare::disagreements;
    use serde_json::json;
    let six = ".Sh SYNOPSIS\n.Ft void *\n.Fn mmap \"void *addr\" \"size_t len\" \"int prot\" \
               \"int flags\" \"int fd\" \"off_t offset\"\n";
    let seven = six.replace("\"off_t offset\"", "\"off_t offset\" \"void **res\"");
    let measured = json!({"stack_arity": {"floor": {"value": 1}, "ceiling": {"value": 1}}});
    let found = disagreements(&parse_page(six, "x.2")[0], &measured);
    assert_eq!(1, found.len(), "{found:?}");
    assert!(found[0].contains("below the measured stack floor of 1"));
    assert!(disagreements(&parse_page(&seven, "x.2")[0], &measured).is_empty());
    let none = json!({"stack_arity": {"ceiling": {"value": 0}}});
    assert!(disagreements(&parse_page(&seven, "x.2")[0], &none)[0]
        .contains("above the measured stack ceiling of 0"));
    // atl-107.57: the integer ceiling counts registers, so one of six holds the page's seven and
    // the stack's bound alone speaks of the seventh. The control: a ceiling of five refuses it.
    let ceiling = |registers: u64| json!({"arity": {"ceiling": {"value": registers}}, "stack_arity": {"ceiling": {"value": 1}}});
    let page = &parse_page(&seven, "x.2")[0];
    assert!(disagreements(page, &ceiling(6)).is_empty());
    assert!(disagreements(page, &ceiling(5))[0].contains("above the measured ceiling of 5"));
}

/// atl-107.57: a page's float takes an xmm register, so six integers beside a double leave the
/// stack empty; a ninth double is on it. The control: the same ninth over a stack ceiling of 1.
#[test]
fn a_pages_floats_go_on_the_stack_past_the_eighth() {
    use atlas_external::freebsd_compare::disagreements;
    use serde_json::json;
    let page = |doubles: usize| {
        let args = " \"double d\"".repeat(doubles) + &" \"int i\"".repeat(6);
        format!(".Sh SYNOPSIS\n.Ft int\n.Fn f{args}\n")
    };
    let stack = |c: u64| json!({"float_arity": {"ceiling": {"value": 8}}, "stack_arity": {"ceiling": {"value": c}}});
    let found = |doubles, c| disagreements(&parse_page(&page(doubles), "x.2")[0], &stack(c));
    assert!(found(1, 0).is_empty(), "{:?}", found(1, 0));
    assert!(found(9, 0)[0].contains("1 stack argument(s), above the measured stack ceiling of 0"));
    assert!(found(9, 1).is_empty(), "{:?}", found(9, 1));
}

/// `sigjmp_buf` is a typedef of an array, so it is passed as a pointer and a measured pointer at
/// its position agrees; a plain integer type there still disagrees, the control.
#[test]
fn an_array_typedef_is_passed_as_a_pointer() {
    use atlas_external::freebsd_compare::disagreements;
    use serde_json::json;
    let page = ".Sh SYNOPSIS\n.Ft int\n.Fn sigsetjmp \"sigjmp_buf env\" \"int savemask\"\n";
    let proto = &parse_page(page, "x.3")[0];
    let pointer = json!({"classes": [{"position": 0, "class": "pointer"}]});
    assert!(disagreements(proto, &pointer).is_empty());
    let page = page.replace("sigjmp_buf env", "long env");
    assert_eq!(
        1,
        disagreements(&parse_page(&page, "x.3")[0], &pointer).len()
    );
}

/// ps4-abi ABI-75: each rule of `EXPORT_RULES` maps Sony's export name to FreeBSD's, and names itself.
#[test]
fn a_pthread_export_name_is_freebsds_in_snake_case() {
    use atlas_external::freebsd_man::name_for_sony_export;
    let (name, rule) = name_for_sony_export("scePthreadMutexDestroy").expect("mapped");
    assert_eq!("pthread_mutex_destroy", name);
    assert_eq!("scePthreadXxxYyy → pthread_xxx_yyy", rule.reads);
    let got = |e: &str| name_for_sony_export(e).map(|(n, _)| n);
    assert_eq!(
        Some("pthread_mutexattr_settype".into()),
        got("scePthreadMutexattrSettype")
    );
    assert_eq!(Some("pthread_self".into()), got("scePthreadSelf"));
}

#[test]
fn a_kernel_export_name_is_freebsds_lowercased() {
    use atlas_external::freebsd_man::name_for_sony_export;
    let (name, rule) = name_for_sony_export("sceKernelMunmap").expect("mapped");
    assert_eq!("munmap", name);
    assert_eq!("sceKernelXxx → xxx", rule.reads);
    assert_eq!(
        Some("gettimeofday".into()),
        name_for_sony_export("sceKernelGettimeofday").map(|(n, _)| n)
    );
}

/// The control: a name under no rule's prefix, a prefix alone, a prefix not followed by a capital,
/// and one followed by a character no FreeBSD name is spelt from, map to nothing.
#[test]
fn a_name_no_rule_covers_maps_to_nothing() {
    use atlas_external::freebsd_man::name_for_sony_export;
    for export in [
        "sceImeUpdate",
        "pthread_mutex_destroy",
        "sceKernel",
        "scePthread",
        "sceKernelmunmap",
        "sceKernel_Munmap",
    ] {
        assert_eq!(None, name_for_sony_export(export), "{export}");
    }
}

/// With the first pinned tree: the mapped names of scePthreadMutexDestroy and sceKernelMunmap have
/// a page. The control: a name the rule maps (sceKernelFooBar → foobar) whose page the tree lacks,
/// so the rule alone gives nothing to propose.
#[test]
fn a_mapped_name_is_only_a_candidate_until_a_page_has_it() {
    use atlas_external::freebsd_man::{name_for_sony_export, scan};
    let tree = atlas_testkit::pins::trees::<atlas_external::Tree>().remove(0);
    let pages = scan(tree.checkout().expect("fetched")).expect("scans");
    let page = |e: &str| {
        let (name, _) = name_for_sony_export(e).expect("mapped");
        pages.get(&name).map(|p| p[0].page.clone())
    };
    assert_eq!(
        Some("share/man/man3/pthread_mutex_destroy.3".into()),
        page("scePthreadMutexDestroy")
    );
    assert!(page("sceKernelMunmap").is_some_and(|p| p.ends_with("munmap.2")));
    assert_eq!(None, page("sceKernelFooBar"));
}

/// ps4-abi ABI-75: a return type agrees with the measured returns only where its width is every return's.
/// `void` agrees with `by: none` and with a function that never returns (call-ud2). The controls: a
/// wider or narrower write, a value passed through from a callee, nothing measured, and a type no
/// list sizes each disagree.
#[test]
fn a_return_type_is_held_to_the_measured_return_width() {
    use atlas_external::freebsd_compare::return_disagreement;
    use serde_json::json;
    let write =
        |bits: u64| json!({"returns": [{"by": "instruction", "bits": bits, "ret_at": "0x9"}]});
    assert_eq!(None, return_disagreement("int", &write(32)));
    assert_eq!(None, return_disagreement("ssize_t", &write(64)));
    assert_eq!(None, return_disagreement("void *", &write(64)));
    assert_eq!(None, return_disagreement("caddr_t", &write(64)));
    assert_eq!(
        None,
        return_disagreement("void", &json!({"returns": [{"by": "none"}]}))
    );
    assert_eq!(
        None,
        return_disagreement("void", &json!({"forwarder": {"shape": "call-ud2"}}))
    );
    for (ty, record) in [
        ("int", write(64)),
        ("long", write(32)),
        ("void", write(32)),
        (
            "int",
            json!({"returns": [{"by": "callee", "call_at": "0x5"}]}),
        ),
        ("int", json!({"returns": []})),
        ("int", json!({"forwarder": {"shape": "call-ud2"}})),
        ("mode_t", write(32)),
    ] {
        assert!(return_disagreement(ty, &record).is_some(), "{ty} {record}");
    }
}
