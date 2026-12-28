import { describe, expect, test } from "bun:test";
import {
  createHash,
  generateKeyPairSync,
  randomBytes,
  sign,
  type KeyObject,
} from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  verifyUpdaterDirectory,
  verifyUpdaterSignature,
} from "../../scripts/ci/verify-updater-signatures";

const encode = (lines: string[]) =>
  Buffer.from(`${lines.join("\n")}\n`).toString("base64");

function createSigner() {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const keyId = randomBytes(8);
  const raw = publicKey.export({ format: "der", type: "spki" }).subarray(-32);
  const encodedKey = encode([
    "untrusted comment: test key",
    Buffer.concat([Buffer.from("Ed"), keyId, raw]).toString("base64"),
  ]);
  return { privateKey, keyId, encodedKey };
}

function signFile(file: Buffer, privateKey: KeyObject, keyId: Buffer): string {
  const digest = createHash("blake2b512").update(file).digest();
  const signature = sign(null, digest, privateKey);
  const comment = "timestamp:1 file:app";
  const globalSignature = sign(
    null,
    Buffer.concat([signature, Buffer.from(comment)]),
    privateKey,
  );
  return encode([
    "untrusted comment: test signature",
    Buffer.concat([Buffer.from("ED"), keyId, signature]).toString("base64"),
    `trusted comment: ${comment}`,
    globalSignature.toString("base64"),
  ]);
}

describe("updater signature verification", () => {
  const file = Buffer.from("updater archive");

  test("accepts a file signed with the shipped key", () => {
    const { privateKey, keyId, encodedKey } = createSigner();
    const signature = signFile(file, privateKey, keyId);
    expect(() =>
      verifyUpdaterSignature(file, signature, encodedKey),
    ).not.toThrow();
  });

  test("rejects a file changed after signing", () => {
    const { privateKey, keyId, encodedKey } = createSigner();
    const signature = signFile(file, privateKey, keyId);
    expect(() =>
      verifyUpdaterSignature(Buffer.from("other"), signature, encodedKey),
    ).toThrow("does not match the file");
  });

  test("rejects a signature made with another key", () => {
    const other = createSigner();
    const signature = signFile(file, other.privateKey, other.keyId);
    expect(() =>
      verifyUpdaterSignature(file, signature, createSigner().encodedKey),
    ).toThrow("different key");
  });

  test("rejects malformed input", () => {
    expect(() =>
      verifyUpdaterSignature(file, "", createSigner().encodedKey),
    ).toThrow("Malformed");
  });

  test("checks each file listed in latest.json", () => {
    const { privateKey, keyId, encodedKey } = createSigner();
    const directory = mkdtempSync(join(tmpdir(), "phonara-updater-"));
    const writeManifest = (platforms: object) =>
      writeFileSync(
        join(directory, "latest.json"),
        JSON.stringify({ platforms }),
      );
    try {
      writeFileSync(join(directory, "App.AppImage"), file);
      const entry = {
        signature: signFile(file, privateKey, keyId),
        url: "https://example.test/download/v1/App.AppImage",
      };
      writeManifest({ "linux-x86_64": entry });
      expect(verifyUpdaterDirectory(directory, encodedKey)).toEqual([
        "linux-x86_64: App.AppImage verified",
      ]);
      writeManifest({});
      expect(() => verifyUpdaterDirectory(directory, encodedKey)).toThrow(
        "no platform",
      );
    } finally {
      rmSync(directory, { recursive: true });
    }
  });
});
