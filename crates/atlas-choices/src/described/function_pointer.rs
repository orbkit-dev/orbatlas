// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function pointer as a prototype spells it (atl-107.71), `void *(*)(void *)`: the one reader of
//! that spelling. The checks of names/ and annotations/, the header's declarator, the manual page
//! and the decompiler's mapping all ask it. The text itself is kept as a person wrote it: what is
//! read is where the name of a parameter or a function goes, how many pointers deep it is, and the
//! types its signature names, each held to the rules of any other type.

/// How deep signatures may nest, so that no spelling exhausts the stack.
const DEPTH: usize = 8;

/// C's own type words, which join into one type (`unsigned long`).
const BUILTIN: &[&str] = &[
    "void", "char", "short", "int", "long", "float", "double", "signed", "unsigned", "bool",
    "_Bool",
];

/// Every other reserved word of C11 and C++17: neither a type of a signature nor a parameter's name.
const RESERVED: &[&str] = &[
    "_Alignas",
    "_Alignof",
    "_Atomic",
    "_Complex",
    "_Generic",
    "_Imaginary",
    "_Noreturn",
    "_Static_assert",
    "_Thread_local",
    "alignas",
    "alignof",
    "and",
    "and_eq",
    "asm",
    "auto",
    "bitand",
    "bitor",
    "break",
    "case",
    "catch",
    "class",
    "compl",
    "const",
    "const_cast",
    "constexpr",
    "continue",
    "decltype",
    "default",
    "delete",
    "do",
    "dynamic_cast",
    "else",
    "enum",
    "explicit",
    "export",
    "extern",
    "false",
    "for",
    "friend",
    "goto",
    "if",
    "inline",
    "mutable",
    "namespace",
    "new",
    "noexcept",
    "not",
    "not_eq",
    "nullptr",
    "operator",
    "or",
    "or_eq",
    "private",
    "protected",
    "public",
    "register",
    "reinterpret_cast",
    "return",
    "sizeof",
    "static",
    "static_assert",
    "static_cast",
    "struct",
    "switch",
    "template",
    "this",
    "thread_local",
    "throw",
    "true",
    "try",
    "typedef",
    "typeid",
    "typename",
    "union",
    "using",
    "virtual",
    "volatile",
    "while",
    "xor",
    "xor_eq",
];

/// A function pointer's spelling, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionPointer {
    /// The spelling before the place a name goes, `void *(*`, and after it, `)(void *)`.
    before: String,
    after: String,
    /// How many pointers deep the function is: 1 for `void (*)(int)`, 2 for `void (**)(int)`.
    pub depth: usize,
    /// Every type its signature names, those of nested signatures included, in order: `void *` and
    /// `int`, without qualifiers. An array is its element's type.
    pub types: Vec<String>,
}

/// Whether `spelling` can only be read as a function pointer, if as anything: no other type of a
/// prototype has a parenthesis.
pub fn has_signature(spelling: &str) -> bool {
    spelling.contains('(')
}

impl FunctionPointer {
    /// `spelling` read whole, or why it is no function pointer a prototype can be given.
    pub fn read(spelling: &str) -> Result<FunctionPointer, String> {
        match Self::declared(spelling)? {
            (f, None) => Ok(f),
            (_, Some(name)) => Err(format!(
                "leave the name `{name}` out of the type: the name has a place of its own"
            )),
        }
    }

