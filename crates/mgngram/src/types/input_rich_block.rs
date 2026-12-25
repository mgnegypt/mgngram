//! Input rich block types, Kurigram's `InputRichBlock` family at
//! `778ab4d`.
//!
//! Write-side types: Kurigram's `write(client, chat_id, photos,
//! documents)` builds a raw `PageBlock`, appending resolved media to
//! the caller's `photos`/`documents` lists for the enclosing
//! `InputRichMessage`, and uploads external or local media through
//! the client first. That upload is client work for the methods
//! phase: here fields stay explicit, the whole raw constructor is
//! preserved when received, and a media block without a resolved
//! input photo/document yields `None` rather than an invented
//! upload or access hash.
//!
//! The high-level `RichText`, `RichBlockCaption`,
//! `RichBlockTableCell`, and `RichMessageButton` families have not
//! landed yet, so text, caption, cell, and button fields carry the
//! raw TL constructors explicitly until their own batches replace
//! them. Constructors Kurigram's family does not name (title,
//! cover, embed, channel, and the rest of `PageBlock`) are
//! preserved whole in [`InputRichBlock::Other`].

use crate::types::Location;
use mgngram_tl::generated::types::{
    InputDocument as RawInputDocument, InputGeoPoint as RawInputGeoPoint,
    InputPhoto as RawInputPhoto, PageBlock as RawPageBlock, PageButton as RawPageButton,
    PageCaption as RawPageCaption, PageListItem as RawPageListItem,
    PageListOrderedItem as RawPageListOrderedItem, PageTableCell as RawPageTableCell,
    PageTableRow as RawPageTableRow, RichText as RawRichText,
};

/// Kurigram's `RichText._write`: absent text writes `TextEmpty`.
#[allow(clippy::unnecessary_box_returns)] // TL fields are boxed.
fn write_text(text: Option<&RawRichText>) -> Box<RawRichText> {
    Box::new(text.cloned().unwrap_or(RawRichText::TextEmpty))
}

/// Kurigram's `_write_caption`: an absent caption writes empty text
/// and credit.
#[allow(clippy::unnecessary_box_returns)] // TL fields are boxed.
fn write_caption(caption: Option<&RawPageCaption>) -> Box<RawPageCaption> {
    Box::new(caption.cloned().unwrap_or(RawPageCaption::PageCaption {
        text: Box::new(RawRichText::TextEmpty),
        credit: Box::new(RawRichText::TextEmpty),
    }))
}

/// A caption whose text and credit are both empty parses back to
/// absent, which writes the identical constructor.
fn parse_caption(caption: &RawPageCaption) -> Option<Box<RawPageCaption>> {
    let RawPageCaption::PageCaption { text, credit } = caption;
    if matches!(**text, RawRichText::TextEmpty) && matches!(**credit, RawRichText::TextEmpty) {
        None
    } else {
        Some(Box::new(caption.clone()))
    }
}

/// Empty credit parses back to absent, as `RichText._write` writes
/// absent credit as `TextEmpty`.
fn parse_credit(credit: &RawRichText) -> Option<Box<RawRichText>> {
    if matches!(credit, RawRichText::TextEmpty) {
        None
    } else {
        Some(Box::new(credit.clone()))
    }
}

/// A false flag parses back to absent: Kurigram passes `None` for
/// these, which leaves the flag unset on the wire.
fn parse_flag(flag: bool) -> Option<bool> {
    flag.then_some(true)
}

#[allow(clippy::vec_box)] // TL vectors hold boxed blocks.
fn write_blocks(
    blocks: &[InputRichBlock],
    photos: &mut Vec<RawInputPhoto>,
    documents: &mut Vec<RawInputDocument>,
) -> Result<Option<Vec<Box<RawPageBlock>>>, String> {
    let photos_len = photos.len();
    let documents_len = documents.len();
    let mut written = Vec::with_capacity(blocks.len());
    for block in blocks {
        match block.to_raw(photos, documents) {
            Ok(Some(raw)) => written.push(Box::new(raw)),
            Ok(None) => {
                photos.truncate(photos_len);
                documents.truncate(documents_len);
                return Ok(None);
            }
            Err(error) => {
                photos.truncate(photos_len);
                documents.truncate(documents_len);
                return Err(error);
            }
        }
    }
    Ok(Some(written))
}

fn parse_blocks(blocks: &[Box<RawPageBlock>]) -> Vec<InputRichBlock> {
    blocks
        .iter()
        .map(|block| InputRichBlock::from_raw((**block).clone()))
        .collect()
}

/// An item of a list to be sent, Kurigram's
/// `InputRichBlockListItem`.
///
/// A list item serializes to `PageListItem`/`PageListOrderedItem`,
/// not `PageBlock`: only [`InputRichBlockList`] ever writes it, so
/// it has its own `to_raw_item`/`to_raw_ordered_item` instead of
/// the family `to_raw`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockListItem {
    /// The content of the item.
    pub blocks: Vec<InputRichBlock>,
    /// Whether the item has a checkbox.
    pub has_checkbox: Option<bool>,
    /// Whether the item has a checked checkbox.
    pub is_checked: Option<bool>,
    /// For ordered lists, the numeric value of the item label.
    pub value: Option<i32>,
    /// For ordered lists, the type of the item label: `"a"`, `"A"`,
    /// `"i"`, `"I"`, or `"1"`, as in Kurigram.
    pub r#type: Option<String>,
}

impl InputRichBlockListItem {
    #[must_use]
    pub fn new(blocks: Vec<InputRichBlock>) -> Self {
        Self {
            blocks,
            ..Self::default()
        }
    }

