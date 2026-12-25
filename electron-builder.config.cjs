const signed = Boolean(process.env.CSC_LINK || process.env.CSC_NAME);

module.exports = {
  appId: 'com.passtuck.desktop',
  productName: 'Passtuck',
  copyright: `© ${new Date().getFullYear()} Passtuck`,
  directories: {
    output: 'release',
    buildResources: 'build',
  },
  files: ['src/**/*', 'build/icon.png', 'build/trayTemplate*.png', 'package.json', '!**/*.map'],
  extraResources: [{ from: 'renderer', to: 'renderer', filter: ['**/*'] }],
  extraMetadata: {
    passtuck: { signed, builtAt: new Date().toISOString() },
  },
  asar: true,
  electronFuses: {
    runAsNode: false,
    enableCookieEncryption: true,
    enableNodeOptionsEnvironmentVariable: false,
    enableNodeCliInspectArguments: false,
    enableEmbeddedAsarIntegrityValidation: true,
    onlyLoadAppFromAsar: true,
    grantFileProtocolExtraPrivileges: false,
  },
  electronLanguages: ['en-US', 'ru', 'uk'],
  publish: [
    {
      provider: 'github',
      owner: 'passtuck',
      repo: 'download',
      releaseType: 'draft',
    },
  ],
  win: {
    target: [{ target: 'nsis', arch: ['x64'] }],
    icon: 'build/icon.png',
    artifactName: '${productName}-Setup-${arch}.${ext}',
  },
  nsis: {
    oneClick: true,
    perMachine: false,
    deleteAppDataOnUninstall: false,
    createDesktopShortcut: 'always',
    createStartMenuShortcut: true,
    shortcutName: 'Passtuck',
    uninstallDisplayName: 'Passtuck',
  },
  linux: {
    target: [
      { target: 'AppImage', arch: ['x64'] },
      { target: 'deb', arch: ['x64'] },
      { target: 'rpm', arch: ['x64'] },
    ],
    icon: 'build/icon.png',
    category: 'Utility',
    executableName: 'passtuck',
    syncDesktopName: true,
    synopsis: 'Team password manager',
    description: 'Passtuck keeps passwords, 2FA codes and secrets end-to-end encrypted and shares them with your team.',
    maintainer: 'Passtuck <support@passtuck.com>',
    vendor: 'Passtuck',
    artifactName: '${productName}-${arch}.${ext}',
    desktop: {
      entry: {
        Name: 'Passtuck',
        Keywords: 'password;vault;2fa;security;',
      },
    },
  },
  deb: {
    depends: ['libnotify4', 'libxtst6', 'libnss3', 'libsecret-1-0'],
  },
  mac: {
    target: [
      { target: 'dmg', arch: ['universal'] },
      { target: 'zip', arch: ['universal'] },
    ],
    icon: 'build/icon.png',
    category: 'public.app-category.productivity',
    artifactName: '${productName}-${arch}.${ext}',
    hardenedRuntime: signed,
    identity: signed ? undefined : '-',
    notarize: signed && Boolean(process.env.APPLE_API_KEY || process.env.APPLE_ID),
  },
  dmg: {
    artifactName: '${productName}-${arch}.${ext}',
  },
};
