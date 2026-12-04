use std::ops::Range;

use crate::__bundled::codemirror_syntax as runtime;

use crate::__bundled::codemirror_language::{HighlightContext, LanguageId};

use super::{NodeProp, NodeType, NodeTypes};
use runtime::ReuseStats;

#[derive(Debug)]
struct Config {
    language: LanguageId,
    rows: NodeTypes,
}

/// An owned syntax tree. It does not borrow the parser or the input text.
#[derive(Debug)]
pub struct SyntaxTree {
    raw: runtime::SyntaxTree,
    config: Option<Config>,
}

impl SyntaxTree {
    pub fn from_raw(raw: runtime::SyntaxTree) -> Self {
        Self { raw, config: None }
    }

    pub fn raw(&self) -> &runtime::SyntaxTree {
        &self.raw
    }

    pub fn with_node_types(mut self, language: impl Into<LanguageId>, rows: NodeTypes) -> Self {
        self.config = Some(Config {
            language: language.into(),
            rows,
        });
        self
    }

    pub fn configured_node_types(&self) -> Option<&NodeTypes> {
        Some(&self.config.as_ref()?.rows)
    }

    /// Return the exact root scope of a configured tree.
    pub fn highlight_context(&self) -> Option<HighlightContext> {
        let row = self.root().node_type()?;
        row.is_top().then(|| {
            HighlightContext::new(self.config.as_ref().expect("configured rows").language)
                .with_root(row.id(), row.data_facet().map(crate::__bundled::codemirror_language::LanguageFacet::id))
        })
    }

    pub fn has_incremental_state(&self) -> bool {
        self.raw.has_incremental_state()
    }

    /// Report prefix checkpoint reuse in the published tree. If strict
    /// parsing failed and recovery built this tree, both values are zero.
    pub fn reuse_stats(&self) -> ReuseStats {
        self.raw.reuse_stats()
    }

    /// Count the token/action decisions reused from a shifted suffix, not
    /// including shared syntax nodes or skipped LR transitions.
    pub fn reused_suffix_actions(&self) -> usize {
        self.raw.reused_suffix_actions()
    }

    pub fn project_glr_ranges(&mut self, original_byte: impl Fn(usize) -> usize) -> usize {
        self.raw.project_glr_ranges(original_byte)
    }

    pub fn move_preceding_children(
        &mut self,
        mut destination: impl for<'a> FnMut(SyntaxNode<'a>, SyntaxNode<'a>) -> Option<SyntaxNode<'a>>,
    ) {
        // YAML adjusts the raw tree before installing any editor services.
        assert!(self.config.is_none());
        self.raw.move_preceding_children(|previous, next| {
            let wrap = |raw| SyntaxNode { raw, config: &None };
            destination(wrap(previous), wrap(next)).map(|node| node.raw)
        });
    }

    /// The root covers the entire input, including skipped text.
    pub fn root(&self) -> SyntaxNode<'_> {
        SyntaxNode {
            raw: self.raw.root(),
            config: &self.config,
        }
    }
}

/// A node in a [`SyntaxTree`].
#[derive(Clone, Copy, Debug)]
pub struct SyntaxNode<'a> {
    raw: runtime::SyntaxNode<'a>,
    config: &'a Option<Config>,
}

impl<'a> SyntaxNode<'a> {
    /// The grammar-local node ID.
    pub fn term(self) -> u16 {
        self.raw.term()
    }

    /// The grammar name for this node.
    pub fn name(self) -> &'a str {
        self.raw.name()
    }

    /// Return the configured grammar row. A bare LR parse has no rows.
    pub fn node_type(self) -> Option<&'a NodeType> {
        self.config.as_ref()?.rows.get(self.term())
    }

    /// Read a node-type property by key identity.
    pub fn prop<T: 'static>(self, key: &NodeProp<T>) -> Option<&'a T> {
        self.node_type()?.prop(key)
    }

    /// Whether this node has the reserved Lezer error term (0).
    pub fn is_error(self) -> bool {
        self.raw.is_error()
    }

    /// A UTF-8 byte range in the original input.
    pub fn range(self) -> Range<usize> {
        self.raw.range()
    }

    /// The direct children in source order, including named skipped nodes.
    pub fn children(self) -> impl DoubleEndedIterator<Item = Self> + ExactSizeIterator + 'a {
        self.raw.children().map(move |raw| Self { raw, ..self })
    }

    /// The language identity configured for this tree.
    pub fn language_id(self) -> Option<LanguageId> {
        Some(self.config.as_ref()?.language)
    }
}
