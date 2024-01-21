//! A canonical textual encoding for records.
//!
//! Two parts of the ledger need to agree byte for byte on what a record "is":
//! the digest chain in the audit trail, and the export format. Rather than let
//! each of them invent a serialisation, both go through [`Canon`], which
//! renders a tagged, ordered list of fields as
//! `tag{name=value;name=value}`.
//!
//! Field order is the caller's, not sorted, because the order a record's
//! fields are written in is part of the record's definition and sorting would
//! quietly let two different records collide once a field was renamed.

use core::fmt;

use crate::digest::{Digest, Hasher};
use crate::fault::LedgerError;

/// Characters that carry structure and therefore have to be escaped.
const SPECIAL: [char; 5] = ['\\', ';', '=', '{', '}'];

/// Escape a value so it can appear inside a canonical record.
pub fn escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if SPECIAL.contains(&character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Reverse [`escape`].
pub fn unescape(value: &str) -> Result<String, LedgerError> {
    let mut plain = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            plain.push(character);
            continue;
        }
        match characters.next() {
            Some(escaped) if SPECIAL.contains(&escaped) => plain.push(escaped),
            Some(escaped) => {
                return Err(LedgerError::invalid(format!(
                    "canonical text escapes {escaped:?}, which is not special"
                )))
            }
            None => {
                return Err(LedgerError::invalid(
                    "canonical text ends in a dangling escape",
                ))
            }
        }
    }
    Ok(plain)
}

/// An ordered, tagged list of fields with one fixed rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canon {
    tag: String,
    fields: Vec<(String, String)>,
}

impl Canon {
    /// Start a record with the given tag.
    pub fn new(tag: &str) -> Canon {
        Canon {
            tag: tag.to_string(),
            fields: Vec::new(),
        }
    }

    /// The record's tag.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The fields, in the order they were added.
    pub fn fields(&self) -> &[(String, String)] {
        &self.fields
    }

    /// How many fields the record carries.
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    /// Whether the record carries no fields at all.
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// The first value stored under `name`, if any.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    }

    /// Append a textual field.
    pub fn text(&mut self, name: &str, value: &str) -> &mut Canon {
        self.fields.push((name.to_string(), value.to_string()));
        self
    }

    /// Append a signed integer field.
    pub fn int(&mut self, name: &str, value: i128) -> &mut Canon {
        self.text(name, &value.to_string())
    }

    /// Append an unsigned integer field.
    pub fn uint(&mut self, name: &str, value: u64) -> &mut Canon {
        self.text(name, &value.to_string())
    }

    /// Append a flag, rendered as `yes` or `no`.
    pub fn flag(&mut self, name: &str, value: bool) -> &mut Canon {
        self.text(name, if value { "yes" } else { "no" })
    }

    /// Append a whole record as one field's value.
    pub fn nested(&mut self, name: &str, inner: &Canon) -> &mut Canon {
        self.text(name, &inner.render())
    }

    /// The canonical rendering.
    pub fn render(&self) -> String {
        let mut rendered = String::new();
        rendered.push_str(&escape(&self.tag));
        rendered.push('{');
        for (index, (name, value)) in self.fields.iter().enumerate() {
            if index > 0 {
                rendered.push(';');
            }
            rendered.push_str(&escape(name));
            rendered.push('=');
            rendered.push_str(&escape(value));
        }
        rendered.push('}');
        rendered
    }

    /// The digest of the canonical rendering.
    ///
    /// The tag and every name and value are fed in separately rather than
    /// hashing the rendered string, so a value that happens to contain an
    /// escaped separator cannot be confused with a real one.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        hasher.write_str(&self.tag);
        hasher.write_u64(self.fields.len() as u64);
        for (name, value) in &self.fields {
            hasher.write_str(name);
            hasher.write_str(value);
        }
        hasher.finish()
    }

    /// Read a record back from its canonical rendering.
    pub fn parse(text: &str) -> Result<Canon, LedgerError> {
        let malformed = |detail: &str| LedgerError::invalid(format!("canonical text {detail}"));
        if !text.ends_with('}') {
            return Err(malformed("does not end with a closing brace"));
        }
        let body_start =
            find_unescaped(text, '{').ok_or_else(|| malformed("has no opening brace"))?;
        let tag = unescape(&text[..body_start])?;
        let body = &text[body_start + 1..text.len() - 1];

        let mut record = Canon::new(&tag);
        if body.is_empty() {
            return Ok(record);
        }
        for chunk in split_unescaped(body, ';') {
            let split = find_unescaped(&chunk, '=')
                .ok_or_else(|| malformed("has a field without a value"))?;
            let name = unescape(&chunk[..split])?;
            let value = unescape(&chunk[split + 1..])?;
            record.fields.push((name, value));
        }
        Ok(record)
    }
}

impl fmt::Display for Canon {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.render())
    }
}

fn find_unescaped(text: &str, wanted: char) -> Option<usize> {
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
        } else if character == wanted {
            return Some(index);
        }
    }
    None
}

