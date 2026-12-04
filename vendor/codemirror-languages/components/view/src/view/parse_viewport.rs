use std::{
    any::Any,
    sync::{Arc, LazyLock},
};

use crate::__bundled::codemirror_view::{
    Assoc, ChangeDesc, EditError, EditorState, Extension, Facet, MapMode, StatePublication, Text,
};

use super::EditorView;

/// A viewport parser configuration. Keep the same `Arc` to reuse a worker
/// across transitions that do not edit the document.
pub trait ViewportConfig: Sized + 'static {
    type Job: ViewportJob;
    type Publication: StatePublication;

    fn viewport_job(&self, text: Text) -> Self::Job;
    fn publication_output(publication: &Self::Publication) -> &Arc<Output<Self>>;
    fn publication(output: Arc<Output<Self>>) -> Self::Publication;
}

/// A parser job that runs only when its view asks for coverage.
pub trait ViewportJob {
    type Output: ViewportOutput;
    type Error: Copy;

    /// Return a byte boundary at least `units` past `start`, in parser units.
    fn cutoff_after(&self, start: usize, units: usize) -> Option<usize>;

    /// Return the current work frontier in document bytes, if available.
    fn in_flight_progress(&self) -> Option<usize> {
        None
    }

    /// Advance toward `upto` with a quota of live rounds. Return the rounds
    /// used and a ready snapshot, if one was staged.
    fn advance(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<(usize, Option<Self::Output>), Self::Error>;
}

/// Coverage of a ready viewport snapshot in raw UTF-8 bytes.
pub trait ViewportOutput {
    fn parsed_to(&self) -> usize;
    fn complete(&self) -> bool;

    fn covers(&self, upto: usize, len: usize) -> bool {
        self.parsed_to() >= upto && (upto < len || self.complete())
    }

    fn extends(&self, old: &Self) -> bool {
        (self.parsed_to(), self.complete()) > (old.parsed_to(), old.complete())
    }
}

type Output<C> = <<C as ViewportConfig>::Job as ViewportJob>::Output;
type JobError<C> = <<C as ViewportConfig>::Job as ViewportJob>::Error;
type IdleStage<C> = (ParseIdleStep, Option<Arc<Output<C>>>);

const START: usize = 3_000;
const START_ROUNDS: usize = 4_096;
const NEAR_END: usize = 1_000;
const AHEAD: usize = 100_000;

/// A caller-held idle work ticket for one view and parse generation.
#[derive(Clone, Debug)]
pub struct ParseIdleWork(Arc<()>);

/// Work accepted by the current view during one idle call.
#[derive(Debug, Eq, PartialEq)]
pub struct ParseIdleStep {
    /// The requested coverage in raw UTF-8 bytes.
    pub target: usize,
    /// The number of live parse rounds used.
    pub rounds: usize,
    /// Whether the state now holds a new published snapshot.
    pub published: bool,
}

/// Failure to parse or to commit a ready viewport tree.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParseViewportError<E> {
    /// The parser stopped. The last published tree remains available.
    Parse(E),
    /// A state update failed. The ready stage can be published on retry.
    Commit(EditError),
}

type Resolver = fn(ViewportBinding<'_>);
static RESOLVER: LazyLock<Facet<Resolver, Option<Resolver>>> =
    LazyLock::new(|| Facet::new(|inputs: &[&Resolver]| inputs.first().map(|input| **input)));

/// Install a viewport worker resolver. The first resolver in extension order
/// runs after accepted state transitions and before view callbacks. It can
/// read another resolved facet to select the active parser. If it does not
/// bind a worker, the view drops its current worker.
pub fn viewport_worker(resolve: fn(ViewportBinding<'_>)) -> Extension {
    RESOLVER.of(resolve)
}

/// Bind the worker for the accepted state. A resolver can bind at most once.
/// The view owns the job and tickets. Only published snapshots live in state.
pub struct ViewportBinding<'a> {
    current: Option<Box<dyn Any>>,
    next: &'a mut Option<Box<dyn Any>>,
    state: &'a mut EditorState,
    previous: Option<&'a EditorState>,
    changes: Option<&'a ChangeDesc>,
    viewport_end: Option<usize>,
}

impl ViewportBinding<'_> {
    /// Read the accepted state to select a parser configuration.
    pub fn state(&self) -> &EditorState {
        self.state
    }

    /// Use `config` for the current viewport. A new worker can seed its first
    /// snapshot without a second state update.
    pub fn bind<C: ViewportConfig>(self, config: Arc<C>) {
        let current = self
            .current
            .and_then(|worker| worker.downcast::<ViewportWorker<C>>().ok())
            .filter(|worker| Arc::ptr_eq(&worker.config, &config));
        if current.is_some() && self.changes.is_none() {
            *self.next = current.map(|worker| worker as Box<dyn Any>);
            return;
        }
        let restore = current.zip(self.changes).and_then(|(worker, changes)| {
            worker.restore_through(
                self.previous,
                changes,
                self.viewport_end,
                self.state.text().len(),
            )
        });
        let incoming = published::<C>(self.state);
        let mut worker = ViewportWorker::new(
            config,
            self.state.text(),
            incoming.is_some_and(|out| out.complete()),
            restore,
        );
        if incoming.is_none()
            && let Some(initial) = worker.bootstrap()
        {
            self.state.seed_publication(C::publication(initial));
        }
        *self.next = Some(Box::new(worker));
    }
}

