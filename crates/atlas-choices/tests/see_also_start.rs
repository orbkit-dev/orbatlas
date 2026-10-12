// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A name-start SEE ALSO proposal needs a start longer than the prefix the library's functions
//! share, up to a word boundary (ATL-63, docs/ui/redesign.md 12.11): on sceKernelUnlink,
//! sceKernelUnlinkat is proposed and sceKernelOpen is not. Each rule is held on several names, and
//! each with a control: the input that only differs where the rule bites.

use atlas_choices::see_also::{library_prefix, name_start_proposals, shared_start, word_boundary};

/// A library shaped as libkernel is: most of its `sce` names are `sceKernel`, a few `scePthread`,
/// and POSIX names beside them.
const LIBRARY: &[&str] = &[
    "sceKernelOpen",
    "sceKernelClose",
    "sceKernelRead",
    "sceKernelReadv",
    "sceKernelWrite",
    "sceKernelUnlink",
    "sceKernelUnlinkat",
    "sceKernelGetCpuTemperature",
    "sceKernelGetCurrentCpu",
    "sceKernelGetProcessTime",
    "scePthreadCreate",
    "scePthreadMutexLock",
    "scePthreadMutexUnlock",
    "pthread_create",
    "pthread_join",
    "pthread_self",
    "pthread_attr_init",
    "pthread_cond_wait",
    "pthread_mutex_init",
    "pthread_mutex_lock",
    "pthread_mutex_unlock",
    "_fstat",
    "__error",
    "clock_gettime",
];