    /// Raw unordered list item, or `None` while a nested block is
    /// still unresolved.
    ///
    /// # Errors
    /// Propagates nested block errors.
    pub fn to_raw_item(
        &self,
        photos: &mut Vec<RawInputPhoto>,
        documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageListItem>, String> {
        Ok(
            write_blocks(&self.blocks, photos, documents)?.map(|blocks| {
                RawPageListItem::PageListItemBlocks {
                    checkbox: self.has_checkbox.unwrap_or(false),
                    checked: self.is_checked.unwrap_or(false),
                    blocks,
                }
            }),
        )
    }

    /// Raw ordered list item, or `None` while a nested block is
    /// still unresolved.
    ///
    /// # Errors
    /// Propagates nested block errors.
    pub fn to_raw_ordered_item(
        &self,
        photos: &mut Vec<RawInputPhoto>,
        documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageListOrderedItem>, String> {
        Ok(
            write_blocks(&self.blocks, photos, documents)?.map(|blocks| {
                RawPageListOrderedItem::PageListOrderedItemBlocks {
                    checkbox: self.has_checkbox.unwrap_or(false),
                    checked: self.is_checked.unwrap_or(false),
                    num: None,
                    blocks,
                    value: self.value,
                    r#type: self.r#type.clone(),
                }
            }),
        )
    }

    fn from_raw_item(raw: &RawPageListItem) -> Option<Self> {
        match raw {
            RawPageListItem::PageListItemBlocks {
                checkbox,
                checked,
                blocks,
            } => Some(Self {
                blocks: parse_blocks(blocks),
                has_checkbox: parse_flag(*checkbox),
                is_checked: parse_flag(*checked),
                value: None,
                r#type: None,
            }),
            // Text items are not Kurigram list items: the enclosing
            // list is preserved whole in `Other` instead.
            RawPageListItem::PageListItemText { .. } => None,
        }
    }

    fn from_raw_ordered_item(raw: &RawPageListOrderedItem) -> Option<Self> {
        match raw {
            RawPageListOrderedItem::PageListOrderedItemBlocks {
                checkbox,
                checked,
                num,
                blocks,
                value,
                r#type,
            } => {
                // Kurigram never writes `num`; an item carrying one
                // keeps the whole list in `Other` instead of
                // dropping it.
                if num.is_some() {
                    return None;
                }
                Some(Self {
                    blocks: parse_blocks(blocks),
                    has_checkbox: parse_flag(*checkbox),
                    is_checked: parse_flag(*checked),
                    value: *value,
                    r#type: r#type.clone(),
                })
            }
            RawPageListOrderedItem::PageListOrderedItemText { .. } => None,
        }
    }
}

macro_rules! text_block {
    ($name:ident, $raw:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            /// Text of the block, raw until the `RichText` family
            /// lands.
            pub text: Option<Box<RawRichText>>,
            /// Whole raw constructor as received.
            pub raw: Option<Box<RawPageBlock>>,
        }

        impl $name {
            #[must_use]
            pub fn new(text: RawRichText) -> Self {
                Self {
                    text: Some(Box::new(text)),
                    raw: None,
                }
            }

            /// Raw page block.
            ///
            /// # Errors
            /// Never fails; the signature matches the family.
            pub fn to_raw(
                &self,
                _photos: &mut Vec<RawInputPhoto>,
                _documents: &mut Vec<RawInputDocument>,
            ) -> Result<Option<RawPageBlock>, String> {
                if let Some(raw) = &self.raw {
                    return Ok(Some((**raw).clone()));
                }
                Ok(Some(RawPageBlock::$raw {
                    text: write_text(self.text.as_deref()),
                }))
            }
        }
    };
}

text_block!(
    InputRichBlockParagraph,
    PageBlockParagraph,
    "A text paragraph, Kurigram's `InputRichBlockParagraph`."
);
text_block!(
    InputRichBlockFooter,
    PageBlockFooter,
    "A footer, Kurigram's `InputRichBlockFooter`."
);
text_block!(
    InputRichBlockThinking,
    PageBlockThinking,
    "A thinking block, Kurigram's `InputRichBlockThinking`."
);

/// A section heading, Kurigram's `InputRichBlockSectionHeading`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockSectionHeading {
    /// Text of the block, raw until the `RichText` family lands.
    pub text: Option<Box<RawRichText>>,
    /// Relative size of the text font, 1-6, as in Kurigram.
    pub size: i32,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockSectionHeading {
    #[must_use]
    pub fn new(text: RawRichText, size: i32) -> Self {
        Self {
            text: Some(Box::new(text)),
            size,
            raw: None,
        }
    }

    /// Raw page block.
    ///
    /// # Errors
    /// A size outside 1-6, with Kurigram's `ValueError` message.
    pub fn to_raw(
        &self,
        _photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        let text = write_text(self.text.as_deref());
        Ok(Some(match self.size {
            1 => RawPageBlock::PageBlockHeading1 { text },
            2 => RawPageBlock::PageBlockHeading2 { text },
            3 => RawPageBlock::PageBlockHeading3 { text },
            4 => RawPageBlock::PageBlockHeading4 { text },
            5 => RawPageBlock::PageBlockHeading5 { text },
            6 => RawPageBlock::PageBlockHeading6 { text },
            size => return Err(format!("Invalid section heading size: {size}")),
        }))
    }
}

/// A preformatted text block, Kurigram's
/// `InputRichBlockPreformatted`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockPreformatted {
    /// Text of the block, raw until the `RichText` family lands.
    pub text: Option<Box<RawRichText>>,
    /// The programming language of the text.
    pub language: Option<String>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockPreformatted {
    #[must_use]
    pub fn new(text: RawRichText) -> Self {
        Self {
            text: Some(Box::new(text)),
            language: None,
            raw: None,
        }
    }

    /// Raw page block; an absent language writes `""`, as in
    /// Kurigram.
    ///
    /// # Errors
    /// Never fails; the signature matches the family.
    pub fn to_raw(
        &self,
        _photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        Ok(Some(RawPageBlock::PageBlockPreformatted {
            text: write_text(self.text.as_deref()),
            language: self.language.clone().unwrap_or_default(),
        }))
    }
}

/// A divider, Kurigram's `InputRichBlockDivider`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockDivider {
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockDivider {
    /// Raw page block.
    ///
    /// # Errors
    /// Never fails; the signature matches the family.
    pub fn to_raw(
        &self,
        _photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        Ok(Some(RawPageBlock::PageBlockDivider))
    }
}

/// A block with a mathematical expression in LaTeX format,
/// Kurigram's `InputRichBlockMathematicalExpression`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockMathematicalExpression {
    /// The mathematical expression in LaTeX format.
    pub expression: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockMathematicalExpression {
    #[must_use]
    pub fn new(expression: String) -> Self {
        Self {
            expression,
            raw: None,
        }
    }

    /// Raw page block.
    ///
    /// # Errors
    /// Never fails; the signature matches the family.
    pub fn to_raw(
        &self,
        _photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        Ok(Some(RawPageBlock::PageBlockMath {
            source: self.expression.clone(),
        }))
    }
}

/// A block with an anchor, Kurigram's `InputRichBlockAnchor`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockAnchor {
    /// The name of the anchor.
    pub name: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockAnchor {
    #[must_use]
    pub fn new(name: String) -> Self {
        Self { name, raw: None }
    }

    /// Raw page block.
    ///
    /// # Errors
    /// Never fails; the signature matches the family.
    pub fn to_raw(
        &self,
        _photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        Ok(Some(RawPageBlock::PageBlockAnchor {
            name: self.name.clone(),
        }))
    }
}

/// A list of blocks, Kurigram's `InputRichBlockList`.
///
/// The list is sent as ordered when any of its items carries
/// `value` or `type`, exactly as in Kurigram.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockList {
    /// Items of the list.
    pub items: Vec<InputRichBlockListItem>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockList {
    #[must_use]
    pub fn new(items: Vec<InputRichBlockListItem>) -> Self {
        Self { items, raw: None }
    }

    /// Raw page block, or `None` while a nested block is still
    /// unresolved.
    ///
    /// # Errors
    /// Propagates nested block errors.
    pub fn to_raw(
        &self,
        photos: &mut Vec<RawInputPhoto>,
        documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        let ordered = self
            .items
            .iter()
            .any(|item| item.value.is_some() || item.r#type.is_some());
        let photos_len = photos.len();
        let documents_len = documents.len();
        if ordered {
            let mut items = Vec::with_capacity(self.items.len());
            for item in &self.items {
                match item.to_raw_ordered_item(photos, documents) {
                    Ok(Some(raw)) => items.push(Box::new(raw)),
                    Ok(None) => {
                        photos.truncate(photos_len);
                        documents.truncate(documents_len);
                        return Ok(None);
                    }
                    Err(error) => {
                        photos.truncate(photos_len);
                        documents.truncate(documents_len);
                        return Err(error);
                    }
                }
            }
            Ok(Some(RawPageBlock::PageBlockOrderedList {
                reversed: false,
                items,
                start: None,
                r#type: None,
            }))
        } else {
            let mut items = Vec::with_capacity(self.items.len());
            for item in &self.items {
                match item.to_raw_item(photos, documents) {
                    Ok(Some(raw)) => items.push(Box::new(raw)),
                    Ok(None) => {
                        photos.truncate(photos_len);
                        documents.truncate(documents_len);
                        return Ok(None);
                    }
                    Err(error) => {
                        photos.truncate(photos_len);
                        documents.truncate(documents_len);
                        return Err(error);
                    }
                }
            }
            Ok(Some(RawPageBlock::PageBlockList { items }))
        }
    }
}

/// A block quotation, Kurigram's `InputRichBlockBlockQuotation`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockBlockQuotation {
    /// Content of the block.
    pub blocks: Vec<InputRichBlock>,
    /// Credit of the block, raw until the `RichText` family lands.
    pub credit: Option<Box<RawRichText>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockBlockQuotation {
    #[must_use]
    pub fn new(blocks: Vec<InputRichBlock>) -> Self {
        Self {
            blocks,
            credit: None,
            raw: None,
        }
    }

    /// Raw page block, or `None` while a nested block is still
    /// unresolved.
    ///
    /// # Errors
    /// Propagates nested block errors.
    pub fn to_raw(
        &self,
        photos: &mut Vec<RawInputPhoto>,
        documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        Ok(
            write_blocks(&self.blocks, photos, documents)?.map(|blocks| {
                RawPageBlock::PageBlockBlockquoteBlocks {
                    collapsed: false,
                    blocks,
                    caption: write_text(self.credit.as_deref()),
                }
            }),
        )
    }
}

macro_rules! quotation_block {
    ($name:ident, $raw:ident, $collapsed:expr, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            /// Text of the block, raw until the `RichText` family
            /// lands.
            pub text: Option<Box<RawRichText>>,
            /// Credit of the block, raw until the `RichText`
            /// family lands.
            pub credit: Option<Box<RawRichText>>,
            /// Whole raw constructor as received.
            pub raw: Option<Box<RawPageBlock>>,
        }

        impl $name {
            #[must_use]
            pub fn new(text: RawRichText) -> Self {
                Self {
                    text: Some(Box::new(text)),
                    credit: None,
                    raw: None,
                }
            }

            /// Raw page block.
            ///
            /// # Errors
            /// Never fails; the signature matches the family.
            pub fn to_raw(
                &self,
                _photos: &mut Vec<RawInputPhoto>,
                _documents: &mut Vec<RawInputDocument>,
            ) -> Result<Option<RawPageBlock>, String> {
                if let Some(raw) = &self.raw {
                    return Ok(Some((**raw).clone()));
                }
                Ok(Some(RawPageBlock::$raw {
                    collapsed: $collapsed,
                    text: write_text(self.text.as_deref()),
                    caption: write_text(self.credit.as_deref()),
                }))
            }
        }
    };
}

quotation_block!(
    InputRichBlockExpandableBlockQuotation,
    PageBlockBlockquote,
    true,
    "An expandable block quotation, Kurigram's \
     `InputRichBlockExpandableBlockQuotation`."
);

/// A pull quotation, Kurigram's `InputRichBlockPullQuotation`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockPullQuotation {
    /// Text of the block, raw until the `RichText` family lands.
    pub text: Option<Box<RawRichText>>,
    /// Credit of the block, raw until the `RichText` family lands.
    pub credit: Option<Box<RawRichText>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockPullQuotation {
    #[must_use]
    pub fn new(text: RawRichText) -> Self {
        Self {
            text: Some(Box::new(text)),
            credit: None,
            raw: None,
        }
    }

    /// Raw page block.
    ///
    /// # Errors
    /// Never fails; the signature matches the family.
    pub fn to_raw(
        &self,
        _photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        Ok(Some(RawPageBlock::PageBlockPullquote {
            text: write_text(self.text.as_deref()),
            caption: write_text(self.credit.as_deref()),
        }))
    }
}

macro_rules! blocks_caption_block {
    ($name:ident, $raw:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            /// Elements of the block.
            pub blocks: Vec<InputRichBlock>,
            /// Caption of the block, raw until the
            /// `RichBlockCaption` family lands.
            pub caption: Option<Box<RawPageCaption>>,
            /// Whole raw constructor as received.
            pub raw: Option<Box<RawPageBlock>>,
        }

        impl $name {
            #[must_use]
            pub fn new(blocks: Vec<InputRichBlock>) -> Self {
                Self {
                    blocks,
                    caption: None,
                    raw: None,
                }
            }

            /// Raw page block, or `None` while a nested block is
            /// still unresolved.
            ///
            /// # Errors
            /// Propagates nested block errors.
            pub fn to_raw(
                &self,
                photos: &mut Vec<RawInputPhoto>,
                documents: &mut Vec<RawInputDocument>,
            ) -> Result<Option<RawPageBlock>, String> {
                if let Some(raw) = &self.raw {
                    return Ok(Some((**raw).clone()));
                }
                Ok(
                    write_blocks(&self.blocks, photos, documents)?.map(|items| {
                        RawPageBlock::$raw {
                            items,
                            caption: write_caption(self.caption.as_deref()),
                        }
                    }),
                )
            }
        }
    };
}

