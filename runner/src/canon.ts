// Canonical JSON (keys sorted, no spaces) and SHA-256, so the same prompts or replies always give the same
// fingerprint on any machine. Every on-chain commit is the SHA-256 of a canonical JSON value.
import { createHash } from "node:crypto";

export function canonical(v: unknown): string {
  if (v === null || typeof v !== "object") return JSON.stringify(v);
  if (Array.isArray(v)) return `[${v.map(canonical).join(",")}]`;
  const o = v as Record<string, unknown>;
  const keys = Object.keys(o).filter((k) => o[k] !== undefined).sort();
  return `{${keys.map((k) => `${JSON.stringify(k)}:${canonical(o[k])}`).join(",")}}`;
}

export function sha256hex(text: string): string {
  return createHash("sha256").update(text, "utf8").digest("hex");
}

export const fingerprint = (v: unknown): string => sha256hex(canonical(v));
