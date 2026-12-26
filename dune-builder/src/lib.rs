// SPDX-License-Identifier: MIT

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

/// Default value for [`DuneBuilder::with_lock_timeout`].
const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// Time to wait before running `dune` again when the build directory is locked.
const LOCK_RETRY_INTERVAL: Duration = Duration::from_millis(500);

/// Specifies how the `dune` command should be invoked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DuneInvocation {
    /// Invoke `dune` directly from the system path.
    System,
    /// Invoke `dune` via `opam exec -- dune`. This is the default.
    OpamExec,
}

/// Finds the root directory in the same way as `dune` does: it is the outermost directory with
/// a `dune-workspace` file, or if there isn't any, the outermost one with a `dune-project` file.
/// `base_dir` itself is also considered.
fn find_dune_root(base_dir: &Path) -> Option<PathBuf> {
    let outermost_with = |file_name: &str| {
        base_dir
            .ancestors()
            .filter(|dir| dir.join(file_name).exists())
            .last()
            .map(Path::to_path_buf)
    };
    outermost_with("dune-workspace").or_else(|| outermost_with("dune-project"))
}

/// What the errors of `dune` say when another instance has locked the build directory
const LOCK_ERRORS: &[&str] = &[
    "has locked the build directory",
    // Since version 3.19 `dune` sends the build to the other instance, but that only works if it is
    // in watch mode. The older of these versions fail when the other build finishes.
    "Build requests require a watch-mode server",
    "This request will never receive a response",
    // The other instance is starting or finishing
    "Another Dune instance is currently running",
    "RPC server not running",
    "failed to connect to RPC server",
];

/// Returns the error message, in a single line, if `dune` didn't run because another instance has
/// locked the build directory. The exit code is the same as for any other error.
fn find_lock_error(stderr: &str) -> Option<String> {
    let message = stderr
        .lines()
        // There can be warnings from opam before it. When it is indented, it is part of the output
        // of something that failed inside of the build, like another build script.
        .skip_while(|line| line.starts_with(' ') || !line.contains("Error"))
        // Dune splits the message in lines, not always at the same place
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ");
    let lowercase_message = message.to_lowercase();
    LOCK_ERRORS
        .iter()
        .any(|error| lowercase_message.contains(&error.to_lowercase()))
        .then_some(message)
}

/// Runs a `dune` command. The error is the message of [`find_lock_error`], and anything else that
/// the command writes to stderr is forwarded.
fn run_dune(command: &mut Command) -> Result<ExitStatus, String> {
    let output = command
        .stdout(Stdio::inherit())
        .stderr(Stdio::piped())
        .output()
        .expect("Dune build command failed to start");
    if !output.status.success() {
        if let Some(lock_error) = find_lock_error(&String::from_utf8_lossy(&output.stderr)) {
            return Err(lock_error);
        }
    }
    let _ = std::io::stderr().write_all(&output.stderr);
    Ok(output.status)
}

