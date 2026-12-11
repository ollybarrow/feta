// The tests need executables that accept Codex and Blender's real arguments.
// Relaunch this integration test as a helper while preserving stdin and cwd.
use std::{
    env,
    path::Path,
    process::{self, Command},
};
fn main() {
    let mut args = env::args();
    let binary = args.next().unwrap();
    let kind = Path::new(&binary).file_stem().unwrap();
    let result = Command::new(env::var_os("FETA_TEST_DRIVER").unwrap())
        .args(["--exact", "mock_studio_tool", "--ignored", "--nocapture"])
        .env("FETA_TEST_TOOL", kind)
        .env("FETA_TEST_ARGS", args.collect::<Vec<_>>().join("\n"))
        .status()
        .unwrap();
    process::exit(result.code().unwrap_or(1));
}