    /// The type of a declaration that may name what it declares, and that name:
    /// `void *(*start)(void *)`.
    pub fn declared(spelling: &str) -> Result<(FunctionPointer, Option<String>), String> {
        if let Some(why) = super::spacing_fault(spelling) {
            return Err(why.into());
        }
        let text = spelling.trim();
        let mut reader = Reader {
            text,
            tokens: tokens(text)?,
            at: 0,
            from: 0,
            types: Vec::new(),
            names: Vec::new(),
        };
        let base = reader.specifiers()?;
        let d = reader.declarator(0)?;
        if let Some(t) = reader.peek() {
            return Err(format!("`{}` is not expected there", t.text(text)));
        }
        reader.formed(&base, &d.is, false)?;
        let depth = d.is.iter().take_while(|i| **i == Is::Pointer).count();
        match d.is.get(depth) {
            Some(Is::Function) if depth > 0 => {}
            Some(Is::Function) => {
                return Err("it is a function, not a pointer to one: `(*)` is missing".into())
            }
            Some(Is::Array) if d.is[depth..].contains(&Is::Function) => {
                return Err(
                    "an array of function pointers is passed as a pointer to its first: spell it \
                     `(**)` in place of the array"
                        .into(),
                )
            }
            _ => return Err("it is no pointer to a function".into()),
        }
        // A name inside is seen by the types after it: one that is also a type would hide it.
        if let Some(name) = reader.names.iter().find(|n| {
            reader
                .types
                .iter()
                .any(|t| t.split([' ', '*']).any(|w| w == **n))
        }) {
            return Err(format!(
                "`{name}` names a parameter and a type in one signature"
            ));
        }
        // Spaces around the place of the name are no part of either side: `( * )` is `( *` and `)`.
        let after = text[d.place..].trim_start();
        let after = after.strip_prefix(d.name.unwrap_or_default());
        Ok((
            FunctionPointer {
                before: text[..d.place].to_string(),
                after: after.unwrap_or_default().trim_start().to_string(),
                depth,
                types: reader.types,
            },
            d.name.map(str::to_string),
        ))
    }

    /// The type alone, as [`declare`](Self::declare) writes it around a name.
    pub fn spelling(&self) -> String {
        format!("{}{}", self.before, self.after)
    }

    /// The declaration around a name: what C writes before it and after it, `void *(*` and
    /// `)(void *)`.
    pub fn around(&self) -> (&str, &str) {
        (&self.before, &self.after)
    }

    /// What stands between the text before a name and the name: a space after a qualifier.
    pub fn gap(&self) -> &'static str {
        if self.before.ends_with(word) {
            " "
        } else {
            ""
        }
    }

    /// `name` declared with this type: `void *(*start)(void *)`. A function returning it is declared
    /// so too, its name and its list for `name`: `void (*f(int a))(int)`.
    pub fn declare(&self, name: &str) -> String {
        format!("{}{}{name}{}", self.before, self.gap(), self.after)
    }
}

/// Each type `spelling` names: those of a function pointer's signature, else itself; the error says
/// why a spelling with a parenthesis is no function pointer.
pub fn types_named(spelling: &str) -> Result<Vec<String>, String> {
    if has_signature(spelling) {
        FunctionPointer::read(spelling).map(|f| f.types)
    } else {
        Ok(vec![spelling.to_string()])
    }
}

fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// A token's bytes in the text.
#[derive(Debug, Clone, Copy)]
struct Token {
    start: usize,
    end: usize,
}

impl Token {
    fn text(self, text: &str) -> &str {
        &text[self.start..self.end]
    }
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let len = if c == ' ' {
            at += 1;
            continue;
        } else if word(c) {
            rest.find(|c| !word(c)).unwrap_or(rest.len())
        } else if rest.starts_with("...") {
            3
        } else if "*()[],".contains(c) {
            1
        } else {
            return Err(format!("`{c}` has no place in a type"));
        };
        out.push(Token {
            start: at,
            end: at + len,
        });
        at += len;
    }
    Ok(out)
}

/// One step from a name to its type, as C reads a declarator: `(*)(int)` is a pointer, then a
/// function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Is {
    Pointer,
    Array,
    Function,
}

struct Declarator<'t> {
    name: Option<&'t str>,
    /// The byte a name goes at.
    place: usize,
    is: Vec<Is>,
}

struct Reader<'t> {
    text: &'t str,
    tokens: Vec<Token>,
    at: usize,
    /// The byte the parameter being read starts at.
    from: usize,
    types: Vec<String>,
    /// Every name a parameter inside has.
    names: Vec<&'t str>,
}

