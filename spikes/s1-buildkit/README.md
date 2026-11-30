# Spike S1: BuildKit through bollard

Tests image builds through `bollard` 0.21 (classic `/build` route and BuildKit gRPC route)
and through `docker buildx`: secret mounts, cross-platform builds, progress, failure output,
secret leaks into the image, and secret rotation vs BuildKit's cache.

Result: bollard can't give both secrets and progress, so builds use the runtime CLI.
BuildKit reuses cached secret steps after a secret changes, so builds pass the secrets'
versions as `VELTRIX_SECRET_VERSIONS` to invalidate the cache.

Run (Docker Desktop or another Docker-compatible runtime; local throwaway images only):

```sh
W=/tmp/s1 && CARGO_TARGET_DIR=$W/target cargo build --release
./run.sh $W        # routes, cross-platform, leak scan, buildx
./rotation.sh $W   # secret rotation vs cache; missing secret without cache
```
