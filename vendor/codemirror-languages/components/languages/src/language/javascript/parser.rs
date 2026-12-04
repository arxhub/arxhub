use std::sync::LazyLock;

use crate::__bundled::codemirror_syntax::javascript;

use super::{
    super::lezer::{ParseError, Parser, SyntaxTree},
    JavascriptNodeKind, JavascriptOptions, Node,
};

static PARSERS: [LazyLock<Parser>; 4] = [
    LazyLock::new(|| parser(false, false, false)),
    LazyLock::new(|| parser(false, true, false)),
    LazyLock::new(|| parser(true, false, false)),
    LazyLock::new(|| parser(true, true, false)),
];
static EXPRESSIONS: [LazyLock<Parser>; 4] = [
    LazyLock::new(|| parser(false, false, true)),
    LazyLock::new(|| parser(false, true, true)),
    LazyLock::new(|| parser(true, false, true)),
    LazyLock::new(|| parser(true, true, true)),
];

pub(super) fn name(term: u16) -> &'static str {
    javascript::node_name(term).expect("visible JavaScript node term")
}

fn parser(typescript: bool, jsx: bool, expression: bool) -> Parser {
    Parser::from_raw(javascript::parser(typescript, jsx, expression))
}

pub(super) fn configured(options: JavascriptOptions, expression: bool) -> &'static Parser {
    let variants = if expression { &EXPRESSIONS } else { &PARSERS };
    &variants[usize::from(options.typescript) * 2 + usize::from(options.jsx)]
}

pub(super) fn parse_fresh(parser: &Parser, source: &str) -> Result<SyntaxTree, ParseError> {
    parser
        .parse(source)
        .or_else(|error| try_glr(parser, source, error))
}

pub(super) fn try_glr(
    parser: &Parser,
    source: &str,
    error: ParseError,
) -> Result<SyntaxTree, ParseError> {
    match error {
        ParseError::Ambiguous { .. } => parser.parse_glr(source),
        _ => Err(error),
    }
}

pub(super) fn collect(tree: &SyntaxTree, end: usize) -> Vec<Node> {
    let truncated = end < tree.root().range().end;
    let mut pending = vec![(Some(tree.root()), None::<usize>)];
    let mut nodes: Vec<Node> = Vec::new();
    while let Some((syntax, parent)) = pending.pop() {
        let id = nodes.len();
        if let Some(parent) = parent {
            nodes[parent].children.push(id);
        }
        let Some(syntax) = syntax else {
            nodes.push(Node {
                kind: JavascriptNodeKind("⚠"),
                term: Some(0),
                range: end..end,
                parent,
                children: Vec::new(),
            });
            continue;
        };
        let term = syntax.term();
        let original = syntax.range();
        let range = original.start..original.end.min(end);
        nodes.push(Node {
            kind: JavascriptNodeKind(name(term)),
            term: Some(term),
            range,
            parent,
            children: Vec::new(),
        });
        if original.end > end
            && syntax
                .children()
                .next_back()
                .is_none_or(|child| child.range().start >= end || child.range().end <= end)
        {
            pending.push((None, Some(id)));
        }
        pending.extend(
            syntax
                .children()
                .rev()
                .filter(|child| !truncated || child.range().start < end)
                .map(|child| (Some(child), Some(id))),
        );
    }
    nodes
}
