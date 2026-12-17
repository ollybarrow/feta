use super::{fs, Agent, Duration, Fault, Instant, Path, PathBuf};

pub(super) const USAGE: &str = r#"feta ideas BRIEF [-o NEW_DIR] [--count 2..4]
    [--agent codex|claude | --agent-command PATH] [--model NAME] [--max-seconds N]
feta ideas BRIEF --collect DIR [-o NEW_DIR] [--count 2..4]

Run independent agents in parallel for rough 3D concepts. Defaults to three
agents, 180 seconds shared across calls and a new out/ideas-* directory.
Use --collect to build numbered replies (01.json, 02.json, ...) from chat
agents without starting more processes. Open index.html to compare drafts.
Aliases: /ideas and */ideas. See docs/ideas.md."#;

pub(super) enum Source {
    Agents(Agent, u64),
    Replies(PathBuf),
}

pub(super) struct Options<'a> {
    pub(super) brief: &'a str,
    pub(super) count: usize,
    pub(super) output: Option<&'a Path>,
    pub(super) source: Source,
}

impl<'a> Options<'a> {
    pub(super) fn parse(args: &'a [String]) -> Result<Self, Fault> {
        let (brief, flags) = args.split_first().ok_or(USAGE)?;
        if brief.trim().is_empty() || brief.starts_with('-') {
            return Err(USAGE.into());
        }
        let (mut output, mut count, mut seconds, mut collect) = (None, None, None, None);
        let (mut provider, mut model, mut command) = (None, None, None);
        let mut flags = flags.iter();
        while let Some(flag) = flags.next() {
            let value = flags
                .next()
                .filter(|v| !v.trim().is_empty())
                .ok_or(USAGE)?
                .as_str();
            match flag.as_str() {
                "-o" if output.is_none() => output = Some(Path::new(value)),
                "--count" if count.is_none() => {
                    count = Some(
                        value
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (2..=4).contains(n))
                            .ok_or("--count expects 2, 3 or 4 prototypes")?,
                    );
                }
                "--max-seconds" if seconds.is_none() => {
                    seconds = Some(
                        value
                            .parse::<u64>()
                            .ok()
                            .filter(|&n| {
                                n > 0
                                    && Instant::now().checked_add(Duration::from_secs(n)).is_some()
                            })
                            .ok_or("--max-seconds expects a positive time budget")?,
                    );
                }
                "--agent" if provider.is_none() => provider = Some(value),
                "--agent-command" if command.is_none() => command = Some(value),
                "--model" if model.is_none() => model = Some(value),
                "--collect" if collect.is_none() => collect = Some(PathBuf::from(value)),
                _ => return Err(USAGE.into()),
            }
        }
        let source = if let Some(dir) = collect {
            if provider.is_some() || command.is_some() || model.is_some() || seconds.is_some() {
                return Err("--collect cannot be combined with agent options".into());
            }
            if !dir.is_dir() {
                return Err("expected an existing directory of numbered replies".into());
            }
            Source::Replies(dir)
        } else {
            Source::Agents(
                Agent::resolve(provider, model, command)?,
                seconds.unwrap_or(180),
            )
        };
        Ok(Self {
            brief,
            count: count.unwrap_or(3),
            output,
            source,
        })
    }
}

pub(super) fn reserve(output: Option<&Path>) -> Result<PathBuf, Fault> {
    if let Some(path) = output {
        let dest = std::env::current_dir()?.join(path);
        fs::create_dir_all(dest.parent().ok_or("choose a new ideas directory")?)?;
        fs::create_dir(&dest)
            .map_err(|e| format!("could not create new directory {}: {e}", dest.display()))?;
        Ok(dest.canonicalize()?)
    } else {
        fs::create_dir_all("out")?;
        Ok(tempfile::Builder::new()
            .prefix("ideas-")
            .tempdir_in("out")?
            .keep()
            .canonicalize()?)
    }
}
