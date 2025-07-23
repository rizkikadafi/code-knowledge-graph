# build: Remove shadcn-vue and transitive dependencies

## Summary

This change removes the `shadcn-vue` package and its transitive dependencies (`vue-metamorph`, `postcss-styl`, `stylus`) to resolve a build issue and reduce dependency bloat.

## Root Cause

The `stylus` package was flagged as malicious and removed from the NPM registry, causing build failures. `stylus` was a transitive dependency of `shadcn-vue`.

## Investigation

- `shadcn-vue` is used as a CLI tool to copy component source code into `src/components/ui`. It is not imported or used at runtime.
- Since the components are already copied into the codebase, the CLI tool and its dependencies are only needed when adding new components, making it a build-time-only tool, not a runtime dependency.

## Resolution

- Removed `shadcn-vue` from `devDependencies` and its corresponding script from `package.json`.
- Removed `components.json`, the `shadcn-vue` configuration file.
- This change eliminates the entire dependency chain that pulled in `stylus`.

## Verification

The frontend build completes successfully after removing these packages. If new shadcn-vue components are needed, they can be added by temporarily installing the CLI with `npx shadcn-vue@latest add ...`. 