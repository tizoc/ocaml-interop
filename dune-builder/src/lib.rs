// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

use std::{
    path::{Path, PathBuf},
    process::Command,
};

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

    /// Builds the specified dune target and returns a list of resulting object files.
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

        command.arg(target_path_str.to_string());
        command.args(&self.dune_args);

        let status = command
            .current_dir(&self.dune_project_dir)
            .status()
            .expect("Dune build command failed to start");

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
}
