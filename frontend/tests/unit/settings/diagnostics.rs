use std::sync::Arc;

use super::*;

#[test]
fn the_summary_names_crashes_only_when_there_are_some() {
    let report = |crashes| Report { lines: Arc::new(vec![String::new(); 1200]), crashes };
    assert_eq!(summary(&report(0)), "1,200 lines");
    assert_eq!(summary(&report(1)), "1 crash, 1,200 lines");
    assert_eq!(summary(&report(3)), "3 crashes, 1,200 lines");
}
