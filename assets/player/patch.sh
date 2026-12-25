#!/bin/sh
set -eu
action=$1
patch=$(cd "$(dirname "$0")" && pwd)
folder=$(head -n 1 "$patch/folder.txt" | tr -d '\r')
remembered="$patch/game.txt"
backup="$patch/backup"
manifest="$patch/files.tsv"
installed="$patch/installed.tsv"
replaced="$patch/replaced.tsv"
decoder="$patch/xdelta3decode"
tab=$(printf '\t')

fail() {
    echo "$1"
    exit 1
}

sha() {
    if [ -f "$1" ]; then sha256sum "$1" | cut -d ' ' -f 1; fi
}

find_data() {
    next="$(dirname "$patch")/$folder"
    if [ -d "$next" ]; then
        echo "$next"
        return
    fi
    saved=$(head -n 1 "$remembered" 2>/dev/null || true)
    if [ -n "$saved" ] && [ -d "$saved" ]; then
        echo "$saved"
        return
    fi
    echo "Cannot find the game folder next to this file." >&2
    echo "Drag the game folder, the one that has $folder inside, into this window, then press Enter." >&2
    printf 'Game folder: ' >&2
    read -r answer
    answer=$(printf '%s' "$answer" | sed 's/^ *//; s/ *$//')
    case $answer in
    \"*|\'*) answer=$(printf '%s' "$answer" | sed "s/^['\"]//; s/['\"]\$//") ;;
    *) answer=$(printf '%s' "$answer" | sed 's/\\\(.\)/\1/g') ;;
    esac
    for candidate in "$answer/$folder" "$answer"; do
        if [ "$(basename "$candidate")" = "$folder" ] && [ -d "$candidate" ]; then
            echo "$candidate"
            return
        fi
    done
    echo "There is no $folder in $answer. Choose the folder of the game this patch is for." >&2
    return 1
}

move_checked() {
    if [ "$(sha "$1")" != "$2" ]; then
        rm -f "$1"
        fail "Could not write $3."
    fi
    mv -f "$1" "$3"
}

is_restorable() {
    [ "$(sha "$data/$4")" = "$2" ] && [ "$(sha "$backup/$(basename "$3" .vcdiff)")" = "$1" ]
}

restore_originals() {
    sed '1!G;h;$!d' "$1" > "$1.reversed"
    while IFS="$tab" read -r original patched delta file; do
        cp "$backup/$(basename "$delta" .vcdiff)" "$data/$file.ufk-partial"
        move_checked "$data/$file.ufk-partial" "$original" "$data/$file"
        echo "Restored $file"
    done < "$1.reversed"
    rm -f "$1.reversed"
}

remove_backups() {
    while IFS="$tab" read -r original patched delta file; do
        rm -f "$backup/$(basename "$delta" .vcdiff)"
    done < "$1"
}

find_replaced() {
    : > "$replaced"
    [ -f "$installed" ] || return 0
    while IFS="$tab" read -r original patched delta file; do
        line="$original$tab$patched$tab$delta$tab$file"
        if ! grep -qxF -e "$line" "$manifest" && is_restorable "$original" "$patched" "$delta" "$file"; then
            printf '%s\n' "$line" >> "$replaced"
        fi
    done < "$installed"
}

check_install() {
    wrong=""
    while IFS="$tab" read -r original patched delta file; do
        current=$(sha "$data/$file")
        if [ "$current" != "$original" ] && [ "$current" != "$patched" ] && ! grep -q "^$original$tab[0-9a-f]*$tab$delta$tab" "$replaced"; then
            wrong="$wrong  $file
"
        fi
    done < "$manifest"
    if [ -n "$wrong" ]; then
        rm -f "$replaced"
        printf 'These game files are not the version this patch is for:\n%s' "$wrong"
        fail "Nothing was changed. Ask the author of the patch which game version it is for."
    fi
}

install_fonts() {
    data=$(find_data) || exit 1
    find_replaced
    check_install
    chmod +x "$decoder"
    echo "$data" > "$remembered"
    mkdir -p "$backup"
    restore_originals "$replaced"
    remove_backups "$replaced"
    rm -f "$replaced"
    cp "$manifest" "$installed"
    while IFS="$tab" read -r original patched delta file; do
        [ "$(sha "$data/$file")" = "$original" ] || continue
        name=$(basename "$delta" .vcdiff)
        cp "$data/$file" "$backup/$name"
        "$decoder" -d -f -s "$data/$file" "$patch/$delta" "$data/$file.ufk-partial" < /dev/null
        move_checked "$data/$file.ufk-partial" "$patched" "$data/$file"
        echo "Patched $file"
    done < "$manifest"
    report_unsaved
    echo "Done. Start the game and check the text."
}

report_unsaved() {
    unsaved=""
    while IFS="$tab" read -r original patched delta file; do
        name=$(basename "$delta" .vcdiff)
        if [ "$(sha "$data/$file")" = "$patched" ] && [ "$(sha "$backup/$name")" != "$original" ]; then
            unsaved="$unsaved  $file
"
        fi
    done < "$manifest"
    if [ -n "$unsaved" ]; then
        printf 'These files were already patched, and ufk-patch has no copy of their originals:\n%s' "$unsaved"
        echo "Restore cannot put them back. To undo, let Steam or your game launcher check the game files."
    fi
}

check_restore() {
    changed=""
    while IFS="$tab" read -r original patched delta file; do
        if [ "$(sha "$data/$file")" != "$original" ] && ! is_restorable "$original" "$patched" "$delta" "$file"; then
            changed="$changed  $file
"
        fi
    done < "$list"
    if [ -n "$changed" ]; then
        printf 'These game files were changed after the install, for example by a game update:\n%s' "$changed"
        fail "Nothing was changed. Let Steam or your game launcher check the game files instead."
    fi
}

restore_files() {
    [ -f "$remembered" ] || fail "The fonts are not installed, nothing to restore."
    data=$(find_data)
    list=$manifest
    if [ -f "$installed" ]; then list=$installed; fi
    check_restore
    : > "$replaced"
    while IFS="$tab" read -r original patched delta file; do
        [ "$(sha "$data/$file")" = "$patched" ] || continue
        printf '%s\n' "$original$tab$patched$tab$delta$tab$file" >> "$replaced"
    done < "$list"
    if [ ! -s "$replaced" ]; then
        rm -f "$replaced"
        echo "Nothing to restore: the files in $data are the original ones."
        return
    fi
    restore_originals "$replaced"
    remove_backups "$list"
    rm -f "$replaced" "$remembered" "$installed"
    if ! rmdir "$backup" 2>/dev/null; then
        echo "Done, but ufk-patch/backup still holds original files of an older patch. To undo that patch too, let Steam or your game launcher check the game files."
        return
    fi
    echo "Done. The game has its original files again."
}

command -v sha256sum > /dev/null || fail "This script needs the sha256sum command, which comes with coreutils."
if [ "$action" = install ]; then install_fonts; else restore_files; fi
