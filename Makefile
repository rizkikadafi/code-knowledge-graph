.PHONY: build clean test

build:
	@echo "Building Rust binary and libraries for current platform..."
	@./scripts/build.sh

build_lib:
	@echo "Building Rust libraries for current platform..."
	@CARGO_PARAMS='--release' ./scripts/build.sh lib

clean:
	@echo "Cleaning build artifacts..."
	rm -rf lib/*/
	cargo clean

test:
	@echo "Running Go tests..."
	cd bindings/go/ && go test ./...
	@echo "Running Rust tests..."
	cargo test
