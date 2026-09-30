// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the application holds between queries (carried from abi-serve's state.rs at ps4-abi
//! f6c51e4): where the repository and the store are, the one
//! workbench (opened on the first library a route names, every other one opened by it as a jump
//! opens it), and the reader's summary of the repository, read once and again after a save.
//!
//! ⚠ With the repository the working directory (`inputs.root` of `.`), every path the workbench
//! shows is relative to it: no route answers where the repository lies on the host (ABI-136.4).

use std::path::{Path, PathBuf};

use crate::launch::{self, Inputs};
use crate::workbench::Workbench;

use super::views::{missing, refused, Refused};

/// The application's state behind [`super::App`].
pub struct State {
    /// What a workbench is opened with; `root` is the repository.
    pub inputs: Inputs,
    /// The store (decision-32), where one is configured: its summary is the one answer that names a
    /// host path.
    pub store: Option<PathBuf>,
    workbench: Option<Workbench>,
    site: Option<atlas_generate::reader::Site>,
}

impl State {
    pub fn new(inputs: Inputs, store: Option<PathBuf>) -> State {
        State {
            inputs,
            store,
            workbench: None,
            site: None,
        }
    }

    /// The repository.
    pub fn root(&self) -> &Path {
        &self.inputs.root
    }

    /// `relative` in the repository, as a front end may be shown it.
    pub fn path(&self, relative: &str) -> PathBuf {
        launch::under(self.root(), relative)
    }

    /// The workbench with `library` current: opened by [`launch::open_library`] on the first
    /// library asked for, and switched to by [`super::views::library`] after.
    pub fn workbench(&mut self, library: &str) -> Result<&mut Workbench, Refused> {
        if self.workbench.is_none() {
            if !self.path(&format!("measured/{library}.json")).is_file() {
                return Err(missing(format!("no library {library} is measured")));
            }
            let wb = launch::open_library(library, &self.inputs).map_err(refused)?;
            self.workbench = Some(wb);
        }
        let wb = self
            .workbench
            .as_mut()
            .ok_or_else(|| refused("no workbench"))?;
        super::views::library(wb, library)?;
        Ok(wb)
    }

    /// The workbench for the code of `library`: [`Self::workbench`] where it is measured, else the
    /// one open, which shows the code of a library nothing measures read-only at the firmware of
    /// the library a call was followed from (ABI-136.22).
    pub fn code_workbench(&mut self, library: &str) -> Result<&mut Workbench, Refused> {
        if self.path(&format!("measured/{library}.json")).is_file() {
            return self.workbench(library);
        }
        self.workbench.as_mut().ok_or_else(|| {
            missing(format!(
                "{library} is not measured, and no measured library is open: its code is read at \
                 the firmware of a library a call into it is followed from"
            ))
        })
    }

    /// The workbench, where a route has opened one.
    pub fn opened(&mut self) -> Option<&mut Workbench> {
        self.workbench.as_mut()
    }

    /// What the reader computes from the repository (the site's own summary, decision-34), read on
    /// first use and again after [`Self::forget_site`], which a save calls: nothing else of the
    /// application changes what it is read from.
    pub fn site(&mut self) -> Result<&atlas_generate::reader::Site, Refused> {
        if self.site.is_none() {
            let paths = atlas_generate::reader::Paths {
                measured: self.path("measured"),
                names: self.path("names"),
                external: self.path("external/ps4libdoc"),
                freebsd_man: self.path(atlas_external::freebsd_doc::DIR),
                include: self.path("include"),
            };
            // The check the summary runs holds a set's FreeBSD family to the pinned trees,
            // whatever trees the session reads pages from.
            let own;
            let pinned = match (crate::settings::pinned(), &self.inputs.settings) {
                (Ok(p), _) => p,
                (Err(_), Some(s)) => {
                    own = s.pinned();
                    &own
                }
                (Err(why), None) => return Err(refused(why)),
            };
            self.site = Some(atlas_generate::reader::site(&paths, pinned).map_err(refused)?);
        }
        self.site.as_ref().ok_or_else(|| refused("no summary"))
    }

    /// The reader's summary read again on next use: names/ changed.
    pub fn forget_site(&mut self) {
        self.site = None;
    }
}
