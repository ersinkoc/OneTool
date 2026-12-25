use pages::ranges;

const RUN: &str = "1-3,5";
const PAIR: &str = "1,2,4";

#[test]
fn joins_a_run() {
    assert_eq!(ranges(&[1, 2, 3, 5]), RUN);
}

#[test]
fn keeps_a_pair() {
    assert_eq!(ranges(&[1, 2, 4]), PAIR);
}
