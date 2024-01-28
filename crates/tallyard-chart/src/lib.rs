//! The chart of accounts: what accounts exist, how they nest, and the named
//! rules that say which pair a routine transaction touches.
//!
//! The chart is the only place that decides whether an account may be posted
//! to. Everything downstream asks it rather than deciding for itself.

pub mod chart_code;
pub mod chart_rule;
pub mod chart_tree;

pub use chart_code::AccountCode;
pub use chart_rule::{PostingRule, ResolvedRule, RuleBook};
pub use chart_tree::{Account, Chart};
