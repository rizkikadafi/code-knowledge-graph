.PHONY: build clean test

build:
	@echo "Building Rust libraries for current platform..."
	@chmod +x scripts/build_all.sh
	@./scripts/build_all.sh

clean:
	@echo "Cleaning build artifacts..."
	rm -rf lib/*/
	cargo clean

test:
	@echo "Running Go tests..."
	cd bindings/go/ && go test ./...
	@echo "Running Rust tests..."
	cargo test
