# Operations

## Local setup

Prerequisites: Rust (latest stable), Bun, CMake; platform toolchains in
[BUILD.md](../../BUILD.md). The VAD model is required for development:

```bash
mkdir -p src-tauri/resources/models
curl -o src-tauri/resources/models/silero_vad_v4.onnx https://blob.handy.computer/silero_vad_v4.onnx
```

`scripts/build.sh` and `scripts/dev.sh` wrap dependency checks, the model
download and the build.

## Windows build requirements

- LLVM/Clang for bindgen with `LIBCLANG_PATH="C:/Program Files/LLVM/bin"`
  (LLVM 18 or 22 work), Vulkan SDK with `VULKAN_SDK` set, CMake and
  Rust/Cargo on `PATH`, MSVC C++ build tools.
- Path-limit failures (`FTK1011`, `MSB3491`, `MSB6003` in
  `whisper-rs-sys`/`vulkan-shaders-gen`): build with a short
  `CARGO_TARGET_DIR` (for example `D:\pt`) and
  `CMAKE_POLICY_VERSION_MINIMUM=3.5`; details in BUILD.md troubleshooting.

## Branches, CI and releases

- `main` has been protected by a required pull request and five required
  checks (quality, Playwright, Rust tests/audit, Nix build, native builds).
  If a direct push is rejected, report the protection; never change protection
  settings to bypass it.
- PR runs of `code-quality` and `nix-check` have no path filter so that
  documentation-only PRs can satisfy the required checks; keep it that way.
- Pushes to `main` run `main-build.yml` and produce CI artifacts only.
- Releases are manual: `release.yml` runs only on `workflow_dispatch`. A push
  must never create a tag, draft release, updater manifest or publishing
  approval. Signed releases and updater publication need explicit
  authorization. A version number in the sources is not a published release.

## Dependencies

- Dependabot updates Bun, Cargo and GitHub Actions weekly. Lockfiles
  (`bun.lock`, `src-tauri/Cargo.lock`, Nix hashes in `.nix/`) are committed;
  keep the Nix `fetchurl` integrity equal to the Bun lock.
- Audits (`bun audit`, `cargo audit --deny warnings`) must stay strict. Policy
  for `.cargo/audit.toml` allowlist entries is in [SECURITY.md](../../SECURITY.md).
- `scripts/mirror_models.py` mirrors catalog GGUF files to R2; dry run by
  default, `--execute` writes and needs authorization.
