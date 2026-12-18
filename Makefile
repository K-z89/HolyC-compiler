.PHONY: sync-version build release test fmt lint clean examples validate workbench workbench-test polyglot-doctor polyglot-validate inspect metrics studio-typecheck

build:
	cargo build

release:
	cargo build --release

test:
	cargo test --all-targets

fmt:
	cargo fmt --all

lint:
	cargo clippy --all-targets -- -D warnings

examples: release
	./target/release/holycc examples/hello.HC --run

clean:
	cargo clean

# Polyglot support-layer validation (C runtime + optional built HolyCC checks)
validate:
	python3 tools/validate.py

# Build the Go companion CLI
workbench:
	mkdir -p target
	cd tools/workbench && go build -o ../../target/holyccx ./cmd/holyccx

workbench-test:
	cd tools/workbench && go test ./...

# Additional language tools: Ruby, Java, Perl, PHP, Bash and SQLite schema.
polyglot-doctor:
	bash scripts/holycc-env.sh

polyglot-validate:
	ruby tools/orchestrator/holycc.rb validate

inspect:
	@test -n "$(FILE)" || (echo 'usage: make inspect FILE=examples/hello.HC' && exit 2)
	java tools/inspector/HolyCCInspector.java "$(FILE)"

metrics:
	@test -n "$(FILE)" || (echo 'usage: make metrics FILE=examples/hello.HC' && exit 2)
	perl tools/metrics/holyc_metrics.pl "$(FILE)"

studio-typecheck:
	tsc --noEmit --target ES2020 --strict studio/src/main.ts

# Optional Go language tooling smoke checks
workbench-build:
	cd tools/workbench && go build ./cmd/holyccx

workbench-vet:
	cd tools/workbench && go vet ./...

# Propagate the Cargo.toml version to the other tools (run after bumping)
sync-version:
	python3 scripts/sync_version.py
