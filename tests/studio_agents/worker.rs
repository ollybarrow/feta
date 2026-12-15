//! Stand-in executable for a single sequential sketch. Record the real stdin
//! and argv at the process boundary and return each prewritten answer verbatim.
use std::{
    env, fs,
    io::{self, Read, Write},
    path::PathBuf,
};

fn main() {
    let fixture = PathBuf::from(env::var_os("FETA_TEST_HOME").unwrap());
    let role = ["surveyor", "author", "reviewer"]
        .into_iter()
        .find(|role| !fixture.join(format!("{role}.stdin")).exists())
        .expect("unexpected retry");
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input).unwrap();
    fs::write(fixture.join(format!("{role}.stdin")), input).unwrap();
    let arguments = env::args().skip(1).collect::<Vec<_>>().join("\n");
    fs::write(fixture.join(format!("{role}.args")), arguments).unwrap();
    if role == "author" {
        fs::write(
            "scene.json",
            r#"{"version":1,"name":"Block","parts":[{"name":"body","shape":{"type":"box","center":[0,0.5,0],"size":[1,1,1]}}]}"#,
        )
        .unwrap();
        fs::write("REBUILD.md", "Run feta build scene.json -o model.glb.").unwrap();
    }
    let answer = fs::read(fixture.join(format!("{role}.reply"))).unwrap();
    io::stdout().write_all(&answer).unwrap();
}