#[derive(Default)]
pub(super) struct ConfiguredViewport {
    worker: Option<Box<dyn Any>>,
    pub(super) has_geometry: bool,
}

impl ConfiguredViewport {
    pub(super) fn sync(
        &mut self,
        state: &mut EditorState,
        previous: Option<&EditorState>,
        changes: Option<&ChangeDesc>,
        viewport_end: usize,
    ) {
        let current = self.worker.take();
        if let Some(resolve) = *state
            .context()
            .facet(&RESOLVER)
            .expect("typed viewport resolver")
        {
            resolve(ViewportBinding {
                current,
                next: &mut self.worker,
                state,
                previous,
                changes,
                viewport_end: self.has_geometry.then_some(viewport_end),
            });
        }
    }

    fn get<C: ViewportConfig>(&self) -> Option<&ViewportWorker<C>> {
        self.worker.as_ref()?.downcast_ref()
    }

    fn get_mut<C: ViewportConfig>(&mut self) -> Option<&mut ViewportWorker<C>> {
        self.worker.as_mut()?.downcast_mut()
    }
}

fn published<C: ViewportConfig>(state: &EditorState) -> Option<&Arc<Output<C>>> {
    state
        .publication::<C::Publication>()
        .map(C::publication_output)
}

/// The view-local job and ready stage for one parser configuration.
pub struct ViewportWorker<C: ViewportConfig> {
    config: Arc<C>,
    generation: ParseIdleWork,
    len: usize,
    job: Option<C::Job>,
    restore: Option<usize>,
    staged: Option<Arc<Output<C>>>,
    retry: bool,
    error: Option<JobError<C>>,
}

impl<C: ViewportConfig> ViewportWorker<C> {
    fn new(config: Arc<C>, text: &Text, complete: bool, restore: Option<usize>) -> Self {
        let job = (!complete).then(|| config.viewport_job(text.clone()));
        Self {
            config,
            generation: ParseIdleWork(Arc::new(())),
            len: text.len(),
            job,
            restore,
            staged: None,
            retry: false,
            error: None,
        }
    }

    /// The configuration bound to this worker.
    pub fn config(&self) -> &C {
        &self.config
    }

    /// The parse error that stopped this worker's job, if any.
    pub fn error(&self) -> Option<JobError<C>> {
        self.error
    }

    /// The parser's current work frontier, which may extend past ready output.
    pub fn in_flight_progress(&self) -> Option<usize> {
        self.job.as_ref().and_then(ViewportJob::in_flight_progress)
    }

    fn restore_through(
        &self,
        previous: Option<&EditorState>,
        changes: &ChangeDesc,
        viewport_end: Option<usize>,
        len: usize,
    ) -> Option<usize> {
        let mapped = |at, assoc| changes.map_pos(at, assoc, MapMode::Simple);
        let output = previous
            .and_then(published::<C>)
            .into_iter()
            .chain(self.staged.as_ref())
            .max_by_key(|output| (output.parsed_to(), output.complete()));
        if output.is_some_and(|out| out.complete()) {
            return Some(len);
        }
        let through = output
            .map(|out| out.parsed_to())
            .max(self.in_flight_progress())
            .and_then(|at| mapped(at, Assoc::Before));
        let visible = viewport_end.and_then(|at| mapped(at, Assoc::After));
        through.into_iter().chain(visible).max()
    }

    fn bootstrap(&mut self) -> Option<Arc<Output<C>>> {
        let start = self
            .job
            .as_ref()?
            .cutoff_after(0, START)
            .unwrap_or(self.len);
        let first = self.restore.map_or(start, |through| through.min(start));
        let rounds = self.advance(first, START_ROUNDS).ok()?;
        let mut output = self.ready(first).cloned();
        if let Some(through) = self.restore.filter(|through| *through > first)
            && self.advance(through, START_ROUNDS - rounds).is_ok()
            && let Some(stage) = self.ready(through)
        {
            output = Some(stage.clone());
        }
        if let Some(output) = &output {
            self.did_publish(output);
        }
        output
    }

