#!/bin/sh
case "$1" in
  upgrade | 1) exit 0 ;;
esac
if [ "$(readlink '/usr/bin/${executable}')" = '/opt/${sanitizedProductName}/${executable}' ]; then
  rm -f '/usr/bin/${executable}'
fi
exit 0
