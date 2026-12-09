//! How a planned command is actually started.
//!
//! [`ProcessRunner`] is the one embedders use. Tests and previews supply
//! their own [`Runner`] so nothing reaches a real harness.

use std::path::PathBuf;
use std::process::Command;

use crate::{Error, Result};

/// One execution of a harness CLI. No shell is involved.
#[derive(Clone, PartialEq, Eq)]
pub struct Invocation {
    /// The executable, either a name on `PATH` or an absolute path.
    pub program: String,
    /// Arguments, already split. A value that contains spaces stays one argument.
    pub args: Vec<String>,
    /// Working directory. Project scope is resolved by the harness from this
    /// directory. `None` means the caller's working directory.
    pub current_dir: Option<PathBuf>,
}

/// Flags whose following argument is a secret (header or env value). The
/// value is replaced with `***`, the same redaction [`crate::Server`] uses.
const SECRET_FLAGS: [&str; 4] = ["--header", "-H", "-e", "--env"];

impl std::fmt::Debug for Invocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut args = Vec::with_capacity(self.args.len());
        let mut iter = self.args.iter();
        while let Some(arg) = iter.next() {
            if SECRET_FLAGS.contains(&arg.as_str()) {
                args.push(arg.clone());
                args.push("***".to_owned());
                iter.next();
            } else {
                args.push(arg.clone());
            }
        }
        f.debug_struct("Invocation")
            .field("program", &self.program)
            .field("args", &args)
            .field("current_dir", &self.current_dir)
            .finish()
    }
}

/// What the process wrote, decoded as lossy UTF-8.
///
/// Stdout of a successful `codex mcp get` can contain the stored server,
/// including environment values. Callers that log [`Output`] should not
/// assume it is free of secrets. The install path discards that stdout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// Exit status, or `-1` when the process was stopped by a signal.
    pub status: i32,
    /// Standard output.
    pub stdout: String,
    /// Standard error. Failure messages from the harness land here.
    pub stderr: String,
}

/// Starts one [`Invocation`].
pub trait Runner {
    /// Run the command to completion.
    ///
    /// [`ProcessRunner`] blocks until the child exits; there is no timeout.
    /// An embedder that must bound the wait should wrap the call itself.
    fn run(&self, invocation: &Invocation) -> Result<Output>;
}

/// Runs the command with [`std::process::Command`].
///
/// Standard input is closed, so a harness that unexpectedly asks a question
/// hits end of file instead of waiting forever. The environment is inherited:
/// the harness needs the same `PATH` and home directory as the person.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProcessRunner;

impl Runner for ProcessRunner {
    fn run(&self, invocation: &Invocation) -> Result<Output> {
        let mut command = Command::new(&invocation.program);
        command
            .args(&invocation.args)
            .stdin(std::process::Stdio::null());
        if let Some(dir) = &invocation.current_dir {
            command.current_dir(dir);
        }
        match command.output() {
            Ok(output) => Ok(Output {
                status: output.status.code().unwrap_or(-1),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(Error::ProgramNotFound {
                    program: invocation.program.clone(),
                })
            }
            Err(error) => Err(Error::Io(error)),
        }
    }
}
