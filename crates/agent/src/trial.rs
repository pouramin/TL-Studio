//! A short task that shows whether a model can do the agent's work: read a
//! file with a tool, change it, and write another.

use crate::tools::Toolbox;
use crate::{Conversation, End, Limits, run};
use std::fs;
use std::path::Path;

pub const TASK: &str = "Change the port in settings.txt to 8080, leaving the rest as it is. \
    Then create a file done.txt that holds only the word done. Use your tools; do not ask anything.";
const BEFORE: &str = "name = demo\nport = 3000\nmode = test\n";

/// Puts the files of the task in an empty folder.
pub fn prepare(dir: &Path) -> Result<(), String> {
    fs::write(dir.join("settings.txt"), BEFORE).map_err(|e| e.to_string())
}

/// What is wrong with the folder after the task, if anything.
pub fn verify(dir: &Path) -> Result<(), String> {
    let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap_or_default();
    if read("settings.txt").trim() != BEFORE.replace("3000", "8080").trim() {
        return Err("it did not change the file correctly".into());
    }
    if read("done.txt").trim() != "done" {
        return Err("it did not create the second file".into());
    }
    Ok(())
}

/// Runs the task and judges it by the files, not by what the model says.
/// Returns the tokens used.
pub async fn trial(conversation: &mut impl Conversation, dir: &Path) -> Result<u64, String> {
    // Nothing may be run: the task needs no commands.
    let mut tools = Toolbox::open(dir, Box::new(|_| false))?;
    let limits = Limits {
        turns: 8,
        tokens: 80_000,
    };
    let outcome = run(conversation, &mut tools, limits, |_| {}).await?;
    verify(dir)?;
    match outcome.end {
        End::Done => Ok(outcome.usage.total()),
        End::Stopped(why) => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_result_passes() {
        let dir = std::env::temp_dir().join(format!("tl-trial-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        prepare(&dir).unwrap();
        assert!(verify(&dir).is_err());
        fs::write(dir.join("settings.txt"), BEFORE.replace("3000", "8080")).unwrap();
        assert!(verify(&dir).is_err());
        fs::write(dir.join("done.txt"), "done\n").unwrap();
        assert!(verify(&dir).is_ok());
        fs::remove_dir_all(&dir).unwrap();
    }
}
