//! Native Markdown block and inline syntax, with ranges in original UTF-8 bytes.
use std::ops::Range;
mod block;
mod inline;
pub use block::parse;
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MarkdownDialect {
    #[default]
    CommonMark,
    Extended,
}

macro_rules! node_kinds {
    ($($node:ident),+ $(,)?) => {
        /// A named syntax node from the Lezer Markdown grammar.
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum MarkdownNodeKind { $($node),+ }

        impl MarkdownNodeKind {
            pub const fn name(self) -> &'static str {
                match self { $(Self::$node => stringify!($node)),+ }
            }
        }
    };
}

node_kinds!(
    Document,
    Paragraph,
    Blockquote,
    BulletList,
    OrderedList,
    ListItem,
    ATXHeading1,
    ATXHeading2,
    ATXHeading3,
    ATXHeading4,
    ATXHeading5,
    ATXHeading6,
    SetextHeading1,
    SetextHeading2,
    FencedCode,
    CodeBlock,
    HorizontalRule,
    HTMLBlock,
    CommentBlock,
    ProcessingInstructionBlock,
    LinkReference,
    Escape,
    Entity,
    HardBreak,
    Emphasis,
    StrongEmphasis,
    Link,
    Image,
    InlineCode,
    HTMLTag,
    Comment,
    ProcessingInstruction,
    Autolink,
    URL,
    HeaderMark,
    QuoteMark,
    ListMark,
    LinkMark,
    EmphasisMark,
    CodeMark,
    CodeText,
    CodeInfo,
    LinkLabel,
    LinkTitle,
    Strikethrough,
    StrikethroughMark,
    Table,
    TableHeader,
    TableRow,
    TableCell,
    TableDelimiter,
    Task,
    TaskMarker,
    Subscript,
    SubscriptMark,
    Superscript,
    SuperscriptMark,
    Emoji,
    Metadata,
    Math,
    WikiLink,
    Footnote,
);

use MarkdownNodeKind::*;

impl MarkdownNodeKind {
    pub const fn heading_level(self) -> Option<u8> {
        Some(match self {
            ATXHeading1 | SetextHeading1 => 1,
            ATXHeading2 | SetextHeading2 => 2,
            ATXHeading3 => 3,
            ATXHeading4 => 4,
            ATXHeading5 => 5,
            ATXHeading6 => 6,
            _ => return None,
        })
    }
}

/// One syntax node with source-ordered children. Plain text is not a node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MarkdownNode {
    kind: MarkdownNodeKind,
    range: Range<usize>,
    children: Vec<Self>,
}

impl MarkdownNode {
    fn new(kind: MarkdownNodeKind, range: Range<usize>, children: Vec<Self>) -> Self {
        Self {
            kind,
            range,
            children,
        }
    }

    fn leaf(kind: MarkdownNodeKind, range: Range<usize>) -> Self {
        Self::new(kind, range, Vec::new())
    }

    fn shift(&mut self, offset: isize) {
        if offset == 0 {
            return;
        }
        let shift = |position: usize| {
            position
                .checked_add_signed(offset)
                .expect("shifted Markdown range")
        };
        self.range = shift(self.range.start)..shift(self.range.end);
        for child in &mut self.children {
            child.shift(offset);
        }
    }

    pub fn kind(&self) -> MarkdownNodeKind {
        self.kind
    }

    /// The node's range in original UTF-8 bytes. A list item can start before
    /// its `ListMark`, including at a tab after an opening quote marker.
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    pub fn children(&self) -> impl DoubleEndedIterator<Item = &Self> + ExactSizeIterator {
        self.children.iter()
    }
}