blocks_caption_block!(
    InputRichBlockCollage,
    PageBlockCollage,
    "A collage, Kurigram's `InputRichBlockCollage`."
);
blocks_caption_block!(
    InputRichBlockSlideshow,
    PageBlockSlideshow,
    "A slideshow, Kurigram's `InputRichBlockSlideshow`."
);

/// A table, Kurigram's `InputRichBlockTable`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockTable {
    /// Cells of the table, raw until the `RichBlockTableCell`
    /// family lands.
    pub cells: Vec<Vec<RawPageTableCell>>,
    /// Whether the table has borders.
    pub is_bordered: Option<bool>,
    /// Whether the table is striped.
    pub is_striped: Option<bool>,
    /// Whether the table is compact.
    pub is_compact: Option<bool>,
    /// Caption of the table, raw until the `RichText` family
    /// lands.
    pub caption: Option<Box<RawRichText>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockTable {
    #[must_use]
    pub fn new(cells: Vec<Vec<RawPageTableCell>>) -> Self {
        Self {
            cells,
            ..Self::default()
        }
    }

    /// Raw page block.
    ///
    /// # Errors
    /// Never fails; the signature matches the family.
    pub fn to_raw(
        &self,
        _photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        let rows = self
            .cells
            .iter()
            .map(|row| {
                Box::new(RawPageTableRow::PageTableRow {
                    cells: row.iter().cloned().map(Box::new).collect(),
                })
            })
            .collect();
        Ok(Some(RawPageBlock::PageBlockTable {
            bordered: self.is_bordered.unwrap_or(false),
            striped: self.is_striped.unwrap_or(false),
            compact: self.is_compact.unwrap_or(false),
            title: write_text(self.caption.as_deref()),
            rows,
        }))
    }
}

/// An expandable block for details disclosure, Kurigram's
/// `InputRichBlockDetails`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockDetails {
    /// Always shown summary of the block, raw until the `RichText`
    /// family lands.
    pub summary: Option<Box<RawRichText>>,
    /// Content of the block.
    pub blocks: Vec<InputRichBlock>,
    /// Whether the content of the block is visible by default.
    pub is_open: Option<bool>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockDetails {
    #[must_use]
    pub fn new(summary: RawRichText, blocks: Vec<InputRichBlock>) -> Self {
        Self {
            summary: Some(Box::new(summary)),
            blocks,
            is_open: None,
            raw: None,
        }
    }

    /// Raw page block, or `None` while a nested block is still
    /// unresolved.
    ///
    /// # Errors
    /// Propagates nested block errors.
    pub fn to_raw(
        &self,
        photos: &mut Vec<RawInputPhoto>,
        documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        Ok(
            write_blocks(&self.blocks, photos, documents)?.map(|blocks| {
                RawPageBlock::PageBlockDetails {
                    open: self.is_open.unwrap_or(false),
                    blocks,
                    title: write_text(self.summary.as_deref()),
                }
            }),
        )
    }
}

