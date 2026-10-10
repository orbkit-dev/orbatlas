//! The viewer's own marks (docs/ui/redesign.md 11.8, ATL-55.9): the steps of a structure or of an
//! argument's values skipped for now, and the proposals of Module state dismissed. They are the
//! viewer's, kept beside the app's settings, never in orbdata. A dismissed proposal is keyed by
//! what the measurement says of it, so it comes back only when a new measurement changes it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// The key the marks are saved under, per viewer, by eframe's storage.
pub const OWN_KEY: &str = "atlas-own";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    #[serde(default)]
    pub skipped: BTreeSet<String>,
    #[serde(default)]
    pub dismissed: BTreeSet<String>,
}

impl Own {
    /// As the viewer's settings keep them.
    pub fn text(&self) -> String {
        ron::to_string(self).unwrap_or_default()
    }

    /// What [`Own::text`] kept, read back.
    pub fn read(saved: &str) -> Result<Own, String> {
        ron::from_str(saved).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is kept reads back; the control: a text that is not the marks does not read.
    #[test]
    fn the_marks_read_back() {
        let mut own = Own::default();
        own.skipped.insert("structure:k:Field:4".into());
        own.dismissed.insert("dismissed:x".into());
        assert_eq!(Ok(own.clone()), Own::read(&own.text()));
        assert!(Own::read("not the marks").is_err());
    }
}
