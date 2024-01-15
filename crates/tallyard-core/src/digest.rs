//! A stable 128-bit fingerprint used everywhere the ledger needs to say
//! "these two things are the same".
//!
//! The hash is FNV-1a widened to 128 bits. It is not a cryptographic hash and
//! is not meant to be one; what it *is* meant to be is fixed forever, so that
//! a digest written into an audit trail in 2024 still reproduces in 2026 from
//! the same inputs. That rules out anything from the standard library, whose
//! hashers are explicitly allowed to change between releases and are seeded
//! per process.
//!
//! Every write is length-framed. Without framing, hashing `"ab"` then `"c"`
//! would land on the same state as hashing `"a"` then `"bc"`, and two entries
//! with different field boundaries would collide.

use core::fmt;

const OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

/// A 128-bit fingerprint.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Digest(u128);

impl Digest {
    /// The digest of no input at all.
    pub const EMPTY: Digest = Digest(OFFSET_BASIS);

    /// Wrap a raw value.
    pub const fn from_raw(value: u128) -> Digest {
        Digest(value)
    }

    /// The raw value.
    pub const fn raw(&self) -> u128 {
        self.0
    }

    /// The full 32-character lower-case hexadecimal form.
    pub fn hex(&self) -> String {
        format!("{:032x}", self.0)
    }

    /// The first twelve hexadecimal characters, for logs and reports.
    pub fn short(&self) -> String {
        self.hex()[..12].to_string()
    }

    /// Fingerprint a single string.
    pub fn of_str(text: &str) -> Digest {
        let mut hasher = Hasher::new();
        hasher.write_str(text);
        hasher.finish()
    }

    /// Fingerprint a sequence of digests, order-sensitively.
    pub fn of_all(parts: &[Digest]) -> Digest {
        let mut hasher = Hasher::new();
        for part in parts {
            hasher.write_digest(*part);
        }
        hasher.finish()
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.hex())
    }
}

impl fmt::Debug for Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Digest({})", self.short())
    }
}

/// Accumulates a [`Digest`] from a sequence of length-framed writes.
#[derive(Clone, Debug)]
pub struct Hasher {
    state: u128,
}

impl Hasher {
    /// A hasher that has consumed nothing.
    pub fn new() -> Hasher {
        Hasher {
            state: OFFSET_BASIS,
        }
    }

    fn absorb(&mut self, byte: u8) {
        self.state ^= u128::from(byte);
        self.state = self.state.wrapping_mul(PRIME);
    }

    /// Feed a length-framed byte run.
    pub fn write_bytes(&mut self, bytes: &[u8]) -> &mut Hasher {
        self.write_len(bytes.len() as u64);
        for byte in bytes {
            self.absorb(*byte);
        }
        self
    }

    fn write_len(&mut self, length: u64) {
        for byte in length.to_be_bytes() {
            self.absorb(byte);
        }
    }

    /// Feed a length-framed string.
    pub fn write_str(&mut self, text: &str) -> &mut Hasher {
        self.write_bytes(text.as_bytes())
    }

    /// Feed an unsigned integer.
    pub fn write_u64(&mut self, value: u64) -> &mut Hasher {
        self.write_bytes(&value.to_be_bytes())
    }

    /// Feed a signed 128-bit integer, which is how amounts arrive.
    pub fn write_i128(&mut self, value: i128) -> &mut Hasher {
        self.write_bytes(&value.to_be_bytes())
    }

    /// Feed a single byte, framed like everything else.
    pub fn write_u8(&mut self, value: u8) -> &mut Hasher {
        self.write_bytes(&[value])
    }

    /// Feed a flag.
    pub fn write_bool(&mut self, value: bool) -> &mut Hasher {
        self.write_u8(u8::from(value))
    }

    /// Feed an already-computed digest.
    pub fn write_digest(&mut self, digest: Digest) -> &mut Hasher {
        self.write_bytes(&digest.raw().to_be_bytes())
    }

    /// The digest of everything fed so far.
    pub fn finish(&self) -> Digest {
        Digest(self.state)
    }
}