fn split_unescaped(text: &str, separator: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            current.push(character);
            escaped = false;
            continue;
        }
        match character {
            '\\' => {
                current.push(character);
                escaped = true;
            }
            _ if character == separator => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(character),
        }
    }
    parts.push(current);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_renders_its_tag_and_fields_in_order() {
        let mut record = Canon::new("posting");
        record.text("account", "acct:00000001").int("minor", -250);
        assert_eq!(record.render(), "posting{account=acct:00000001;minor=-250}");
    }

    #[test]
    fn an_empty_record_renders_as_empty_braces() {
        assert_eq!(Canon::new("nothing").render(), "nothing{}");
        assert!(Canon::new("nothing").is_empty());
        assert_eq!(Canon::new("nothing").len(), 0);
    }

    #[test]
    fn fields_keep_the_order_they_were_added() {
        let mut record = Canon::new("r");
        record.text("z", "1").text("a", "2");
        assert_eq!(record.render(), "r{z=1;a=2}");
    }

    #[test]
    fn flags_render_as_yes_and_no() {
        let mut record = Canon::new("r");
        record.flag("open", true).flag("closed", false);
        assert_eq!(record.render(), "r{open=yes;closed=no}");
    }

    #[test]
    fn unsigned_and_signed_integers_both_render() {
        let mut record = Canon::new("r");
        record.uint("seq", 12).int("delta", -3);
        assert_eq!(record.render(), "r{seq=12;delta=-3}");
    }

    #[test]
    fn a_field_can_be_read_back_by_name() {
        let mut record = Canon::new("r");
        record.text("a", "1").text("b", "2");
        assert_eq!(record.get("b"), Some("2"));
        assert_eq!(record.get("c"), None);
    }

    #[test]
    fn reading_a_repeated_name_finds_the_first() {
        let mut record = Canon::new("r");
        record.text("a", "1").text("a", "2");
        assert_eq!(record.get("a"), Some("1"));
        assert_eq!(record.len(), 2);
    }

    #[test]
    fn separators_inside_a_value_are_escaped() {
        let mut record = Canon::new("r");
        record.text("note", "a;b=c");
        assert_eq!(record.render(), "r{note=a\\;b\\=c}");
    }

    #[test]
    fn braces_and_backslashes_inside_a_value_are_escaped() {
        let mut record = Canon::new("r");
        record.text("note", "{x}\\");
        assert_eq!(record.render(), "r{note=\\{x\\}\\\\}");
    }

    #[test]
    fn escaping_leaves_ordinary_text_alone() {
        assert_eq!(escape("plain text 123"), "plain text 123");
    }

    #[test]
    fn escaping_round_trips() {
        for value in ["", "plain", "a;b", "a=b", "{}", "\\", "a\\;b"] {
            assert_eq!(unescape(&escape(value)).unwrap(), value);
        }
    }

    #[test]
    fn a_dangling_escape_is_refused() {
        assert!(unescape("abc\\").is_err());
    }

    #[test]
    fn escaping_something_ordinary_is_refused() {
        assert!(unescape("a\\b").is_err());
    }

    #[test]
    fn a_record_round_trips_through_its_rendering() {
        let mut record = Canon::new("entry");
        record
            .text("ref", "invoice/001")
            .int("amount", -1_250)
            .flag("posted", true);
        let parsed = Canon::parse(&record.render()).unwrap();
        assert_eq!(parsed, record);
    }

    #[test]
    fn a_record_with_escaped_values_round_trips() {
        let mut record = Canon::new("entry");
        record.text("memo", "paid; in {full} = yes\\no");
        let parsed = Canon::parse(&record.render()).unwrap();
        assert_eq!(parsed.get("memo"), record.get("memo"));
    }

    #[test]
    fn an_empty_record_round_trips() {
        let parsed = Canon::parse("nothing{}").unwrap();
        assert_eq!(parsed.tag(), "nothing");
        assert!(parsed.is_empty());
    }

    #[test]
    fn parsing_refuses_a_missing_closing_brace() {
        assert!(Canon::parse("r{a=1").is_err());
    }

    #[test]
    fn parsing_refuses_a_missing_opening_brace() {
        assert!(Canon::parse("ra=1}").is_err());
    }

    #[test]
    fn parsing_refuses_a_field_without_a_value() {
        assert!(Canon::parse("r{a}").is_err());
    }

    #[test]
    fn a_nested_record_survives_as_one_field() {
        let mut inner = Canon::new("line");
        inner.text("account", "acct:00000002").int("minor", 500);
        let mut outer = Canon::new("entry");
        outer.text("ref", "x").nested("line", &inner);
        let parsed = Canon::parse(&outer.render()).unwrap();
        let recovered = Canon::parse(parsed.get("line").unwrap()).unwrap();
        assert_eq!(recovered, inner);
    }

    #[test]
    fn the_digest_is_reproducible() {
        let mut record = Canon::new("r");
        record.text("a", "1");
        let mut same = Canon::new("r");
        same.text("a", "1");
        assert_eq!(record.digest(), same.digest());
    }

    #[test]
    fn reordering_fields_changes_the_digest() {
        let mut forward = Canon::new("r");
        forward.text("a", "1").text("b", "2");
        let mut backward = Canon::new("r");
        backward.text("b", "2").text("a", "1");
        assert_ne!(forward.digest(), backward.digest());
    }

    #[test]
    fn the_tag_takes_part_in_the_digest() {
        let mut left = Canon::new("one");
        left.text("a", "1");
        let mut right = Canon::new("two");
        right.text("a", "1");
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn a_field_boundary_cannot_be_forged_from_a_value() {
        let mut split = Canon::new("r");
        split.text("a", "1").text("b", "2");
        let mut joined = Canon::new("r");
        joined.text("a", "1;b=2");
        assert_ne!(split.digest(), joined.digest());
    }

    #[test]
    fn display_matches_the_rendering() {
        let mut record = Canon::new("r");
        record.text("a", "1");
        assert_eq!(record.to_string(), record.render());
    }

    #[test]
    fn a_tag_containing_a_brace_still_round_trips() {
        let mut record = Canon::new("odd{tag");
        record.text("a", "1");
        let parsed = Canon::parse(&record.render()).unwrap();
        assert_eq!(parsed.tag(), "odd{tag");
    }
}
