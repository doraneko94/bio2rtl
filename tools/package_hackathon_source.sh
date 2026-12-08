#!/usr/bin/env bash
# Export the portable compiler, demonstration inputs, proof sources and public reports.
set -euo pipefail
rev=${1:?usage: package_hackathon_source.sh REV NEW.tar.gz}
out=${2:?expected output archive}
cd "$(git rev-parse --show-toplevel)"
id=$(git rev-parse --verify "$rev^{commit}")
# Historical unredacted logs and local tool binaries are outside this distribution.
paths=(.github/workflows Makefile Cargo.toml Cargo.lock build.rs src tools tests examples technology LICENSE
       README.md README_ja.md FILE_GUIDE.md FILE_GUIDE_ja.md CHANGELOG.md
       docs/FPGA_RELEASE.md docs/FPGA_RELEASE_ja.md docs/FPGA_REPRODUCTION.md docs/FPGA_REPRODUCTION_ja.md
       docs/CLI.md docs/SETUP.md docs/TOML.md docs/VERIFICATION.md docs/XSCHEM_OUTPUTS.md
       docs/release-candidate)
while IFS= read -r path; do
    [[ $path != *.json ]] || paths+=("$path")
done < <(git ls-tree -r --name-only "$id" docs/baseline)
# Write a temporary file and link it without overwriting an existing export.
temp=$(mktemp -- "${out}.XXXXXX")
trap 'unlink -- "$temp"' EXIT
git archive --format=tar --prefix=bio2rtl/ "$id" -- "${paths[@]}" | gzip -n >"$temp"
ln -- "$temp" "$out"
sha256sum "$out"
