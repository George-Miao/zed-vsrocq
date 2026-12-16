use std::{num::TryFromIntError, path::PathBuf};

pub(crate) use async_lsp::lsp_types::Position;
use async_lsp::lsp_types::{Range, TextDocumentContentChangeEvent, TextDocumentItem};
use serde::Serialize;
use snafu::{OptionExt, ResultExt, Snafu, ensure};
use url::Url;

#[derive(Debug, Snafu)]
pub(crate) enum Error {
    #[snafu(display("didChange has a reversed range: {range:?}"))]
    ReversedRange { range: Range },

    #[snafu(display("server sentence offset {byte} is not a UTF-8 boundary"))]
    InvalidByteOffset { byte: usize },

    #[snafu(display("document has too many lines: {lines}"))]
    LineCountOverflow { lines: usize, source: TryFromIntError },

    #[snafu(display("document line has too many UTF-16 units: {units}"))]
    LineWidthOverflow { units: usize, source: TryFromIntError },

    #[snafu(display("LSP line {line} is outside the open document"))]
    LineOutsideDocument { line: u32 },

    #[snafu(display("LSP position {position:?} splits a UTF-16 surrogate pair"))]
    SplitSurrogate { position: Position },

    #[snafu(display("LSP position {position:?} is outside the open document line"))]
    CharacterOutsideLine { position: Position },
}

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Clone, Debug)]
pub(crate) struct Document {
    pub(crate) uri: String,
    pub(crate) language: String,
    pub(crate) version: i64,
    pub(crate) text: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Label {
    pub(crate) uri: String,
    pub(crate) name: String,
    pub(crate) version: i64,
}

impl Document {
    pub(crate) fn open(text_document: TextDocumentItem) -> Self {
        Self {
            uri: text_document.uri.into(),
            language: text_document.language_id,
            version: i64::from(text_document.version),
            text: text_document.text,
        }
    }

    pub(crate) fn change<'a>(
        &mut self,
        version: i64,
        changes: impl IntoIterator<Item = &'a mut TextDocumentContentChangeEvent>,
    ) -> Result<()> {
        let mut changes = changes.into_iter();
        if let Some(first) = changes.next() {
            if let Some(second) = changes.next() {
                // Each edit validates before writing, but a later edit can
                // still fail.
                let mut text = self.text.clone();
                for change in [first, second].into_iter().chain(changes) {
                    apply_change(&mut text, change)?;
                }
                self.text = text;
            } else {
                apply_change(&mut self.text, first)?;
            }
        }
        self.version = version;
        Ok(())
    }

    pub(crate) fn validate_position(&self, position: Position) -> Result<Position> {
        offset(&self.text, position)?;
        Ok(position)
    }

    pub(crate) fn byte_offset(&self, position: Position) -> Result<usize> {
        offset(&self.text, position)
    }

    pub(crate) fn position_at(&self, byte: usize) -> Result<Position> {
        let prefix = self.text.get(..byte).context(InvalidByteOffsetSnafu { byte })?;
        end_position(prefix)
    }

    pub(crate) fn label(&self) -> Label {
        let name = local_path(&self.uri)
            .and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
            .unwrap_or_else(|| self.uri.clone());
        Label {
            uri: self.uri.clone(),
            name,
            version: self.version,
        }
    }
}

pub(crate) fn local_path(uri: &str) -> Option<PathBuf> {
    Url::parse(uri).ok()?.to_file_path().ok()
}

fn apply_change(text: &mut String, change: &mut TextDocumentContentChangeEvent) -> Result<()> {
    let bytes = if let Some(range) = change.range {
        let start = offset(text, range.start)?;
        let end = offset(text, range.end)?;
        ensure!(start <= end, ReversedRangeSnafu { range });
        start..end
    } else {
        // VsRocq requires a range even for full-document replacements.
        change.range = Some(Range {
            start: Position::default(),
            end: end_position(text)?,
        });
        0..text.len()
    };
    text.replace_range(bytes, &change.text);
    Ok(())
}

fn end_position(text: &str) -> Result<Position> {
    let lines = text.bytes().filter(|byte| *byte == b'\n').count();
    let line = u32::try_from(lines).context(LineCountOverflowSnafu { lines })?;
    let last_line = text.rsplit_once('\n').map_or(text, |(_, line)| line);
    let units = last_line.encode_utf16().count();
    let character = u32::try_from(units).context(LineWidthOverflowSnafu { units })?;
    Ok(Position { line, character })
}

fn offset(text: &str, position: Position) -> Result<usize> {
    let mut start = 0;
    for _ in 0..position.line {
        let length = text[start..]
            .find('\n')
            .context(LineOutsideDocumentSnafu { line: position.line })?;
        start += length + 1;
    }
    let mut chars = text[start..].chars();
    let mut remaining = position.character as usize;
    while remaining > 0 {
        let character = chars.next().context(CharacterOutsideLineSnafu { position })?;
        let line_end =
            character == '\n' || (character == '\r' && (chars.as_str().is_empty() || chars.as_str().starts_with('\n')));
        ensure!(!line_end, CharacterOutsideLineSnafu { position });
        remaining = remaining
            .checked_sub(character.len_utf16())
            .context(SplitSurrogateSnafu { position })?;
    }
    Ok(text.len() - chars.as_str().len())
}

