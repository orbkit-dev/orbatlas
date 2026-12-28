//! atlas-fake behind counters and explicit completion gates (ATL-13).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use atlas_api::*;
use atlas_fake::Fake;

pub struct Probe {
    /// A test-driven completion and clock, where a sleep would make the ordering a race.
    pub driven: Option<super::time::Driver>,
    /// Release a named query's replies one at a time, independently of frame timing.
    pub reply: Option<(&'static str, Mutex<mpsc::Receiver<()>>)>,
    /// Whether the review's functions are read (atl-107.65), where a test says.
    pub ready: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// External pull request state can change without a local edit.
    pub pulls: Option<Arc<Mutex<Vec<atlas_api::PullRequestReview>>>>,
    /// What is known of the open pull requests, where a test says it apart from the whole list.
    pub known: Option<Arc<Mutex<atlas_api::KnownPullRequests>>>,
    /// What a test changes of each step's form as it is answered.
    pub fill: Option<fn(&mut FillIn)>,
    pub inner: Box<dyn Atlas>,
    /// A UI command has captured its inputs before releasing the worker it needs.
    pub release_on_command: Option<super::time::Driver>,
    /// The worker stopped where it reads the revision after a command it has answered: how many
    /// reads of the revision until then (0: it is not stopped), and what lets it go on.
    pub answered: Option<(Arc<AtomicUsize>, Mutex<mpsc::Receiver<()>>)>,
    /// Every query that reached the fake.
    pub asked: Arc<AtomicUsize>,
    /// Each query that reached the fake, by its name, in order (ATL-38).
    pub order: Arc<Mutex<Vec<&'static str>>>,
}

impl Probe {
    pub fn new(inner: Fake) -> (Probe, Arc<AtomicUsize>) {
        Self::wrap(Box::new(inner))
    }

    pub fn wrap(inner: Box<dyn Atlas>) -> (Probe, Arc<AtomicUsize>) {
        let asked = Arc::new(AtomicUsize::new(0));
        let p = Probe {
            driven: None,
            reply: None,
            ready: None,
            pulls: None,
            known: None,
            fill: None,
            inner,
            release_on_command: None,
            answered: None,
            asked: asked.clone(),
            order: Arc::default(),
        };
        (p, asked)
    }

    fn ask(&self, name: &'static str) {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.order
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(name);
        if let Some(driven) = &self.driven {
            driven.answer(name);
        }
        if let Some((query, reply)) = &self.reply {
            if *query == name {
                reply
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10))
                    .expect("the test releases the query's reply");
            }
        }
    }
}

macro_rules! via {
    ($($m:ident ( $($a:ident : $t:ty),* ) -> $r:ty;)*) => {
        $(fn $m(&self, $($a: $t),*) -> $r {
            self.ask(stringify!($m));
            self.inner.$m($($a),*)
        })*
    };
}

impl Atlas for Probe {
    fn fill_in(&self, at: Revision, step: &StepAt) -> Result<FillIn, Refusal> {
        self.ask("fill_in");
        let mut fill = self.inner.fill_in(at, step)?;
        if let Some(change) = self.fill {
            change(&mut fill);
        }
        Ok(fill)
    }

    fn pull_requests_known(&self, at: Revision, _: u64) -> Result<KnownPullRequests, Refusal> {
        if let Some(known) = &self.known {
            self.ask("pull_requests_known");
            return Ok(known.lock().unwrap().clone());
        }
        Ok(KnownPullRequests {
            pulls: self.pull_requests(at)?,
            asking: false,
        })
    }

    fn pull_requests(&self, at: Revision) -> Result<Vec<atlas_api::PullRequestReview>, Refusal> {
        let pulls = self.pulls.as_ref().map(|p| p.lock().unwrap().clone());
        self.ask("pull_requests");
        match pulls {
            Some(pulls) if at == self.inner.revision() => Ok(pulls),
            _ => self.inner.pull_requests(at),
        }
    }

