#!/usr/bin/env bash
cd "$(dirname "$0")"
chmod +x ./setup-1click.cmd 2>/dev/null || true
exec sh ./setup-1click.cmd
