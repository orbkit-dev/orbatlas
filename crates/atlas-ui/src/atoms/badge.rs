//! Badge: where a name goes (rule 7), solid "goes to the header", dashed "for reading only".

use egui::{Response, Ui, Widget};

use super::Tag;
use crate::theme::Destination;

/// A destination's badge, in its own words or a longer form of them ("a name here goes to the
/// header").
#[derive(Clone, Debug)]
pub struct Badge<'a> {
    destination: Destination,
    words: Option<&'a str>,
}

impl<'a> Badge<'a> {
    pub fn new(destination: Destination) -> Badge<'a> {
        Badge {
            destination,
            words: None,
        }
    }

    pub fn words(mut self, words: &'a str) -> Badge<'a> {
        self.words = Some(words);
        self
    }
}

impl Widget for Badge<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let words = self.words.unwrap_or(self.destination.words());
        ui.add(Tag::destination(words, self.destination))
    }
}
