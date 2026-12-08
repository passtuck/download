const { app } = require('electron');

const dict = {
  en: {
    trayOpen: 'Open Passtuck',
    trayRestart: 'Restart to update to {version}',
    trayDownloading: 'Downloading update… {percent}%',
    trayQuit: 'Quit Passtuck',
    checkForUpdates: 'Check for Updates…',
    about: 'About Passtuck',
    showLogs: 'Show Logs',
    cut: 'Cut',
    copy: 'Copy',
    paste: 'Paste',
    selectAll: 'Select All',
  },
  ru: {
    trayOpen: 'Открыть Passtuck',
    trayRestart: 'Перезапустить и обновить до {version}',
    trayDownloading: 'Загрузка обновления… {percent}%',
    trayQuit: 'Выйти из Passtuck',
    checkForUpdates: 'Проверить обновления…',
    about: 'О Passtuck',
    showLogs: 'Показать логи',
    cut: 'Вырезать',
    copy: 'Копировать',
    paste: 'Вставить',
    selectAll: 'Выделить всё',
  },
  uk: {
    trayOpen: 'Відкрити Passtuck',
    trayRestart: 'Перезапустити й оновити до {version}',
    trayDownloading: 'Завантаження оновлення… {percent}%',
    trayQuit: 'Вийти з Passtuck',
    checkForUpdates: 'Перевірити оновлення…',
    about: 'Про Passtuck',
    showLogs: 'Показати логи',
    cut: 'Вирізати',
    copy: 'Копіювати',
    paste: 'Вставити',
    selectAll: 'Виділити все',
  },
};

let preferred = null;

function locale() {
  if (preferred && dict[preferred]) return preferred;
  const lang = app.getLocale().slice(0, 2).toLowerCase();
  return dict[lang] ? lang : 'en';
}

function setLocale(value) {
  if (dict[value]) preferred = value;
}

function t(key, params = {}) {
  const text = dict[locale()][key] ?? dict.en[key] ?? key;
  return text.replace(/\{(\w+)\}/g, (_, k) => String(params[k] ?? ''));
}

module.exports = { t, setLocale, locale };
