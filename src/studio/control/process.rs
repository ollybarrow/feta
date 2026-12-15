use super::{fault, update, Control, State, POLL};
use feta::operations::Fault;
use std::{
    process::{Child, Command, ExitStatus},
    sync::atomic::Ordering,
    thread,
};

// Killing only the agent can leave a generator writing into the next revision.
// Start a fresh group per worker so simultaneous component workers are isolated.
fn terminate(child: &mut Child) {
    #[cfg(unix)]
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .output();
    #[cfg(windows)]
    let _ = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &child.id().to_string()])
        .output();
    let _ = child.kill();
    let _ = child.wait();
}

impl Control {
    pub(in super::super) fn execute(
        &self,
        cmd: &mut Command,
        revision: usize,
        role: &str,
        modeler: bool,
    ) -> Result<ExitStatus, Fault> {
        self.check(revision)?;
        if self.expired() {
            return Err(fault("budget", "Studio time budget exhausted"));
        }
        // Reserve one call atomically across all candidates and jobs.
        self.calls
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                (n < self.limit.unwrap_or(usize::MAX)).then_some(n + 1)
            })
            .map_err(|_| fault("budget", "Studio agent call budget exhausted"))?;
        update(&self.root, |s| {
            s.verify(revision)?;
            s.calls = self.calls();
            Ok(())
        })?;
        self.launch(cmd, &format!("{role} agent"), Some(revision), modeler)
    }

    pub(in super::super) fn render(&self, cmd: &mut Command) -> Result<ExitStatus, Fault> {
        // Finish the render of the captured scene even after a direction
        // change. Its views are the reference for the next modeler.
        self.wait(None)?;
        if self.expired() {
            return Err(fault("budget", "Studio time budget exhausted"));
        }
        self.launch(cmd, "Blender", None, false)
    }

    fn launch(
        &self,
        cmd: &mut Command,
        label: &str,
        revision: Option<usize>,
        modeler: bool,
    ) -> Result<ExitStatus, Fault> {
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(cmd, 0);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("could not launch {label}: {e}"))?;
        let result = self.monitor(&mut child, revision, modeler);
        if result.is_err() {
            terminate(&mut child);
        }
        let status = result?;
        self.wait(revision)?;
        Ok(status)
    }

    fn monitor(
        &self,
        child: &mut Child,
        revision: Option<usize>,
        modeler: bool,
    ) -> Result<ExitStatus, Fault> {
        if let Some(revision) = revision.filter(|&n| modeler && n != 0) {
            update(&self.root, |s| {
                s.verify(revision)?;
                s.consumed = revision;
                Ok(())
            })?;
        }
        loop {
            let state = State::read(&self.root)?;
            state.verify(revision.unwrap_or(state.instructions.len()))?;
            if self.expired() {
                return Err(fault("budget", "Studio time budget exhausted"));
            }
            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }
            // Pause takes effect at the next checkpoint. A redirect stops
            // Agent workers immediately and cancel also stops external renders.
            thread::sleep(POLL);
        }
    }
}
