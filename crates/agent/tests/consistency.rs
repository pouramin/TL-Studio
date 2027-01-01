//! The check after a task: only contradictions the task brought count.

use std::fs;
use tl_agent::tools::{CONSISTENCY_CHECK, Toolbox};

#[tokio::test]
async fn only_new_contradictions_fail_the_check() {
    let dir = std::env::temp_dir().join(format!("tl-consistency-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.js"), "import x from './was-missing';\n").unwrap();

    let mut tools = Toolbox::open(&dir, Box::new(|_| false)).unwrap();
    assert!(!tools.has_checks());
    tools.remember_problems();
    assert!(tools.has_checks());
    let checked = tools.check().await;
    assert!(checked.iter().all(|c| c.passed), "{checked:?}");

    fs::write(
        dir.join("b.js"),
        "\nimport { y } from './a';\nimport z from './gone';\n",
    )
    .unwrap();
    let checked = tools.check().await;
    let found = checked
        .iter()
        .find(|c| c.label == CONSISTENCY_CHECK)
        .unwrap();
    assert!(!found.passed);
    assert!(found.output.contains("./gone"), "{}", found.output);
    assert!(!found.output.contains("was-missing"), "{}", found.output);
    let _ = fs::remove_dir_all(&dir);
}
