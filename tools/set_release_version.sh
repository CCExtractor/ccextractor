#!/usr/bin/env bash
set -euo pipefail

# Sync CCExtractor release version from a git tag (e.g. v0.96.6 or 0.96.6)
# into the build headers and autotools definitions before compiling packages.

tag=${1:-}
version=${tag#v}
if [[ ! $version =~ ^[0-9][0-9A-Za-z.+_-]*$ ]]; then
    printf 'Invalid CCExtractor release tag: %s\n' "$tag" >&2
    exit 1
fi

tmp_file=""
trap 'rm -f "${tmp_file:-}"' EXIT

replace_in_file() {
    local file=$1 pattern=$2 replacement=$3
    if ! grep -q "$pattern" "$file"; then
        printf 'Missing version pattern in %s\n' "$file" >&2
        exit 1
    fi
    tmp_file=$(mktemp "$file.XXXXXX")
    cp -p "$file" "$tmp_file"
    sed "s|$pattern|$replacement|" "$file" > "$tmp_file"
    mv -f "$tmp_file" "$file"
    tmp_file=""
}

replace_in_file src/lib_ccx/lib_ccx.h '^#define VERSION "[^"]*"' "#define VERSION \"$version\""
replace_in_file linux/configure.ac '^AC_INIT(\[CCExtractor\], \[[^]]*\]' "AC_INIT([CCExtractor], [$version]"
replace_in_file mac/configure.ac '^AC_INIT(\[CCExtractor\],\[[^]]*\]' "AC_INIT([CCExtractor],[$version]"

printf 'CCExtractor release version %s\n' "$version"
