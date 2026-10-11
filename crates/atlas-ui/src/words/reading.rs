//! The words of the manual page and the assembly that atlas-api answers as facts (ATL-59.14 to
//! ATL-59.17): FreeBSD's page read in another tree, a register passed along, why a page is
//! proposed for SEE ALSO.

use atlas_api::{PassedAlong, SeeAlsoProposal, SeeAlsoWhy};

use super::argument;

/// A section of FreeBSD's page read in a tree other than the matched one (board `Errors`): what
/// the function's page takes comes from the matched tree alone.
pub fn pulls_from(tree: &str) -> String {
    format!("for reading: pulls come from {tree}")
}

/// A register passed along, as the assembly's arguments strip says it (board `Assembly`): `passed
/// along, not an argument (you settled on 2)`.
pub fn passed_along(p: &PassedAlong) -> String {
    format!(
        "passed along, not an argument (you settled on {})",
        p.settled
    )
}

/// What a register passed along rests on, for its hover: where its value went and what the run
/// did not see.
pub fn passed_along_precise(p: &PassedAlong) -> String {
    format!(
        "measured: its value reaches {}'s {} unmoved at {:#x}, and the run saw no use of it in \
         this function",
        p.callee,
        argument(p.callee_position as usize),
        p.at
    )
}

/// Why a page is proposed for SEE ALSO, short, beside the page (board `Main`): `the FreeBSD page
/// matched to it`, `shares the start of its name: sceKernelR`.
pub fn see_also_why(why: &SeeAlsoWhy) -> String {
    match why {
        SeeAlsoWhy::Matched {
            by_person: false, ..
        } => "the FreeBSD page matched to it".into(),
        SeeAlsoWhy::Matched { .. } => "the FreeBSD page you pointed at".into(),
        SeeAlsoWhy::NameStart { start } if start.is_empty() => {
            "a declared function, though no part of its name is shared".into()
        }
        SeeAlsoWhy::NameStart { start } => format!("shares the start of its name: {start}"),
    }
}

/// The evidence of the SEE ALSO step (board `Main`): each page proposed and why, the pages that
/// share one start of the name together.
pub fn see_also_evidence(why: &[SeeAlsoProposal]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut starts: Vec<(&str, Vec<&str>)> = Vec::new();
    for p in why {
        match &p.why {
            SeeAlsoWhy::NameStart { start } => match starts.iter_mut().find(|(s, _)| s == start) {
                Some((_, pages)) => pages.push(&p.page),
                None => starts.push((start, vec![&p.page])),
            },
            SeeAlsoWhy::Matched {
                tree,
                by_person: false,
            } => parts.push(format!(
                "{}, the FreeBSD page matched to it, in {tree}",
                p.page
            )),
            SeeAlsoWhy::Matched { tree, .. } => parts.push(format!(
                "{}, the FreeBSD page you pointed at, in {tree}",
                p.page
            )),
        }
    }
    for (start, pages) in starts {
        let (list, verb) = match pages.as_slice() {
            [one] => (one.to_string(), "which shares"),
            [rest @ .., last] => (format!("{} and {last}", rest.join(", ")), "which share"),
            [] => continue,
        };
        parts.push(if start.is_empty() {
            format!("{list}, declared, though no part of the name is shared")
        } else {
            format!("{list}, {verb} the start of its name, {start}")
        });
    }
    format!("Proposed: {}.", parts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(page: &str, why: SeeAlsoWhy) -> SeeAlsoProposal {
        SeeAlsoProposal {
            page: page.into(),
            why,
        }
    }

    /// Each page is said with what it shares, and pages sharing one start are said together. The
    /// control: a page of another start is said apart.
    #[test]
    fn see_also_says_what_each_page_shares() {
        let start = |s: &str| SeeAlsoWhy::NameStart { start: s.into() };
        let why = [
            p(
                "rename(2)",
                SeeAlsoWhy::Matched {
                    tree: "FreeBSD 11".into(),
                    by_person: false,
                },
            ),
            p("sceKernelRmdir(3)", start("sceKernelR")),
            p("sceKernelRead(3)", start("sceKernelR")),
            p("sceKernelOpen(3)", start("sceKernel")),
        ];
        assert_eq!(
            see_also_evidence(&why),
            "Proposed: rename(2), the FreeBSD page matched to it, in FreeBSD 11; sceKernelRmdir(3) \
             and sceKernelRead(3), which share the start of its name, sceKernelR; \
             sceKernelOpen(3), which shares the start of its name, sceKernel."
        );
        assert_eq!(
            see_also_why(&start("sceKernelR")),
            "shares the start of its name: sceKernelR"
        );
    }
}
