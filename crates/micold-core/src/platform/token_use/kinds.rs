//! Token counts of the four kinds the API reports, the two cache writes apart.

use serde::{Deserialize, Serialize};

/// Token counts of requests. All sums are exact integers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kinds {
    pub input: u64,
    pub write_5m: u64,
    pub write_1h: u64,
    pub read: u64,
    pub output: u64,
}

impl Kinds {
    /// Sum of all five.
    pub fn total(&self) -> u64 {
        self.input + self.write_5m + self.write_1h + self.read + self.output
    }

    /// The price-weighted figure, in thousandths of a token.
    pub fn weighted(&self) -> u64 {
        1_000 * self.input
            + 1_250 * self.write_5m
            + 2_000 * self.write_1h
            + 100 * self.read
            + 5_000 * self.output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_is_the_sum_of_all_five() {
        let k = Kinds {
            input: 1,
            write_5m: 2,
            write_1h: 4,
            read: 8,
            output: 16,
        };
        assert_eq!(k.total(), 31);
    }

    #[test]
    fn weighted_counts_each_kind_by_its_price() {
        // contracts/analysis.md §3: 2,000 written for 1 hour + 2,000 read = 4,200 tokens.
        let k = Kinds {
            write_1h: 2_000,
            read: 2_000,
            ..Kinds::default()
        };
        assert_eq!(k.weighted(), 4_200_000);
        let each = Kinds {
            input: 1,
            write_5m: 1,
            write_1h: 1,
            read: 1,
            output: 1,
        };
        assert_eq!(each.weighted(), 1_000 + 1_250 + 2_000 + 100 + 5_000);
    }
}
