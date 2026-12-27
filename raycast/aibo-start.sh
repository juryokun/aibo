#!/bin/bash

# Required parameters:
# @raycast.schemaVersion 1
# @raycast.title aibo: 追加して開始
# @raycast.mode compact

# Optional parameters:
# @raycast.packageName aibo
# @raycast.argument1 { "type": "text", "placeholder": "タスク名" }
# @raycast.argument2 { "type": "text", "placeholder": "プロジェクト", "optional": true }

exec "${AIBO_BIN:-$HOME/.cargo/bin/aibo}" add --start -p "$2" -- "$1" 2>&1