/// A block with a map, Kurigram's `InputRichBlockMap`.
#[derive(Debug, Clone, PartialEq)]
pub struct InputRichBlockMap {
    /// Location of the center of the map.
    pub location: Location,
    /// Map zoom level, 0-24.
    pub zoom: Option<i32>,
    /// Map width, 0-10000.
    pub width: Option<i32>,
    /// Map height, 0-10000.
    pub height: Option<i32>,
    /// Caption of the block, raw until the `RichBlockCaption`
    /// family lands.
    pub caption: Option<Box<RawPageCaption>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockMap {
    #[must_use]
    pub fn new(location: Location) -> Self {
        Self {
            location,
            zoom: None,
            width: None,
            height: None,
            caption: None,
            raw: None,
        }
    }

    /// Raw page block; absent zoom, width, and height write `0`,
    /// as in Kurigram.
    ///
    /// # Errors
    /// A location without latitude or longitude: Kurigram's
    /// `Location` always carries both, so an absent coordinate is
    /// never replaced with an invented `0.0`.
    pub fn to_raw(
        &self,
        _photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        let lat = self
            .location
            .latitude
            .ok_or("map location has no latitude")?;
        let long = self
            .location
            .longitude
            .ok_or("map location has no longitude")?;
        Ok(Some(RawPageBlock::InputPageBlockMap {
            geo: Box::new(RawInputGeoPoint::InputGeoPoint {
                lat,
                long,
                accuracy_radius: self.location.accuracy_radius,
            }),
            zoom: self.zoom.unwrap_or(0),
            w: self.width.unwrap_or(0),
            h: self.height.unwrap_or(0),
            caption: write_caption(self.caption.as_deref()),
        }))
    }
}

/// A block containing a list of buttons that are shown in one row,
/// Kurigram's `InputRichBlockButtons`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockButtons {
    /// List of 1-8 buttons to send, raw until the
    /// `RichMessageButton` family lands.
    pub buttons: Vec<RawPageButton>,
    /// Horizontal alignment of the buttons: `"left"`, `"center"`,
    /// or `"right"`, as in Kurigram.
    pub align: Option<String>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockButtons {
    #[must_use]
    pub fn new(buttons: Vec<RawPageButton>) -> Self {
        Self {
            buttons,
            align: None,
            raw: None,
        }
    }

    /// Raw page block; an alignment Kurigram does not name leaves
    /// all three flags unset, exactly as Kurigram writes it.
    ///
    /// # Errors
    /// Never fails; the signature matches the family.
    pub fn to_raw(
        &self,
        _photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        Ok(Some(RawPageBlock::PageBlockButtonRow {
            align_left: self.align.as_deref() == Some("left"),
            align_center: self.align.as_deref() == Some("center"),
            align_right: self.align.as_deref() == Some("right"),
            buttons: self.buttons.iter().cloned().map(Box::new).collect(),
        }))
    }
}

macro_rules! document_block {
    ($name:ident, $field:ident, $raw:ident, $id_field:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            /// Resolved input document. Kurigram takes the
            /// matching `InputMedia` type and uploads external or
            /// local media through the client; that upload is
            /// client work, so an unresolved block yields `None`
            /// from `to_raw` instead of an invented upload.
            pub $field: Option<Box<RawInputDocument>>,
            /// Caption of the block, raw until the
            /// `RichBlockCaption` family lands.
            pub caption: Option<Box<RawPageCaption>>,
            /// Whole raw constructor as received.
            pub raw: Option<Box<RawPageBlock>>,
        }

        impl $name {
            #[must_use]
            pub fn new($field: RawInputDocument) -> Self {
                Self {
                    $field: Some(Box::new($field)),
                    caption: None,
                    raw: None,
                }
            }

            /// Raw page block, appending the resolved document to
            /// `documents` exactly as Kurigram's `write` does, or
            /// `None` while the media is still unresolved.
            ///
            /// # Errors
            /// Never fails; the signature matches the family.
            pub fn to_raw(
                &self,
                _photos: &mut Vec<RawInputPhoto>,
                documents: &mut Vec<RawInputDocument>,
            ) -> Result<Option<RawPageBlock>, String> {
                if let Some(raw) = &self.raw {
                    return Ok(Some((**raw).clone()));
                }
                let Some(input) = &self.$field else {
                    return Ok(None);
                };
                let RawInputDocument::InputDocument { id, .. } = &**input else {
                    return Ok(None);
                };
                let id = *id;
                documents.push((**input).clone());
                Ok(Some(RawPageBlock::$raw {
                    $id_field: id,
                    caption: write_caption(self.caption.as_deref()),
                }))
            }
        }
    };
}

// Animation and voice note write `PageBlockVideo` in Kurigram,
// exactly like video; only the explicit construction tells them
// apart, so a received `PageBlockVideo` parses as
// `InputRichBlockVideo`.
macro_rules! video_block {
    ($name:ident, $field:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            /// Resolved input document. Kurigram takes the
            /// matching `InputMedia` type and uploads external or
            /// local media through the client; that upload is
            /// client work, so an unresolved block yields `None`
            /// from `to_raw` instead of an invented upload.
            pub $field: Option<Box<RawInputDocument>>,
            /// Caption of the block, raw until the
            /// `RichBlockCaption` family lands.
            pub caption: Option<Box<RawPageCaption>>,
            /// Whole raw constructor as received.
            pub raw: Option<Box<RawPageBlock>>,
        }

        impl $name {
            #[must_use]
            pub fn new($field: RawInputDocument) -> Self {
                Self {
                    $field: Some(Box::new($field)),
                    caption: None,
                    raw: None,
                }
            }

            /// Raw page block, appending the resolved document to
            /// `documents` exactly as Kurigram's `write` does, or
            /// `None` while the media is still unresolved.
            ///
            /// # Errors
            /// Never fails; the signature matches the family.
            pub fn to_raw(
                &self,
                _photos: &mut Vec<RawInputPhoto>,
                documents: &mut Vec<RawInputDocument>,
            ) -> Result<Option<RawPageBlock>, String> {
                if let Some(raw) = &self.raw {
                    return Ok(Some((**raw).clone()));
                }
                let Some(input) = &self.$field else {
                    return Ok(None);
                };
                let RawInputDocument::InputDocument { id, .. } = &**input else {
                    return Ok(None);
                };
                let id = *id;
                documents.push((**input).clone());
                Ok(Some(RawPageBlock::PageBlockVideo {
                    autoplay: false,
                    r#loop: false,
                    spoiler: false,
                    video_id: id,
                    caption: write_caption(self.caption.as_deref()),
                }))
            }
        }
    };
}

video_block!(
    InputRichBlockAnimation,
    animation,
    "A block with an animation, Kurigram's \
     `InputRichBlockAnimation`."
);
document_block!(
    InputRichBlockAudio,
    audio,
    PageBlockAudio,
    audio_id,
    "A block with an audio, Kurigram's `InputRichBlockAudio`."
);
document_block!(
    InputRichBlockDocument,
    document,
    PageBlockDocument,
    document_id,
    "A block with a document, Kurigram's \
     `InputRichBlockDocument`."
);
video_block!(
    InputRichBlockVideo,
    video,
    "A block with a video, Kurigram's `InputRichBlockVideo`."
);
video_block!(
    InputRichBlockVoiceNote,
    voice_note,
    "A block with a voice note, Kurigram's \
     `InputRichBlockVoiceNote`."
);

/// A block with a photo, Kurigram's `InputRichBlockPhoto`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputRichBlockPhoto {
    /// Resolved input photo. Kurigram takes `InputMediaPhoto` and
    /// uploads external or local media through the client; that
    /// upload is client work, so an unresolved block yields `None`
    /// from `to_raw` instead of an invented upload.
    pub photo: Option<Box<RawInputPhoto>>,
    /// Caption of the block, raw until the `RichBlockCaption`
    /// family lands.
    pub caption: Option<Box<RawPageCaption>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPageBlock>>,
}

