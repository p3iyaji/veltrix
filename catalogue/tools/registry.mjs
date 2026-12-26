// Resolves image tags to pinned digests through the registry API (Catalogue Spec §5.1, §7.2
// step 2): the OCI index digest and the linux/amd64 and linux/arm64 manifest digests, and
// whether the index carries attestations (SBOMs). Anonymous, read-only requests to Docker Hub;
// the User-Agent names no user.
const UA = "veltrix-catalogue-refresh";
const INDEX_TYPES = [
  "application/vnd.oci.image.index.v1+json",
  "application/vnd.docker.distribution.manifest.list.v2+json",
].join(", ");

const tokens = new Map();

async function token(repo) {
  if (tokens.has(repo)) return tokens.get(repo);
  const url = `https://auth.docker.io/token?service=registry.docker.io&scope=repository:${repo}:pull`;
  const res = await fetch(url, { headers: { "User-Agent": UA } });
  if (!res.ok) throw new Error(`token for ${repo}: HTTP ${res.status}`);
  const t = (await res.json()).token;
  tokens.set(repo, t);
  return t;
}

/** `docker.io/library/php:8.5.1-cli-bookworm` → { repo: "library/php", tag: "8.5.1-cli-bookworm" }. */
export function parseRef(ref) {
  const m = /^docker\.io\/([a-z0-9._/-]+):([A-Za-z0-9._-]+)$/.exec(ref);
  if (!m) throw new Error(`${ref}: only docker.io references are supported`);
  return { repo: m[1], tag: m[2] };
}

/** The pin for `ref`, or null if the tag doesn't exist. */
export async function resolve(ref) {
  const { repo, tag } = parseRef(ref);
  const res = await fetch(`https://registry-1.docker.io/v2/${repo}/manifests/${tag}`, {
    headers: { "User-Agent": UA, Accept: INDEX_TYPES, Authorization: `Bearer ${await token(repo)}` },
  });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`${ref}: HTTP ${res.status}`);
  const digest = res.headers.get("docker-content-digest");
  const index = await res.json();
  if (!Array.isArray(index.manifests)) throw new Error(`${ref}: not a multi-architecture image`);
  const platform = (arch) =>
    index.manifests.find(
      (m) => m.platform?.os === "linux" && m.platform?.architecture === arch && (arch !== "arm64" || !m.platform.variant || m.platform.variant === "v8"),
    )?.digest;
  const amd64 = platform("amd64");
  const arm64 = platform("arm64");
  if (!amd64 || !arm64) throw new Error(`${ref}: missing linux/amd64 or linux/arm64`);
  const attested = index.manifests.some(
    (m) => m.annotations?.["vnd.docker.reference.type"] === "attestation-manifest",
  );
  return {
    ref,
    index_digest: digest,
    platforms: { "linux/amd64": amd64, "linux/arm64": arm64 },
    sbom: attested ? "available" : "none",
  };
}

/** Every tag of `repo` (paged). */
export async function tags(repo) {
  const all = [];
  let url = `https://registry-1.docker.io/v2/${repo}/tags/list?n=1000`;
  while (url) {
    const res = await fetch(url, { headers: { "User-Agent": UA, Authorization: `Bearer ${await token(repo)}` } });
    if (!res.ok) throw new Error(`tags of ${repo}: HTTP ${res.status}`);
    all.push(...((await res.json()).tags ?? []));
    const next = /<([^>]+)>;\s*rel="next"/.exec(res.headers.get("link") ?? "");
    url = next ? new URL(next[1], "https://registry-1.docker.io").href : null;
  }
  return all;
}
