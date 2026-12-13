#!/usr/bin/env bash
# Bind the PDK's installed cell libraries inside one generated Xschem project.
set -eu
cd "${1:?provide the generated xschem directory}"
root=${PDK_ROOT:-"$HOME/pdk"}
lib="$root/libs.tech/xschem"
if [ ! -d "$lib" ]; then lib="$root/${PDK:-TR-1um}/libs.tech/xschem"; fi
lib=$(realpath "$lib")
link_library() {
    local target="$1" old="$2" actual
    actual="$lib/$target"
    if [ ! -d "$actual" ]; then actual="$lib/$old"; fi
    test -d "$actual" || { echo "Missing PDK library $target ($old)" >&2; exit 1; }
    if [ -e "$target" ]; then
        test "$(realpath "$target")" = "$(realpath "$actual")" || { echo "Existing library differs: $target" >&2; exit 1; }
    else
        ln -s "$actual" "$target"
    fi
}
link_library TR-1um_5_stdcell IP62_5_stdcell
link_library TR-1umLIB IP62LIB