impl InputRichBlockPhoto {
    #[must_use]
    pub fn new(photo: RawInputPhoto) -> Self {
        Self {
            photo: Some(Box::new(photo)),
            caption: None,
            raw: None,
        }
    }

    /// Raw page block, appending the resolved photo to `photos`
    /// exactly as Kurigram's `write` does, or `None` while the
    /// media is still unresolved.
    ///
    /// # Errors
    /// Never fails; the signature matches the family.
    pub fn to_raw(
        &self,
        photos: &mut Vec<RawInputPhoto>,
        _documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        let Some(input) = &self.photo else {
            return Ok(None);
        };
        let RawInputPhoto::InputPhoto { id, .. } = &**input else {
            return Ok(None);
        };
        let id = *id;
        photos.push((**input).clone());
        Ok(Some(RawPageBlock::PageBlockPhoto {
            spoiler: false,
            photo_id: id,
            caption: write_caption(self.caption.as_deref()),
            url: None,
            webpage_id: None,
        }))
    }
}

/// A block of a rich formatted message to be sent, Kurigram's
/// `InputRichBlock` base. Constructors Kurigram's family does not
/// name are preserved whole in `Other`.
#[derive(Debug, Clone, PartialEq)]
pub enum InputRichBlock {
    ListItem(InputRichBlockListItem),
    Paragraph(InputRichBlockParagraph),
    SectionHeading(InputRichBlockSectionHeading),
    Preformatted(InputRichBlockPreformatted),
    Footer(InputRichBlockFooter),
    Divider(InputRichBlockDivider),
    MathematicalExpression(InputRichBlockMathematicalExpression),
    Anchor(InputRichBlockAnchor),
    List(InputRichBlockList),
    BlockQuotation(InputRichBlockBlockQuotation),
    ExpandableBlockQuotation(InputRichBlockExpandableBlockQuotation),
    PullQuotation(InputRichBlockPullQuotation),
    Collage(InputRichBlockCollage),
    Slideshow(InputRichBlockSlideshow),
    Table(InputRichBlockTable),
    Details(InputRichBlockDetails),
    Map(InputRichBlockMap),
    Buttons(InputRichBlockButtons),
    Animation(InputRichBlockAnimation),
    Audio(InputRichBlockAudio),
    Document(InputRichBlockDocument),
    Photo(InputRichBlockPhoto),
    Video(InputRichBlockVideo),
    VoiceNote(InputRichBlockVoiceNote),
    Thinking(InputRichBlockThinking),
    Other(Box<RawPageBlock>),
}

