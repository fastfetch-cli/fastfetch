#!/usr/bin/env sh

set -e

cargo run --release --locked -- "$@"
