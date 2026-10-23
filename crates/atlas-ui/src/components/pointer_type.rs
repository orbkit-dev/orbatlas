//! A variable's type as a pointer to a structure of the image (owner, 2026-10-16): under the type
//! field, the image's structures offered as `X *`, and a new one named in place, made in the same
//! edit as the variable with no instance and no field, its size given or not known until its
//! fields say. Typing `X *` for an `X` the image has not offers to make it. One component for the
//! code's Name… and Module state's Rename or retype the global….

use atlas_api::{pointed_structure as pointed, NewStructure};

use crate::blocks::{PanelAction, PanelField, PanelPart};

/// The pick that opens a new structure's box.
pub const NEW: &str = "a new structure…";
/// The box's button: the variable named and typed, the structure made, in one edit.
pub const MAKE_IT: &str = crate::views::customize::MAKE_IT;
/// What the box says.
pub const MADE_WITH: &str = "Made in the same edit as the variable, a structure of this image \
                             with no field yet. Name its fields where the code reads them \
                             through the pointer, or in Module state. Apply alone keeps the \
                             type a pointer to a structure not defined yet.";

/// The keys of its parts, apart from the panel's own.
const PICKS: &str = "pointer";
const NAME: &str = "pointee";
const SIZE: &str = "pointee-size";
const MAKE: &str = "make";

/// What the person asked of the component this frame.
pub enum Asked {
    /// Nothing of its own: the action is the panel's.
    Not,
    /// Handled: the panel stays open.
    Handled,
    /// The variable named and typed, the structure made with it: what to send.
    Make(NewStructure),
}

/// The new structure's box, once opened (its name and size as typed).
#[derive(Default, Clone, Debug)]
pub struct PointerType {
    new: Option<(String, String)>,
    /// Why the last Make was refused, beside the box.
    pub refused: Option<String>,
}

/// The words the component draws, made before the parts borrow them.
pub struct Words {
    options: Vec<String>,
    chosen: Option<usize>,
    /// The box: its title, its name and size as shown.
    open: Option<(String, String, String)>,
}

impl PointerType {
    /// What it draws for the type `ty` typed, the image's `structures` by name.
    pub fn words(&self, ty: &str, structures: &[String]) -> Words {
        let options: Vec<String> = structures.iter().map(|s| format!("{s} *")).collect();
        let pointed = pointed(ty);
        let chosen = pointed.and_then(|p| structures.iter().position(|s| s == p));
        // Typed `X *` for an X the image has not: the box, with X.
        let open = match (&self.new, pointed) {
            (Some((n, s)), _) => Some((n.clone(), s.clone())),
            (None, Some(p)) if chosen.is_none() => Some((p.to_string(), String::new())),
            _ => None,
        }
        .map(|(n, s)| {
            let title = if n.trim().is_empty() {
                "A new structure of this image".to_string()
            } else {
                format!("{} does not exist yet", n.trim())
            };
            (title, n, s)
        });
        Words {
            options,
            chosen,
            open,
        }
    }

