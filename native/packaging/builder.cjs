const base = require('../../electron-builder.config.cjs');

const scripts = { afterInstall: 'native/packaging/after-install.sh', afterRemove: 'native/packaging/after-remove.sh' };

module.exports = {
  appId: base.appId,
  productName: base.productName,
  copyright: base.copyright,
  directories: base.directories,
  publish: base.publish,
  win: base.win,
  nsis: { ...base.nsis, packElevateHelper: false },
  linux: base.linux,
  deb: { ...scripts, depends: ['libc6 (>= 2.31)', 'libfontconfig1', 'libxkbcommon0', 'libxkbcommon-x11-0', 'libxcursor1', 'libxi6'] },
  rpm: { ...scripts, depends: ['libfontconfig.so.1()(64bit)', 'libxkbcommon.so.0()(64bit)', 'libxkbcommon-x11.so.0()(64bit)', 'libXcursor.so.1()(64bit)', 'libXi.so.6()(64bit)'] },
  mac: { ...base.mac, identity: null, hardenedRuntime: false, notarize: false },
  dmg: base.dmg,
};
