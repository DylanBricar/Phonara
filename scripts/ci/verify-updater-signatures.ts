import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";

const ED25519_SPKI_PREFIX = Buffer.from("302a300506032b6570032100", "hex");
const KEY_ID_END = 10;
const SIGNATURE_LENGTH = 74;
const PUBLIC_KEY_LENGTH = 42;

const ed25519Key = (raw: Buffer) =>
  createPublicKey({
    key: Buffer.concat([ED25519_SPKI_PREFIX, raw]),
    format: "der",
    type: "spki",
  });

const minisignLines = (encoded: string) =>
  Buffer.from(encoded, "base64").toString("utf8").trim().split(/\r?\n/);

/** Checks a Tauri (base64 minisign) signature; throws when it does not match. */
export function verifyUpdaterSignature(
  file: Buffer,
  encodedSignature: string,
  encodedPublicKey: string,
): void {
  const publicKey = Buffer.from(
    minisignLines(encodedPublicKey)[1] ?? "",
    "base64",
  );
  const [, signatureLine = "", trustedComment = "", globalLine = ""] =
    minisignLines(encodedSignature);
  const signature = Buffer.from(signatureLine, "base64");
  if (
    publicKey.length !== PUBLIC_KEY_LENGTH ||
    signature.length !== SIGNATURE_LENGTH
  ) {
    throw new Error("Malformed minisign key or signature");
  }
  if (
    !publicKey.subarray(2, KEY_ID_END).equals(signature.subarray(2, KEY_ID_END))
  ) {
    throw new Error("Signed with a different key than the shipped public key");
  }

  const key = ed25519Key(publicKey.subarray(KEY_ID_END));
  const isPrehashed = signature.subarray(0, 2).toString("latin1") === "ED";
  const message = isPrehashed
    ? createHash("blake2b512").update(file).digest()
    : file;
  const signatureBytes = signature.subarray(KEY_ID_END);
  if (!verify(null, message, key, signatureBytes)) {
    throw new Error("Signature does not match the file");
  }
  const comment = Buffer.from(trustedComment.replace(/^trusted comment: /, ""));
  if (
    !verify(
      null,
      Buffer.concat([signatureBytes, comment]),
      key,
      Buffer.from(globalLine, "base64"),
    )
  ) {
    throw new Error("Trusted comment signature is invalid");
  }
}

interface UpdaterManifest {
  platforms: Record<string, { signature: string; url: string }>;
}

/** Verifies every updater file that latest.json advertises. */
export function verifyUpdaterDirectory(
  directory: string,
  encodedPublicKey: string,
): string[] {
  const manifest: UpdaterManifest = JSON.parse(
    readFileSync(join(directory, "latest.json"), "utf8"),
  );
  const entries = Object.entries(manifest.platforms);
  if (entries.length === 0) throw new Error("latest.json lists no platform");
  return entries.map(([target, { signature, url }]) => {
    const name = basename(decodeURIComponent(new URL(url).pathname));
    verifyUpdaterSignature(
      readFileSync(join(directory, name)),
      signature,
      encodedPublicKey,
    );
    return `${target}: ${name} verified`;
  });
}

if (import.meta.main) {
  const directory = process.argv[2];
  if (!directory) throw new Error("Usage: verify-updater-signatures.ts <dir>");
  const configPath = resolve(
    import.meta.dir,
    "../../src-tauri/tauri.conf.json",
  );
  const config = JSON.parse(readFileSync(configPath, "utf8"));
  for (const line of verifyUpdaterDirectory(
    directory,
    config.plugins.updater.pubkey,
  )) {
    console.log(line);
  }
}