    fn revision(&self) -> Revision {
        if let Some((left, go)) = &self.answered {
            let last = left.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
            if last == Ok(1) {
                go.lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10))
                    .expect("the test lets the worker go on");
            }
        }
        self.inner.revision()
    }

    via! {
        next_function(at: Revision, libraries: &[String]) -> Result<atlas_api::NextFunction, Refusal>;
        functions() -> Vec<(FunctionId, String)>;
        function_c(at: Revision, f: &FunctionId) -> Result<FunctionC, Refusal>;
        call_card(at: Revision, c: &CallAt) -> Result<CallCard, Refusal>;
        token_menu(at: Revision, t: &TokenAt) -> Result<TokenMenu, Refusal>;
        customize_form(at: Revision, l: &LocalId) -> Result<CustomizeForm, Refusal>;
        reading(at: Revision, f: &FunctionId) -> Result<atlas_api::Reading, Refusal>;
        steps(at: Revision, f: &FunctionId) -> Result<Steps, Refusal>;
        manual(at: Revision, p: &PageId) -> Result<ManualPage, Refusal>;
        header(at: Revision, l: &str) -> Result<HeaderPreview, Refusal>;
        preview_page(at: Revision, p: &str) -> Result<PreviewFile, Refusal>;
        preview_url(at: Revision, f: &FunctionId) -> Result<String, Refusal>;
        versions(at: Revision, l: &str) -> Result<Versions, Refusal>;
        layouts(at: Revision, l: &str) -> Result<Layouts, Refusal>;
        layout(at: Revision, k: &str) -> Result<Layout, Refusal>;
        layout_steps(at: Revision, k: &str) -> Result<StepList, Refusal>;
        layout_proposals(at: Revision, k: &str, f: Option<usize>) -> Result<Proposals, Refusal>;
        module_state(at: Revision, l: &str) -> Result<Vec<Range>, Refusal>;
        range_steps(at: Revision, l: &str, s: u64, e: u64) -> Result<StepList, Refusal>;
        range_detail(at: Revision, l: &str, s: u64, e: u64) -> Result<atlas_api::RangeDetail, Refusal>;
        firmware_comparison(at: Revision, l: &str, o: &str) -> Result<atlas_api::FirmwareComparison, Refusal>;
        code_comparison(at: Revision, f: &FunctionId, o: &str) -> Result<atlas_api::CodeComparison, Refusal>;
        nid_of(at: Revision, n: &str) -> Result<String, Refusal>;
        other_sides(at: Revision, f: &FunctionId) -> Result<Vec<atlas_api::OtherSide>, Refusal>;
        platform_comparison(at: Revision, l: &str, o: &str) -> Result<atlas_api::PlatformComparison, Refusal>;
        platform_code(at: Revision, f: &FunctionId, o: &str) -> Result<atlas_api::CodeComparison, Refusal>;
        function_list(at: Revision, q: &ListQuery) -> Result<FunctionList, Refusal>;
        declaration(at: Revision, f: &FunctionId) -> Result<Declaration, Refusal>;
        step_evidence(at: Revision, s: &StepAt) -> Result<Vec<EvidenceEntry>, Refusal>;
        carry(at: Revision, f: &FunctionId) -> Result<CarryView, Refusal>;
        source_form(at: Revision, o: &FormFor) -> Result<SourceForm, Refusal>;
        check_source(at: Revision, a: &CheckAsk) -> Result<Checked, Refusal>;
        constants(at: Revision, l: &str) -> Result<ConstantList, Refusal>;
        constant_set(at: Revision, l: &str, s: &str) -> Result<ConstantSet, Refusal>;
        value_rows(at: Revision, k: &atlas_api::RowsAsk) -> Result<atlas_api::RowsChecked, Refusal>;
        constant_family(at: Revision, l: &str, f: &Family, a: Option<&(FunctionId, usize)>) -> Result<FamilyYield, Refusal>;
        constant_argument(at: Revision, a: &(FunctionId, usize)) -> Result<atlas_api::ArgumentDetails, Refusal>;
        constant_headers(at: Revision, l: &str, t: &str, a: &(FunctionId, usize)) -> Result<Vec<HeaderProposal>, Refusal>;
        arg_values(at: Revision, f: &FunctionId) -> Result<Vec<ArgValues>, Refusal>;
        project(at: Revision) -> Result<Project, Refusal>;
        store_at(at: Revision, p: &str) -> Result<atlas_api::Store, Refusal>;
        dump_at(at: Revision, p: &str) -> Result<atlas_api::DumpRead, Refusal>;
        pages_of(at: Revision, f: &FunctionId) -> Result<FunctionPages, Refusal>;
        history(at: Revision) -> Result<History, Refusal>;
        notes(at: Revision, l: Option<&str>) -> Result<Vec<atlas_api::FunctionNote>, Refusal>;
        unsaved(at: Revision) -> Result<Unsaved, Refusal>;
        listing(at: Revision, f: &FunctionId) -> Result<Listing, Refusal>;
        listing_card(at: Revision, c: &CallAt) -> Result<CallCard, Refusal>;
        listing_menu(at: Revision, t: &TokenAt) -> Result<TokenMenu, Refusal>;
        follow(at: Revision, v: View, c: &CallAt) -> Result<Followed, Refusal>;
        trial(at: Revision, a: &TrialAsk) -> Result<Vec<CodeLine>, Refusal>;
        split_panel(at: Revision, l: &LocalId) -> Result<atlas_api::SplitPanel, Refusal>;
        global_proposal(at: Revision, t: &TokenAt) -> Result<GlobalProposal, Refusal>;
        type_card(at: Revision, t: &atlas_api::TypeAt) -> Result<atlas_api::TypeCard, Refusal>;
        summary(at: Revision, f: &FunctionId) -> Result<atlas_api::Summary, Refusal>;
        pointer_targets(at: Revision, view: View, token: &TokenAt) -> Result<Vec<atlas_api::PointerTarget>, Refusal>;
        pointer_accesses(at: Revision, target: &atlas_api::PointerTarget) -> Result<Vec<atlas_api::PointerAccess>, Refusal>;
        touches(at: Revision, l: &str, a: u64) -> Result<atlas_api::Touches, Refusal>;
        function_at(at: Revision, l: &str, a: u64) -> Result<atlas_api::FunctionAt, Refusal>;
        call_sites(at: Revision, f: &FunctionId) -> Result<atlas_api::CallSites, Refusal>;
        kept_c(at: Revision, f: &FunctionId) -> Result<FunctionC, Refusal>;
        kept_current(at: Revision, f: &FunctionId) -> Result<bool, Refusal>;
        library_find(at: Revision, a: &atlas_api::FindAsk) -> Result<atlas_api::LibraryFound, Refusal>;
        internal(at: Revision, f: &FunctionId) -> Result<atlas_api::Internal, Refusal>;
        image_structures(at: Revision, f: &FunctionId) -> Result<atlas_api::ImageStructures, Refusal>;
        image_structure(at: Revision, s: &atlas_api::StructureAt) -> Result<atlas_api::ImageStructure, Refusal>;
        field_type_size(at: Revision, s: &atlas_api::TypeSizeAt) -> Result<Option<u64>, Refusal>;
        review(at: Revision) -> Result<atlas_api::Review, Refusal>;
        review_functions(at: Revision) -> Result<Vec<atlas_api::ReviewFunction>, Refusal>;
        review_function_after(at: Revision, f: &atlas_api::ReviewFunctionId) -> Result<atlas_api::ReviewDetail, Refusal>;
        review_function_detail(at: Revision, f: &atlas_api::ReviewFunctionId) -> Result<atlas_api::ReviewDetail, Refusal>;
        review_call_sites(at: Revision, f: &atlas_api::ReviewFunctionId) -> Result<atlas_api::CallSites, Refusal>;
        review_detail(at: Revision, c: usize) -> Result<atlas_api::ReviewDetail, Refusal>;
        result(at: Revision, f: &FunctionId) -> Result<atlas_api::FunctionResult, Refusal>;
        preview_edit(at: Revision, e: &atlas_api::Edit) -> Result<atlas_api::EditPreview, Refusal>;
        try_edits(at: Revision, t: &atlas_api::EditTrial) -> Result<atlas_api::Tried, Refusal>;
    }

    fn progress(&self, at: Revision) -> Result<ProjectProgress, Refusal> {
        self.ask("progress");
        self.inner.progress(at)
    }

    fn configure(&mut self, configure: Configure) -> Configured {
        self.inner.configure(configure)
    }

    fn command(&mut self, command: Command) -> Result<Applied, Refusal> {
        if let Some(driver) = &self.release_on_command {
            driver.release();
        }
        self.inner.command(command)
    }

    fn start_job(&mut self, start: atlas_api::StartJob) -> Result<atlas_api::Started, Refusal> {
        self.inner.start_job(start)
    }

    fn review_ready(&self, at: Revision, ask: &ReviewAsk) -> Result<bool, Refusal> {
        self.ask("review_ready");
        match &self.ready {
            Some(ready) => Ok(ready.load(Ordering::SeqCst)),
            None => self.inner.review_ready(at, ask),
        }
    }

    fn open_review(&mut self, id: atlas_api::JobId) -> Result<Applied, Refusal> {
        self.inner.open_review(id)
    }

    fn finish_job(&mut self, id: atlas_api::JobId) -> Result<Applied, Refusal> {
        self.inner.finish_job(id)
    }

    fn select(&mut self, select: atlas_api::Select) -> Result<Applied, Refusal> {
        self.inner.select(select)
    }
}
