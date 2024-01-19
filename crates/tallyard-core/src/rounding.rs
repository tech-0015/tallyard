//! Rounding modes and exact proportional allocation.
//!
//! Money is stored in minor units, so any time the ledger divides — a fee of
//! seven and a half basis points, a payment split three ways — something has
//! to happen to the fraction that will not fit. Leaving that choice implicit
//! is how a ledger ends up a cent out, so every dividing operation in the
//! workspace takes a [`Rounding`] and no operation has a default.

use core::cmp::Ordering;
use core::fmt;

use crate::fault::LedgerError;

/// What to do with the part of a quotient that will not fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rounding {
    /// Discard the fraction, moving toward zero.
    TowardZero,
    /// Always move away from zero when there is any fraction at all.
    AwayFromZero,
    /// Move toward negative infinity.
    Floor,
    /// Move toward positive infinity.
    Ceiling,
    /// Nearest, with an exact half moving away from zero.
    HalfUp,
    /// Nearest, with an exact half moving toward zero.
    HalfDown,
    /// Nearest, with an exact half moving to the even neighbour.
    HalfEven,
}

impl Rounding {
    /// The wire-stable name of this mode.
    pub fn label(&self) -> &'static str {
        match self {
            Rounding::TowardZero => "toward_zero",
            Rounding::AwayFromZero => "away_from_zero",
            Rounding::Floor => "floor",
            Rounding::Ceiling => "ceiling",
            Rounding::HalfUp => "half_up",
            Rounding::HalfDown => "half_down",
            Rounding::HalfEven => "half_even",
        }
    }

    /// Read a mode back from its label.
    pub fn parse(text: &str) -> Result<Rounding, LedgerError> {
        for mode in Rounding::all() {
            if mode.label() == text {
                return Ok(*mode);
            }
        }
        Err(LedgerError::invalid(format!("unknown rounding {text:?}")))
    }

    /// Every mode, in declaration order.
    pub fn all() -> &'static [Rounding] {
        &[
            Rounding::TowardZero,
            Rounding::AwayFromZero,
            Rounding::Floor,
            Rounding::Ceiling,
            Rounding::HalfUp,
            Rounding::HalfDown,
            Rounding::HalfEven,
        ]
    }

    /// Whether the mode looks at how big the fraction is.
    ///
    /// The three directed modes do not — they only look at the sign — which
    /// is what makes them cheap to reason about when the exact quotient is
    /// not representable at all.
    pub fn is_nearest(&self) -> bool {
        matches!(
            self,
            Rounding::HalfUp | Rounding::HalfDown | Rounding::HalfEven
        )
    }

    /// Divide `numerator` by `denominator`, applying this mode.
    ///
    /// The denominator may be negative; the sign is normalised onto the
    /// numerator first, so `Floor` always means toward negative infinity in
    /// terms of the true quotient rather than in terms of the operands.
    pub fn divide(&self, numerator: i128, denominator: i128) -> Result<i128, LedgerError> {
        if denominator == 0 {
            return Err(LedgerError::invalid("division by zero"));
        }
        let (numerator, denominator) = if denominator < 0 {
            (
                numerator.checked_neg().ok_or(LedgerError::AmountOverflow)?,
                denominator
                    .checked_neg()
                    .ok_or(LedgerError::AmountOverflow)?,
            )
        } else {
            (numerator, denominator)
        };

        let quotient = numerator / denominator;
        let remainder = numerator % denominator;
        if remainder == 0 {
            return Ok(quotient);
        }

        let negative = remainder < 0;
        // Comparing `|remainder|` against `denominator - |remainder|` answers
        // "is the fraction more than a half?" without ever doubling anything,
        // so no intermediate can overflow.
        let magnitude = remainder.unsigned_abs();
        let complement = denominator.unsigned_abs() - magnitude;
        let half = magnitude.cmp(&complement);

        let step_away = match self {
            Rounding::TowardZero => false,
            Rounding::AwayFromZero => true,
            Rounding::Floor => negative,
            Rounding::Ceiling => !negative,
            Rounding::HalfUp => half != Ordering::Less,
            Rounding::HalfDown => half == Ordering::Greater,
            Rounding::HalfEven => match half {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => quotient % 2 != 0,
            },
        };

        if !step_away {
            return Ok(quotient);
        }
        let step = if negative { -1 } else { 1 };
        quotient
            .checked_add(step)
            .ok_or(LedgerError::AmountOverflow)
    }
}

