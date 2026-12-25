//! Standalone example compiled by the desktop tour. The three cases
//! cover mixed values, a filter with no matches and an empty input.

fn sum_even(numbers: &[i32]) -> i32 {
    numbers.iter().filter(|n| *n % 2 == 0).sum()
}

#[test]
fn mixed_numbers() {
    assert_eq!(sum_even(&[1, 2, 3, 4]), 6);
}

#[test]
fn only_odd_numbers() {
    assert_eq!(sum_even(&[1, 3, 5]), 0);
}

#[test]
fn empty_input() {
    assert_eq!(sum_even(&[]), 0);
}
