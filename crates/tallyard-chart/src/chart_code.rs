//! Hierarchical account codes.
//!
//! A code is a run of dot-separated segments — `1000`, `1000.100`,
//! `1000.100.10` — and the dots are load-bearing: a code's parent is its code
//! with the last segment removed, which is what lets the chart be a tree
//! without storing the tree separately from the naming.
//!
//! Ordering compares segment by segment, numerically when both segments are
//! all digits. Plain string ordering would put `1000.10` before `1000.9`, and
//! a trial balance printed in that order looks wrong to everyone who reads it.

use core::cmp::Ordering;
use core::fmt;

use tallyard_core::LedgerError;

/// The most segments a code may have.
pub const MAX_DEPTH: usize = 6;

/// The most characters one segment may have.
pub const MAX_SEGMENT: usize = 8;

/// A dot-separated hierarchical account code.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct AccountCode {
    text: String,
}

impl AccountCode {
    /// Validate and wrap a code.
    ///
    /// Segments are one to [`MAX_SEGMENT`] characters of ASCII digits or
    /// uppercase letters, and there must be at least one and at most
    /// [`MAX_DEPTH`] of them. Empty segments are refused rather than skipped,
    /// so `1000..10` never quietly becomes `1000.10`.
    pub fn new(text: &str) -> Result<AccountCode, LedgerError> {
        if text.is_empty() {
            return Err(LedgerError::invalid("account code is empty"));
        }
        let segments: Vec<&str> = text.split('.').collect();
        if segments.len() > MAX_DEPTH {
            return Err(LedgerError::invalid(format!(
                "account code {text:?} is {} levels deep, past {MAX_DEPTH}",
                segments.len()
            )));
        }
        for segment in &segments {
            if segment.is_empty() {
                return Err(LedgerError::invalid(format!(
                    "account code {text:?} has an empty segment"
                )));
            }
            if segment.len() > MAX_SEGMENT {
                return Err(LedgerError::invalid(format!(
                    "segment {segment:?} is longer than {MAX_SEGMENT} characters"
                )));
            }
            let acceptable = segment
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte.is_ascii_uppercase());
            if !acceptable {
                return Err(LedgerError::invalid(format!(
                    "segment {segment:?} is not digits or upper case letters"
                )));
            }
        }
        Ok(AccountCode {
            text: text.to_string(),
        })
    }

    /// The code as written.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The segments, outermost first.
    pub fn segments(&self) -> Vec<&str> {
        self.text.split('.').collect()
    }

    /// How many segments the code has.
    pub fn depth(&self) -> usize {
        self.text.bytes().filter(|byte| *byte == b'.').count() + 1
    }

    /// Whether this code sits at the top of the chart.
    pub fn is_root(&self) -> bool {
        self.depth() == 1
    }

    /// The code one level up, or `None` for a root.
    pub fn parent(&self) -> Option<AccountCode> {
        let cut = self.text.rfind('.')?;
        Some(AccountCode {
            text: self.text[..cut].to_string(),
        })
    }

    /// Extend this code with one more segment.
    pub fn child(&self, segment: &str) -> Result<AccountCode, LedgerError> {
        AccountCode::new(&format!("{}.{segment}", self.text))
    }

    /// The last segment.
    pub fn leaf(&self) -> &str {
        match self.text.rfind('.') {
            Some(cut) => &self.text[cut + 1..],
            None => &self.text,
        }
    }

    /// Whether `other` sits strictly below this code in the tree.
    pub fn is_ancestor_of(&self, other: &AccountCode) -> bool {
        other.text.len() > self.text.len()
            && other.text.starts_with(&self.text)
            && other.text.as_bytes()[self.text.len()] == b'.'
    }

    /// Whether this code sits strictly below `other`.
    pub fn is_descendant_of(&self, other: &AccountCode) -> bool {
        other.is_ancestor_of(self)
    }

    /// Every ancestor, outermost first, excluding the code itself.
    pub fn ancestors(&self) -> Vec<AccountCode> {
        let mut ancestors = Vec::new();
        let mut current = self.parent();
        while let Some(code) = current {
            current = code.parent();
            ancestors.push(code);
        }
        ancestors.reverse();
        ancestors
    }
}

fn compare_segment(left: &str, right: &str) -> Ordering {
    let numeric = |segment: &str| segment.bytes().all(|byte| byte.is_ascii_digit());
    if numeric(left) && numeric(right) {
        match left.len().cmp(&right.len()) {
            Ordering::Equal => left.cmp(right),
            other => other,
        }
    } else {
        left.cmp(right)
    }
}

impl Ord for AccountCode {
    fn cmp(&self, other: &AccountCode) -> Ordering {
        let mine = self.segments();
        let theirs = other.segments();
        for (left, right) in mine.iter().zip(theirs.iter()) {
            match compare_segment(left, right) {
                Ordering::Equal => continue,
                other => return other,
            }
        }
        mine.len().cmp(&theirs.len())
    }
}

impl PartialOrd for AccountCode {
    fn partial_cmp(&self, other: &AccountCode) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for AccountCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

impl fmt::Debug for AccountCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "code{:?}", self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(text: &str) -> AccountCode {
        AccountCode::new(text).unwrap()
    }

    #[test]
    fn a_single_segment_code_is_a_root() {
        let root = code("1000");
        assert!(root.is_root());
        assert_eq!(root.depth(), 1);
        assert_eq!(root.parent(), None);
    }