impl fmt::Display for Rounding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.label())
    }
}

/// Split `total` across `weights` so that the parts sum back to `total`.
///
/// Each part gets its truncated proportional share first. That always leaves
/// a few units unassigned, and those go to the entries whose discarded
/// fraction was largest — the largest-remainder method. Ties go to the
/// earlier entry, so the split depends only on the inputs and never on
/// iteration order.
///
/// Weights must be non-negative and must not all be zero. A zero weight is
/// allowed and always receives nothing, including none of the remainder.
pub fn allocate(total: i128, weights: &[i128]) -> Result<Vec<i128>, LedgerError> {
    if weights.is_empty() {
        return Err(LedgerError::invalid("cannot allocate across no weights"));
    }
    let mut sum: i128 = 0;
    for weight in weights {
        if *weight < 0 {
            return Err(LedgerError::invalid(
                "allocation weights must not be negative",
            ));
        }
        sum = sum
            .checked_add(*weight)
            .ok_or(LedgerError::AmountOverflow)?;
    }
    if sum == 0 {
        return Err(LedgerError::invalid("allocation weights are all zero"));
    }

    let mut parts = Vec::with_capacity(weights.len());
    let mut remainders = Vec::with_capacity(weights.len());
    let mut assigned: i128 = 0;
    for weight in weights {
        let scaled = total
            .checked_mul(*weight)
            .ok_or(LedgerError::AmountOverflow)?;
        let share = scaled / sum;
        let leftover = scaled % sum;
        assigned = assigned
            .checked_add(share)
            .ok_or(LedgerError::AmountOverflow)?;
        parts.push(share);
        remainders.push(leftover.unsigned_abs());
    }

    let shortfall = total
        .checked_sub(assigned)
        .ok_or(LedgerError::AmountOverflow)?;
    if shortfall == 0 {
        return Ok(parts);
    }
    let step: i128 = if shortfall < 0 { -1 } else { 1 };
    let mut order: Vec<usize> = (0..weights.len()).filter(|i| weights[*i] > 0).collect();
    order.sort_by(|left, right| {
        remainders[*right]
            .cmp(&remainders[*left])
            .then(left.cmp(right))
    });

    let mut outstanding = shortfall.unsigned_abs();
    for index in order {
        if outstanding == 0 {
            break;
        }
        parts[index] += step;
        outstanding -= 1;
    }
    if outstanding != 0 {
        return Err(LedgerError::invalid(
            "allocation could not place every unit",
        ));
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exact_division_is_unaffected_by_the_mode() {
        for mode in Rounding::all() {
            assert_eq!(mode.divide(100, 4).unwrap(), 25, "{mode}");
            assert_eq!(mode.divide(-100, 4).unwrap(), -25, "{mode}");
        }
    }

    #[test]
    fn dividing_by_zero_is_refused() {
        assert!(Rounding::HalfUp.divide(1, 0).is_err());
    }

    #[test]
    fn toward_zero_discards_the_fraction_on_both_signs() {
        assert_eq!(Rounding::TowardZero.divide(7, 2).unwrap(), 3);
        assert_eq!(Rounding::TowardZero.divide(-7, 2).unwrap(), -3);
    }

    #[test]
    fn away_from_zero_grows_the_magnitude_on_both_signs() {
        assert_eq!(Rounding::AwayFromZero.divide(7, 2).unwrap(), 4);
        assert_eq!(Rounding::AwayFromZero.divide(-7, 2).unwrap(), -4);
    }

    #[test]
    fn away_from_zero_moves_even_the_smallest_fraction() {
        assert_eq!(Rounding::AwayFromZero.divide(1, 100).unwrap(), 1);
        assert_eq!(Rounding::AwayFromZero.divide(-1, 100).unwrap(), -1);
    }

    #[test]
    fn floor_moves_toward_negative_infinity() {
        assert_eq!(Rounding::Floor.divide(7, 2).unwrap(), 3);
        assert_eq!(Rounding::Floor.divide(-7, 2).unwrap(), -4);
    }

    #[test]
    fn ceiling_moves_toward_positive_infinity() {
        assert_eq!(Rounding::Ceiling.divide(7, 2).unwrap(), 4);
        assert_eq!(Rounding::Ceiling.divide(-7, 2).unwrap(), -3);
    }

    #[test]
    fn half_up_sends_an_exact_half_away_from_zero() {
        assert_eq!(Rounding::HalfUp.divide(5, 2).unwrap(), 3);
        assert_eq!(Rounding::HalfUp.divide(-5, 2).unwrap(), -3);
    }

    #[test]
    fn half_down_sends_an_exact_half_toward_zero() {
        assert_eq!(Rounding::HalfDown.divide(5, 2).unwrap(), 2);
        assert_eq!(Rounding::HalfDown.divide(-5, 2).unwrap(), -2);
    }

    #[test]
    fn half_even_sends_an_exact_half_to_the_even_neighbour() {
        assert_eq!(Rounding::HalfEven.divide(5, 2).unwrap(), 2);
        assert_eq!(Rounding::HalfEven.divide(7, 2).unwrap(), 4);
        assert_eq!(Rounding::HalfEven.divide(-5, 2).unwrap(), -2);
        assert_eq!(Rounding::HalfEven.divide(-7, 2).unwrap(), -4);
    }

    #[test]
    fn the_nearest_modes_agree_when_the_fraction_is_not_a_half() {
        for numerator in [1, 2, 4, 8, 11, -1, -2, -4, -8, -11] {
            let up = Rounding::HalfUp.divide(numerator, 3).unwrap();
            let down = Rounding::HalfDown.divide(numerator, 3).unwrap();
            let even = Rounding::HalfEven.divide(numerator, 3).unwrap();
            assert_eq!(up, down, "numerator {numerator}");
            assert_eq!(up, even, "numerator {numerator}");
        }
    }

    #[test]
    fn a_negative_denominator_is_normalised_onto_the_numerator() {
        assert_eq!(Rounding::Floor.divide(7, -2).unwrap(), -4);
        assert_eq!(Rounding::Floor.divide(-7, -2).unwrap(), 3);
        assert_eq!(Rounding::Ceiling.divide(7, -2).unwrap(), -3);
    }

    #[test]
    fn dividing_by_one_is_the_identity() {
        for mode in Rounding::all() {
            assert_eq!(mode.divide(i128::MAX, 1).unwrap(), i128::MAX, "{mode}");
        }
    }

    #[test]
    fn a_huge_denominator_does_not_overflow_the_half_test() {
        let numerator = i128::MAX;
        let denominator = i128::MAX / 2 + 1;
        assert!(Rounding::HalfEven.divide(numerator, denominator).is_ok());
        assert!(Rounding::HalfUp.divide(numerator, denominator).is_ok());
    }

    #[test]
    fn rounding_labels_round_trip() {
        for mode in Rounding::all() {
            assert_eq!(Rounding::parse(mode.label()).unwrap(), *mode);
        }
    }

    #[test]
    fn an_unknown_rounding_label_is_refused() {
        assert!(Rounding::parse("bankers").is_err());
    }

    #[test]
    fn only_the_half_modes_are_nearest() {
        let nearest = Rounding::all()
            .iter()
            .filter(|mode| mode.is_nearest())
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(
            nearest,
            vec![Rounding::HalfUp, Rounding::HalfDown, Rounding::HalfEven]
        );
    }

    #[test]
    fn rounding_display_is_its_label() {
        assert_eq!(Rounding::HalfEven.to_string(), "half_even");
    }

    #[test]
    fn an_even_split_needs_no_remainder() {
        assert_eq!(allocate(100, &[1, 1, 1, 1]).unwrap(), vec![25, 25, 25, 25]);
    }

    #[test]
    fn an_uneven_split_still_sums_to_the_total() {
        let parts = allocate(100, &[1, 1, 1]).unwrap();
        assert_eq!(parts.iter().sum::<i128>(), 100);
        assert_eq!(parts, vec![34, 33, 33]);
    }

    #[test]
    fn the_remainder_goes_to_the_largest_discarded_fraction() {
        let parts = allocate(10, &[3, 3, 4]).unwrap();
        assert_eq!(parts.iter().sum::<i128>(), 10);
        assert_eq!(parts, vec![3, 3, 4]);
    }

    #[test]
    fn a_tie_in_the_remainder_goes_to_the_earlier_entry() {
        let parts = allocate(7, &[1, 1, 1]).unwrap();
        assert_eq!(parts, vec![3, 2, 2]);
    }

    #[test]
    fn weights_scale_the_shares() {
        assert_eq!(allocate(90, &[1, 2]).unwrap(), vec![30, 60]);
    }

    #[test]
    fn a_zero_weight_receives_nothing() {
        let parts = allocate(10, &[0, 1, 1, 0]).unwrap();
        assert_eq!(parts, vec![0, 5, 5, 0]);
    }

    #[test]
    fn a_zero_weight_receives_none_of_the_remainder() {
        let parts = allocate(10, &[0, 1, 1, 1]).unwrap();
        assert_eq!(parts[0], 0);
        assert_eq!(parts.iter().sum::<i128>(), 10);
    }

    #[test]
    fn a_negative_total_splits_negatively_and_still_sums() {
        let parts = allocate(-100, &[1, 1, 1]).unwrap();
        assert_eq!(parts.iter().sum::<i128>(), -100);
        assert_eq!(parts, vec![-34, -33, -33]);
    }

    #[test]
    fn a_zero_total_splits_into_nothing() {
        assert_eq!(allocate(0, &[5, 3, 2]).unwrap(), vec![0, 0, 0]);
    }

    #[test]
    fn a_single_weight_takes_everything() {
        assert_eq!(allocate(37, &[9]).unwrap(), vec![37]);
    }

    #[test]
    fn allocating_across_no_weights_is_refused() {
        assert!(allocate(10, &[]).is_err());
    }

    #[test]
    fn allocating_across_only_zero_weights_is_refused() {
        assert!(allocate(10, &[0, 0]).is_err());
    }

    #[test]
    fn a_negative_weight_is_refused() {
        assert!(allocate(10, &[1, -1]).is_err());
    }

    #[test]
    fn allocation_is_reproducible() {
        let first = allocate(1_000_003, &[7, 11, 13, 17]).unwrap();
        let second = allocate(1_000_003, &[7, 11, 13, 17]).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.iter().sum::<i128>(), 1_000_003);
    }

    #[test]
    fn every_part_is_within_one_unit_of_its_exact_share() {
        let total = 1_000i128;
        let weights = [3i128, 5, 7, 11];
        let sum: i128 = weights.iter().sum();
        let parts = allocate(total, &weights).unwrap();
        for (part, weight) in parts.iter().zip(weights.iter()) {
            let exact = total * weight;
            let low = part * sum - exact;
            assert!(low.abs() <= sum, "part {part} is too far from its share");
        }
    }
}
