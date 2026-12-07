#!/bin/bash
# Fail when deployment-specific Cloudflare values leak into tracked templates.

set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

ID_PATTERN='20af5d7e521c82550b1ffe8705e981c5|884ae30b-0a93-4716-83f6-89f62a18156a|e35b69000ee445469639878d623139a5'
PROFILE_PATTERN='newsblur'
TARGETS=(Makefile AGENTS.md README.md scripts workers/crabigator-api)

scan_matches() {
    local pattern="$1"
    shift
    local skip_tests="$1"
    if command -v rg >/dev/null 2>&1; then
        local globs=(
            --glob '!workers/crabigator-api/wrangler.jsonc'
            --glob '!workers/crabigator-api/wrangler.production.jsonc'
            --glob '!scripts/check-portability.sh'
            --glob '!**/node_modules/**'
            --glob '!.wrangler/**'
            --glob '!.git/**'
        )
        if [ "$skip_tests" = "1" ]; then
            globs+=(
                --glob '!workers/crabigator-api/test/**'
                --glob '!workers/crabigator-api/scripts/test-*.mjs'
            )
        fi
        rg -n --hidden "${globs[@]}" "$pattern" "${TARGETS[@]}"
    else
        local excludes=(
            --exclude='wrangler.jsonc'
            --exclude='wrangler.production.jsonc'
            --exclude='check-portability.sh'
            --exclude-dir='node_modules'
            --exclude-dir='.wrangler'
            --exclude-dir='.git'
        )
        if [ "$skip_tests" = "1" ]; then
            excludes+=(
                --exclude-dir='test'
                --exclude='test-*.mjs'
            )
        fi
        grep -rnE "${excludes[@]}" "$pattern" "${TARGETS[@]}"
    fi
}

check_pattern() {
    local pattern="$1"
    local skip_tests="$2"
    local status=0
    scan_matches "$pattern" "$skip_tests" || status=$?
    if [ "$status" -eq 0 ]; then
        echo "Deployment-specific Cloudflare values found in tracked files."
        exit 1
    elif [ "$status" -ne 1 ]; then
        echo "Portability scan failed with exit code $status."
        exit "$status"
    fi
}

check_pattern "$ID_PATTERN" 0
check_pattern "$PROFILE_PATTERN" 1

if [ -e workers/crabigator-api/wrangler.toml ]; then
    echo "Use the tracked wrangler.example.jsonc and ignored wrangler.jsonc instead of wrangler.toml."
    exit 1
fi

if ! git check-ignore -q workers/crabigator-api/wrangler.jsonc; then
    echo "workers/crabigator-api/wrangler.jsonc must stay ignored."
    exit 1
fi

echo "Portability check passed."
