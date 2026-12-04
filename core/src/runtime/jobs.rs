use crate::{PluginError, PluginResult};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Opening,
    Ready,
    Stopped,
    Failed(String),
}

struct Shared {
    state: State,
    cancelled: bool,
}

#[derive(Clone)]
pub struct Readiness(Arc<Signal>);

struct Signal {
    state: Mutex<Shared>,
    changed: Condvar,
}

impl Readiness {
    pub fn state(&self) -> State {
        self.0.state.lock().unwrap().state.clone()
    }
    pub fn wait(&self) -> State {
        let Signal {
            state: lock,
            changed,
        } = self.0.as_ref();
        changed
            .wait_while(lock.lock().unwrap(), |s| s.state == State::Opening)
            .unwrap()
            .state
            .clone()
    }
    fn set(&self, state: State) {
        self.0.state.lock().unwrap().state = state;
        self.0.changed.notify_all();
    }
}

pub struct Worker {
    status: Readiness,
}
impl Worker {
    pub fn ready(&self) {
        self.status.set(State::Ready);
    }
    pub fn cancelled(&self) -> bool {
        self.status.0.state.lock().unwrap().cancelled
    }
    pub fn wait_for_stop(&self) {
        let Signal {
            state: lock,
            changed,
        } = self.status.0.as_ref();
        drop(
            changed
                .wait_while(lock.lock().unwrap(), |s| !s.cancelled)
                .unwrap(),
        );
    }
}

#[derive(Default)]
pub(super) struct Jobs(Vec<(&'static str, Readiness, thread::JoinHandle<PluginResult>)>);
impl Jobs {
    pub(super) fn spawn(
        &mut self,
        name: &'static str,
        task: impl FnOnce(Worker) -> PluginResult + Send + 'static,
    ) -> Result<Readiness, PluginError> {
        let status = Readiness(Arc::new(Signal {
            state: Mutex::new(Shared {
                state: State::Opening,
                cancelled: false,
            }),
            changed: Condvar::new(),
        }));
        let borrowed = status.clone();
        let handle = thread::Builder::new().name(name.into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                task(Worker {
                    status: borrowed.clone(),
                })
            }))
            .unwrap_or_else(|_| Err("background operation panicked".into()));
            borrowed.set(match &result {
                Ok(()) => State::Stopped,
                Err(e) => State::Failed(e.to_string()),
            });
            result
        })?;
        self.0.push((name, status.clone(), handle));
        Ok(status)
    }

    pub(super) fn stop(&mut self) -> Vec<(&'static str, PluginError)> {
        for (_, status, _) in &self.0 {
            status.0.state.lock().unwrap().cancelled = true;
            status.0.changed.notify_all();
        }
        self.0
            .drain(..)
            .filter_map(|(name, _, handle)| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err("background operation panicked".into()))
                    .err()
                    .map(|e| (name, e))
            })
            .collect()
    }
}
impl Drop for Jobs {
    fn drop(&mut self) {
        self.stop();
    }
}
