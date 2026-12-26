// SPDX-License-Identifier: MIT

//! Builds projects with different layouts, which requires OCaml and Dune.

use ocaml_interop_dune_builder::DuneBuilder;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Once,
    time::{Duration, Instant},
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

    /// Starts a build that has the build directory locked while there is a file named `building`.
    fn start_long_build(&self) -> Child {
        let building = self.path("building");
        fs::write(&building, "").unwrap();
        let action = format!("while [ -e '{}' ]; do sleep 0.1; done", building.display());
        fs::create_dir_all(self.path("long")).unwrap();
        fs::write(
            self.path("long/dune"),
            format!("(rule (alias long) (action (system \"{action}\")))"),
        )
        .unwrap();
        let mut child = Command::new("opam")
            .args(["exec", "--", "dune", "build", "@long/long"])
            .current_dir(&self.0)
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // Dune writes its pid there after getting the lock
        while fs::read(self.path("_build/.lock")).map_or(true, |pid| pid.is_empty()) {
            assert_eq!(child.try_wait().unwrap(), None, "The build finished");
            std::thread::sleep(Duration::from_millis(10));
        }
        child
    }

    fn finish_long_build(&self, mut child: Child) {
        fs::remove_file(self.path("building")).unwrap();
        assert!(child.wait().unwrap().success());
    }
}

/// Calls the function, that has to panic, and returns the message.
fn panic_message<T>(f: impl FnOnce() -> T + std::panic::UnwindSafe) -> String {
    let panic = std::panic::catch_unwind(f).err().expect("It didn't panic");
    *panic.downcast::<String>().unwrap()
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

#[test]
fn test_waits_for_other_build() {
    let dir = TestDir::new("waits").write("dune-project", DUNE_PROJECT);
    let long_build = dir.start_long_build();
    std::thread::scope(|scope| {
        let build = scope.spawn(|| {
            dir.assert_builds_in(DuneBuilder::new(dir.path("ocaml")), "_build/default/ocaml");
        });
        std::thread::sleep(Duration::from_secs(1));
        let waited = !build.is_finished();
        dir.finish_long_build(long_build);
        assert!(waited);
    });
}

#[test]
fn test_lock_timeout() {
    let dir = TestDir::new("timeout").write("dune-project", DUNE_PROJECT);
    let long_build = dir.start_long_build();
    let builder = DuneBuilder::new(dir.path("ocaml")).with_lock_timeout(Duration::from_millis(100));
    let message = panic_message(|| builder.build("callable.exe.o"));
    dir.finish_long_build(long_build);
    assert!(message.contains("was still locked"), "{message}");
    assert!(message.contains("watch mode"), "{message}");
}

/// Not a test, `test_inside_of_dune` runs it from a dune rule.
#[test]
#[ignore]
fn build_from_dune_rule() {
    if let Some(dir) = std::env::var_os("TEST_DUNE_BUILDER_DIR") {
        let message = panic_message(|| DuneBuilder::new(dir).build("callable.exe.o"));
        println!("Message: {message}");
    }
}

#[test]
fn test_inside_of_dune() {
    let dir = TestDir::new("inside").write("dune-project", DUNE_PROJECT);
    fs::write(
        dir.path("rust/dune"),
        format!(
            "(rule (with-stdout-to output.txt
               (run \"{}\" --ignored --exact build_from_dune_rule --nocapture)))",
            std::env::current_exe().unwrap().display()
        ),
    )
    .unwrap();

    let start = Instant::now();
    let status = Command::new("opam")
        .args(["exec", "--", "dune", "build", "rust/output.txt"])
        .env("TEST_DUNE_BUILDER_DIR", dir.path("ocaml"))
        .current_dir(&dir.0)
        .status()
        .unwrap();
    assert!(status.success());
    // Waiting would be useless because the outer build is waiting too
    assert!(start.elapsed() < Duration::from_secs(60));

    let output = fs::read_to_string(dir.path("_build/default/rust/output.txt")).unwrap();
    assert!(output.contains("would never be released"), "{output}");
}
