#!/usr/bin/env bash
# Run from bio2rtl with Git, Rust, Python 3.10+ and pyserial, using a new directory.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
work=$(mkdir -- "$1" && cd "$1" && pwd)
cd "$root"
record=docs/practical/upstream-matrix.json
checkout() {
    local tool=$1 version=$2 repo=$3 path=$4 sha pin
    sha=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]][sys.argv[3]])' "$record" "$tool" "$version")
    git init -q "$work/$path"
    git -C "$work/$path" fetch --quiet --depth 1 "https://github.com/$repo.git" "$sha"
    git -C "$work/$path" checkout --quiet --detach FETCH_HEAD
    test "$(git -C "$work/$path" rev-parse HEAD)" = "$sha"
    if [[ $version == pr ]]; then
        if [[ $tool == xous ]]; then
            pin="git checkout --detach $sha"
        else
            pin="pipx install \"git+https://github.com/$repo.git@$sha\""
        fi
        for readme in README.md README_ja.md; do
            grep -Fqx "$pin" "$readme"
        done
    fi
}
checkout xous official betrusted-io/xous-core xous-base
checkout xous pr doraneko94/xous-core xous
checkout bio_loader official baochip/bio-loader loader-base
checkout bio_loader pr doraneko94/bio-loader loader
# Repeat the folder merge in the disposable checkout; include untracked files in the check.
cmds=apps-dabao/dabao-console/src/cmds
cp -R examples/dabao-console/replacement/apps-dabao "$work/xous/"
diff -u <(printf '%s\n' "$cmds/counter.rs" "$cmds/serialpdm.rs" "$cmds/test.rs") \
    <(git -C "$work/xous" ls-files --modified --others --exclude-standard | LC_ALL=C sort)
cmp "$work/xous/$cmds/bio.rs" <(git -C "$work/xous" show "HEAD:$cmds/bio.rs")

cargo test --locked --manifest-path "$work/xous/apps-dabao/dabao-console/tests/bio-loader/Cargo.toml"
python3 -m unittest discover -s "$work/loader/tests" -v
python3 tests/practical/upstream_matrix.py "$work/xous-base" "$work/xous" \
    "$work/loader-base" "$work/loader" "$work/matrix.json"
cmp "$record" "$work/matrix.json"
