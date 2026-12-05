use super::*;
use crate::FragmentKind;

#[test]
fn a_block_of_steps_is_written_with_one_of_its_words() {
    // Every word starts a block of its own or carries one on.
    let starts: Vec<&str> = StepWord::NAMES
        .iter()
        .filter(|w| FragmentKind::of(StepWord::parse(w).unwrap()).is_some())
        .copied()
        .collect();
    let mut kinds = FragmentKind::NAMES.to_vec();
    kinds.sort_unstable();
    let mut sorted = starts.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, kinds);
    assert_eq!(StepWord::parse("par"), Some(StepWord::Parallel));
    assert_eq!(StepWord::parse("if").map(StepWord::name), Some("when"));
    assert_eq!(FragmentKind::of(StepWord::Else), None);
}