/// The parent of a process, and the command that it runs
fn process_info(pid: u32) -> Option<(u32, String)> {
    let output = Command::new("ps")
        .args(["-o", "ppid=", "-o", "comm=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let output = String::from_utf8(output.stdout).ok()?;
    let (parent, command) = output.trim().split_once(char::is_whitespace)?;
    Some((parent.parse().ok()?, command.trim().to_string()))
}

/// Whether the process `pid` is a `dune` that started the current one, directly or not. The result is
/// `false` too if there is no way to know it, as in the systems without `ps`.
///
/// It is not enough that it started this one, because `dune exec` releases the lock and becomes the
/// program that it runs, and the old versions leave the pid in the lock file.
fn is_dune_running_this_program(pid: u32) -> bool {
    let mut current = std::process::id();
    while let Some((parent, command)) = process_info(current) {
        if current == pid {
            let command = Path::new(&command).file_stem();
            return command.is_some_and(|name| name == "dune");
        }
        // The first process has no parent, but it is not the same everywhere how that is reported
        if parent == 0 || parent == current {
            break;
        }
        current = parent;
    }
    false
}

/// Helper for building OCaml code with dune and collecting object files for linking with Rust.
pub struct DuneBuilder {
    /// Absolute path to the root directory of the dune project or workspace.
    dune_project_dir: PathBuf,
    /// Absolute path to the dune build output directory: <dune_project_dir>/_build/default.
    /// The last component is the name of the build context, that is not related to the profile.
    dune_build_dir: PathBuf,
    /// Path to the OCaml source directory, relative to the dune project root (e.g. "ocaml").
    ocaml_build_dir: PathBuf,
    /// Dune build profile (e.g., "default", "release").
    profile: String,
    /// Custom arguments to pass to `dune build`.
    dune_args: Vec<String>,
    /// How to invoke the `dune` command.
    dune_invocation: DuneInvocation,
    /// How long to wait for other `dune` processes that use the same build directory.
    lock_timeout: Duration,
}

impl DuneBuilder {
    /// Creates a new DuneBuilder with the "default" profile and no custom dune arguments.
    ///
    /// `ocaml_dir` is the path to the OCaml source directory relative to the crate's manifest directory.
    /// By default, `dune` is invoked via `opam exec -- dune`.
    pub fn new<P: AsRef<Path>>(ocaml_dir: P) -> Self {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| {
            panic!("CARGO_MANIFEST_DIR not set. This crate is intended for use in build scripts.");
        });
        let callable_ocaml_dir = Path::new(&manifest_dir).join(ocaml_dir.as_ref());
        // Without symbolic links and `..`, like the current directory that dune sees
        let callable_ocaml_dir = callable_ocaml_dir.canonicalize().unwrap_or_else(|e| {
            panic!(
                "Failed to find the OCaml source directory '{}': {e}",
                callable_ocaml_dir.display()
            )
        });

        let dune_project_dir =
            find_dune_root(&callable_ocaml_dir).expect("Failed to find dune project location");
        let ocaml_build_dir = callable_ocaml_dir
            .strip_prefix(&dune_project_dir)
            .expect("Failed to determine OCaml build directory relative to dune project")
            .to_path_buf();

        let profile = "default".to_string();
        let dune_build_dir = dune_project_dir.join("_build").join("default");

        Self {
            dune_project_dir,
            dune_build_dir,
            ocaml_build_dir,
            profile,
            dune_args: Vec::new(),
            dune_invocation: DuneInvocation::OpamExec, // Default invocation
            lock_timeout: DEFAULT_LOCK_TIMEOUT,
        }
    }

    /// Returns a new `DuneBuilder` instance with the specified build profile.
    pub fn with_profile(self, profile_name: &str) -> Self {
        Self {
            profile: profile_name.to_string(),
            ..self
        }
    }

    /// Returns a new `DuneBuilder` instance with the specified custom arguments for `dune build`.
    ///
    /// These arguments will be appended to the `dune build` command.
    pub fn with_dune_args(self, extra_args: Vec<String>) -> Self {
        Self {
            dune_args: extra_args,
            ..self
        }
    }

    /// Returns a new `DuneBuilder` instance with the specified Dune invocation method.
    pub fn with_dune_invocation(self, invocation: DuneInvocation) -> Self {
        Self {
            dune_invocation: invocation,
            ..self
        }
    }

    /// Returns a new `DuneBuilder` instance with the specified limit for the time that it waits
    /// while another `dune` process is using the same build directory. The default is 5 minutes.
    ///
    /// Cargo runs the build scripts in parallel, so this happens when more than one crate builds
    /// OCaml code of the same dune project. The limit is there because a `dune` in watch mode
    /// doesn't release the build directory until it is stopped. Use [`Duration::ZERO`] to not wait.
    pub fn with_lock_timeout(self, timeout: Duration) -> Self {
        Self {
            lock_timeout: timeout,
            ..self
        }
    }

    /// Builds the specified dune target and returns a list of resulting object files.
    ///
    /// If another `dune` process is using the same build directory, it waits for it to finish.
    ///
    /// # Panics
    ///
    /// Panics if the build fails, or if the build directory is still locked after the time set with
    /// [`DuneBuilder::with_lock_timeout`]. If the process that has the lock is a `dune` that is
    /// running this program it panics without waiting, because that `dune` is waiting too.
    pub fn build<T: AsRef<Path>>(&self, target: T) -> Vec<PathBuf> {
        let target_ref = target.as_ref();
        // target_path_buf is relative to ocaml_build_dir, which is relative to dune_project_dir.
        // This path is what `dune build` expects for the target.
        let target_path_for_dune = self.ocaml_build_dir.join(target_ref);
        let target_path_str = target_path_for_dune.to_str().unwrap_or_else(|| {
            panic!(
                "Constructed target path for dune is not valid UTF-8: {}",
                target_path_for_dune.display()
            )
        });

        let mut command = match self.dune_invocation {
            DuneInvocation::System => Command::new("dune"),
            DuneInvocation::OpamExec => {
                let mut cmd = Command::new("opam");
                cmd.arg("exec").arg("--");
                cmd.arg("dune");
                cmd
            }
        };

        command.arg("build");

        if self.profile != "default" {
            command.arg("--profile").arg(&self.profile);
        }

        command.arg(target_path_str);
        command.args(&self.dune_args);

        command.current_dir(&self.dune_project_dir);
        let status = self.run_when_unlocked(&mut command, target_path_str);

        if !status.success() {
            panic!(
                "Dune build failed for target: {}. Profile: {}. Args: {:?}. Exit status: {:?}",
                target_path_str,
                self.profile,
                self.dune_args,
                status.code()
            );
        }

        // Find all .o files in the build output directory for the ocaml dir.
        let build_output_dir = self.dune_build_dir.join(&self.ocaml_build_dir);
        let mut objects = Vec::new();
        match std::fs::read_dir(&build_output_dir) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        if let Some(ext) = path.extension() {
                            if ext == "o" {
                                objects.push(path);
                            }
                        }
                    }
                }
            }
            Err(e) => {
                panic!(
                    "Failed to read dune build output directory '{}': {}",
                    build_output_dir.display(),
                    e
                );
            }
        }

        if objects.is_empty() {
            eprintln!(
                "Warning: No .o files found in {}. Ensure the dune target '{}' produces .o files in this directory.",
                build_output_dir.display(),
                target_ref.display()
            );
        }
        objects
    }

    /// The process that has locked the build directory, if any
    fn lock_owner(&self) -> Option<u32> {
        let lock_file = self.dune_build_dir.with_file_name(".lock");
        std::fs::read_to_string(lock_file).ok()?.trim().parse().ok()
    }

    /// Runs the command, again and again while another process has locked the build directory.
    fn run_when_unlocked(&self, command: &mut Command, target: &str) -> ExitStatus {
        // This can't wait for the error, some versions of dune would wait for the other one forever
        if self.lock_owner().is_some_and(is_dune_running_this_program) {
            panic!(
                "Dune build failed for target: {target}. The build directory is locked by the \
                dune process that is running this program, so it would never be released. Dune \
                can't build a project from inside of another build of the same project."
            );
        }

        let start = Instant::now();
        let mut lock_error = match run_dune(command) {
            Ok(status) => return status,
            Err(lock_error) => lock_error,
        };
        eprintln!(
            "Waiting for another dune process, up to {:?}. {lock_error}",
            self.lock_timeout
        );
        while start.elapsed() < self.lock_timeout {
            std::thread::sleep(LOCK_RETRY_INTERVAL);
            lock_error = match run_dune(command) {
                Ok(status) => return status,
                Err(lock_error) => lock_error,
            };
        }
        panic!(
            "Dune build failed for target: {target}. The build directory was still locked by \
            another dune process after waiting for {:?}. If it is in watch mode, stop it and try \
            again. If it is a long build, increase the limit with \
            `DuneBuilder::with_lock_timeout`. {lock_error}",
            self.lock_timeout
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCK_ERROR: &str = "Error: A running dune (pid: 6622) instance has locked the build \
        directory. If this is not the case, please delete _build/.lock";

    #[test]
    fn test_find_lock_error() {
        let assert_found = |stderr: &str| {
            assert_eq!(find_lock_error(stderr).as_deref(), Some(LOCK_ERROR));
        };
        // The line breaks depend on the length of the pid
        assert_found(&LOCK_ERROR.replace("If this", "If\nthis"));
        assert_found(&LOCK_ERROR.replace("If this", "\nIf this"));
        assert_found(&format!("[WARNING] Running as root\n{LOCK_ERROR}\n"));

        let colored = LOCK_ERROR.replace("Error", "\x1b[1;31mError\x1b[0m");
        assert!(find_lock_error(&colored).is_some());

        for lock_error in [
            // Dune 3.25
            "\x1b[1;31mError\x1b[0m: Server returned error: \nBuild requests require a watch-mode \
                server. (error kind: Invalid_request)\n",
            "Error: Another Dune instance is currently running. Aborting...\n",
            // The versions before it, if the other one finishes
            "Error: Server returned error:\nconnection terminated. this request will never\nreceive a \
                response (error kind: Connection_dead)\n",
            "Error: RPC server not running.\n",
        ] {
            assert!(find_lock_error(lock_error).is_some(), "{lock_error}");
        }

        assert_eq!(find_lock_error(""), None);
        assert_eq!(find_lock_error("Error: Unbound value foo"), None);
        // Cargo indents the output of the build scripts that fail
        assert_eq!(find_lock_error(&format!("  {LOCK_ERROR}")), None);
    }

    #[cfg(unix)]
    #[test]
    fn test_is_dune_running_this_program() {
        let (parent, command) = process_info(std::process::id()).unwrap();
        assert_eq!(parent, std::os::unix::process::parent_id());
        assert!(!command.is_empty());
        // The parent is not dune
        assert!(!is_dune_running_this_program(parent));
        assert!(!is_dune_running_this_program(std::process::id()));
    }
}
