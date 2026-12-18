# Keyboard Gobloon — русский. Every key must exist in every lang/*.ftl.

# Tray icon menu
tray-enabled = Включён
tray-settings = Настройки…
tray-exit = Выход

# Settings tabs (behind the gear)
tab-general = Общие
tab-hotkeys = Клавиши
tab-languages = Языки
tab-about = О программе

# General tab
general-autostart = Запускать вместе с Windows
general-auto-switch = Исправлять слова, набранные не в той раскладке
general-auto-switch-tip = Когда слово закончено, Keyboard Gobloon перепечатывает его в нужной раскладке и переключается на неё. Pause сразу после этого отменяет исправление. Работает для языков с языковым пакетом (английский, русский).
general-language = Язык
general-theme = Тема
general-accent = Цвет акцента
general-accent-reset = Вернуть зелёный Gobloon
general-language-system = Как в Windows
theme-system = Системная
theme-system-tip = Светлая или тёмная, как настроено в Windows
theme-light = Светлая
theme-dark = Тёмная

# Hotkeys tab
hotkeys-intro = Нажмите на клавиши действия и затем новые клавиши; Esc отменяет. Модификатор, нажатый и отпущенный отдельно (например, правый Ctrl), работает как одиночное нажатие.
action-switch-layout = Сменить раскладку
action-convert-last = Исправить последнее слово
action-convert-selection = Исправить выделенный текст
action-change-case = Сменить регистр выделенного текста
action-toggle-enabled = Включить или выключить Keyboard Gobloon
switch-system = Windows: { $keys }
keys-none = Не задано
keys-press = Нажмите клавиши…
keys-record = Нажмите и затем новые клавиши
keys-clear = Убрать сочетание
keys-cancel = Отмена
keys-moved = { $keys } было у действия «{ $action }»: теперь оно здесь.
keys-reset = Вернуть сочетания по умолчанию

# About tab
about-text = Исправляет текст, набранный не в той раскладке.
about-alpha = альфа
about-created = Автор: { $name }
about-support = Поддержать проект
about-support-tip = Внести вклад через PayPal
about-website = Сайт
about-source = Исходный код
about-issues = Сообщить об ошибке
about-releases = Выпуски
about-license = Бесплатно и с открытым кодом, лицензия MIT.

# Languages tab
languages-intro = Языковые пакеты помогают Keyboard Gobloon замечать слова, набранные не в той раскладке. Английский и русский входят в программу, остальные можно скачать здесь. Пакет работает, если в Windows есть раскладка для его языка.
languages-included = Встроен
languages-installed = Версия { $version }
languages-download = Скачать
languages-update = Обновить до новой версии
languages-delete = Удалить
languages-no-layout = В Windows нет раскладки для языка «{ $name }»: добавьте её в параметрах Windows, чтобы пакет работал.
languages-loading = Загрузка списка языков…
languages-offline = Не удалось загрузить список языков: { $error }
languages-retry = Повторить

# Notes in the footer
status-autostart-failed = Не удалось изменить запуск вместе с Windows.
status-pack-downloaded = «{ $name }»: скачан.
status-pack-failed = Не удалось скачать «{ $name }»: { $error }
status-pack-deleted = «{ $name }»: удалён.

# Panel: header, footer
panel-settings = Настройки
panel-back = Назад
panel-usage = Keyboard Gobloon: { $mem } МБ · ЦП { $cpu } %
panel-usage-tip = Сколько использует фоновая программа (память и ЦП за последнюю секунду). Эта панель занимает { $panel } МБ, пока открыта, и ничего после закрытия.
panel-no-app = Keyboard Gobloon не запущен: при наборе ничего не исправляется. Изменённые здесь настройки вступят в силу при запуске.
panel-start = Запустить Keyboard Gobloon
panel-starting = Keyboard Gobloon запускается…

# Panel: home view
home-enabled = Keyboard Gobloon включён
home-enabled-tip = Выключенный, он ничего не исправляет, и его горячие клавиши не действуют (кроме той, что включает его)
home-layouts = Раскладки клавиатуры
home-no-layouts = Раскладки клавиатуры не найдены.
home-pack-ready = Автосмена
home-pack-ready-tip = Языковой пакет установлен: слова, набранные не в той раскладке, исправляются.
home-pack-off = Пакет есть
home-pack-off-tip = Языковой пакет установлен; автоматическая смена раскладки выключена.
home-pack-get = Скачать пакет
home-pack-get-tip = Скачать пакет этого языка, чтобы исправлять слова, набранные не в той раскладке
home-hotkeys = Горячие клавиши
home-edit = Изменить

# Caps Lock / Num Lock overlay
lock-caps-on = Caps Lock включён
lock-caps-off = Caps Lock выключен
lock-num-on = Num Lock включён
lock-num-off = Num Lock выключен
general-lock-overlay = Показывать Caps Lock и Num Lock на экране
general-lock-overlay-tip = На мгновение после нажатия Caps Lock или Num Lock небольшое окно показывает, включён он теперь или выключен.
general-lock-corner = Окно клавиш
corner-top-left = Вверху слева
corner-top-center = Вверху по центру
corner-top-right = Вверху справа
corner-bottom-left = Внизу слева
corner-bottom-center = Внизу по центру
corner-bottom-right = Внизу справа