impl Default for Hasher {
    fn default() -> Hasher {
        Hasher::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_hasher_finishes_at_the_empty_digest() {
        assert_eq!(Hasher::new().finish(), Digest::EMPTY);
    }

    #[test]
    fn the_same_input_always_produces_the_same_digest() {
        assert_eq!(Digest::of_str("posting"), Digest::of_str("posting"));
    }

    #[test]
    fn different_input_produces_a_different_digest() {
        assert_ne!(Digest::of_str("posting"), Digest::of_str("postings"));
    }

    #[test]
    fn framing_separates_runs_that_would_otherwise_concatenate() {
        let mut split_early = Hasher::new();
        split_early.write_str("a").write_str("bc");
        let mut split_late = Hasher::new();
        split_late.write_str("ab").write_str("c");
        assert_ne!(split_early.finish(), split_late.finish());
    }

    #[test]
    fn an_empty_write_still_changes_the_state() {
        let mut hasher = Hasher::new();
        hasher.write_str("");
        assert_ne!(hasher.finish(), Digest::EMPTY);
    }

    #[test]
    fn hex_is_thirty_two_lower_case_characters() {
        let hex = Digest::of_str("x").hex();
        assert_eq!(hex.len(), 32);
        assert!(hex.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(hex.chars().all(|c| !c.is_ascii_uppercase()));
    }

    #[test]
    fn the_short_form_is_the_hex_prefix() {
        let digest = Digest::of_str("shorten me");
        assert_eq!(digest.short(), digest.hex()[..12]);
    }

    #[test]
    fn a_small_value_is_zero_padded() {
        assert_eq!(
            Digest::from_raw(1).hex(),
            "00000000000000000000000000000001"
        );
    }

    #[test]
    fn display_matches_the_hex_form() {
        let digest = Digest::of_str("display");
        assert_eq!(digest.to_string(), digest.hex());
    }

    #[test]
    fn debug_shows_the_short_form() {
        let digest = Digest::of_str("debug");
        assert_eq!(format!("{digest:?}"), format!("Digest({})", digest.short()));
    }

    #[test]
    fn a_raw_value_round_trips() {
        let raw = 0x0123_4567_89ab_cdef_0123_4567_89ab_cdefu128;
        assert_eq!(Digest::from_raw(raw).raw(), raw);
    }

    #[test]
    fn combining_digests_is_order_sensitive() {
        let first = Digest::of_str("first");
        let second = Digest::of_str("second");
        assert_ne!(
            Digest::of_all(&[first, second]),
            Digest::of_all(&[second, first])
        );
    }

    #[test]
    fn combining_nothing_is_the_empty_digest() {
        assert_eq!(Digest::of_all(&[]), Digest::EMPTY);
    }

    #[test]
    fn integers_of_different_widths_do_not_collide() {
        let mut wide = Hasher::new();
        wide.write_i128(7);
        let mut narrow = Hasher::new();
        narrow.write_u64(7);
        assert_ne!(wide.finish(), narrow.finish());
    }

    #[test]
    fn a_negative_amount_differs_from_its_magnitude() {
        let mut negative = Hasher::new();
        negative.write_i128(-250);
        let mut positive = Hasher::new();
        positive.write_i128(250);
        assert_ne!(negative.finish(), positive.finish());
    }

    #[test]
    fn booleans_hash_as_single_bytes() {
        let mut flag = Hasher::new();
        flag.write_bool(true);
        let mut byte = Hasher::new();
        byte.write_u8(1);
        assert_eq!(flag.finish(), byte.finish());
    }

    #[test]
    fn writes_chain() {
        let mut chained = Hasher::new();
        chained.write_str("a").write_u64(2).write_bool(false);
        let mut stepwise = Hasher::new();
        stepwise.write_str("a");
        stepwise.write_u64(2);
        stepwise.write_bool(false);
        assert_eq!(chained.finish(), stepwise.finish());
    }

    #[test]
    fn finishing_twice_reports_the_same_digest() {
        let mut hasher = Hasher::new();
        hasher.write_str("idempotent");
        assert_eq!(hasher.finish(), hasher.finish());
    }

    #[test]
    fn digests_sort_by_their_raw_value() {
        let mut digests = [Digest::from_raw(9), Digest::from_raw(2)];
        digests.sort();
        assert_eq!(digests[0].raw(), 2);
    }

    #[test]
    fn the_empty_digest_is_the_documented_basis() {
        assert_eq!(Digest::EMPTY.raw(), OFFSET_BASIS);
    }
}
