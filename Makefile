.PHONY: test test-examples test-all lint

test:
	@echo "Running main crate tests..."
	cargo test
	@echo "Running derive crate tests..."
	cargo test -p ocaml-interop-derive
	@echo "Running binding generator tests..."
	cargo test -p ocaml-interop-bindgen
	@echo "Running OCaml interop inspect tests..."
	cargo test -p ocaml-interop-inspect
	@echo "Running Dune builder tests..."
	cargo test -p ocaml-interop-dune-builder

test-examples:
	@echo "Running rust-caller tests..."
	cargo test -p rust-caller
	@echo "Running ocaml-caller tests..."
	cd testing/ocaml-caller; opam exec -- dune test -f
	@echo "--- Running Documentation Examples ---"
	@echo "Running Tuples example (docs/examples/tuples)..."
	cd docs/examples/tuples; opam exec -- dune test -f
	@echo "Running Records example (docs/examples/records)..."
	cd docs/examples/records; opam exec -- dune test -f
	@echo "Running Binding Generation example (docs/examples/binding_generation)..."
	cd docs/examples/binding_generation; opam exec -- dune test -f
	@echo "Running Variants example (docs/examples/variants)..."
	cd docs/examples/variants; opam exec -- dune test -f
	@echo "Running Polymorphic Variants example (docs/examples/polymorphic_variants)..."
	cd docs/examples/polymorphic_variants; opam exec -- dune test -f
	@echo "Running Noalloc Primitives example (docs/examples/noalloc_primitives)..."
	cd docs/examples/noalloc_primitives; opam exec -- dune test -f
	@echo "--- Finished Documentation Examples ---"
	@echo "Running OCaml interop inspect examples..."
	cargo test -p ocaml-interop-inspect --example basic_usage
	cd inspect/examples/inspect_runtime_example; cargo run

test-all: test test-examples
	@echo "All tests (crate and examples) completed."

lint:
	cargo fmt --all --check
	cargo clippy -p ocaml-interop -p ocaml-interop-bindgen -p ocaml-interop-derive -p ocaml-interop-inspect -p ocaml-interop-dune-builder \
		--all-targets --features=ocaml-interop/without-ocamlopt,ocaml-interop/no-caml-startup -- -D warnings
