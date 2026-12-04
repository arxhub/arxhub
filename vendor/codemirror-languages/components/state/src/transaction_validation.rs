//! Validation carried by transaction metadata, independent of the editor configuration.

use crate::__bundled::codemirror_state::{
    ConfigurationError, FacetReader, StateContext, Transaction, extension::Reconfiguration,
};

/// The flattened configuration proposed by a transaction, before it runs any
/// field or facet callbacks.
#[derive(Clone, Copy)]
pub struct TransactionConfiguration<'a>(&'a Reconfiguration);

impl TransactionConfiguration<'_> {
    /// Check whether the proposed configuration includes an input for this facet.
    pub fn has_facet<O>(&self, facet: &FacetReader<O>) -> bool {
        self.0.has_facet(facet)
    }
}

/// The point at which a transaction metadata validator runs.
///
/// Validation runs after filters and extenders. In each phase, effects run
/// before annotations, in their stored order. The first error rejects the
/// transaction. The validators run even if their extension is not installed.
#[derive(Clone, Copy)]
pub enum TransactionValidation<'a> {
    /// Check the transaction before prospective configuration is prepared and
    /// same-text replacements are removed.
    Before,
    /// Check the prospective configuration before resolving it. `None` means
    /// there is no reconfiguration in the transaction.
    Configuration(Option<TransactionConfiguration<'a>>),
    /// Check the resolved result before post-resolution hooks and state changes.
    After(StateContext<'a>),
}

pub(crate) fn has_validation(transaction: &Transaction) -> bool {
    transaction
        .effects()
        .iter()
        .any(|effect| effect.has_validation())
        || transaction
            .annotations
            .iter()
            .any(|annotation| annotation.has_validation())
}

pub(crate) fn validate_before(
    start: StateContext<'_>,
    transaction: &Transaction,
) -> Result<(), ConfigurationError> {
    validate(start, transaction, TransactionValidation::Before)
}

pub(crate) fn validate_configuration(
    start: StateContext<'_>,
    transaction: &Transaction,
    configuration: Option<&Reconfiguration>,
) -> Result<(), ConfigurationError> {
    validate(
        start,
        transaction,
        TransactionValidation::Configuration(configuration.map(TransactionConfiguration)),
    )
}

pub(crate) fn validate_after(
    start: StateContext<'_>,
    result: StateContext<'_>,
    transaction: &Transaction,
) -> Result<(), ConfigurationError> {
    validate(start, transaction, TransactionValidation::After(result))
}

fn validate(
    start: StateContext<'_>,
    transaction: &Transaction,
    phase: TransactionValidation<'_>,
) -> Result<(), ConfigurationError> {
    for effect in transaction.effects() {
        effect.validate(transaction, start, phase)?;
    }
    for annotation in &transaction.annotations {
        annotation.validate(transaction, start, phase)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::__bundled::codemirror_state::{
        AnnotationType, Change, ChangeSet, EditError, EditorState, StateEffectType, post_resolve,
    };

    #[test]
    fn metadata_validates_in_order_before_result_hooks() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let hook = {
            let events = events.clone();
            post_resolve(move |start, result| {
                assert_eq!(start.text().as_str(), "a");
                assert_eq!(result.text().as_str(), "ab");
                events.lock().unwrap().push((3, 0));
                Ok(())
            })
        };
        let validate = {
            let events = events.clone();
            move |value: &u8,
                  _: &Transaction,
                  start: StateContext<'_>,
                  phase: TransactionValidation<'_>| {
                assert_eq!(start.text().as_str(), "a");
                let phase = match phase {
                    TransactionValidation::Before => 0,
                    TransactionValidation::Configuration(config) => {
                        assert!(config.is_some());
                        1
                    }
                    TransactionValidation::After(result) => {
                        assert_eq!(result.text().as_str(), "ab");
                        2
                    }
                };
                events.lock().unwrap().push((phase, *value));
                Ok(())
            }
        };
        let effect = StateEffectType::with_validation(validate.clone());
        let annotation = AnnotationType::with_validation(validate);
        let mut state = EditorState::new("a");
        let changes = ChangeSet::single(Change::new(1..1, "b")).unwrap();
        state
            .update(
                Transaction::new(changes)
                    .with_annotation(annotation.of(3))
                    .with_effects([effect.of(1), hook.append(), effect.of(2)])
                    .with_annotation(annotation.of(4)),
            )
            .unwrap();
        let mut expected = (0..3)
            .flat_map(|phase| (1..=4).map(move |item| (phase, item)))
            .collect::<Vec<_>>();
        expected.push((3, 0));
        assert_eq!(*events.lock().unwrap(), expected);
    }

    #[test]
    fn post_validation_can_reject_without_any_extensions() {
        let effect = StateEffectType::with_validation(|_: &(), _, _, phase| {
            if matches!(phase, TransactionValidation::After(_)) {
                Err(ConfigurationError::InvalidFieldData)
            } else {
                Ok(())
            }
        });
        let mut state = EditorState::new("a");
        let changes = ChangeSet::single(Change::new(1..1, "b")).unwrap();
        assert_eq!(
            state.update(Transaction::new(changes).with_effects([effect.of(())])),
            Err(EditError::Configuration(
                ConfigurationError::InvalidFieldData
            ))
        );
        assert_eq!(state.text().as_str(), "a");
    }
}