impl<'t> Reader<'t> {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.at).copied()
    }

    fn next_is(&self, ahead: usize, what: &str) -> bool {
        self.tokens
            .get(self.at + ahead)
            .is_some_and(|t| t.text(self.text) == what)
    }

    fn take(&mut self, what: &str) -> bool {
        let taken = self.next_is(0, what);
        self.at += usize::from(taken);
        taken
    }

    fn close(&mut self, what: &str) -> Result<(), String> {
        if self.take(what) {
            return Ok(());
        }
        Err(match self.peek() {
            Some(t) => format!("`{what}` is expected at `{}`", &self.text[t.start..]),
            None => format!("`{what}` is missing at its end"),
        })
    }

    /// The next token where it is a word that starts no number.
    fn word(&self) -> Option<&'t str> {
        let w = self.peek()?.text(self.text);
        w.starts_with(|c: char| word(c) && !c.is_ascii_digit())
            .then_some(w)
    }

    fn qualifiers(&mut self) -> Result<(), String> {
        while let Some(w) = self.word() {
            if atlas_shared::types::spells_restrict(w) {
                return Err(format!(
                    "`{w}` is no C++ keyword, and the headers are included from C++ too: leave it \
                     out, the pointer is passed the same"
                ));
            }
            if !matches!(w, "const" | "volatile") {
                break;
            }
            self.at += 1;
        }
        Ok(())
    }

    /// The type a declaration starts with, without its qualifiers: `struct Foo`, `unsigned int`.
    fn specifiers(&mut self) -> Result<String, String> {
        self.qualifiers()?;
        let Some(first) = self.word() else {
            return Err(match self.peek() {
                Some(t) => format!("a type is expected at `{}`", &self.text[t.start..]),
                None => "a type is missing at its end".into(),
            });
        };
        let mut words = vec![first];
        self.at += 1;
        self.qualifiers()?;
        if matches!(first, "struct" | "union" | "enum") {
            let tag = self
                .word()
                .filter(|w| !BUILTIN.contains(w) && !RESERVED.contains(w))
                .ok_or_else(|| format!("`{first}` needs its name"))?;
            words.push(tag);
            self.at += 1;
        } else if RESERVED.contains(&first) {
            return Err(format!("`{first}` is no type"));
        } else if BUILTIN.contains(&first) {
            while let Some(w) = self.word().filter(|w| BUILTIN.contains(w)) {
                words.push(w);
                self.at += 1;
                self.qualifiers()?;
            }
        }
        self.qualifiers()?;
        Ok(words.join(" "))
    }

    fn declarator(&mut self, depth: usize) -> Result<Declarator<'t>, String> {
        if depth > DEPTH {
            return Err(format!("it nests more than {DEPTH} deep"));
        }
        let mut pointers = 0;
        while self.take("*") {
            pointers += 1;
            self.qualifiers()?;
        }
        let mut d = if self.next_is(0, "(") && (self.next_is(1, "*") || self.next_is(1, "(")) {
            self.at += 1;
            let inner = self.declarator(depth + 1)?;
            self.close(")")?;
            inner
        } else {
            let place = match self.at.checked_sub(1) {
                Some(before) => self.tokens[before].end,
                None => 0,
            };
            let name = self.word();
            if let Some(name) = name {
                if BUILTIN.contains(&name) || RESERVED.contains(&name) {
                    return Err(format!("`{name}` is not expected there"));
                }
                self.at += 1;
            }
            Declarator {
                name,
                place,
                is: Vec::new(),
            }
        };
        let mut elements = 1;
        loop {
            if self.take("[") {
                elements = self.count(&d, elements)?;
                self.close("]")?;
                d.is.push(Is::Array);
            } else if self.take("(") {
                self.parameters(depth + 1)?;
                d.is.push(Is::Function);
            } else {
                break;
            }
        }
        d.is.extend(std::iter::repeat_n(Is::Pointer, pointers));
        Ok(d)
    }

    /// An array's count after its `[`, times the `elements` of the counts before it. Outside a
    /// signature [`atlas_shared::types::array`] reads a count and a declaration writes the number;
    /// here the spelling itself is written, so only one that C reads as that number passes.
    fn count(&mut self, d: &Declarator, elements: u64) -> Result<u64, String> {
        let count = self
            .peek()
            .map(|t| t.text(self.text))
            .filter(|t| t.bytes().all(|b| b.is_ascii_digit()));
        let Some(n) = count else {
            // `int[]`, `const char *argv[]`: what the parameter is, where it is one array.
            let element = self
                .text
                .get(self.from..d.place)
                .map(str::trim_end)
                .filter(|t| !t.contains('('))
                .filter(|_| d.is.is_empty() && self.next_is(0, "]") && !self.next_is(1, "["));
            return Err(match element {
                Some(t) => format!(
                    "an array gives its count in digits, and one without a count is passed as a \
                     pointer: spell it `{t}{}*`",
                    if t.ends_with('*') { "" } else { " " }
                ),
                None => "an array gives its count in digits".into(),
            });
        };
        if n.bytes().all(|b| b == b'0') {
            return Err("an array of no element is no type".into());
        }
        if n.starts_with('0') {
            return Err(format!(
                "C reads the count `{n}` as octal: spell it `{}`",
                n.trim_start_matches('0')
            ));
        }
        // Far below what a compiler refuses, whatever the element is.
        let elements = n
            .parse()
            .ok()
            .and_then(|n: u64| n.checked_mul(elements))
            .filter(|n| *n <= u64::from(u32::MAX))
            .ok_or_else(|| format!("with the count `{n}` the array is too large"))?;
        self.at += 1;
        Ok(elements)
    }

    /// A parameter list after its `(`, its `)` with it.
    fn parameters(&mut self, depth: usize) -> Result<(), String> {
        if self.next_is(0, ")") {
            return Err(
                "`()` leaves the arguments open in C and means none in C++: spell none `(void)`"
                    .into(),
            );
        }
        if self.next_is(0, "void") && self.next_is(1, ")") {
            self.at += 2;
            return Ok(());
        }
        let mut names: Vec<&str> = Vec::new();
        let outer = self.from;
        loop {
            self.from = self.peek().map_or(self.text.len(), |t| t.start);
            if self.take("...") {
                if self.tokens[self.at - 2].text(self.text) == "(" {
                    return Err("`...` needs a parameter before it".into());
                }
                return self.close(")");
            }
            let base = self.specifiers()?;
            let d = self.declarator(depth)?;
            if !self.next_is(0, ",") {
                // A list cut short is said as that, whatever its last parameter is.
                self.close(")")?;
                self.at -= 1;
            }
            self.formed(&base, &d.is, true)?;
            if let Some(name) = d.name {
                if names.contains(&name) {
                    return Err(format!("`{name}` names two parameters of one signature"));
                }
                names.push(name);
                self.names.push(name);
            }
            self.from = outer;
            if !self.take(",") {
                return self.close(")");
            }
        }
    }

    /// Whether C has the type `is` makes of `base`, as a parameter or as the whole; the type it
    /// names is kept.
    fn formed(&mut self, base: &str, is: &[Is], parameter: bool) -> Result<(), String> {
        for pair in is.windows(2) {
            match pair {
                [Is::Function, Is::Function] => return Err("a function returns no function".into()),
                [Is::Function, Is::Array] => return Err("a function returns no array".into()),
                [Is::Array, Is::Function] => return Err("there is no array of functions".into()),
                [Is::Pointer, Is::Array] => {
                    return Err(
                        "a pointer to an array is not supported: spell a pointer to its first \
                         element, passed the same, as `int *` for `int (*)[4]`"
                            .into(),
                    )
                }
                _ => {}
            }
        }
        if parameter && is.first() == Some(&Is::Function) {
            return Err("a function is passed as a pointer to it: spell it `(*)`".into());
        }
        if base == "void" && (is.last() == Some(&Is::Array) || parameter && is.is_empty()) {
            return Err("`void` is the type of no value".into());
        }
        let stars = is.iter().rev().take_while(|i| **i == Is::Pointer).count();
        self.types.push(match stars {
            0 => base.to_string(),
            n => format!("{base} {}", "*".repeat(n)),
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(spelling: &str) -> FunctionPointer {
        FunctionPointer::read(spelling).unwrap_or_else(|why| panic!("{spelling}: {why}"))
    }

    /// Where the name goes, how deep the pointer is and the types inside, for each shape C allows.
    #[test]
    fn a_function_pointer_is_read_whole_and_declares_a_name() {
        for (spelling, declared, depth, types) in [
            (
                "void *(*)(void *)",
                "void *(*f)(void *)",
                1,
                vec!["void *", "void *"],
            ),
            ("void (*)(void)", "void (*f)(void)", 1, vec!["void"]),
            ("void (**)(int)", "void (**f)(int)", 2, vec!["int", "void"]),
            (
                "int32_t (*)(const char *fmt, ...)",
                "int32_t (*f)(const char *fmt, ...)",
                1,
                vec!["char *", "int32_t"],
            ),
            // A pointer to a function that takes a function pointer, and one that returns one.
            (
                "void (*)(int (*)(const struct A *, unsigned long), void *)",
                "void (*f)(int (*)(const struct A *, unsigned long), void *)",
                1,
                vec!["struct A *", "unsigned long", "int", "void *", "void"],
            ),
            (
                "void (*(*)(Before[2]))(struct Before **)",
                "void (*(*f)(Before[2]))(struct Before **)",
                1,
                vec!["Before", "struct Before **", "void"],
            ),
            // An array of them inside a signature, and a qualified pointer.
            (
                "void (*)(int (*handlers[4])(void))",
                "void (*f)(int (*handlers[4])(void))",
                1,
                vec!["int", "void"],
            ),
            (
                "void (* const)(int)",
                "void (* const f)(int)",
                1,
                vec!["int", "void"],
            ),
        ] {
            let f = read(spelling);
            assert_eq!(declared, f.declare("f"), "{spelling}");
            assert_eq!(depth, f.depth, "{spelling}");
            assert_eq!(types, f.types, "{spelling}");
            let (before, after) = f.around();
            assert_eq!(spelling, format!("{before}{after}"));
            assert_eq!(spelling, f.spelling());
            // The same declaration read back is the same type, and says its name.
            assert_eq!(
                Ok((f.clone(), Some("f".to_string()))),
                FunctionPointer::declared(&f.declare("f")),
                "{spelling}"
            );
        }
        // Spaces around the name's place are left out: the side after a name starts at its bracket.
        for (spelling, declared) in [
            ("void *( * )(void *)", "void *( *f)(void *)"),
            ("void *(* )(void *)", "void *(*f)(void *)"),
            ("void ( * const )(int)", "void ( * const f)(int)"),
            ("void (*(* )(int))(void)", "void (*(*f)(int))(void)"),
        ] {
            let f = read(spelling);
            assert_eq!(declared, f.declare("f"), "{spelling}");
            assert!(f.around().1.starts_with(')'), "{spelling}");
        }
        assert_eq!(
            "void (*f(int a))(int)",
            read("void (*)(int)").declare("f(int a)")
        );
    }

    /// The controls: each spelling C, C++ or this tool has no reading of, and what is said of it.
    #[test]
    fn a_spelling_that_is_no_function_pointer_says_why() {
        for (spelling, why) in [
            ("void *", "no pointer to a function"),
            ("void *(*)(void", "`)` is missing"),
            ("void *(*)(void *))", "`)` is not expected"),
            ("void *(*(void *)", "`)` is missing"),
            ("(*)(void)", "a type is expected"),
            ("void *(*)(void *,)", "a type is expected"),
            ("void (*)(,)", "a type is expected"),
            ("void (*)()", "spell none `(void)`"),
            ("void (*)(...)", "needs a parameter before"),
            ("void (*)(int, ..., int)", "`)` is expected"),
            ("void (*)(int, void)", "type of no value"),
            ("void (*)(void x)", "type of no value"),
            ("void (int)", "a function, not a pointer"),
            ("void (*)(void (int))", "spell it `(*)`"),
            ("int (*)[4]", "pointer to an array"),
            ("void (*[4])(int)", "array of function pointers"),
            ("void (*)(int)(int)", "returns no function"),
            ("int (*(*)(void))[4]", "pointer to an array"),
            ("int (*)(void)[4]", "returns no array"),
            ("void (*)(int[])", "spell it `int *`"),
            (
                "void (*)(int, const char *argv[])",
                "spell it `const char **`",
            ),
            ("void (*)(int (*[])(void))", "count in digits"),
            ("void (*)(int[N])", "count in digits"),
            ("void (*)(int[0])", "no element"),
            ("void (*)(uint8_t[08])", "octal: spell it `8`"),
            ("void (*)(uint8_t[010])", "octal: spell it `10`"),
            ("void (*)(uint8_t[2][04])", "octal: spell it `4`"),
            (
                "void (*)(uint8_t[99999999999999999999])",
                "the array is too large",
            ),
            ("void (*)(uint8_t[4294967296])", "the array is too large"),
            ("void (*)(uint8_t[65536][65536])", "the array is too large"),
            ("void (*\t)(int)", "write a space"),
            ("void (*)(int,\n int)", "write a space"),
            // At an end too, before a trim takes it (atl-107.75).
            ("void (*)(int)\n", "write a space"),
            ("\u{3}void (*)(int)", "write a space"),
            ("void (*start)(int)", "leave the name `start` out"),
            ("void (* _Nullable)(int)", "leave the name `_Nullable` out"),
            ("void (*)(char *restrict)", "`restrict` is no C++ keyword"),
            (
                "void (*)(char * __restrict)",
                "`__restrict` is no C++ keyword",
            ),
            ("void (*)(int class)", "`class` is not expected"),
            ("void (*)(int a, int a)", "names two parameters"),
            ("void (*)(Size Size, Size n)", "a parameter and a type"),
            ("void (*)(struct)", "needs its name"),
            ("void (*)(static int)", "`static` is no type"),
            ("void (*)(int &)", "`&` has no place"),
            ("void (*)(intř)", "`ř` has no place"),
            ("void (*)(int int32_t x)", "is expected at `x"),
        ] {
            let got = FunctionPointer::read(spelling).expect_err(spelling);
            assert!(got.contains(why), "{spelling}: {got}");
        }
        let deep = format!("void (*)({}int{})", "void (*)(".repeat(40), ")".repeat(40));
        assert!(FunctionPointer::read(&deep).unwrap_err().contains("deep"));
        // The controls of the counts: the same arrays with a count C reads as it is written.
        for spelling in [
            "void (*)(uint8_t[8])",
            "void (*)(uint8_t[10])",
            "void (*)(uint8_t[2][4])",
            "void (*)(uint8_t[4294967295])",
            "void (*)(uint8_t[65536], uint8_t[65536])",
        ] {
            assert_eq!(spelling, read(spelling).spelling());
        }
        let nested = format!("void {}*{}(int)", "(".repeat(9000), ")".repeat(9000));
        assert!(FunctionPointer::read(&nested).unwrap_err().contains("deep"));
    }

    #[test]
    fn the_types_of_a_signature_are_named_and_a_plain_type_names_itself() {
        assert_eq!(
            Ok(vec!["int".to_string(), "void".into()]),
            types_named("void (*)(int)")
        );
        assert_eq!(
            Ok(vec!["const char *".to_string()]),
            types_named("const char *")
        );
        assert!(types_named("void (*)(int").is_err());
    }

    /// One rule for libc's prototypes and a person's: `code`, as deep as the spelling. The controls: a
    /// type inside that nobody declares is said, and a spelling cut short keeps each side's fallback.
    #[test]
    fn decomp_takes_one_form_for_libcs_and_a_persons_function_pointers() {
        use crate::described::{decomp_type, Carrier, HeaderTypes};
        struct NoHeaders;
        impl HeaderTypes for NoHeaders {
            fn canonical(
                &self,
                _: &str,
                names: &[String],
            ) -> std::collections::BTreeMap<String, Result<String, String>> {
                let none = |n: &String| (n.clone(), Err("no header".to_string()));
                names.iter().map(none).collect()
            }
            fn layout(
                &self,
                _: &str,
                tag: &str,
            ) -> Result<atlas_external::freebsd_layout::Layout, String> {
                Err(format!("no layout of {tag}"))
            }
        }
        let carried = |ty: &str| {
            Carrier::new(&NoHeaders, Default::default(), Default::default()).map(
                "tree",
                ty,
                &mut Vec::new(),
                &mut Vec::new(),
            )
        };
        let libc = |ty: &str| carried(ty).unwrap();
        let structs = std::collections::BTreeSet::from(["Known".to_string()]);
        let ours = |ty: &str| decomp_type(ty, &structs).unwrap();
        for (ty, form) in [
            ("void *(*)(void *)", "code *"),
            ("void (**)(int32_t)", "code **"),
            ("void (*)(Known *, ...)", "code *"),
        ] {
            assert_eq!((form, None), (ours(ty).text.as_str(), ours(ty).unknown));
            assert_eq!(form, libc(ty));
        }
        for (ty, unknown) in [
            ("void (*)(Unknown *)", "Unknown *"),
            ("void (*)(int, Known (*)(Unknown))", "Unknown"),
        ] {
            assert_eq!(
                ("code *", Some(unknown)),
                (ours(ty).text.as_str(), ours(ty).unknown.as_deref())
            );
        }
        assert_eq!("code *", libc("void (*"));
        // The controls: libc's spellings with a bracket that point at no function go to the headers.
        for ty in ["(char *)0", "_Atomic(T) *"] {
            assert_ne!(Ok("code *".to_string()), carried(ty), "{ty}");
        }
        assert_eq!(
            ("void *", Some("void (*")),
            (
                ours("void (*").text.as_str(),
                ours("void (*").unknown.as_deref()
            )
        );
        // The fallback of a pointer nobody knows is no known form.
        assert_eq!(Some("Unknown *"), ours("Unknown *").unknown.as_deref());
    }
}
