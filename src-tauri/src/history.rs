use serde::Serialize;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub text: String,
    pub revision: i64,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub versions: Vec<Version>,
}
pub struct Operation {
    pub id: String,
    pub old: String,
    pub new: String,
    pub revision: i64,
}
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || c == '\''
}
fn tokens(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = 0;
    for (offset, c) in text.char_indices() {
        if !word(c) {
            if start < offset {
                result.push(&text[start..offset]);
            }
            result.push(&text[offset..offset + c.len_utf8()]);
            start = offset + c.len_utf8();
        }
    }
    if start < text.len() {
        result.push(&text[start..]);
    }
    result
}
fn offsets(tokens: &[&str]) -> Vec<usize> {
    let mut offsets = vec![0];
    for token in tokens {
        offsets.push(offsets.last().unwrap() + token.len());
    }
    offsets
}
pub fn replay(operations: Vec<Operation>) -> Vec<Change> {
    let mut changes: Vec<Change> = vec![];
    for operation in operations {
        let old_tokens = tokens(&operation.old);
        let new_tokens = tokens(&operation.new);
        let old_offsets = offsets(&old_tokens);
        let new_offsets = offsets(&new_tokens);
        let diff = similar::TextDiff::from_slices(&old_tokens, &new_tokens);
        let mut current = operation.old.clone();
        let mut shift = 0isize;
        for (index, part) in diff.ops().iter().enumerate() {
            if part.tag() == similar::DiffTag::Equal {
                continue;
            }
            let old_range = part.old_range();
            let new_range = part.new_range();
            let start = old_offsets[old_range.start]
                .checked_add_signed(shift)
                .unwrap();
            let end = old_offsets[old_range.end]
                .checked_add_signed(shift)
                .unwrap();
            let replacement =
                &operation.new[new_offsets[new_range.start]..new_offsets[new_range.end]];
            let mut updated = current.clone();
            updated.replace_range(start..end, replacement);
            let new_end = start + replacement.len();
            let op = Operation {
                id: format!("{}:{index}", operation.id),
                old: current,
                new: updated.clone(),
                revision: operation.revision,
            };
            let delta = new_end as isize - end as isize;
            let affected: Vec<_> = changes
                .iter()
                .filter(|c| {
                    (c.start_byte < end && c.end_byte > start)
                        || (start == end && c.start_byte < start && c.end_byte > start)
                        || (c.start_byte == c.end_byte
                            && c.start_byte >= start
                            && c.start_byte < end)
                })
                .cloned()
                .collect();
            let left = affected
                .iter()
                .map(|c| c.start_byte)
                .min()
                .unwrap_or(start)
                .min(start);
            let right = affected
                .iter()
                .map(|c| c.end_byte)
                .max()
                .unwrap_or(end)
                .max(end);
            let mut versions = vec![Version {
                text: op.old[left..right].into(),
                revision: op.revision - 1,
            }];
            for c in &affected {
                for version in &c.versions {
                    let mut text = op.old[left..right].to_string();
                    text.replace_range(c.start_byte - left..c.end_byte - left, &version.text);
                    if !versions
                        .iter()
                        .any(|v| v.text == text && v.revision == version.revision)
                    {
                        versions.push(Version {
                            text,
                            revision: version.revision,
                        });
                    }
                }
            }
            changes.retain(|c| !affected.iter().any(|a| a.id == c.id));
            for c in &mut changes {
                if c.start_byte >= end {
                    c.start_byte = c.start_byte.checked_add_signed(delta).unwrap();
                    c.end_byte = c.end_byte.checked_add_signed(delta).unwrap();
                }
            }
            let updated_right = right.checked_add_signed(delta).unwrap();
            let latest = op.new[left..updated_right].to_string();
            versions.sort_by_key(|v| v.revision);
            versions.push(Version {
                text: latest,
                revision: op.revision,
            });
            changes.push(Change {
                id: op.id,
                start_byte: left,
                end_byte: updated_right,
                versions,
            });
            current = updated;
            shift += delta;
        }
    }
    changes.sort_by_key(|c| c.start_byte);
    changes
}
#[cfg(test)]
mod tests {
    use super::*;
    fn op(old: &str, new: &str, revision: i64) -> Operation {
        Operation {
            id: revision.to_string(),
            old: old.into(),
            new: new.into(),
            revision,
        }
    }
    #[test]
    fn repeated_unicode_word_changes_keep_all_versions_and_shift() {
        let marks = replay(vec![
            op("Grüße fehla!", "Grüße Fehler!", 1),
            op("Grüße Fehler!", "Grüße Fehlers!", 2),
            op("Grüße Fehlers!", "Neue Grüße Fehlers!", 3),
        ]);
        let mark = marks
            .iter()
            .find(|m| m.versions.last().unwrap().text == "Fehlers")
            .unwrap();
        assert_eq!(
            mark.versions
                .iter()
                .map(|v| v.text.as_str())
                .collect::<Vec<_>>(),
            vec!["fehla", "Fehler", "Fehlers"]
        );
        assert_eq!(mark.start_byte, "Neue Grüße ".len());
    }
    #[test]
    fn deletion_and_insertions_preserve_boundaries() {
        let marks = replay(vec![op("a Grüße b", "a b", 1), op("a b", "a neue b", 2)]);
        assert!(
            marks
                .iter()
                .all(|m| "a neue b".get(m.start_byte..m.end_byte).is_some())
        );
    }
    #[test]
    fn distant_edits_in_one_save_do_not_mark_unchanged_words() {
        let marks = replay(vec![op(
            "fehla bleibt hier und fehla2",
            "Fehler bleibt hier und Fehler2",
            1,
        )]);
        assert_eq!(marks.len(), 2);
        assert_eq!(marks[0].versions.last().unwrap().text, "Fehler");
        assert_eq!(marks[1].versions.last().unwrap().text, "Fehler2");
    }
}
