const { app } = require('electron');

const dict = {
  en: {
    readyTitle: 'Update ready',
    readyMessage: 'Passtuck {version} has been downloaded.',
    readyDetail: 'Restart the app to finish updating. Your vault stays locked and encrypted.',
    restart: 'Restart now',
    later: 'Later',
    availableTitle: 'Update available',
    availableMessage: 'Passtuck {version} is available.',
    availableDetail: 'Download the new version from the Passtuck website.',
    download: 'Download',
    latestTitle: 'No updates',
    latestMessage: 'You have the latest version of Passtuck ({version}).',
    errorTitle: 'Update failed',
    errorMessage: 'Could not check for updates.',
    ok: 'OK',
    checkForUpdates: 'Check for Updates…',
    about: 'About Passtuck',
    showLogs: 'Show Logs',
    cut: 'Cut',
    copy: 'Copy',
    paste: 'Paste',
    selectAll: 'Select All',
  },
  ru: {
    readyTitle: 'Обновление готово',
    readyMessage: 'Passtuck {version} загружен.',
    readyDetail: 'Перезапустите приложение, чтобы завершить обновление. Хранилище останется зашифрованным.',
    restart: 'Перезапустить',
    later: 'Позже',
    availableTitle: 'Доступно обновление',
    availableMessage: 'Вышла версия Passtuck {version}.',
    availableDetail: 'Скачайте новую версию на сайте Passtuck.',
    download: 'Скачать',
    latestTitle: 'Обновлений нет',
    latestMessage: 'У вас последняя версия Passtuck ({version}).',
    errorTitle: 'Ошибка обновления',
    errorMessage: 'Не удалось проверить обновления.',
    ok: 'OK',
    checkForUpdates: 'Проверить обновления…',
    about: 'О Passtuck',
    showLogs: 'Показать логи',
    cut: 'Вырезать',
    copy: 'Копировать',
    paste: 'Вставить',
    selectAll: 'Выделить всё',
  },
  uk: {
    readyTitle: 'Оновлення готове',
    readyMessage: 'Passtuck {version} завантажено.',
    readyDetail: 'Перезапустіть застосунок, щоб завершити оновлення. Сховище залишиться зашифрованим.',
    restart: 'Перезапустити',
    later: 'Пізніше',
    availableTitle: 'Доступне оновлення',
    availableMessage: 'Вийшла версія Passtuck {version}.',
    availableDetail: 'Завантажте нову версію на сайті Passtuck.',
    download: 'Завантажити',
    latestTitle: 'Оновлень немає',
    latestMessage: 'У вас остання версія Passtuck ({version}).',
    errorTitle: 'Помилка оновлення',
    errorMessage: 'Не вдалося перевірити оновлення.',
    ok: 'OK',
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
