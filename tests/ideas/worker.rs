use std::{
    env, fs, io,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

fn main() {
    let home = PathBuf::from(env::var_os("FETA_TEST_HOME").unwrap());
    let request = io::read_to_string(io::stdin()).unwrap();
    let ids = ["01", "02", "03"];
    let id = ids
        .into_iter()
        .find(|id| request.contains(&format!(r#""id":"{id}""#)))
        .unwrap();
    fs::write(
        home.join(format!("{id}.cwd")),
        env::current_dir().unwrap().to_str().unwrap(),
    )
    .unwrap();
    fs::write(home.join(format!("{id}.stdin")), request).unwrap();
    if env::var_os("FETA_TEST_BARRIER").is_some() {
        // No worker returns a prototype until the other two have started.
        let start = Instant::now();
        while ids
            .iter()
            .any(|i| !home.join(format!("{i}.stdin")).is_file())
        {
            assert!(start.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(20));
        }
    }
    let reply = fs::read_to_string(home.join(format!("{id}.reply"))).unwrap();
    if id == "02" && env::var_os("FETA_TEST_STALL").is_some() {
        thread::sleep(Duration::from_secs(15));
    }
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.first().map(String::as_str) {
        Some("exec") => {
            assert!(args.windows(2).any(|w| w == ["--sandbox", "read-only"]));
            let i = args
                .iter()
                .position(|a| a == "--output-last-message")
                .unwrap();
            fs::write(&args[i + 1], reply).unwrap();
        }
        Some("-p") => {
            assert!(args.windows(2).any(|w| w == ["--tools", ""]));
            println!(r#"{{"type":"result","subtype":"success","result":{reply:?}}}"#);
        }
        None => println!("{reply}"),
        _ => panic!("unexpected worker arguments"),
    }
}
