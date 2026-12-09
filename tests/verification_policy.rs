#[path = "../src/verification_policy.rs"]
mod policy;

const CASES: [(bool, bool); 4] = [(false, false), (false, true), (true, false), (true, true)];

#[test]
fn switch_only_requires_real_root() {
    for ((root, manual), expected) in CASES.into_iter().zip([true, false, true, true]) {
        assert_eq!(policy::launch_permitted(root, manual), expected);
    }
}

#[test]
fn readiness_requires_both_console_conditions() {
    for ((active, blocked), expected) in CASES.into_iter().zip([false, false, false, true]) {
        assert_eq!(policy::lock_ready(active, blocked), expected);
    }
}

#[test]
fn unlock_requires_both_results_from_one_attempt() {
    for ((password, account), expected) in CASES.into_iter().zip([false, false, false, true]) {
        assert_eq!(policy::attempt_accepted(password, account), expected);
    }
}
