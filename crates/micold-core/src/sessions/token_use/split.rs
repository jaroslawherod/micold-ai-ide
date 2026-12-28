//! Dividing whole tokens by weight (contracts/analysis.md §3).

/// `n` divided by `weights`: the floor of each share, then one more to the largest remainders,
/// ties to the earlier. The shares sum to `n` exactly. With all weights 0 they count as equal.
pub fn split(n: u64, weights: &[u64]) -> Vec<u64> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shares_sum_to_n() {
        // contracts/analysis.md §5: 1,001 by 100 and 300.
        assert_eq!(split(1_001, &[100, 300]), vec![250, 751]);
        // §3: 3,000 by the estimates of an answer and a result.
        assert_eq!(split(3_000, &[300, 2_400]), vec![333, 2_667]);
    }

    #[test]
    fn a_tie_goes_to_the_earlier() {
        assert_eq!(split(1, &[1, 1]), vec![1, 0]);
        assert_eq!(split(5, &[1, 1, 1]), vec![2, 2, 1]);
    }

    #[test]
    fn weights_of_zero_count_as_equal() {
        assert_eq!(split(5, &[0, 0]), vec![3, 2]);
        assert_eq!(split(5, &[0, 10]), vec![0, 5]);
    }

    #[test]
    fn nothing_splits_into_zeros() {
        assert_eq!(split(0, &[3, 4]), vec![0, 0]);
        assert_eq!(split(0, &[0, 0]), vec![0, 0]);
        assert_eq!(split(7, &[]), Vec::<u64>::new());
    }
}