    /// Read staged output if it covers `upto`. This does not run the job.
    pub fn ready(&self, upto: usize) -> Option<&Arc<Output<C>>> {
        self.staged
            .as_ref()
            .filter(|out| out.covers(upto, self.len))
    }

    fn advance(&mut self, upto: usize, rounds: usize) -> Result<usize, JobError<C>> {
        if self.ready(upto).is_some() {
            return Ok(0);
        }
        let Some(job) = &mut self.job else {
            return self.error.map_or(Ok(0), Err);
        };
        match job.advance(upto, rounds) {
            Ok((rounds, output)) => {
                if let Some(output) = output {
                    if output.complete() {
                        self.job = None;
                    }
                    self.staged = Some(Arc::new(output));
                }
                Ok(rounds)
            }
            Err(error) => {
                self.error = Some(error);
                self.job = None;
                Err(error)
            }
        }
    }

    fn ensure(
        &mut self,
        upto: usize,
        rounds: usize,
        state: &EditorState,
    ) -> Result<Option<Arc<Output<C>>>, JobError<C>> {
        if !state.text().is_char_boundary(upto) {
            return Ok(None);
        }
        let published =
            published::<C>(state).filter(|output| output.covers(upto, state.text().len()));
        if published.is_none() {
            self.advance(upto, rounds)?;
        }
        Ok(self
            .ready(upto)
            .filter(|stage| published.is_none_or(|out| stage.extends(out)))
            .or(published)
            .cloned())
    }

    fn publish(
        &mut self,
        output: Arc<Output<C>>,
        state: &mut EditorState,
    ) -> Result<Option<(EditorState, ChangeDesc)>, EditError> {
        if !self
            .staged
            .as_ref()
            .is_some_and(|stage| Arc::ptr_eq(stage, &output))
            || published::<C>(state).is_some_and(|old| !output.extends(old))
        {
            return Ok(None);
        }
        let previous = state.clone();
        let changes = state
            .publish(C::publication(output.clone()))
            .inspect_err(|_| {
                self.retry = true;
            })?;
        self.did_publish(&output);
        Ok(Some((previous, changes)))
    }

    fn did_publish(&mut self, output: &Output<C>) {
        self.staged = None;
        self.retry = false;
        if self
            .restore
            .is_some_and(|through| output.covers(through, self.len))
        {
            self.restore = None;
        }
    }

    fn idle_work(&self, state: &EditorState, viewport_end: usize) -> Option<ParseIdleWork> {
        self.idle_target(viewport_end, published::<C>(state).map(Arc::as_ref))?;
        Some(self.generation.clone())
    }

    fn idle_stage(
        &mut self,
        work: &ParseIdleWork,
        rounds: usize,
        state: &EditorState,
        viewport_end: usize,
    ) -> Result<Option<IdleStage<C>>, JobError<C>> {
        if !Arc::ptr_eq(&self.generation.0, &work.0) {
            return Ok(None);
        }
        let Some(target) = self.idle_target(viewport_end, published::<C>(state).map(Arc::as_ref))
        else {
            return Ok(None);
        };
        let rounds = self.advance(target, rounds)?;
        Ok(Some((
            ParseIdleStep {
                target,
                rounds,
                published: false,
            },
            self.ready(target).cloned(),
        )))
    }

    fn idle_target(&self, viewport_end: usize, published: Option<&Output<C>>) -> Option<usize> {
        if self.error.is_some() {
            return None;
        }
        if self.retry {
            return self.staged.as_ref().map(|out| out.parsed_to());
        }
        if let Some(restore) = self.restore {
            return Some(restore.max(viewport_end));
        }
        let covers = |at| published.is_some_and(|out| out.covers(at, self.len));
        let target = match &self.job {
            Some(job)
                if !covers(viewport_end)
                    && self.ready(viewport_end).is_none()
                    && job.cutoff_after(viewport_end, NEAR_END).is_some() =>
            {
                viewport_end
            }
            Some(job) => job.cutoff_after(viewport_end, AHEAD).unwrap_or(self.len),
            None => self.len,
        };
        (!covers(target)
            || self
                .ready(target)
                .is_some_and(|stage| published.is_none_or(|out| stage.extends(out))))
        .then_some(target)
    }
}

impl<M: Clone> EditorView<M> {
    /// Read the active viewport worker if it has the requested configuration type.
    pub fn viewport_worker<C: ViewportConfig>(&self) -> Option<&ViewportWorker<C>> {
        self.viewport_worker.get()
    }

