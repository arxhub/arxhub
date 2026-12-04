//! Language adapters for caller-driven viewport parsing.
//!
//! Import [`LrViewportExt`] or [`WastViewportExt`] to use these methods on
//! [`crate::view::EditorView`]. The view owns each parse job. Published
//! snapshots belong to the editor state and can outlive the job or the view.

use crate::__bundled::codemirror_languages::view::ViewportBinding;

use super::{active_lr_viewport, active_wast_viewport};

mod lr;
mod wast;

pub use lr::{
    JsonIdleStep, JsonIdleWork, JsonViewportError, LezerIdleStep, LezerIdleWork,
    LezerViewportError, LrViewportExt,
};
pub use wast::{WastIdleStep, WastIdleWork, WastViewportError, WastViewportExt};

pub(super) fn sync_binding(binding: ViewportBinding<'_>) {
    let state = binding.state().context();
    if let Some(config) = active_wast_viewport(&state) {
        binding.bind(config);
    } else if let Some(config) = active_lr_viewport(&state) {
        binding.bind(config);
    }
}

#[cfg(test)]
mod tests {
    use crate::__bundled::codemirror_languages::{
        Compartment, EditorState, Extension, Transaction,
        language_data::{attached_language_snapshot, json_language, wast_language},
        view::{EditorView, Viewport},
    };

    use super::{LrViewportExt, WastViewportExt};

    #[test]
    fn the_worker_follows_the_active_attachment() {
        let slot = Compartment::new();
        let json = json_language();
        let state = EditorState::with_extensions(
            format!("[\n{}0\n]", "0,\n".repeat(2_000)),
            Extension::group([
                slot.of(json.viewport_extension().unwrap()),
                wast_language().viewport_extension().unwrap(),
            ]),
        )
        .unwrap();
        let mut view = EditorView::<()>::new(state);
        let viewport = Viewport::around(view.state().text(), std::iter::once(0..1)).unwrap();
        view.set_viewport_geometry(viewport).unwrap();
        let ticket = view.json_idle_work().unwrap();
        assert!(view.json_syntax_tree(0).is_some());
        assert!(view.wast_syntax_tree(0).is_none());

        view.update(
            Transaction::default().with_effects([slot.reconfigure(json.extension())]),
            (),
            |_| (None, ()),
        )
        .unwrap();
        assert!(attached_language_snapshot(view.state()).is_some());
        assert!(view.json_syntax_tree(0).is_none());
        assert!(view.wast_idle_work().is_none());

        view.update(
            Transaction::default().with_effects([slot.reconfigure(Extension::default())]),
            (),
            |_| (None, ()),
        )
        .unwrap();
        assert!(attached_language_snapshot(view.state()).is_none());
        assert!(view.wast_syntax_tree(0).is_some());
        assert!(view.wast_idle_work().is_some());
        assert_eq!(view.run_wast_idle(&ticket, 1), Ok(None));
    }
}