/// Every index of `name`, 0 to one past its end, that is a word boundary.
fn boundaries(name: &str) -> Vec<usize> {
    (0..=name.len() + 1)
        .filter(|&at| word_boundary(name, at))
        .collect()
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn a_capital_after_a_small_letter_starts_a_word() {
    assert_eq!(boundaries("sceKernelUnlink"), [3, 9, 15]);
    assert_eq!(boundaries("sceVideoOutOpen"), [3, 8, 11, 15]);
    // The control: a small letter after a small letter is no boundary.
    assert_eq!(boundaries("unlinkat"), [8]);
}

#[test]
fn an_underscore_ends_a_word_and_a_run_of_them_once() {
    assert_eq!(boundaries("pthread_mutex_lock"), [7, 13, 18]);
    assert_eq!(boundaries("a__b"), [1, 4]);
    // A leading run of underscores is part of the first word.
    assert_eq!(boundaries("__error"), [7]);
    assert_eq!(boundaries("_fstat"), [6]);
}

#[test]
fn a_digit_then_a_capital_starts_a_word_but_a_digit_alone_does_not() {
    assert_eq!(boundaries("sceGnmDraw2Index"), [3, 6, 11, 16]);
    assert_eq!(boundaries("sceKernelMmap2"), [3, 9, 14]);
}

#[test]
fn capitals_split_before_the_last_one_when_a_small_letter_follows() {
    assert_eq!(boundaries("sceKernelGPUMemoryMap"), [3, 9, 12, 18, 21]);
    assert_eq!(boundaries("ABc"), [1, 3]);
    // The control: capitals with no small letter after them stay one word.
    assert_eq!(boundaries("ABC"), [3]);
}

#[test]
fn no_boundary_at_zero_past_the_end_or_inside_a_character() {
    assert!(!word_boundary("", 0));
    assert!(!word_boundary("sceKernel", 0));
    assert!(!word_boundary("sceKernel", 10));
    assert!(!word_boundary("sceKernel", 100));
    // 'É' is two bytes: index 1 lies inside it.
    assert!(!word_boundary("ÉtatOpen", 1));
    assert_eq!(boundaries("ÉtatOpen"), [5, 9]);
}

#[test]
fn the_library_prefix_is_what_most_of_the_first_words_family_shares() {
    assert_eq!(library_prefix("sceKernelUnlink", LIBRARY), "sceKernel");
    assert_eq!(library_prefix("sceKernelOpen", LIBRARY), "sceKernel");
    // scePthread is not shared by most `sce` names: the prefix stops at `sce`.
    assert_eq!(library_prefix("scePthreadMutexLock", LIBRARY), "sce");
    assert_eq!(library_prefix("pthread_mutex_lock", LIBRARY), "pthread");
}

#[test]
fn a_name_alone_in_its_family_is_its_own_prefix() {
    assert_eq!(library_prefix("__error", LIBRARY), "__error");
    assert_eq!(library_prefix("clock_gettime", LIBRARY), "clock_gettime");
    assert_eq!(library_prefix("sceKernelUnlink", &[]), "sceKernelUnlink");
}

#[test]
fn a_library_of_one_family_shares_its_longer_prefix() {
    let video = [
        "sceVideoOutOpen",
        "sceVideoOutClose",
        "sceVideoOutSubmitFlip",
        "sceVideoOutSetFlipRate",
        "sceVideoOutGetFlipStatus",
    ];
    assert_eq!(library_prefix("sceVideoOutOpen", &video), "sceVideoOut");
    assert_eq!(
        library_prefix("sceVideoOutSetFlipRate", &video),
        "sceVideoOut"
    );
}

#[test]
fn own_is_counted_once_whether_or_not_names_hold_it() {
    // Not in the library: counted beside it, 11 sceKernel of 14 sce names.
    assert_eq!(library_prefix("sceKernelFoo", LIBRARY), "sceKernel");
    let mut twice = LIBRARY.to_vec();
    twice.push("sceKernelUnlink");
    assert_eq!(library_prefix("sceKernelUnlink", &twice), "sceKernel");
}

#[test]
fn a_name_repeated_is_counted_once() {
    // 20 copies of scePthreadCreate would make sceKernel fewer than half if each were counted.
    let mut repeated = LIBRARY.to_vec();
    repeated.extend(std::iter::repeat_n("scePthreadCreate", 20));
    assert_eq!(library_prefix("sceKernelUnlink", &repeated), "sceKernel");
}

#[test]
fn a_name_shares_a_prefix_only_up_to_its_own_word_boundary() {
    // sceKernelUnlinkat and sceKernelUnlinkall do not start with the word sceKernelUnlink.
    let small = ["sceKernelUnlinkat", "sceKernelUnlinkall", "sceKernelOpen"];
    assert_eq!(library_prefix("sceKernelUnlink", &small), "sceKernel");
    // The control: sceKernelUnlinkAt and sceKernelUnlinkAll do, three of four.
    let capital = ["sceKernelUnlinkAt", "sceKernelUnlinkAll", "sceKernelOpen"];
    assert_eq!(
        library_prefix("sceKernelUnlink", &capital),
        "sceKernelUnlink"
    );
}

#[test]
fn exactly_half_is_not_more_than_half() {
    let four = [
        "sceFooBarOne",
        "sceFooBarTwo",
        "sceFooBazThree",
        "sceFooBazFour",
    ];
    assert_eq!(library_prefix("sceFooBarOne", &four), "sceFoo");
    let five = [
        "sceFooBarOne",
        "sceFooBarTwo",
        "sceFooBazThree",
        "sceFooBazFour",
        "sceFooBarFive",
    ];
    assert_eq!(library_prefix("sceFooBarOne", &five), "sceFooBar");
}

#[test]
fn a_shared_start_ends_at_a_word_boundary_of_either_name() {
    assert_eq!(
        shared_start("sceKernelUnlink", "sceKernelUnlinkat", "sceKernel"),
        Some("sceKernelUnlink")
    );
    assert_eq!(
        shared_start("sceKernelUnlinkat", "sceKernelUnlink", "sceKernel"),
        Some("sceKernelUnlink")
    );
    assert_eq!(
        shared_start("sceKernelRead", "sceKernelReadv", "sceKernel"),
        Some("sceKernelRead")
    );
    // The whole of the other name is a word boundary of it.
    assert_eq!(
        shared_start("sceKernelUnlink", "sceKernelUnli", "sceKernel"),
        Some("sceKernelUnli")
    );
}

#[test]
fn a_shared_start_is_cut_back_to_the_last_boundary() {
    // Their common start is sceKernelGetCu; the last boundary in it is after Get.
    assert_eq!(
        shared_start(
            "sceKernelGetCpuTemperature",
            "sceKernelGetCurrentCpu",
            "sceKernel"
        ),
        Some("sceKernelGet")
    );
    assert_eq!(
        shared_start("pthread_mutex_lock", "pthread_mutex_unlock", "pthread"),
        Some("pthread_mutex")
    );
    // sceKernelUnl is no boundary of either: cut back to sceKernel, no longer than the prefix.
    assert_eq!(
        shared_start("sceKernelUnlink", "sceKernelUnlock", "sceKernel"),
        None
    );
}

#[test]
fn a_shared_start_must_be_longer_than_the_prefix() {
    assert_eq!(
        shared_start("sceKernelUnlink", "sceKernelOpen", "sceKernel"),
        None
    );
    // The control: the same pair against a shorter prefix.
    assert_eq!(
        shared_start("sceKernelUnlink", "sceKernelOpen", "sce"),
        Some("sceKernel")
    );
    assert_eq!(
        shared_start(
            "sceKernelGetCpuTemperature",
            "sceKernelGetCurrentCpu",
            "sceKernelGet"
        ),
        None
    );
    // Longer, though not a start of own: the length decides.
    assert_eq!(
        shared_start("scePthreadMutexLock", "scePthreadMutexUnlock", "sceKernel"),
        Some("scePthreadMutex")
    );
}

#[test]
fn a_name_shares_no_start_with_itself() {
    assert_eq!(shared_start("sceKernelUnlink", "sceKernelUnlink", ""), None);
    assert_eq!(shared_start("a", "a", ""), None);
}

#[test]
fn a_start_never_cuts_a_character() {
    assert_eq!(shared_start("ÉtatOpen", "ÉtatClose", ""), Some("État"));
    assert_eq!(shared_start("Éa", "Éb", ""), None);
    // é and ê share their first byte only.
    assert_eq!(shared_start("é", "ê", ""), None);
}

#[test]
fn on_unlink_only_unlinkat_is_proposed() {
    assert_eq!(
        name_start_proposals("sceKernelUnlink", LIBRARY, 8),
        pairs(&[("sceKernelUnlinkat", "sceKernelUnlink")])
    );
    assert_eq!(
        name_start_proposals("sceKernelRead", LIBRARY, 8),
        pairs(&[("sceKernelReadv", "sceKernelRead")])
    );
    assert_eq!(
        name_start_proposals("sceKernelOpen", LIBRARY, 8),
        pairs(&[])
    );
}

#[test]
fn proposals_of_the_same_start_go_by_name() {
    assert_eq!(
        name_start_proposals("sceKernelGetCurrentCpu", LIBRARY, 8),
        pairs(&[
            ("sceKernelGetCpuTemperature", "sceKernelGet"),
            ("sceKernelGetProcessTime", "sceKernelGet"),
        ])
    );
    assert_eq!(
        name_start_proposals("pthread_mutex_lock", LIBRARY, 8),
        pairs(&[
            ("pthread_mutex_init", "pthread_mutex"),
            ("pthread_mutex_unlock", "pthread_mutex"),
        ])
    );
}

#[test]
fn the_longest_start_comes_first_and_limit_cuts() {
    // sceFooBar is half of the ten, not more: the prefix is sceFoo.
    let names = [
        "sceFooBarBazTwo",
        "sceFooBarQux",
        "sceFooBarQuux",
        "sceFooBarAlpha",
        "sceFooZip",
        "sceFooZap",
        "sceFooZop",
        "sceFooZup",
        "sceFooZep",
    ];
    assert_eq!(library_prefix("sceFooBarBazOne", &names), "sceFoo");
    let all = pairs(&[
        ("sceFooBarBazTwo", "sceFooBarBaz"),
        ("sceFooBarAlpha", "sceFooBar"),
        ("sceFooBarQuux", "sceFooBar"),
        ("sceFooBarQux", "sceFooBar"),
    ]);
    assert_eq!(name_start_proposals("sceFooBarBazOne", &names, 100), all);
    assert_eq!(name_start_proposals("sceFooBarBazOne", &names, 4), all);
    assert_eq!(name_start_proposals("sceFooBarBazOne", &names, 2), all[..2]);
    assert_eq!(
        name_start_proposals("sceFooBarBazOne", &names, 0),
        pairs(&[])
    );
    // Against `sce`, scePthreadMutex before scePthread; the sceKernel names share only `sce`.
    assert_eq!(
        name_start_proposals("scePthreadMutexLock", LIBRARY, 8),
        pairs(&[
            ("scePthreadMutexUnlock", "scePthreadMutex"),
            ("scePthreadCreate", "scePthread"),
        ])
    );
}

#[test]
fn no_sce_kernel_function_is_proposed_for_sharing_only_the_prefix() {
    for own in LIBRARY.iter().filter(|n| n.starts_with("sceKernel")) {
        for (name, start) in name_start_proposals(own, LIBRARY, 100) {
            assert_ne!(start, "sceKernel", "{own}: {name}");
            assert!(start.len() > "sceKernel".len(), "{own}: {name} {start}");
        }
    }
}

#[test]
fn a_name_is_proposed_once_and_never_own() {
    let mut names = LIBRARY.to_vec();
    names.extend(["sceKernelUnlinkat", "sceKernelUnlink", "sceKernelUnlink"]);
    assert_eq!(
        name_start_proposals("sceKernelUnlink", &names, 8),
        pairs(&[("sceKernelUnlinkat", "sceKernelUnlink")])
    );
    assert_eq!(name_start_proposals("__error", LIBRARY, 8), pairs(&[]));
    assert_eq!(name_start_proposals("sceKernelUnlink", &[], 8), pairs(&[]));
}
