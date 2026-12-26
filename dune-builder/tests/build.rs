// Copyright (c) Bruno Deferrari
// SPDX-License-Identifier: MIT

//! Builds projects with different layouts, which requires OCaml and Dune.

use ocaml_interop_dune_builder::DuneBuilder;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Once,
};

const DUNE_PROJECT: &str = "(lang dune 2.6)";

/// Makes opam use the switch of this repository in the test directories too. They are outside of
/// the repository, so opam doesn't find its switch from there if it is a local one, as in CI.
fn use_switch_of_repository() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let output = Command::new("opam")
            .args(["switch", "show"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("Failed to run opam");
        assert!(output.status.success(), "opam switch show: {output:?}");
        let switch = String::from_utf8(output.stdout).unwrap();
        std::env::set_var("OPAMSWITCH", switch.trim());
    });
}

/// A directory outside of this repository, because it contains a Dune project.
struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        use_switch_of_repository();
        let dir = std::env::temp_dir().join(format!("dune-builder-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("rust")).unwrap();
        fs::create_dir_all(dir.join("ocaml")).unwrap();
        fs::write(
            dir.join("ocaml/dune"),
            "(executable (name callable) (modes object))",
        )
        .unwrap();
        fs::write(dir.join("ocaml/callable.ml"), "let () = ()").unwrap();
        Self(fs::canonicalize(dir).unwrap())
    }

    fn write(self, path: &str, contents: &str) -> Self {
        fs::write(self.0.join(path), contents).unwrap();
        self
    }

    fn assert_builds_in(&self, builder: DuneBuilder, build_dir: &str) {
        let objects = builder.build("callable.exe.o");
        let object = self.0.join(build_dir).join("callable.exe.o");
        assert!(objects.contains(&object), "{object:?} not in {objects:?}");
    }

    fn path(&self, path: impl AsRef<Path>) -> PathBuf {
        self.0.join(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn test_project_in_parent_directory() {
    let dir = TestDir::new("parent").write("dune-project", DUNE_PROJECT);
    dir.assert_builds_in(DuneBuilder::new(dir.path("ocaml")), "_build/default/ocaml");
}

#[test]
fn test_project_in_the_same_directory() {
    let dir = TestDir::new("same").write("ocaml/dune-project", DUNE_PROJECT);
    dir.assert_builds_in(DuneBuilder::new(dir.path("ocaml")), "ocaml/_build/default");
}

#[test]
fn test_nested_projects() {
    // Dune builds everything from the outermost one
    let dir = TestDir::new("nested")
        .write("dune-project", DUNE_PROJECT)
        .write("ocaml/dune-project", DUNE_PROJECT);
    dir.assert_builds_in(DuneBuilder::new(dir.path("ocaml")), "_build/default/ocaml");
}

#[test]
fn test_workspace_inside_of_project() {
    // It has priority over an outer project
    let dir = TestDir::new("workspace")
        .write("dune-project", DUNE_PROJECT)
        .write("ocaml/dune-project", DUNE_PROJECT)
        .write("ocaml/dune-workspace", DUNE_PROJECT);
    dir.assert_builds_in(DuneBuilder::new(dir.path("ocaml")), "ocaml/_build/default");
}

#[test]
fn test_path_with_parent_components() {
    let dir = TestDir::new("components").write("dune-project", DUNE_PROJECT);
    dir.assert_builds_in(
        DuneBuilder::new(dir.path("rust/../ocaml")),
        "_build/default/ocaml",
    );
}

#[test]
fn test_release_profile() {
    let dir = TestDir::new("release").write("dune-project", DUNE_PROJECT);
    dir.assert_builds_in(
        DuneBuilder::new(dir.path("ocaml")).with_profile("release"),
        "_build/default/ocaml",
    );
}
