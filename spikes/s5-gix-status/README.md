# Spike S5: gix status vs git status

Compares `gix` 0.91 status with `git status --porcelain=v2 -uall` (normalised to `path → XY`)
and times both. Result: exact match on a synthetic repo with every change type, a Laravel app
and the Linux kernel (97k files); gix is faster. Two rules came out of it: open untrusted repos
with reduced trust (gix runs repo-configured filter commands otherwise), and let the Git CLI
refresh the index after bulk changes (gix status doesn't write it back).

```sh
W=/tmp/s5 && CARGO_TARGET_DIR=$W/target cargo build --release
./make-repos.sh $W                                  # synthetic, laravel (needs composer), linux (shallow clone)
$W/target/release/spike-s5-gix-status $W/repos/synthetic 5
REDUCED_TRUST=1 GIX_ONLY=1 $W/target/release/spike-s5-gix-status $W/repos/synthetic
```
Not yet run: an LFS repository with git-lfs installed.