impl InputRichBlock {
    /// Convert a raw page block, preserving it whole in the
    /// matching variant's `raw`. A received `PageBlockVideo`
    /// parses as `Video`: animation and voice note write the same
    /// constructor in Kurigram, so only explicit construction
    /// tells them apart.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One arm per raw constructor.
    pub fn from_raw(raw: RawPageBlock) -> Self {
        use RawPageBlock as R;
        match &raw {
            R::PageBlockParagraph { text } => Self::Paragraph(InputRichBlockParagraph {
                text: Some(text.clone()),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockHeading1 { text } => Self::heading(&text.clone(), 1, raw),
            R::PageBlockHeading2 { text } => Self::heading(&text.clone(), 2, raw),
            R::PageBlockHeading3 { text } => Self::heading(&text.clone(), 3, raw),
            R::PageBlockHeading4 { text } => Self::heading(&text.clone(), 4, raw),
            R::PageBlockHeading5 { text } => Self::heading(&text.clone(), 5, raw),
            R::PageBlockHeading6 { text } => Self::heading(&text.clone(), 6, raw),
            R::PageBlockPreformatted { text, language } => {
                Self::Preformatted(InputRichBlockPreformatted {
                    text: Some(text.clone()),
                    language: (!language.is_empty()).then(|| language.clone()),
                    raw: Some(Box::new(raw)),
                })
            }
            R::PageBlockFooter { text } => Self::Footer(InputRichBlockFooter {
                text: Some(text.clone()),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockDivider => Self::Divider(InputRichBlockDivider {
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockMath { source } => {
                Self::MathematicalExpression(InputRichBlockMathematicalExpression {
                    expression: source.clone(),
                    raw: Some(Box::new(raw)),
                })
            }
            R::PageBlockAnchor { name } => Self::Anchor(InputRichBlockAnchor {
                name: name.clone(),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockList { items } => {
                let parsed: Option<Vec<_>> = items
                    .iter()
                    .map(|item| InputRichBlockListItem::from_raw_item(item))
                    .collect();
                match parsed {
                    Some(items) => Self::List(InputRichBlockList {
                        items,
                        raw: Some(Box::new(raw)),
                    }),
                    None => Self::Other(Box::new(raw)),
                }
            }
            R::PageBlockOrderedList {
                reversed,
                items,
                start,
                r#type,
            } => {
                // Kurigram's list write never sets reversed, start,
                // or the list type; a list carrying them is
                // preserved whole instead of dropping them.
                if *reversed || start.is_some() || r#type.is_some() {
                    return Self::Other(Box::new(raw));
                }
                let parsed: Option<Vec<_>> = items
                    .iter()
                    .map(|item| InputRichBlockListItem::from_raw_ordered_item(item))
                    .collect();
                match parsed {
                    Some(items) => Self::List(InputRichBlockList {
                        items,
                        raw: Some(Box::new(raw)),
                    }),
                    None => Self::Other(Box::new(raw)),
                }
            }
            R::PageBlockBlockquoteBlocks {
                collapsed,
                blocks,
                caption,
            } => {
                if *collapsed {
                    // Kurigram's block quotation never collapses.
                    return Self::Other(Box::new(raw));
                }
                Self::BlockQuotation(InputRichBlockBlockQuotation {
                    blocks: parse_blocks(blocks),
                    credit: parse_credit(caption),
                    raw: Some(Box::new(raw)),
                })
            }
            R::PageBlockBlockquote {
                collapsed,
                text,
                caption,
            } => {
                if !collapsed {
                    // Only the expandable quotation writes this
                    // constructor, always collapsed.
                    return Self::Other(Box::new(raw));
                }
                Self::ExpandableBlockQuotation(InputRichBlockExpandableBlockQuotation {
                    text: Some(text.clone()),
                    credit: parse_credit(caption),
                    raw: Some(Box::new(raw)),
                })
            }
            R::PageBlockPullquote { text, caption } => {
                Self::PullQuotation(InputRichBlockPullQuotation {
                    text: Some(text.clone()),
                    credit: parse_credit(caption),
                    raw: Some(Box::new(raw)),
                })
            }
            R::PageBlockCollage { items, caption } => Self::Collage(InputRichBlockCollage {
                blocks: parse_blocks(items),
                caption: parse_caption(caption),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockSlideshow { items, caption } => Self::Slideshow(InputRichBlockSlideshow {
                blocks: parse_blocks(items),
                caption: parse_caption(caption),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockTable {
                bordered,
                striped,
                compact,
                title,
                rows,
            } => Self::Table(InputRichBlockTable {
                cells: rows
                    .iter()
                    .map(|row| {
                        let RawPageTableRow::PageTableRow { cells } = &**row;
                        cells.iter().map(|cell| (**cell).clone()).collect()
                    })
                    .collect(),
                is_bordered: parse_flag(*bordered),
                is_striped: parse_flag(*striped),
                is_compact: parse_flag(*compact),
                caption: parse_credit(title),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockDetails {
                open,
                blocks,
                title,
            } => Self::Details(InputRichBlockDetails {
                summary: Some(title.clone()),
                blocks: parse_blocks(blocks),
                is_open: parse_flag(*open),
                raw: Some(Box::new(raw)),
            }),
            R::InputPageBlockMap {
                geo,
                zoom,
                w,
                h,
                caption,
            } => {
                let (latitude, longitude, accuracy_radius) = match &**geo {
                    RawInputGeoPoint::InputGeoPoint {
                        lat,
                        long,
                        accuracy_radius,
                    } => (Some(*lat), Some(*long), *accuracy_radius),
                    RawInputGeoPoint::InputGeoPointEmpty => (None, None, None),
                };
                Self::Map(InputRichBlockMap {
                    location: Location {
                        longitude,
                        latitude,
                        accuracy_radius,
                        address: None,
                        live_period: None,
                        heading: None,
                        proximity_alert_radius: None,
                        raw: None,
                    },
                    zoom: (*zoom != 0).then_some(*zoom),
                    width: (*w != 0).then_some(*w),
                    height: (*h != 0).then_some(*h),
                    caption: parse_caption(caption),
                    raw: Some(Box::new(raw)),
                })
            }
            R::PageBlockMap {
                geo,
                zoom,
                w,
                h,
                caption,
            } => Self::Map(InputRichBlockMap {
                location: Location::from_geo(geo).unwrap_or(Location {
                    longitude: None,
                    latitude: None,
                    accuracy_radius: None,
                    address: None,
                    live_period: None,
                    heading: None,
                    proximity_alert_radius: None,
                    raw: Some(geo.clone()),
                }),
                zoom: (*zoom != 0).then_some(*zoom),
                width: (*w != 0).then_some(*w),
                height: (*h != 0).then_some(*h),
                caption: parse_caption(caption),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockButtonRow {
                align_left,
                align_center,
                align_right,
                buttons,
            } => Self::Buttons(InputRichBlockButtons {
                buttons: buttons.iter().map(|button| (**button).clone()).collect(),
                align: if *align_left {
                    Some("left".to_owned())
                } else if *align_center {
                    Some("center".to_owned())
                } else if *align_right {
                    Some("right".to_owned())
                } else {
                    None
                },
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockPhoto { caption, .. } => Self::Photo(InputRichBlockPhoto {
                photo: None,
                caption: parse_caption(caption),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockVideo { caption, .. } => Self::Video(InputRichBlockVideo {
                video: None,
                caption: parse_caption(caption),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockAudio { caption, .. } => Self::Audio(InputRichBlockAudio {
                audio: None,
                caption: parse_caption(caption),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockDocument { caption, .. } => Self::Document(InputRichBlockDocument {
                document: None,
                caption: parse_caption(caption),
                raw: Some(Box::new(raw)),
            }),
            R::PageBlockThinking { text } => Self::Thinking(InputRichBlockThinking {
                text: Some(text.clone()),
                raw: Some(Box::new(raw)),
            }),
            _ => Self::Other(Box::new(raw)),
        }
    }

    fn heading(text: &RawRichText, size: i32, raw: RawPageBlock) -> Self {
        Self::SectionHeading(InputRichBlockSectionHeading {
            text: Some(Box::new(text.clone())),
            size,
            raw: Some(Box::new(raw)),
        })
    }

    /// Raw page block, appending resolved media to `photos` and
    /// `documents` exactly as Kurigram's `write` does, or `None`
    /// while nested or media blocks are still unresolved.
    ///
    /// # Errors
    /// An invalid section heading size, a map location without
    /// coordinates, or a list item written as a page block:
    /// Kurigram only writes list items through
    /// [`InputRichBlockList`].
    pub fn to_raw(
        &self,
        photos: &mut Vec<RawInputPhoto>,
        documents: &mut Vec<RawInputDocument>,
    ) -> Result<Option<RawPageBlock>, String> {
        match self {
            Self::ListItem(_) => {
                Err("list item is not a page block; write it through InputRichBlockList".to_owned())
            }
            Self::Paragraph(block) => block.to_raw(photos, documents),
            Self::SectionHeading(block) => block.to_raw(photos, documents),
            Self::Preformatted(block) => block.to_raw(photos, documents),
            Self::Footer(block) => block.to_raw(photos, documents),
            Self::Divider(block) => block.to_raw(photos, documents),
            Self::MathematicalExpression(block) => block.to_raw(photos, documents),
            Self::Anchor(block) => block.to_raw(photos, documents),
            Self::List(block) => block.to_raw(photos, documents),
            Self::BlockQuotation(block) => block.to_raw(photos, documents),
            Self::ExpandableBlockQuotation(block) => block.to_raw(photos, documents),
            Self::PullQuotation(block) => block.to_raw(photos, documents),
            Self::Collage(block) => block.to_raw(photos, documents),
            Self::Slideshow(block) => block.to_raw(photos, documents),
            Self::Table(block) => block.to_raw(photos, documents),
            Self::Details(block) => block.to_raw(photos, documents),
            Self::Map(block) => block.to_raw(photos, documents),
            Self::Buttons(block) => block.to_raw(photos, documents),
            Self::Animation(block) => block.to_raw(photos, documents),
            Self::Audio(block) => block.to_raw(photos, documents),
            Self::Document(block) => block.to_raw(photos, documents),
            Self::Photo(block) => block.to_raw(photos, documents),
            Self::Video(block) => block.to_raw(photos, documents),
            Self::VoiceNote(block) => block.to_raw(photos, documents),
            Self::Thinking(block) => block.to_raw(photos, documents),
            Self::Other(raw) => Ok(Some((**raw).clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        InlineButtonType as RawInlineButtonType, PageTableCell as RawCell,
    };

    fn plain(text: &str) -> RawRichText {
        RawRichText::TextPlain {
            text: text.to_owned(),
        }
    }

    fn caption(text: &str) -> RawPageCaption {
        RawPageCaption::PageCaption {
            text: Box::new(plain(text)),
            credit: Box::new(RawRichText::TextEmpty),
        }
    }

    fn input_document(id: i64) -> RawInputDocument {
        RawInputDocument::InputDocument {
            id,
            access_hash: 7,
            file_reference: vec![1, 2, 3],
        }
    }

    fn write(block: &InputRichBlock) -> RawPageBlock {
        let mut photos = Vec::new();
        let mut documents = Vec::new();
        block
            .to_raw(&mut photos, &mut documents)
            .expect("write")
            .expect("resolved")
    }

    #[test]
    fn text_blocks_write_kurigram_constructors() {
        assert_eq!(
            write(&InputRichBlock::Paragraph(InputRichBlockParagraph::new(
                plain("hi")
            ))),
            RawPageBlock::PageBlockParagraph {
                text: Box::new(plain("hi"))
            }
        );
        assert_eq!(
            write(&InputRichBlock::Footer(InputRichBlockFooter::new(plain(
                "foot"
            )))),
            RawPageBlock::PageBlockFooter {
                text: Box::new(plain("foot"))
            }
        );
        assert_eq!(
            write(&InputRichBlock::Thinking(InputRichBlockThinking::new(
                plain("hmm")
            ))),
            RawPageBlock::PageBlockThinking {
                text: Box::new(plain("hmm"))
            }
        );
        assert_eq!(
            write(&InputRichBlock::Divider(InputRichBlockDivider::default())),
            RawPageBlock::PageBlockDivider
        );
        assert_eq!(
            write(&InputRichBlock::MathematicalExpression(
                InputRichBlockMathematicalExpression::new("x^2".to_owned())
            )),
            RawPageBlock::PageBlockMath {
                source: "x^2".to_owned()
            }
        );
        assert_eq!(
            write(&InputRichBlock::Anchor(InputRichBlockAnchor::new(
                "top".to_owned()
            ))),
            RawPageBlock::PageBlockAnchor {
                name: "top".to_owned()
            }
        );
        // Absent language writes "" exactly as Kurigram does.
        assert_eq!(
            write(&InputRichBlock::Preformatted(
                InputRichBlockPreformatted::new(plain("code"))
            )),
            RawPageBlock::PageBlockPreformatted {
                text: Box::new(plain("code")),
                language: String::new()
            }
        );
    }

    #[test]
    fn section_heading_sizes_and_invalid_size() {
        for size in 1..=6 {
            let block =
                InputRichBlock::SectionHeading(InputRichBlockSectionHeading::new(plain("h"), size));
            let parsed = InputRichBlock::from_raw(write(&block));
            match parsed {
                InputRichBlock::SectionHeading(heading) => assert_eq!(heading.size, size),
                other => panic!("expected heading, got {other:?}"),
            }
        }
        let invalid =
            InputRichBlock::SectionHeading(InputRichBlockSectionHeading::new(plain("h"), 7));
        let mut photos = Vec::new();
        let mut documents = Vec::new();
        assert_eq!(
            invalid.to_raw(&mut photos, &mut documents),
            Err("Invalid section heading size: 7".to_owned())
        );
    }

    #[test]
    fn list_ordered_detection_matches_kurigram() {
        let item = |value, r#type| InputRichBlockListItem {
            blocks: vec![InputRichBlock::Paragraph(InputRichBlockParagraph::new(
                plain("item"),
            ))],
            has_checkbox: Some(true),
            is_checked: None,
            value,
            r#type,
        };
        let unordered = InputRichBlock::List(InputRichBlockList::new(vec![item(None, None)]));
        match write(&unordered) {
            RawPageBlock::PageBlockList { items } => {
                assert_eq!(items.len(), 1);
                match &*items[0] {
                    RawPageListItem::PageListItemBlocks {
                        checkbox, checked, ..
                    } => {
                        assert!(*checkbox);
                        assert!(!checked);
                    }
                    other @ RawPageListItem::PageListItemText { .. } => {
                        panic!("expected blocks item, got {other:?}")
                    }
                }
            }
            other => panic!("expected list, got {other:?}"),
        }
        // Any item carrying value or type makes the whole list
        // ordered, exactly as Kurigram decides.
        let ordered = InputRichBlock::List(InputRichBlockList::new(vec![
            item(None, None),
            item(Some(3), Some("a".to_owned())),
        ]));
        match write(&ordered) {
            RawPageBlock::PageBlockOrderedList {
                reversed,
                items,
                start,
                r#type,
            } => {
                assert!(!reversed);
                assert_eq!(start, None);
                assert_eq!(r#type, None);
                assert_eq!(items.len(), 2);
                match &*items[1] {
                    RawPageListOrderedItem::PageListOrderedItemBlocks {
                        num,
                        value,
                        r#type,
                        ..
                    } => {
                        assert_eq!(*num, None);
                        assert_eq!(*value, Some(3));
                        assert_eq!(r#type.as_deref(), Some("a"));
                    }
                    other @ RawPageListOrderedItem::PageListOrderedItemText { .. } => {
                        panic!("expected ordered blocks item, got {other:?}")
                    }
                }
            }
            other => panic!("expected ordered list, got {other:?}"),
        }
        // A list item alone is not a page block.
        let lone = InputRichBlock::ListItem(item(None, None));
        let mut photos = Vec::new();
        let mut documents = Vec::new();
        assert!(lone.to_raw(&mut photos, &mut documents).is_err());
    }

    #[test]
    fn quotations_collage_slideshow_details_write() {
        let paragraph = || InputRichBlock::Paragraph(InputRichBlockParagraph::new(plain("body")));
        match write(&InputRichBlock::BlockQuotation(
            InputRichBlockBlockQuotation::new(vec![paragraph()]),
        )) {
            RawPageBlock::PageBlockBlockquoteBlocks {
                collapsed,
                blocks,
                caption,
            } => {
                assert!(!collapsed);
                assert_eq!(blocks.len(), 1);
                // Absent credit writes TextEmpty.
                assert_eq!(*caption, RawRichText::TextEmpty);
            }
            other => panic!("expected blockquote blocks, got {other:?}"),
        }
        match write(&InputRichBlock::ExpandableBlockQuotation(
            InputRichBlockExpandableBlockQuotation::new(plain("long")),
        )) {
            RawPageBlock::PageBlockBlockquote { collapsed, .. } => assert!(collapsed),
            other => panic!("expected blockquote, got {other:?}"),
        }
        match write(&InputRichBlock::PullQuotation(
            InputRichBlockPullQuotation::new(plain("pull")),
        )) {
            RawPageBlock::PageBlockPullquote { .. } => {}
            other => panic!("expected pullquote, got {other:?}"),
        }
        match write(&InputRichBlock::Collage(InputRichBlockCollage::new(vec![
            paragraph(),
        ]))) {
            RawPageBlock::PageBlockCollage { items, caption } => {
                assert_eq!(items.len(), 1);
                // Absent caption writes empty text and credit.
                assert_eq!(
                    *caption,
                    RawPageCaption::PageCaption {
                        text: Box::new(RawRichText::TextEmpty),
                        credit: Box::new(RawRichText::TextEmpty),
                    }
                );
            }
            other => panic!("expected collage, got {other:?}"),
        }
        match write(&InputRichBlock::Slideshow(InputRichBlockSlideshow::new(
            vec![paragraph()],
        ))) {
            RawPageBlock::PageBlockSlideshow { items, .. } => assert_eq!(items.len(), 1),
            other => panic!("expected slideshow, got {other:?}"),
        }
        let mut details = InputRichBlockDetails::new(plain("summary"), vec![paragraph()]);
        details.is_open = Some(true);
        match write(&InputRichBlock::Details(details)) {
            RawPageBlock::PageBlockDetails { open, title, .. } => {
                assert!(open);
                assert_eq!(*title, plain("summary"));
            }
            other => panic!("expected details, got {other:?}"),
        }
    }

    #[test]
    fn table_buttons_and_map_write() {
        let cell = RawCell::PageTableCell {
            header: true,
            align_center: false,
            align_right: false,
            valign_middle: false,
            valign_bottom: false,
            text: Some(Box::new(plain("cell"))),
            colspan: None,
            rowspan: None,
        };
        let mut table = InputRichBlockTable::new(vec![vec![cell]]);
        table.is_bordered = Some(true);
        table.caption = Some(Box::new(plain("title")));
        match write(&InputRichBlock::Table(table)) {
            RawPageBlock::PageBlockTable {
                bordered,
                striped,
                title,
                rows,
                ..
            } => {
                assert!(bordered);
                assert!(!striped);
                assert_eq!(*title, plain("title"));
                assert_eq!(rows.len(), 1);
            }
            other => panic!("expected table, got {other:?}"),
        }

        let button = RawPageButton::PageButton {
            text: Box::new(plain("go")),
            r#type: Box::new(RawInlineButtonType::InlineButtonTypeUrl {
                url: "https://example.com".to_owned(),
            }),
            style: None,
        };
        let mut buttons = InputRichBlockButtons::new(vec![button]);
        buttons.align = Some("center".to_owned());
        match write(&InputRichBlock::Buttons(buttons)) {
            RawPageBlock::PageBlockButtonRow {
                align_left,
                align_center,
                align_right,
                buttons,
            } => {
                assert!(!align_left);
                assert!(align_center);
                assert!(!align_right);
                assert_eq!(buttons.len(), 1);
            }
            other => panic!("expected button row, got {other:?}"),
        }

        let location = Location {
            longitude: Some(31.25),
            latitude: Some(30.06),
            accuracy_radius: Some(10),
            address: None,
            live_period: None,
            heading: None,
            proximity_alert_radius: None,
            raw: None,
        };
        match write(&InputRichBlock::Map(InputRichBlockMap::new(location))) {
            RawPageBlock::InputPageBlockMap {
                geo, zoom, w, h, ..
            } => {
                // Absent zoom/width/height write 0, as Kurigram.
                assert_eq!((zoom, w, h), (0, 0, 0));
                match *geo {
                    RawInputGeoPoint::InputGeoPoint {
                        lat,
                        long,
                        accuracy_radius,
                    } => {
                        assert!((lat - 30.06).abs() < f64::EPSILON);
                        assert!((long - 31.25).abs() < f64::EPSILON);
                        assert_eq!(accuracy_radius, Some(10));
                    }
                    other @ RawInputGeoPoint::InputGeoPointEmpty => {
                        panic!("expected geo point, got {other:?}")
                    }
                }
            }
            other => panic!("expected map, got {other:?}"),
        }
        // Absent coordinates are a named error, never invented 0.0.
        let empty = Location {
            longitude: None,
            latitude: None,
            accuracy_radius: None,
            address: None,
            live_period: None,
            heading: None,
            proximity_alert_radius: None,
            raw: None,
        };
        let block = InputRichBlock::Map(InputRichBlockMap::new(empty));
        let mut photos = Vec::new();
        let mut documents = Vec::new();
        assert_eq!(
            block.to_raw(&mut photos, &mut documents),
            Err("map location has no latitude".to_owned())
        );
    }

    #[test]
    fn failed_nested_write_rolls_back_media_accumulators() {
        let resolved = InputRichBlock::Document(InputRichBlockDocument::new(input_document(21)));
        let unresolved = InputRichBlock::Video(InputRichBlockVideo::default());
        let collage = InputRichBlock::Collage(InputRichBlockCollage::new(vec![
            resolved.clone(),
            unresolved,
        ]));
        let mut photos = Vec::new();
        let mut documents = Vec::new();
        assert_eq!(collage.to_raw(&mut photos, &mut documents), Ok(None));
        assert_eq!(photos.len(), 0);
        assert_eq!(documents.len(), 0);

        let resolved_collage = InputRichBlock::Collage(InputRichBlockCollage::new(vec![resolved]));
        assert!(
            resolved_collage
                .to_raw(&mut photos, &mut documents)
                .expect("write")
                .is_some()
        );
        assert_eq!(documents.len(), 1);
    }

    #[test]
    fn media_blocks_append_resolved_media() {
        let mut photos = Vec::new();
        let mut documents = Vec::new();
        let mut animation = InputRichBlockAnimation::new(input_document(11));
        animation.caption = Some(Box::new(caption("anim")));
        let raw = InputRichBlock::Animation(animation)
            .to_raw(&mut photos, &mut documents)
            .expect("write")
            .expect("resolved");
        match raw {
            RawPageBlock::PageBlockVideo {
                autoplay,
                r#loop,
                spoiler,
                video_id,
                caption: caption_value,
            } => {
                assert!(!autoplay && !r#loop && !spoiler);
                assert_eq!(video_id, 11);
                assert_eq!(*caption_value, caption("anim"));
            }
            other => panic!("expected video block, got {other:?}"),
        }
        assert_eq!(documents.len(), 1);

        let raw = InputRichBlock::Audio(InputRichBlockAudio::new(input_document(12)))
            .to_raw(&mut photos, &mut documents)
            .expect("write")
            .expect("resolved");
        assert!(matches!(
            raw,
            RawPageBlock::PageBlockAudio { audio_id: 12, .. }
        ));
        let raw = InputRichBlock::Document(InputRichBlockDocument::new(input_document(13)))
            .to_raw(&mut photos, &mut documents)
            .expect("write")
            .expect("resolved");
        assert!(matches!(
            raw,
            RawPageBlock::PageBlockDocument {
                document_id: 13,
                ..
            }
        ));
        let raw = InputRichBlock::VoiceNote(InputRichBlockVoiceNote::new(input_document(14)))
            .to_raw(&mut photos, &mut documents)
            .expect("write")
            .expect("resolved");
        assert!(matches!(
            raw,
            RawPageBlock::PageBlockVideo { video_id: 14, .. }
        ));
        assert_eq!(documents.len(), 4);

        let photo = RawInputPhoto::InputPhoto {
            id: 15,
            access_hash: 7,
            file_reference: vec![9],
        };
        let raw = InputRichBlock::Photo(InputRichBlockPhoto::new(photo))
            .to_raw(&mut photos, &mut documents)
            .expect("write")
            .expect("resolved");
        assert!(matches!(
            raw,
            RawPageBlock::PageBlockPhoto {
                spoiler: false,
                photo_id: 15,
                url: None,
                webpage_id: None,
                ..
            }
        ));
        assert_eq!(photos.len(), 1);

        // Unresolved media yields None, never an invented upload.
        let unresolved = InputRichBlock::Video(InputRichBlockVideo::default());
        assert_eq!(
            unresolved
                .to_raw(&mut photos, &mut documents)
                .expect("write"),
            None
        );
        assert_eq!(documents.len(), 4);
    }

    #[test]
    fn from_raw_roundtrip_and_other_preservation() {
        // Every named constructor round-trips through from_raw and
        // back, raw preserved whole.
        let named = vec![
            RawPageBlock::PageBlockParagraph {
                text: Box::new(plain("p")),
            },
            RawPageBlock::PageBlockHeading3 {
                text: Box::new(plain("h")),
            },
            RawPageBlock::PageBlockPreformatted {
                text: Box::new(plain("c")),
                language: "rust".to_owned(),
            },
            RawPageBlock::PageBlockFooter {
                text: Box::new(plain("f")),
            },
            RawPageBlock::PageBlockDivider,
            RawPageBlock::PageBlockMath {
                source: "y".to_owned(),
            },
            RawPageBlock::PageBlockAnchor {
                name: "a".to_owned(),
            },
            RawPageBlock::PageBlockBlockquote {
                collapsed: true,
                text: Box::new(plain("q")),
                caption: Box::new(RawRichText::TextEmpty),
            },
            RawPageBlock::PageBlockPullquote {
                text: Box::new(plain("q")),
                caption: Box::new(plain("credit")),
            },
            RawPageBlock::PageBlockThinking {
                text: Box::new(plain("t")),
            },
            RawPageBlock::PageBlockPhoto {
                spoiler: true,
                photo_id: 21,
                caption: Box::new(caption("cap")),
                url: Some("https://example.com".to_owned()),
                webpage_id: Some(22),
            },
            RawPageBlock::PageBlockVideo {
                autoplay: true,
                r#loop: true,
                spoiler: false,
                video_id: 23,
                caption: Box::new(caption("cap")),
            },
        ];
        for raw in named {
            let parsed = InputRichBlock::from_raw(raw.clone());
            assert_eq!(write(&parsed), raw);
        }
        // Constructors Kurigram's family does not name stay whole
        // in Other, including a non-collapsed blockquote and an
        // ordered list carrying reversed/start/type.
        for raw in [
            RawPageBlock::PageBlockTitle {
                text: Box::new(plain("title")),
            },
            RawPageBlock::PageBlockUnsupported,
            RawPageBlock::PageBlockBlockquote {
                collapsed: false,
                text: Box::new(plain("q")),
                caption: Box::new(RawRichText::TextEmpty),
            },
            RawPageBlock::PageBlockOrderedList {
                reversed: true,
                items: Vec::new(),
                start: None,
                r#type: None,
            },
            RawPageBlock::PageBlockList {
                items: vec![Box::new(RawPageListItem::PageListItemText {
                    checkbox: false,
                    checked: false,
                    text: Box::new(plain("text item")),
                })],
            },
        ] {
            let parsed = InputRichBlock::from_raw(raw.clone());
            assert!(
                matches!(parsed, InputRichBlock::Other(_)),
                "expected Other, got {parsed:?}"
            );
            assert_eq!(write(&parsed), raw);
        }
    }
}
