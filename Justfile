# Use bash strict mode
set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

# Read active rust toolchain from mise for display/logging

# Shared env (same as CI)
RUSTFLAGS_BASE := "-Zshare-generics=y -Zthreads=0"
RUSTDOCFLAGS_BASE := "-Zshare-generics=y -Zthreads=0"
WASM_TARGET := "wasm32-unknown-unknown"

# Default: run everything
default:
    @just --list

# Install system libraries used by CI (Ubuntu/Debian)
deps:
	@sudo apt-get update
	@sudo apt-get install --no-install-recommends -y libasound2-dev libudev-dev libwayland-dev

# Format check
fmt:
	@env \
	RUSTFLAGS="{{RUSTFLAGS_BASE}}" \
	RUSTDOCFLAGS="{{RUSTDOCFLAGS_BASE}}" \
	cargo fmt --all -- --check

# Docs check
docs:
	@env \
	RUSTFLAGS="{{RUSTFLAGS_BASE}}" \
	RUSTDOCFLAGS="{{RUSTDOCFLAGS_BASE}}" \
	cargo doc --locked --workspace --profile ci --all-features --document-private-items --no-deps

# Clippy lints
clippy:
	@env \
	RUSTFLAGS="{{RUSTFLAGS_BASE}}" \
	RUSTDOCFLAGS="{{RUSTDOCFLAGS_BASE}}" \
	cargo clippy --locked --workspace --all-targets --profile ci --all-features

# Bevy lints (needs bevy_lint on PATH; its pinned nightly predates the rust-version bevy 0.20 declares, so that gate is skipped)
bevy-lints:
	@env \
	RUSTFLAGS="{{RUSTFLAGS_BASE}}" \
	RUSTDOCFLAGS="{{RUSTDOCFLAGS_BASE}}" \
	bevy_lint --locked --workspace --all-targets --profile ci --all-features --ignore-rust-version

# Install Bevy linter via the Bevy CLI installer, then ensure bevy_lint exists
bevy-lint-install:
	@bevy lint install
	@command -v bevy_lint >/dev/null 2>&1 || { echo "bevy_lint not on PATH; ensure installer completed."; exit 1; }

# Tests with cranelift backend
test:
	cargo test --locked --workspace

# Web compilation check with getrandom wasm cfg injection
check-web:
	@env \
	RUSTFLAGS="{{RUSTFLAGS_BASE}} --cfg getrandom_backend=\"wasm_js\"" \
	RUSTDOCFLAGS="{{RUSTDOCFLAGS_BASE}}" \
	cargo check \
	  --config 'profile.web.inherits="dev"' \
	  --profile ci \
	  --target {{WASM_TARGET}}

# Build the web page of the game into bevy_web/web-release/wandtato in the target directory (needs bevy, wasm-opt, and wasm-bindgen in the version Cargo.lock names)
build-web:
	#!/usr/bin/env bash
	set -euo pipefail
	RUSTFLAGS="{{RUSTFLAGS_BASE}} --cfg getrandom_backend=\"wasm_js\"" \
	RUSTDOCFLAGS="{{RUSTDOCFLAGS_BASE}}" \
	bevy build --locked --release web --bundle --wasm-opt=--strip-debug --wasm-opt=-O1
	target=$(cargo metadata --no-deps --format-version 1 |
		sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
	page="$target/bevy_web/web-release/wandtato"
	bytes=$(wc -c < "$page/build/wandtato_bg.wasm")
	sed -i "s/data-wasm-bytes=\"\"/data-wasm-bytes=\"$bytes\"/" "$page/index.html"
	grep -q "data-wasm-bytes=\"$bytes\"" "$page/index.html"

# Run everything in CI order
all: fmt docs clippy bevy-lints test check-web

# Play the game on a private display, for checking a change: tools/PLAYTEST.md
[no-cd, positional-arguments]
play *args:
	@'{{justfile_directory()}}/tools/play' "$@"

# Play whole runs without a window and print how they went, for the given seeds or for ten: tools/PLAYTEST.md
[positional-arguments]
autoplay *seeds:
	#!/usr/bin/env bash
	set -euo pipefail
	target=$(cargo metadata --no-deps --format-version 1 |
		sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
	mkdir -p "$target"
	game=$(mktemp)
	trap 'rm -f "$game"' EXIT
	flock "$target/wandtato.lock" sh -euc '
		touch src/main.rs
		cargo build
		strip --strip-debug -o "$2" "$1/debug/wandtato"
	' build "$target" "$game"
	chmod +x "$game"
	"$game" autoplay "$@"

# Clean
clean:
	@cargo clean

# Run native via Bevy CLI
run:
	@env \
	RUSTFLAGS="{{RUSTFLAGS_BASE}}" \
	RUSTDOCFLAGS="{{RUSTDOCFLAGS_BASE}}" \
	bevy run

# Run web via Bevy CLI
# Bevy CLI handles building to wasm32-unknown-unknown and serving locally.
run-web:
	@env \
	RUSTFLAGS="{{RUSTFLAGS_BASE}}" \
	RUSTDOCFLAGS="{{RUSTDOCFLAGS_BASE}}" \
	bevy run web
