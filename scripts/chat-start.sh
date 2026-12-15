#!/bin/sh
# Trusted project SessionStart hook. Never read the host's chat input or install anything.
set -u
case "${FETA_UPDATE_CHECK:-}" in 0|[Ff][Aa][Ll][Ss][Ee]|[Oo][Ff][Ff]) echo '{}'; exit 0 ;; esac
if [ "${FETA_AGENT_CHILD:-}" = 1 ]; then echo '{}'; exit 0; fi
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd) || exit 0
for bin in "$root/target/release/feta" "$root/target/debug/feta" feta; do
    if command -v "$bin" >/dev/null 2>&1 && reply=$("$bin" check-update --hook </dev/null 2>/dev/null); then
        printf '%s\n' "$reply"
        exit 0
    fi
done

# A fresh development checkout has no executable yet. Compare only public
# main to the local HEAD. A different hash does not imply an upgrade.
context='Feta version check unavailable. Continue offline.'
remote=$(curl -q --silent --fail --proto '=https' --max-time 2 --connect-timeout 1 \
    --max-filesize 128 -H 'Accept: application/vnd.github.sha' \
    https://api.github.com/repos/ollybarrow/feta/commits/main </dev/null 2>/dev/null) || remote=''
local_head=$(git -C "$root" rev-parse --verify HEAD 2>/dev/null) || local_head=''
case "$remote" in
    ''|*[!0-9a-fA-F]*) ;;
    *)
        if [ "${#remote}" = 40 ] && [ -n "$local_head" ]; then
            if [ "$remote" = "$local_head" ]; then
                context='Feta checkout matches GitHub main.'
            else
                context='Feta checkout differs from GitHub main. Check revision history before updating.'
            fi
        fi ;;
esac
printf '{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"%s"}}\n' "$context"
