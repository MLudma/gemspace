#!/usr/bin/env bash
# Test fixture for whelp_exec tests. Emits a fixed wire-format response.
# Args: $1 = "serve", $2 = url
case "$2" in
    *"/cache-me"*)
        printf 'TTL: 30\n20 text/gemini; charset=utf-8\n---\ncached response\n'
        ;;
    *"/no-cache"*)
        printf 'TTL: 0\n20 text/gemini; charset=utf-8\n---\nlive response\n'
        ;;
    *"/not-found"*)
        printf 'TTL: 60\n51 not found\n---\n'
        ;;
    *"/server-error"*)
        printf 'TTL: 60\n50 something broke\n---\n'
        ;;
    *"/exit-fail"*)
        echo "fixture intentional failure" >&2
        exit 1
        ;;
    *"/malformed"*)
        printf 'this is not the wire format\n'
        ;;
    *"/timeout"*)
        exec sleep 30
        ;;
    *"/oversized"*)
        # Emit > MAX_OUTPUT (5 MiB) bytes so wyrm's streaming cap fires.
        # dd writes to stdout; stderr noise is suppressed.
        dd if=/dev/zero bs=1048576 count=6 2>/dev/null
        ;;
    *)
        printf 'TTL: 60\n20 text/gemini; charset=utf-8\n---\nhello\n'
        ;;
esac
