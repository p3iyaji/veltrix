import type { CheckStatus } from "@/components/veltrix/status";

/** `sha256:3f2a91c0…` as its first 12 hex digits, for tables. */
export function shortDigest(digest: string): string {
  const hex = digest.startsWith("sha256:") ? digest.slice(7) : digest;
  return `sha256:${hex.slice(0, 12)}`;
}

/** The smoke test's result as a check status. */
export function smokeStatus(smoke: string): CheckStatus {
  return smoke === "passed" ? "passed" : smoke === "failed" ? "failed" : "not_run";
}
