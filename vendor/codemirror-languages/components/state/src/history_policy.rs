use std::sync::{Arc, LazyLock};

use crate::__bundled::codemirror_state::{EditorState, Extension, Facet, Transaction};

const DEFAULT_DEPTH: usize = 100;
const DEFAULT_DELAY: u64 = 500;

type Join = Arc<dyn Fn(&Transaction, bool) -> bool + Send + Sync>;

#[derive(Default)]
struct Input {
    min_depth: Option<usize>,
    new_group_delay: Option<u64>,
    join_to_event: Option<Join>,
}

type HistoryConfig = Facet<Input, Option<HistoryPolicy>>;
static CONFIG: LazyLock<HistoryConfig> = LazyLock::new(|| {
    Facet::new(|inputs: &[&Input]| {
        (!inputs.is_empty()).then(|| HistoryPolicy {
            min_depth: inputs
                .iter()
                .filter_map(|input| input.min_depth)
                .max()
                .unwrap_or(DEFAULT_DEPTH),
            new_group_delay: inputs
                .iter()
                .filter_map(|input| input.new_group_delay)
                .min()
                .unwrap_or(DEFAULT_DELAY),
            join_to_event: inputs
                .iter()
                .filter_map(|input| input.join_to_event.clone())
                .collect(),
        })
    })
});

#[doc(hidden)]
pub struct HistoryPolicy {
    pub min_depth: usize,
    pub new_group_delay: u64,
    join_to_event: Vec<Join>,
}

impl HistoryPolicy {
    pub const DEFAULT_DELAY: u64 = DEFAULT_DELAY;
    pub fn needs_transaction(&self) -> bool {
        !self.join_to_event.is_empty()
    }

    pub fn joins(&self, transaction: Option<&Transaction>, adjacent: bool) -> bool {
        if self.needs_transaction() {
            let transaction = transaction.expect("configured transaction");
            self.join_to_event
                .iter()
                .any(|join| join(transaction, adjacent))
        } else {
            adjacent
        }
    }
}

impl EditorState {
    /// Enable the CodeMirror history policy for a history or view
    /// that uses this state's extensions. The minimum
    /// branch depth defaults to 100. The exclusive grouping delay defaults to
    /// 500 milliseconds. Use [`Transaction::with_time`] to supply timestamps.
    /// If there are multiple inputs, use the largest explicit depth and
    /// shortest explicit delay. The policy retains up to 20 extra branch
    /// entries before it prunes. It does not record edits on a standalone
    /// `EditorState`.
    pub fn history_config(min_depth: Option<usize>, new_group_delay: Option<u64>) -> Extension {
        CONFIG.of(Input {
            min_depth,
            new_group_delay,
            ..Input::default()
        })
    }

    /// Enable the CodeMirror history policy with a custom edit join predicate.
    /// The inputs are the accepted transaction and whether its changes touch
    /// the previous edit. The predicates replace the default adjacency check
    /// and run in extension precedence order until one returns `true`.
    /// Time and user event checks still apply. Composition updates can join
    /// even when the predicates do not permit it.
    pub fn history_join_to_event(
        join: impl Fn(&Transaction, bool) -> bool + Send + Sync + 'static,
    ) -> Extension {
        CONFIG.of(Input {
            join_to_event: Some(Arc::new(join)),
            ..Input::default()
        })
    }

    #[doc(hidden)]
    pub fn configured_history(&self) -> Arc<Option<HistoryPolicy>> {
        self.context().facet(&CONFIG).expect("typed history policy")
    }
}
