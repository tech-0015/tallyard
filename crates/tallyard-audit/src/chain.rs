//! The hash chain that ties audit records together.
//!
//! Each record's link digest covers the link before it as well as the record
//! itself, so changing anything anywhere changes every link from that point
//! on. Checking a whole trail is then one fold, and the first link that does
//! not reproduce is the first record that was touched.
//!
//! This is a tamper-*evidence* mechanism, not a tamper-*proof* one. Whoever
//! can rewrite the records can recompute the chain. What it buys is that a
//! partial edit — one amount, one subject — cannot be made to add up.

use tallyard_core::{Digest, Hasher, LedgerError, SeqNo};

/// The digest of the empty chain.
pub const GENESIS: Digest = Digest::EMPTY;

/// Compute the link that follows `previous` for a record with `content`.
pub fn link(previous: Digest, position: SeqNo, content: Digest) -> Digest {
    let mut hasher = Hasher::new();
    hasher.write_digest(previous);
    hasher.write_u64(position.value());
    hasher.write_digest(content);
    hasher.finish()
}

/// Fold a run of record contents into the head they should produce.
pub fn recompute(contents: &[(SeqNo, Digest)]) -> Digest {
    let mut head = GENESIS;
    for (position, content) in contents {
        head = link(head, *position, *content);
    }
    head
}

/// The first position at which `links` stops agreeing with `contents`.
///
/// Both runs are walked together; the answer is `None` when every link
/// reproduces and the lengths agree.
pub fn first_divergence(contents: &[(SeqNo, Digest)], links: &[Digest]) -> Option<SeqNo> {
    let mut head = GENESIS;
    for (index, (position, content)) in contents.iter().enumerate() {
        head = link(head, *position, *content);
        match links.get(index) {
            Some(recorded) if *recorded == head => continue,
            _ => return Some(*position),
        }
    }
    if links.len() > contents.len() {
        return contents.last().map(|(position, _)| *position);
    }
    None
}

/// Fail unless every link reproduces.
pub fn verify(contents: &[(SeqNo, Digest)], links: &[Digest]) -> Result<Digest, LedgerError> {
    match first_divergence(contents, links) {
        Some(position) => Err(LedgerError::conflict(format!(
            "audit chain diverges at {position}"
        ))),
        None => Ok(recompute(contents)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(seed: &str) -> Digest {
        Digest::of_str(seed)
    }

    fn run(seeds: &[&str]) -> Vec<(SeqNo, Digest)> {
        seeds
            .iter()
            .enumerate()
            .map(|(index, seed)| (SeqNo::new(index as u64 + 1), content(seed)))
            .collect()
    }

    fn links_for(contents: &[(SeqNo, Digest)]) -> Vec<Digest> {
        let mut head = GENESIS;
        contents
            .iter()
            .map(|(position, content)| {
                head = link(head, *position, *content);
                head
            })
            .collect()
    }

    #[test]
    fn an_empty_chain_is_the_genesis_digest() {
        assert_eq!(recompute(&[]), GENESIS);
    }

    #[test]
    fn a_link_depends_on_the_one_before_it() {
        let first = link(GENESIS, SeqNo::new(1), content("a"));
        let second = link(first, SeqNo::new(2), content("b"));
        let detached = link(GENESIS, SeqNo::new(2), content("b"));
        assert_ne!(second, detached);
    }

    #[test]
    fn a_link_depends_on_its_position() {
        assert_ne!(
            link(GENESIS, SeqNo::new(1), content("a")),
            link(GENESIS, SeqNo::new(2), content("a"))
        );
    }

    #[test]
    fn a_link_depends_on_its_content() {
        assert_ne!(
            link(GENESIS, SeqNo::new(1), content("a")),
            link(GENESIS, SeqNo::new(1), content("b"))
        );
    }

    #[test]
    fn recomputing_is_reproducible() {
        let contents = run(&["a", "b", "c"]);
        assert_eq!(recompute(&contents), recompute(&contents));
    }

    #[test]
    fn reordering_records_changes_the_head() {
        assert_ne!(recompute(&run(&["a", "b"])), recompute(&run(&["b", "a"])));
    }

    #[test]
    fn appending_a_record_changes_the_head() {
        assert_ne!(recompute(&run(&["a"])), recompute(&run(&["a", "b"])));
    }

    #[test]
    fn an_untouched_chain_verifies() {
        let contents = run(&["a", "b", "c"]);
        let links = links_for(&contents);
        assert_eq!(verify(&contents, &links).unwrap(), recompute(&contents));
        assert_eq!(first_divergence(&contents, &links), None);
    }

    #[test]
    fn an_empty_chain_verifies() {
        assert_eq!(verify(&[], &[]).unwrap(), GENESIS);
    }

    #[test]
    fn a_changed_record_is_caught_at_its_own_position() {
        let original = run(&["a", "b", "c"]);
        let links = links_for(&original);
        let mut tampered = original.clone();
        tampered[1].1 = content("elsewhere");
        assert_eq!(first_divergence(&tampered, &links), Some(SeqNo::new(2)));
        assert!(verify(&tampered, &links).is_err());
    }

    #[test]
    fn a_change_to_the_first_record_is_caught_first() {
        let original = run(&["a", "b", "c"]);
        let links = links_for(&original);
        let mut tampered = original.clone();
        tampered[0].1 = content("elsewhere");
        assert_eq!(first_divergence(&tampered, &links), Some(SeqNo::new(1)));
    }

    #[test]
    fn a_change_to_the_last_record_is_still_caught() {
        let original = run(&["a", "b", "c"]);
        let links = links_for(&original);
        let mut tampered = original.clone();
        tampered[2].1 = content("elsewhere");
        assert_eq!(first_divergence(&tampered, &links), Some(SeqNo::new(3)));
    }

    #[test]
    fn a_removed_record_is_caught() {
        let original = run(&["a", "b", "c"]);
        let links = links_for(&original);
        let shortened = &original[..2];
        assert_eq!(first_divergence(shortened, &links), Some(SeqNo::new(2)));
    }

    #[test]
    fn an_extra_record_is_caught() {
        let original = run(&["a", "b"]);
        let links = links_for(&original);
        let extended = run(&["a", "b", "c"]);
        assert_eq!(first_divergence(&extended, &links), Some(SeqNo::new(3)));
    }

    #[test]
    fn a_reordering_is_caught_at_the_first_moved_record() {
        let original = run(&["a", "b", "c"]);
        let links = links_for(&original);
        let swapped = run(&["b", "a", "c"]);
        assert_eq!(first_divergence(&swapped, &links), Some(SeqNo::new(1)));
    }

    #[test]
    fn a_recomputed_chain_hides_the_change() {
        let mut tampered = run(&["a", "b", "c"]);
        tampered[1].1 = content("elsewhere");
        let links = links_for(&tampered);
        assert_eq!(first_divergence(&tampered, &links), None);
    }

    #[test]
    fn missing_links_are_caught_at_the_first_gap() {
        let contents = run(&["a", "b", "c"]);
        let links = links_for(&contents);
        assert_eq!(
            first_divergence(&contents, &links[..1]),
            Some(SeqNo::new(2))
        );
    }

    #[test]
    fn the_error_names_the_position_that_diverged() {
        let original = run(&["a", "b"]);
        let links = links_for(&original);
        let mut tampered = original.clone();
        tampered[1].1 = content("x");
        let error = verify(&tampered, &links).unwrap_err();
        assert!(error.to_string().contains('2'), "{error}");
    }
}
