# Spike S6: bind-mount performance on macOS

Times `composer install`, `npm ci` and `npm run build` with the run worktree bind-mounted,
hybrid (bind mount + dependency directories on a volume), and copied into a volume, on
Docker Desktop (VirtioFS), with warm package caches.

Result: hybrid is 1.6–3x faster than bind and avoids copying (27 s for a 97k-file repo).
macOS `tar` adds AppleDouble `._*` files unless `COPYFILE_DISABLE=1 --no-mac-metadata` is used.

```sh
# needs the s10-tool-php8.5 image and a Laravel app from spike S10
./run.sh /tmp/s6 /path/to/laravel-app 3
```