    /// Get ready output or stage it without publishing. Return `None` if the
    /// requested parser is not active or the quota did not give enough coverage.
    pub fn ensure_viewport<C: ViewportConfig>(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<Option<Arc<Output<C>>>, JobError<C>> {
        let Some(worker) = self.viewport_worker.get_mut::<C>() else {
            return Ok(None);
        };
        worker.ensure(upto, rounds, self.history.state())
    }

    /// Publish newer output from the current worker's ready stage. On success,
    /// notify plugins and listeners without adding a history entry.
    pub fn publish_viewport<C: ViewportConfig>(
        &mut self,
        output: Arc<Output<C>>,
    ) -> Result<bool, EditError> {
        let Some(worker) = self.viewport_worker.get_mut::<C>() else {
            return Ok(false);
        };
        let Some((previous, changes)) = worker.publish(output, self.history.state_mut())? else {
            return Ok(false);
        };
        self.notify(
            &previous,
            &changes,
            &self.viewport.clone(),
            false,
            false,
            &[],
        );
        Ok(true)
    }

    /// Ensure coverage, then publish it if the worker staged newer output.
    /// Return whether the requested coverage is now published.
    pub fn force_viewport<C: ViewportConfig>(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<bool, ParseViewportError<JobError<C>>> {
        let Some(output) = self
            .ensure_viewport::<C>(upto, rounds)
            .map_err(ParseViewportError::Parse)?
        else {
            return Ok(false);
        };
        self.publish_viewport::<C>(output)
            .map_err(ParseViewportError::Commit)?;
        Ok(true)
    }

    /// Get an idle ticket for the requested worker after the host reports geometry.
    pub fn viewport_idle_work<C: ViewportConfig>(&self) -> Option<ParseIdleWork> {
        if !self.viewport_worker.has_geometry {
            return None;
        }
        self.viewport_worker::<C>()?
            .idle_work(self.state(), self.viewport.interval().end)
    }

    /// Give the current worker a quota of idle rounds, then publish any ready
    /// output. Return `None` for a stale ticket or when no work remains.
    pub fn run_viewport_idle<C: ViewportConfig>(
        &mut self,
        work: &ParseIdleWork,
        rounds: usize,
    ) -> Result<Option<ParseIdleStep>, ParseViewportError<JobError<C>>> {
        if !self.viewport_worker.has_geometry {
            return Ok(None);
        }
        let Some(worker) = self.viewport_worker.get_mut::<C>() else {
            return Ok(None);
        };
        let Some((mut step, output)) = worker
            .idle_stage(
                work,
                rounds,
                self.history.state(),
                self.viewport.interval().end,
            )
            .map_err(ParseViewportError::Parse)?
        else {
            return Ok(None);
        };
        if let Some(output) = output {
            step.published = self
                .publish_viewport::<C>(output)
                .map_err(ParseViewportError::Commit)?;
        }
        Ok(Some(step))
    }
}

#[cfg(test)]
mod tests {
    use crate::__bundled::codemirror_view::StateContext;

    use super::*;

    struct Parser;

    #[derive(Debug)]
    struct Prefix(usize);

    #[derive(Debug)]
    struct Publication(Arc<Prefix>);

    impl StatePublication for Publication {
        fn retain(&self, _: &StateContext<'_>, _: &StateContext<'_>) -> bool {
            true
        }
    }

    impl ViewportOutput for Prefix {
        fn parsed_to(&self) -> usize {
            self.0
        }

        fn complete(&self) -> bool {
            false
        }
    }

    impl ViewportConfig for Parser {
        type Job = Self;
        type Publication = Publication;

        fn viewport_job(&self, _: Text) -> Self::Job {
            Self
        }

        fn publication_output(publication: &Publication) -> &Arc<Prefix> {
            &publication.0
        }

        fn publication(output: Arc<Prefix>) -> Publication {
            Publication(output)
        }
    }

    impl ViewportJob for Parser {
        type Output = Prefix;
        type Error = ();

        fn cutoff_after(&self, start: usize, units: usize) -> Option<usize> {
            start.checked_add(units)
        }

        fn advance(
            &mut self,
            upto: usize,
            rounds: usize,
        ) -> Result<(usize, Option<Self::Output>), Self::Error> {
            Ok((rounds, Some(Prefix(upto))))
        }
    }

    #[test]
    fn ready_stage_cannot_replace_a_longer_publication() {
        let mut state = EditorState::new("abcdef");
        let published = Arc::new(Prefix(4));
        state.seed_publication(Publication(Arc::clone(&published)));
        let mut worker = ViewportWorker::new(Arc::new(Parser), state.text(), false, None);
        worker.advance(3, 1).unwrap();
        let shorter = worker.ready(3).unwrap().clone();
        assert!(worker.publish(shorter, &mut state).unwrap().is_none());
        assert!(Arc::ptr_eq(
            &published,
            &state.publication::<Publication>().unwrap().0
        ));
    }
}
