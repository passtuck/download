#!/bin/bash
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq build-essential curl ca-certificates perl pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev >/dev/null
curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
. "$HOME/.cargo/env"
cargo build --release --locked -p passtuck-native
chmod -R a+rwX target