    #[test]
    fn a_nested_code_reports_its_depth() {
        assert_eq!(code("1000.100.10").depth(), 3);
        assert!(!code("1000.100").is_root());
    }

    #[test]
    fn the_parent_drops_the_last_segment() {
        assert_eq!(code("1000.100.10").parent().unwrap(), code("1000.100"));
        assert_eq!(code("1000.100").parent().unwrap(), code("1000"));
    }

    #[test]
    fn a_child_extends_the_code() {
        assert_eq!(code("1000").child("100").unwrap(), code("1000.100"));
    }

    #[test]
    fn a_child_with_a_bad_segment_is_refused() {
        assert!(code("1000").child("").is_err());
        assert!(code("1000").child("a1").is_err());
    }

    #[test]
    fn the_leaf_is_the_last_segment() {
        assert_eq!(code("1000.100.10").leaf(), "10");
        assert_eq!(code("1000").leaf(), "1000");
    }

    #[test]
    fn segments_come_back_outermost_first() {
        assert_eq!(code("1000.100.10").segments(), vec!["1000", "100", "10"]);
    }

    #[test]
    fn an_empty_code_is_refused() {
        assert!(AccountCode::new("").is_err());
    }

    #[test]
    fn an_empty_segment_is_refused() {
        assert!(AccountCode::new("1000..10").is_err());
        assert!(AccountCode::new("1000.").is_err());
        assert!(AccountCode::new(".1000").is_err());
    }

    #[test]
    fn a_lower_case_segment_is_refused() {
        assert!(AccountCode::new("1000.cash").is_err());
    }

    #[test]
    fn an_upper_case_segment_is_accepted() {
        assert_eq!(code("ASSETS.CASH").depth(), 2);
    }

    #[test]
    fn a_segment_with_punctuation_is_refused() {
        assert!(AccountCode::new("1000.10-1").is_err());
        assert!(AccountCode::new("1000 100").is_err());
    }

    #[test]
    fn an_over_long_segment_is_refused() {
        assert!(AccountCode::new("123456789").is_err());
        assert!(AccountCode::new("12345678").is_ok());
    }

    #[test]
    fn a_code_deeper_than_the_ceiling_is_refused() {
        let deep = ["1"; MAX_DEPTH + 1].join(".");
        assert!(AccountCode::new(&deep).is_err());
        let allowed = ["1"; MAX_DEPTH].join(".");
        assert!(AccountCode::new(&allowed).is_ok());
    }

    #[test]
    fn an_ancestor_is_recognised() {
        assert!(code("1000").is_ancestor_of(&code("1000.100")));
        assert!(code("1000").is_ancestor_of(&code("1000.100.10")));
        assert!(code("1000.100.10").is_descendant_of(&code("1000")));
    }

    #[test]
    fn a_code_is_not_its_own_ancestor() {
        assert!(!code("1000").is_ancestor_of(&code("1000")));
    }

    #[test]
    fn a_shared_prefix_without_a_dot_is_not_an_ancestor() {
        assert!(!code("1000").is_ancestor_of(&code("10001")));
        assert!(!code("100").is_ancestor_of(&code("1000")));
    }

    #[test]
    fn a_deeper_code_is_not_an_ancestor_of_a_shallower_one() {
        assert!(!code("1000.100").is_ancestor_of(&code("1000")));
    }

    #[test]
    fn ancestors_come_back_outermost_first() {
        let ancestors = code("1000.100.10").ancestors();
        assert_eq!(ancestors, vec![code("1000"), code("1000.100")]);
    }

    #[test]
    fn a_root_has_no_ancestors() {
        assert!(code("1000").ancestors().is_empty());
    }

    #[test]
    fn numeric_segments_order_by_value_not_by_text() {
        assert!(code("1000.9") < code("1000.10"));
        assert!(code("1000.2") < code("1000.100"));
    }

    #[test]
    fn a_parent_sorts_before_its_children() {
        assert!(code("1000") < code("1000.100"));
        assert!(code("1000.100") < code("1000.100.10"));
    }

    #[test]
    fn siblings_sort_among_themselves() {
        let mut codes = [code("1000.30"), code("1000.4"), code("1000.200")];
        codes.sort();
        assert_eq!(
            codes.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
            vec!["1000.4", "1000.30", "1000.200"]
        );
    }

    #[test]
    fn different_branches_order_by_their_first_difference() {
        assert!(code("1000.999") < code("2000.1"));
    }

    #[test]
    fn letter_segments_order_lexicographically() {
        assert!(code("ASSETS") < code("EQUITY"));
        assert!(code("ASSETS.BANK") < code("ASSETS.CASH"));
    }

    #[test]
    fn a_numeric_segment_and_a_letter_segment_still_order() {
        let mut codes = [code("1000"), code("ASSETS")];
        codes.sort();
        assert_eq!(codes[0].as_str(), "1000");
    }

    #[test]
    fn a_code_displays_as_written() {
        assert_eq!(code("1000.100").to_string(), "1000.100");
        assert_eq!(format!("{:?}", code("1000")), "code\"1000\"");
    }

    #[test]
    fn codes_compare_by_value() {
        assert_eq!(code("1000.100"), AccountCode::new("1000.100").unwrap());
        assert_ne!(code("1000.100"), code("1000.101"));
    }
}
