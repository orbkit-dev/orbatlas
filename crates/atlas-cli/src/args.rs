// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Every subcommand's flags, read one way (ps4-abi ABI-103): a flag the subcommand does not know, a value
//! flag without its value, a flag given twice that takes one value, or two flags that exclude each
//! other are a usage error, which the command exits 2 on. Nothing is ignored and nothing is quietly
//! overridden by a later flag.

use std::collections::{BTreeMap, BTreeSet};

/// What one subcommand accepts.
pub struct Spec {
    pub name: &'static str,
    /// Flags without a value, each at most once.
    pub switches: &'static [&'static str],
    /// Flags with one value, each at most once: `--flag value` or `--flag=value`.
    pub values: &'static [&'static str],
    /// Flags with a value that may be given again, each value kept in order.
    pub repeated: &'static [&'static str],
    /// Pairs of flags that contradict each other when both are given.
    pub exclusive: &'static [(&'static str, &'static str)],
    /// How many positional arguments, at least and at most.
    pub positional: (usize, usize),
}

impl Spec {
    /// Every flag this subcommand accepts.
    #[cfg(test)]
    pub fn flags(&self) -> BTreeSet<&'static str> {
        self.switches
            .iter()
            .chain(self.values)
            .chain(self.repeated)
            .copied()
            .collect()
    }
}

/// A usage error: why, for the person who typed it. The command prints it with the usage and
/// exits 2.
#[derive(Debug)]
pub struct Usage(pub String);

impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Usage {}

/// A subcommand's arguments, read against its [`Spec`].
#[derive(Debug, Default)]
pub struct Parsed {
    switches: BTreeSet<&'static str>,
    values: BTreeMap<&'static str, Vec<String>>,
    pub positional: Vec<String>,
}

impl Parsed {
    pub fn has(&self, flag: &str) -> bool {
        self.switches.contains(flag)
    }

    /// The value of a flag given at most once.
    pub fn value(&self, flag: &str) -> Option<&str> {
        self.values
            .get(flag)
            .and_then(|v| v.first())
            .map(String::as_str)
    }

    /// Every value of a repeatable flag, in the order given.
    pub fn all(&self, flag: &str) -> &[String] {
        self.values.get(flag).map_or(&[], Vec::as_slice)
    }

    fn given(&self, flag: &str) -> bool {
        self.has(flag) || self.values.contains_key(flag)
    }
}

/// Reads `args` against `spec`. An argument that begins with `-` is a flag; anything else is
/// positional.
pub fn parse(spec: &Spec, args: &[String]) -> Result<Parsed, Usage> {
    let mut parsed = Parsed::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if !arg.starts_with('-') || arg == "-" {
            parsed.positional.push(arg.clone());
            continue;
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value.to_string())),
            None => (arg.as_str(), None),
        };
        if let Some(&known) = spec.switches.iter().find(|s| **s == flag) {
            if inline.is_some() {
                return Err(Usage(format!("{} {known} takes no value", spec.name)));
            }
            if !parsed.switches.insert(known) {
                return Err(Usage(format!("{} {known} is given twice", spec.name)));
            }
            continue;
        }
        let single = spec.values.iter().find(|s| **s == flag);
        let Some(&known) = single.or_else(|| spec.repeated.iter().find(|s| **s == flag)) else {
            return Err(Usage(format!("{} does not take {flag}", spec.name)));
        };
        let Some(value) = inline.or_else(|| it.next().cloned()) else {
            return Err(Usage(format!("{} {known} needs a value", spec.name)));
        };
        let list = parsed.values.entry(known).or_default();
        if single.is_some() && !list.is_empty() {
            return Err(Usage(format!(
                "{} {known} is given twice ({} and {value}); it takes one",
                spec.name, list[0]
            )));
        }
        list.push(value);
    }
    for (a, b) in spec.exclusive {
        if parsed.given(a) && parsed.given(b) {
            return Err(Usage(format!(
                "{} {a} and {b} contradict each other; give one",
                spec.name
            )));
        }
    }
    let (least, most) = spec.positional;
    let n = parsed.positional.len();
    if n < least || n > most {
        let wanted = if least == most {
            format!("{least}")
        } else if most == usize::MAX {
            format!("at least {least}")
        } else {
            format!("{least} to {most}")
        };
        return Err(Usage(format!(
            "{} takes {wanted} argument(s) besides its flags, not {n}: {:?}",
            spec.name, parsed.positional
        )));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: Spec = Spec {
        name: "t",
        switches: &["--check"],
        values: &["--out", "--stdout-file"],
        repeated: &["--library"],
        exclusive: &[("--out", "--stdout-file")],
        positional: (1, 1),
    };

    fn run(args: &[&str]) -> Result<Parsed, Usage> {
        parse(
            &SPEC,
            &args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>(),
        )
    }

    #[test]
    fn a_well_formed_line_is_read() {
        let p = run(&["x", "--check", "--out=a", "--library", "l", "--library=m"]).unwrap();
        assert!(p.has("--check"));
        assert_eq!(Some("a"), p.value("--out"));
        assert_eq!(["l", "m"], p.all("--library"));
        assert_eq!(["x"], p.positional.as_slice());
    }

    #[test]
    fn every_malformed_line_is_refused() {
        for bad in [
            &["x", "--nope"][..],
            &["x", "--out"],
            &["x", "--out", "a", "--out", "b"],
            &["x", "--check", "--check"],
            &["x", "--check=yes"],
            &["x", "--out", "a", "--stdout-file", "b"],
            &[],
            &["x", "y"],
        ] {
            assert!(run(bad).is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn control_each_refused_line_without_its_fault_is_read() {
        for good in [
            &["x"][..],
            &["x", "--out", "a"],
            &["x", "--out", "a", "--library", "b", "--library", "c"],
            &["x", "--check"],
            &["x", "--stdout-file", "b"],
        ] {
            assert!(run(good).is_ok(), "{good:?} was refused");
        }
    }
}
