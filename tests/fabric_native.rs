use std::path::PathBuf;

use fabric::testrunner::{discover, run_all};

#[test]
fn fabric_native_tests_pass() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let files = discover(&[root.join("tests").join("fabric")], &root).unwrap();
    assert!(files.len() >= 30, "found only {} test files", files.len());
    let summary = run_all(&files, None);
    assert!(summary.ok(), "{}", summary.render());
}
