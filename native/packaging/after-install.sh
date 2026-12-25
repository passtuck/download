#!/bin/sh
update-alternatives --remove '${executable}' '/opt/${sanitizedProductName}/${executable}' >/dev/null 2>&1 || true
ln -sf '/opt/${sanitizedProductName}/${executable}' '/usr/bin/${executable}'
if [ -e '/etc/apparmor.d/${executable}' ]; then
  apparmor_parser --remove '/etc/apparmor.d/${executable}' >/dev/null 2>&1 || true
  rm -f '/etc/apparmor.d/${executable}'
fi
update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
exit 0
