#!/bin/bash

# Required parameters:
# @raycast.schemaVersion 1
# @raycast.title aibo: 停止
# @raycast.mode compact

# Optional parameters:
# @raycast.packageName aibo

exec "${AIBO_BIN:-$HOME/.cargo/bin/aibo}" stop 2>&1
