// Held out of the project and the model transcript.
use pages::ranges;

#[test]
fn holdout() {
    assert_eq!(ranges(&[]), "");
    assert_eq!(ranges(&[7]), "7");
    assert_eq!(ranges(&[1, 3, 4, 8, 9, 10, 11]), "1,3,4,8-11");
}