    /// Its parts, drawn under the type field.
    pub fn parts<'a>(&self, w: &'a Words) -> Vec<PanelPart<'a>> {
        self.parts_observed(w, false)
    }

    pub fn parts_observed<'a>(&self, w: &'a Words, observed: bool) -> Vec<PanelPart<'a>> {
        let mut out = vec![PanelPart::Picks {
            key: PICKS,
            options: w.options.iter().map(String::as_str).collect(),
            chosen: w.chosen,
            more: Some(NEW),
        }];
        if let Some((title, name, size)) = &w.open {
            out.push(PanelPart::New {
                key: MAKE,
                title,
                fields: vec![
                    PanelField::new(NAME, "structure", name),
                    PanelField::new(SIZE, "size", size)
                        .width(72.0)
                        .note("bytes, or empty: not known until its fields say"),
                ],
                text: if observed { "Made in one edit with the variable and the widest observed field at each offset. Leave size empty: the object's size is unknown." } else { MADE_WITH },
                button: if observed { "Take pointer proposal" } else { MAKE_IT },
            });
        }
        out
    }

    /// The panel's action, where it is the component's: a structure picked types the variable
    /// `struct X *`; the box opened, typed in, or its Make asked.
    pub fn act(&mut self, action: &PanelAction, ty: &mut String, structures: &[String]) -> Asked {
        match action {
            PanelAction::Picked(k, i) if k == PICKS => {
                if let Some(s) = structures.get(*i) {
                    *ty = format!("struct {s} *");
                    self.new = None;
                    self.refused = None;
                }
                Asked::Handled
            }
            PanelAction::More(k) if k == PICKS => {
                self.new.get_or_insert_with(Default::default);
                Asked::Handled
            }
            PanelAction::Edited(k, text) if k == NAME || k == SIZE => {
                let typed = pointed(ty)
                    .filter(|p| !structures.iter().any(|s| s == p))
                    .map(str::to_string)
                    .unwrap_or_default();
                let new = self.new.get_or_insert_with(|| (typed, String::new()));
                if k == NAME {
                    new.0 = text.clone();
                } else {
                    new.1 = text.clone();
                }
                self.refused = None;
                Asked::Handled
            }
            PanelAction::Link(k) if k == MAKE => {
                let w = self.words(ty, structures);
                let Some((_, name, size)) = w.open else {
                    return Asked::Handled;
                };
                let name = name.trim().trim_start_matches("struct ").trim().to_string();
                if name.is_empty() {
                    self.refused = Some("name the structure first".into());
                    return Asked::Handled;
                }
                let size = match size.trim() {
                    "" => None,
                    s => match parse_size(s) {
                        Some(n) => Some(n),
                        None => {
                            self.refused =
                                Some(format!("{s:?} is no size in bytes: a number, or empty"));
                            return Asked::Handled;
                        }
                    },
                };
                *ty = format!("struct {name} *");
                Asked::Make(NewStructure {
                    name,
                    size,
                    observed: false,
                })
            }
            _ => Asked::Not,
        }
    }

    /// The box closed: the structure made, or the panel closed.
    pub fn made(&mut self) {
        self.new = None;
        self.refused = None;
    }
}

fn parse_size(s: &str) -> Option<u64> {
    match s.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
    .filter(|n| *n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A structure picked types the variable a pointer to it; `X *` typed for an X the image has
    /// not opens the box with X, and Make sends it with its size or none. The controls: a pointer
    /// to a structure the image has opens no box, a plain type none, and a size that is no number
    /// is refused, nothing sent.
    #[test]
    fn a_pointer_to_a_structure_is_picked_or_made() {
        let structures = vec!["TinyPair".to_string()];
        let mut c = PointerType::default();
        let mut ty = String::new();
        assert!(matches!(
            c.act(&PanelAction::Picked(PICKS.into(), 0), &mut ty, &structures),
            Asked::Handled
        ));
        assert_eq!("struct TinyPair *", ty);
        assert!(
            c.words(&ty, &structures).open.is_none(),
            "control: it exists"
        );
        assert!(c.words("uint32_t", &structures).open.is_none(), "control");
        let mut ty = "TinyHandle *".to_string();
        let w = c.words(&ty, &structures);
        assert_eq!(Some("TinyHandle"), w.open.as_ref().map(|o| o.1.as_str()));
        match c.act(&PanelAction::Link(MAKE.into()), &mut ty, &structures) {
            Asked::Make(n) => assert_eq!(
                NewStructure {
                    observed: false,
                    name: "TinyHandle".into(),
                    size: None
                },
                n
            ),
            _ => panic!("made"),
        }
        assert_eq!("struct TinyHandle *", ty);
        let mut ty = "TinyHandle *".to_string();
        c.act(
            &PanelAction::Edited(SIZE.into(), "lots".into()),
            &mut ty,
            &structures,
        );
        assert!(matches!(
            c.act(&PanelAction::Link(MAKE.into()), &mut ty, &structures),
            Asked::Handled
        ));
        assert!(c.refused.is_some(), "control: no size");
        c.act(
            &PanelAction::Edited(SIZE.into(), "0xe0".into()),
            &mut ty,
            &structures,
        );
        assert!(matches!(
            c.act(&PanelAction::Link(MAKE.into()), &mut ty, &structures),
            Asked::Make(NewStructure {
                size: Some(0xe0),
                ..
            })
        ));
    }
}
