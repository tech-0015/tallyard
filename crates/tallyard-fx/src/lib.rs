//! Exchange rates and conversion.
//!
//! Rates are exact ratios between major units, and conversion is one integer
//! division at the end of the calculation rather than a chain of them. Only
//! pairs the table quotes directly are converted; see [`conversion::convert`]
//! for exactly how far that reaches.

pub mod conversion;
pub mod rate_table;

pub use conversion::{can_convert, convert, convert_with, Conversion};
pub use rate_table::{Rate, RateTable};
