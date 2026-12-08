#!/usr/bin/env bash
set -euo pipefail

BUILD_USER="${BUILD_USER:-builder}"
NODE_MAJOR="${NODE_MAJOR:-24}"

if [ "$(id -u)" -ne 0 ]; then
  echo "provision.sh must run as root" >&2
  exit 1
fi

export DEBIAN_FRONTEND=noninteractive

apt-get update -qq
apt-get install -y -qq --no-install-recommends \
  ca-certificates curl gnupg git rsync unzip xz-utils file \
  build-essential python3 \
  fakeroot dpkg-dev rpm libarchive-tools squashfs-tools \
  libnss3 libatk-bridge2.0-0 libgtk-3-0 libgbm1 libasound2t64 libxss1 libxtst6 libnotify4 libsecret-1-0 \
  xvfb >/dev/null

current_major="$(node -v 2>/dev/null | sed -E 's/^v([0-9]+).*/\1/' || true)"
if [ "${current_major:-0}" != "$NODE_MAJOR" ]; then
  install -d -m 0755 /etc/apt/keyrings
  curl -fsSL https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key | gpg --dearmor --yes -o /etc/apt/keyrings/nodesource.gpg
  echo "deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://deb.nodesource.com/node_${NODE_MAJOR}.x nodistro main" > /etc/apt/sources.list.d/nodesource.list
  apt-get update -qq
  apt-get install -y -qq nodejs >/dev/null
fi

if ! id "$BUILD_USER" >/dev/null 2>&1; then
  useradd -m -s /bin/bash "$BUILD_USER"
fi

cat > /etc/wsl.conf <<EOF
[user]
default=$BUILD_USER

[boot]
systemd=false

[interop]
appendWindowsPath=false

[automount]
options="metadata,umask=22,fmask=11"
EOF

sudo -u "$BUILD_USER" bash -lc 'mkdir -p ~/src ~/.cache/electron ~/.cache/electron-builder && git config --global init.defaultBranch main && git config --global --add safe.directory "*"'

echo "node $(node -v), npm $(npm -v), rpmbuild $(rpmbuild --version | awk '{print $3}'), user $BUILD_USER"