#[cfg(test)]
mod tests {
    use async_lsp::lsp_types::{Position, Range, TextDocumentContentChangeEvent, TextDocumentItem};

    use super::{Document, Error};

    fn document(text: &str) -> Document {
        Document::open(TextDocumentItem {
            uri: "file:///proof.v".parse().unwrap(),
            language_id: "rocq".into(),
            version: 1,
            text: text.into(),
        })
    }

    fn range(start: (u32, u32), end: (u32, u32)) -> Range {
        Range {
            start: Position::new(start.0, start.1),
            end: Position::new(end.0, end.1),
        }
    }

    fn change(range: Option<Range>, text: &str) -> TextDocumentContentChangeEvent {
        TextDocumentContentChangeEvent {
            range,
            range_length: None,
            text: text.into(),
        }
    }

    #[test]
    fn opens_typed_documents_without_narrowing_versions() {
        let doc = Document::open(TextDocumentItem {
            uri: "file:///proof.v".parse().unwrap(),
            language_id: "coq".into(),
            version: i32::MIN,
            text: "Check nat.".into(),
        });
        assert_eq!(doc.uri, "file:///proof.v");
        assert_eq!(doc.language, "coq");
        assert_eq!(doc.version, i64::from(i32::MIN));
        assert_eq!(doc.text, "Check nat.");
    }

    #[test]
    fn empty_batch_only_updates_the_version() {
        let mut doc = document("Check nat.");
        doc.change(2, &mut []).unwrap();
        assert_eq!(doc.text, "Check nat.");
        assert_eq!(doc.version, 2);
    }

    #[test]
    fn applies_incremental_edits_against_each_previous_change() {
        let mut doc = document("a\u{1f9a4}b\nCheck nat.");
        doc.change(2, &mut [
            change(Some(range((0, 1), (0, 3))), "x"),
            change(Some(range((0, 2), (1, 0))), ".\n"),
        ])
        .unwrap();
        assert_eq!(doc.text, "ax.\nCheck nat.");
        assert_eq!(doc.version, 2);
    }

    #[test]
    fn edits_can_replace_but_not_split_a_crlf_after_a_surrogate_pair() {
        let mut doc = document("a\u{1f9a4}\r\nb");
        assert!(matches!(
            doc.change(2, &mut [change(Some(range((0, 3), (0, 4))), ".")]),
            Err(Error::CharacterOutsideLine { .. })
        ));
        doc.change(2, &mut [change(Some(range((0, 3), (1, 0))), ".")]).unwrap();
        assert_eq!(doc.text, "a\u{1f9a4}.b");
    }

    #[test]
    fn single_replacement_preserves_the_text_to_forward() {
        let mut doc = document("old\n\u{1f9a4}");
        let mut changes = [change(None, "Check nat.")];
        doc.change(2, &mut changes).unwrap();
        assert_eq!(changes[0].range, Some(range((0, 0), (1, 2))));
        assert_eq!(changes[0].text, "Check nat.");
        assert_eq!(doc.text, changes[0].text);
        assert_eq!(doc.version, 2);
    }

    #[test]
    fn full_replacements_are_forwarded_as_sequential_utf16_ranges() {
        let mut doc = document("old");
        let mut changes = [
            change(Some(range((0, 0), (0, 3))), "a\r\nb\u{1f9a4}"),
            change(None, "Lemma demo : False.\nProof.\n  exact I.\nQed.\n"),
            change(None, "Check nat."),
        ];
        let version = i64::from(i32::MAX) + 1;
        doc.change(version, &mut changes).unwrap();
        assert_eq!(changes[1].range, Some(range((0, 0), (1, 3))));
        assert_eq!(changes[2].range, Some(range((0, 0), (4, 0))));
        assert_eq!(doc.text, "Check nat.");
        assert_eq!(doc.version, version);
    }

    #[test]
    fn rejects_split_surrogates_without_committing_a_partial_batch() {
        let mut doc = document("\u{1f9a4}");
        assert!(matches!(
            doc.change(2, &mut [change(Some(range((0, 1), (0, 2))), "x")]),
            Err(Error::SplitSurrogate {
                position: Position { line: 0, character: 1 },
            })
        ));
        assert_eq!(doc.version, 1);
        assert_eq!(doc.text, "\u{1f9a4}");
    }

    #[test]
    fn rejects_a_later_invalid_range_without_committing_earlier_changes() {
        let mut doc = document("old");
        assert!(matches!(
            doc.change(2, &mut [
                change(None, "a\u{1f9a4}"),
                change(Some(range((0, 1), (0, 2))), "x"),
            ]),
            Err(Error::SplitSurrogate {
                position: Position { line: 0, character: 2 },
            })
        ));
        assert_eq!(doc.version, 1);
        assert_eq!(doc.text, "old");
    }
}
