import { expect, test } from "bun:test";
import {
  resolvePortableInstallerUrl,
  PORTABLE_RELEASES_URL,
} from "../../src/components/update-checker/portableInstaller";

const X64_SETUP =
  "https://github.com/DylanBricar/Phonara/releases/download/v0.9.4/Phonara_0.9.4_x64-setup.exe";
const ARM64_SETUP =
  "https://github.com/DylanBricar/Phonara/releases/download/v0.9.4/Phonara_0.9.4_arm64-setup.exe";

// Trimmed copy of the real latest.json served from the updater endpoint.
const manifest = {
  version: "0.9.4",
  platforms: {
    "windows-x86_64-nsis": { url: X64_SETUP, signature: "…" },
    "windows-x86_64-msi": {
      url: "https://github.com/DylanBricar/Phonara/releases/download/v0.9.4/Phonara_0.9.4_x64_en-US.msi",
    },
    "windows-aarch64-nsis": { url: ARM64_SETUP, signature: "…" },
    "darwin-aarch64": {
      url: "https://github.com/DylanBricar/Phonara/releases/download/v0.9.4/Phonara_aarch64.app.tar.gz",
    },
  },
};

test("offers the installer built for the running Windows architecture", () => {
  expect(resolvePortableInstallerUrl(manifest, "windows", "x86_64")).toBe(
    X64_SETUP,
  );
  expect(resolvePortableInstallerUrl(manifest, "windows", "aarch64")).toBe(
    ARM64_SETUP,
  );
});

test("falls back to the releases page when no installer fits", () => {
  const cases: [unknown, string, string][] = [
    [undefined, "windows", "x86_64"],
    [manifest, "windows", "x86"],
    [manifest, "macos", "aarch64"],
    [{ platforms: "nope" }, "windows", "x86_64"],
  ];
  for (const [value, os, arch] of cases) {
    expect(resolvePortableInstallerUrl(value, os, arch)).toBe(
      PORTABLE_RELEASES_URL,
    );
  }
});
