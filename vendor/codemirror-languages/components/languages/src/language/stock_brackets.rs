use crate::__bundled::codemirror_languages::{
    Assoc, EditorState, Extension,
    language::{
        brackets::{
            BracketDirection, BracketMatch, BracketMatchContext, BracketMatchDecision,
            BracketMates, bracket_match_provider, bracket_pairs, directional_bracket_near,
            named_delimiter,
        },
        lezer::{CLOSED_BY, NodeType, OPENED_BY, match_lr_marked},
        line_projection::splits_crlf,
        markdown::markdown_snapshot,
    },
    language_data::{NativeSyntax, SupportedDocument, attached_language_snapshot},
};

pub(crate) fn tracked_bracket_provider() -> Extension {
    bracket_match_provider(|state, context, head| {
        let Some(document) = attached_language_snapshot(state) else {
            return BracketMatchDecision::Defer;
        };
        let config = context.config();
        let found = match document.syntax() {
            NativeSyntax::Cpp(doc) => doc.bracket_near_with_config(head, config),
            NativeSyntax::Go(doc) => doc.bracket_near_with_config(head, config),
            NativeSyntax::Java(doc) => doc.bracket_near_with_config(head, config),
            NativeSyntax::Json(doc) => doc.bracket_near_with_config(head, config),
            NativeSyntax::LezerGrammar(doc) => doc.bracket_near_with_config(head, config),
            NativeSyntax::Rust(doc) => doc.bracket_near_with_config(head, config),
            NativeSyntax::Wast(doc) => doc.bracket_near_with_config(head, config),
            _ => return BracketMatchDecision::Defer,
        };
        BracketMatchDecision::Handled(found)
    })
}

pub(crate) fn markdown_bracket_provider() -> Extension {
    bracket_match_provider(|state, context, head| {
        // A synchronous native snapshot takes precedence over installed Markdown.
        if attached_language_snapshot(state).is_some() {
            return BracketMatchDecision::Defer;
        }
        let Some(markdown) = markdown_snapshot(state).filter(|doc| doc.has_markdown_lr_mounts())
        else {
            return BracketMatchDecision::Defer;
        };
        BracketMatchDecision::Handled(markdown_near(state, &markdown, context, head))
    })
}

fn markdown_near(
    state: &EditorState,
    markdown: &SupportedDocument,
    context: &BracketMatchContext<'_>,
    head: usize,
) -> Option<BracketMatch> {
    let source = state.text().as_str();
    let config = context.config();
    let pairs = bracket_pairs(config);
    directional_bracket_near(source, head, config.after_cursor, |pos, dir| {
        let side = if dir == BracketDirection::Forward {
            Assoc::After
        } else {
            Assoc::Before
        };
        let node = markdown.markdown_lr_bracket_node(pos, side);
        if let Some(node) = node
            && let Some(hit) = match_lr_marked(state.text(), node, pos, dir, pairs)
        {
            return Some(hit);
        }
        context
            .scan(pos, dir, |at| {
                if splits_crlf(source, at) {
                    return false;
                }
                match (node, markdown.markdown_lr_bracket_node(at, Assoc::After)) {
                    (Some(start), Some(next)) => start.same_mounted_bracket_type(next),
                    (None, None) => true,
                    _ => false,
                }
            })
            .filter(|hit| {
                !splits_crlf(source, hit.start.start) && !splits_crlf(source, hit.start.end)
            })
    })
}

pub(crate) fn node_delimiter<'a>(
    row: &'a NodeType,
    direction: BracketDirection,
    pairs: &'a str,
) -> Option<BracketMates<'a>> {
    let key = if direction == BracketDirection::Forward {
        &CLOSED_BY
    } else {
        &OPENED_BY
    };
    if let Some(names) = row.prop(key) {
        return Some(BracketMates::Configured(names));
    }
    named_delimiter(row.name(), direction, pairs).map(Into::into)
}
