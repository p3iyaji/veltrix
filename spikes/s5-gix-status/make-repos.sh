#!/usr/bin/env bash
# Spike S5: builds the test repositories under <workdir>/repos.
# Usage: spikes/s5-gix-status/make-repos.sh <workdir>
set -euo pipefail
W=${1:?workdir}; R=$W/repos; mkdir -p "$R"
g() { git -c user.name=spike -c user.email=spike@example.invalid -c commit.gpgsign=false "$@"; }

# 1. Synthetic: one of every change type.
rm -rf "$R/synthetic" "$R/sub-origin"
mkdir -p "$R/sub-origin" && cd "$R/sub-origin" && g init -q -b main && echo sub > s.txt && g add . && g commit -qm sub
mkdir -p "$R/synthetic" && cd "$R/synthetic" && g init -q -b main
printf 'build/\n*.log\n' > .gitignore
for f in keep modify staged-modify both delete-wt delete-staged rename-me exec typechange conflict; do echo "$f" > "$f.txt"; done
printf 'line1\r\nline2\r\n' > crlf.txt
echo "UPPER" > filtered.txt
printf '* text=auto\nfiltered.txt filter=upper\n' > .gitattributes
mkdir -p "dir with spaces" "ünïcode" deep/a/b && echo x > "dir with spaces/file name.txt" && echo y > "ünïcode/fïle.txt" && echo z > deep/a/b/c.txt
g -c protocol.file.allow=always submodule add -q "$R/sub-origin" vendor/sub
g add . && g commit -qm base
g switch -q -c other && echo other > conflict.txt && g commit -qam other && g switch -q main
echo main > conflict.txt && g commit -qam main
g merge -q other >/dev/null 2>&1 || true                              # UU conflict.txt
echo changed >> modify.txt                                            # .M
echo changed >> staged-modify.txt && g add staged-modify.txt          # M.
echo staged >> both.txt && g add both.txt && echo wt >> both.txt      # MM
rm delete-wt.txt                                                      # .D
g rm -q delete-staged.txt                                             # D.
g mv rename-me.txt renamed.txt                                        # R.
chmod +x exec.txt                                                     # .M (mode)
rm typechange.txt && ln -s keep.txt typechange.txt                    # .T
echo new > added.txt && g add added.txt                               # A.
echo ita > intent.txt && g add -N intent.txt                          # .A
mkdir -p untracked/nested && echo u > untracked/nested/u.txt && echo u > top-untracked.txt
mkdir -p build && echo ignored > build/out.txt && echo ignored > debug.log
echo "dirty" >> "dir with spaces/file name.txt" && echo "dirty" >> "ünïcode/fïle.txt"
(cd vendor/sub && echo more >> s.txt && echo new > untracked-in-sub.txt)   # submodule dirty
# Clean filter: `filtered.txt` in the worktree differs only by case; after the filter it's unchanged.
g config filter.upper.clean "tr a-z A-Z" && echo "upper" > filtered.txt
# CRLF file touched without content change
touch crlf.txt
echo "synthetic ready"

# 2. A fresh Laravel app (vendor/ and node_modules/ are ignored by its .gitignore). Needs composer.
if ! command -v composer >/dev/null; then echo "laravel skipped (no composer)";
elif [[ ! -d "$R/laravel/.git" ]]; then
  rm -rf "$R/laravel"
  if composer create-project --quiet --no-interaction --prefer-dist laravel/laravel "$R/laravel" >"$W/composer.log" 2>&1; then
    (cd "$R/laravel" && g init -q -b main && g add . && g commit -qm init)
  else
    echo "laravel skipped (composer failed: $(tail -2 "$W/composer.log" | tr '\n' ' '))"; rm -rf "$R/laravel"
  fi
fi
[[ -d "$R/laravel/.git" ]] && cd "$R/laravel" && echo "// change" >> routes/web.php && echo "x" > storage/new-untracked.txt
[[ -d "$R/laravel/.git" ]] && echo "laravel ready ($(git ls-files | wc -l | tr -d ' ') tracked)"

# 2b. Git LFS (only if git-lfs is installed): pointer files with the lfs filter process.
if git lfs version >/dev/null 2>&1; then
  rm -rf "$R/lfs" && mkdir -p "$R/lfs" && cd "$R/lfs" && g init -q -b main && git lfs install --local >/dev/null
  git lfs track "*.bin" >/dev/null
  head -c 1048576 /dev/urandom > big.bin && head -c 1048576 /dev/urandom > same.bin && echo t > small.txt
  g add . && g commit -qm lfs
  head -c 1048576 /dev/urandom > big.bin       # modified LFS file
  touch same.bin                               # stat change only: needs the clean filter to decide
  head -c 1000 /dev/urandom > new.bin          # untracked LFS-pattern file
  echo "lfs ready ($(git lfs version | cut -d' ' -f1))"
else
  echo "lfs skipped (git-lfs not installed)"
fi

# 3. Large: shallow Linux kernel checkout (SKIP_LINUX=1 on Windows: names like aux.c are invalid there).
[[ -n "${SKIP_LINUX:-}" ]] && { echo "linux skipped"; exit 0; }
if [[ ! -d "$R/linux/.git" ]]; then
  git clone -q --depth 1 https://github.com/torvalds/linux.git "$R/linux"
fi
cd "$R/linux" && echo "/* spike */" >> README && echo x > spike-untracked.txt && g rm -q --cached MAINTAINERS 2>/dev/null || true
echo "linux ready ($(git ls-files | wc -l | tr -d ' ') tracked)"
