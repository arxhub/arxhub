use super::{MarkdownDialect, MarkdownNode, MarkdownNodeKind};
use arx_lezer::markdown;

pub(super) fn parse(source: &str, _: MarkdownDialect) -> MarkdownNode {
    fn convert(node: &markdown::MarkdownNode) -> Option<MarkdownNode> {
        Some(MarkdownNode::new(
            MarkdownNodeKind::from_arx(node.kind().name())?,
            node.range(),
            node.children().filter_map(convert).collect(),
        ))
    }
    convert(&markdown::parse(source)).expect("Document is a shared Markdown node")
}
