const base = require('../../electron-builder.config.cjs');

module.exports = {
  appId: base.appId,
  productName: base.productName,
  copyright: base.copyright,
  directories: base.directories,
  publish: base.publish,
  win: base.win,
  nsis: { ...base.nsis, packElevateHelper: false },
  linux: base.linux,
  deb: { depends: ['libc6', 'libfontconfig1', 'libxkbcommon0', 'libxkbcommon-x11-0'] },
  rpm: { depends: ['glibc', 'fontconfig', 'libxkbcommon', 'libxkbcommon-x11'] },
  mac: { ...base.mac, identity: null, hardenedRuntime: false, notarize: false },
  dmg: base.dmg,
};
