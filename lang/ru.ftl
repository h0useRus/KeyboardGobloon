# Keyboard Gobloon — русский. Every key must exist in every lang/*.ftl.

# Tray icon menu
tray-enabled = Включён
tray-settings = Настройки…
tray-exit = Выход

# Panel: tabs
tab-home = Главная
tab-hotkeys = Клавиши
tab-words = Слова
tab-apps = Программы
tab-general = Общие
tab-about = Инфо

# General tab
general-autostart = Запускать вместе с Windows
general-admin = Работать и в окнах администратора
general-admin-tip = Windows не даёт обычным программам печатать в программах, запущенных от имени администратора, например в терминале администратора. С этим переключателем программа Keyboard Gobloon в трее работает с правами администратора из копии в Program Files, которую другие программы не могут изменить. Windows спросит разрешения сейчас и один раз после каждого обновления. Окно исправления текста и запросов, а также вставка как Markdown, JSON или файла там по-прежнему не работают.
general-auto-switch = Исправлять слова, набранные не в той раскладке
general-auto-switch-tip = Когда слово закончено, Keyboard Gobloon перепечатывает его в нужной раскладке и переключается на неё. Pause сразу после этого отменяет исправление. Работает для языков с языковым пакетом.
general-fix-typos = Исправлять опечатки при наборе
general-fix-typos-tip = Когда слово закончено и его нет в словаре, Keyboard Gobloon исправляет промах пальца (соседняя клавиша, две клавиши переставлены, клавиша пропущена или нажата дважды), если нужное слово очевидно. Pause сразу после этого возвращает слово. Работает для языков с языковым пакетом.
general-fix-case = Исправлять промахи с Shift и Caps Lock
general-fix-case-tip = Shift, отпущенный слишком поздно (ПРивет), и забытый Caps Lock (пРИВЕТ) дают Привет, когда слово закончено, а Caps Lock выключается. Pause сразу после этого возвращает слово. Работает для языков с языковым пакетом.
general-capitals = Начинать предложения с заглавной буквы
general-capitals-tip = Первое слово после точки, ! или ? получает заглавную букву, когда закончено. Первое слово после Enter или щелчка остаётся как набрано. Pause сразу после этого возвращает его. Работает для языков с языковым пакетом.
general-language = Язык
general-theme = Тема
general-accent = Цвет акцента
general-accent-reset = Вернуть зелёный Gobloon
general-accent-windows = Взять цвет акцента Windows
general-language-system = Как в Windows
theme-system = Системная
theme-system-tip = Светлая или тёмная, как настроено в Windows
theme-light = Светлая
theme-dark = Тёмная

# Hotkeys tab
hotkeys-intro = Нажмите на клавиши и затем новое сочетание. Esc отменяет, Backspace или правый щелчок очищает: действие без клавиш выключено. Модификатор, нажатый отдельно (например, правый Ctrl), работает как одиночное нажатие.
action-switch-layout = Сменить раскладку
action-convert-last = Исправить последнее слово
action-convert-selection = Исправить выделенный текст
action-change-case = Сменить регистр выделенного
action-transliterate = Транслитерировать выделенное (привет ↔ privet)
action-edit-text = Исправить или переписать выделенный текст
action-optimize-prompt = Улучшить выделенный запрос для ИИ
action-translate = Перевести выделенный текст
action-screen-text = Скопировать текст с части экрана
action-fix-typo = Исправить опечатку в последнем слове
action-paste-plain = Вставить как простой текст
action-paste-markdown = Вставить как Markdown
action-paste-json = Вставить как JSON
action-paste-txt-file = Вставить как файл .txt
action-paste-html-file = Вставить как файл .html
action-paste-png-file = Вставить как файл .png
action-paste-image-text = Вставить текст с картинки
action-toggle-enabled = Включить или выключить Keyboard Gobloon
switch-system = Windows: { $keys }
keys-none = Не задано
keys-press = Нажмите клавиши…
keys-record = Нажмите и затем новые клавиши
keys-clear = Правый щелчок очищает
keys-moved = { $keys } было у действия «{ $action }»: теперь оно здесь.

# Apps tab
apps-intro = Здесь слова остаются такими, как вы их набрали: само ничего не исправляется. Горячие клавиши работают.
apps-full-screen = Полноэкранные программы
apps-full-screen-tip = Игры, видео и всё, что занимает весь экран вместе с панелью задач. Развёрнутое окно не считается.
apps-remote = Удалённые рабочие столы и виртуальные машины
apps-remote-tip = Удалённый рабочий стол, Hyper-V, VMware, VirtualBox, TeamViewer, AnyDesk и другие: у компьютера на той стороне своя раскладка.
apps-list = Ваши программы
apps-none = Пока нет
apps-add = Добавить программу
apps-add-tip = Показывает программы, открытые сейчас
apps-add-none = Других открытых программ нет
apps-remove = Убрать: снова исправлять слова здесь

words-own = Ваши слова
words-own-intro = Никогда не исправляются: имена, сленг, термины. Набранные не в той раскладке, они узнаются, как и любое другое слово.
words-own-hint = Слово
words-own-none = Пока нет
words-replace = Замены
words-replace-intro = Подставляются, когда слово закончено. Pause сразу после этого возвращает набранное.
words-from-hint = спс
words-to-hint = спасибо
words-symbols = Символы: ©, ™, → и другие
words-replace-none = Пока нет
words-add = Добавить
words-remove = Убрать

# About tab
about-text = Исправляет текст, набранный не в той раскладке.
about-alpha = альфа
about-created = Автор: { $name }
about-support = Поддержать разработку
about-support-tip = Внести вклад через PayPal
about-website = Сайт
about-source = Исходный код
about-issues = Сообщить о проблеме
about-releases = Выпуски
about-license = Бесплатно и с открытым кодом, лицензия MIT.
star-title = Нравится Keyboard Gobloon?
star-text = Звезда на GitHub помогает другим найти программу. Кнопка Star справа вверху на странице.
star-open = Поставить звезду
star-later = В другой раз

# The language model's download (the popup and the Home tab)
model-title = Языковая модель
model-choose = Выбрать модель
model-change = Сменить модель
model-unset = Работает на этом компьютере или онлайн с вашим ключом.
model-online = { $service }, { $model }. Выделенный текст отправляется туда.
model-sub = Исправляет выделенный текст ({ $keys })
model-sub-no-keys = Клавиши для неё задаются на вкладке «Клавиши»
model-get = Скачать ({ $size } ГБ)
model-get-tip = Скачивает модель Gemma 4 с huggingface.co и её движок llama.cpp с github.com
model-continue = Продолжить
model-pause = Пауза
model-running = Скачивается: { $have } из { $size } ГБ
model-paused = На паузе: { $have } из { $size } ГБ
model-checking = Проверяю файлы…
model-ready = Готова к работе
model-gpu = Использовать видеокарту
model-gpu-tip = В несколько раз быстрее, особенно на длинных текстах. Пока модель загружена, она занимает около 2 ГБ памяти видеокарты. Без подходящей видеокарты она работает на процессоре.
model-keep = Держать в памяти
model-keep-no = Нет
model-keep-minutes = { $minutes } минут
model-keep-tip = После закрытия окна модель остаётся в памяти (около 3 ГБ) на это время, и следующий текст обрабатывается сразу.
model-no-space = На диске мало места: нужно { $size } ГБ и небольшой запас.
model-failed = Загрузка остановилась: { $error }
model-delete = Удалить языковую модель
model-delete-local = Удалить языковую модель, скачанную на этот компьютер
model-deleted = Языковая модель удалена.
model-no-runtime = Языковой модели нужны библиотеки Microsoft Visual C++, а их на этом компьютере нет. Установите их и попробуйте ещё раз.
model-runtime-get = Скачать с сайта Microsoft

# Updates (About tab)
update-check = Проверить обновления
update-channel-release = Только релизы
update-channel-release-tip = Обновления приносят только финальные релизы, проверенные лучше всего.
update-channel-alpha = Также альфа-сборки
update-channel-alpha-tip = Обновления приносят самую новую сборку: альфа-сборки с последними изменениями сразу после выхода и финальные релизы.
update-channel-tip = Какие сборки обновляют Keyboard Gobloon
update-checking = Поиск новой версии…
update-latest = У вас последняя версия
update-available = Доступна версия { $version }
update-install = Обновить
update-downloading = Загрузка версии { $version }…
update-error = Не удалось проверить обновления
update-debug = Отладочные сборки не обновляются
update-install-error = Не удалось установить обновление: { $error }

# Notes in the footer
status-admin-failed = Права администратора не изменены.
status-autostart-failed = Не удалось изменить запуск вместе с Windows.
status-accent-failed = Не удалось прочитать цвет акцента Windows.
status-pack-downloaded = «{ $name }»: скачан.
status-pack-failed = Не удалось скачать «{ $name }»: { $error }
status-pack-deleted = «{ $name }»: удалён.
status-pack-none = Языкового пакета для языка «{ $name }» пока нет.
status-catalog-failed = Не удалось загрузить список языковых пакетов: { $error }

# Panel: header, footer
panel-usage = Keyboard Gobloon: { $mem } МБ · ЦП { $cpu } %
panel-usage-tip = Сколько использует фоновая программа (память и ЦП за последнюю секунду). Эта панель занимает { $panel } МБ, пока открыта, и ничего после закрытия.
panel-no-app = Keyboard Gobloon не запущен: при наборе ничего не исправляется. Изменённые здесь настройки вступят в силу при запуске.
panel-start = Запустить Keyboard Gobloon
panel-starting = Keyboard Gobloon запускается…
panel-not-running = Keyboard Gobloon не запущен
panel-not-running-sub = Набор текста не исправляется; изменения применятся при запуске.

# Panel: home view
home-enabled-tip = Выключенный, он ничего не исправляет, и его горячие клавиши не действуют (кроме той, что включает его)
home-no-layouts = Раскладки клавиатуры не найдены.
home-on = Включён: исправляет набранное
home-off = Выключен: ничего не исправляет, горячие клавиши отдыхают
home-stopped = Не запущен
home-turn-on = Включить
home-turn-off = Выключить
home-pack-included = Языковой пакет { $version }, входит в программу
home-pack-downloaded = Языковой пакет { $version }, скачан
home-pack-none = Нет языкового пакета
home-pack-update = Обновить
home-pack-delete = Удалить языковой пакет
home-fixed = Слова, набранные не в той раскладке, исправляются
home-fixed-off = Автоматическое исправление выключено
home-not-fixed = Слова на этом языке исправляют только горячие клавиши
home-pack-get = Скачать пакет
home-pack-get-tip = Скачивает пакет этого языка из релизов программы на GitHub, чтобы исправлять слова, набранные не в той раскладке

general-layout-per-program = Помнить раскладку каждой программы
general-layout-per-program-tip = Когда вы возвращаетесь в программу, включается раскладка, которой вы пользовались в ней последней. Программа, открытая впервые, получает текущую. Забывается при выходе из Keyboard Gobloon.
general-language-mark = Показывать язык у текстового курсора при смене
general-language-mark-tip = Когда раскладка меняется, её буквы или флаг на мгновение появляются под текстовым курсором, как на значке в трее. Если программа не сообщает, где её курсор, метка появляется у указателя мыши. Поверх полноэкранных программ не показывается.
general-lock-overlay = Показывать Caps Lock и Num Lock на экране
general-lock-overlay-tip = На мгновение после нажатия Caps Lock или Num Lock значок замка показывает, включён он теперь (закрыт) или выключен (открыт).
general-lock-corner = Окно клавиш
general-tray-icon = Значок в трее
tray-icon-letters = Две буквы
tray-icon-letters-key = Две буквы на клавише цвета акцента
tray-icon-flag = Флаг страны (буквы, если флага для неё нет)
tray-icon-flag-key = Флаг страны на клавише цвета акцента (буквы, если флага для неё нет)
general-check-updates = Проверять новую версию при запуске и устанавливать её
corner-top-left = Вверху слева
corner-top-center = Вверху по центру
corner-top-right = Вверху справа
corner-bottom-left = Внизу слева
corner-bottom-center = Внизу по центру
corner-bottom-right = Внизу справа

# Окно, которое правит выделенный текст
edit-fix = Исправить
edit-rephrase = Иначе
edit-professional = Деловой
edit-friendly = Дружеский
edit-shorter = Короче
edit-prompt = Запрос
edit-prompt-for = Для
edit-prompt-check = Проверьте перед отправкой: { $words }
edit-translate = Перевод
edit-translate-into = На
edit-translate-check = Сверьте с оригиналом: { $words }
language-en = английский
language-ru = русский
language-es = испанский
language-fr = французский
language-de = немецкий
language-pl = польский
language-ar = арабский
language-fa = персидский
edit-working = Обрабатываю…
edit-no-mistakes = Ошибок не найдено.
edit-nothing-selected = Сначала выделите текст, потом нажмите клавиши ещё раз.
edit-too-long = Текст слишком длинный. Выделите примерно до 6000 символов.
edit-offer = Для исправлений и перевода нужна языковая модель. Она работает на этом компьютере: ваш текст никуда не отправляется. Скачать её нужно один раз ({ $size } ГБ); пока модель загружена, она занимает около 3 ГБ памяти.
edit-offer-closing = Окно можно закрыть: загрузка продолжится.
edit-cannot-start = Языковая модель не запустилась. Попробуйте ещё раз или удалите её на вкладке «Главная» и скачайте заново.
edit-failed = Не получилось. Выберите стиль ещё раз, чтобы повторить.
edit-private = Остаётся на этом компьютере
edit-online = Отправляется в { $service }
setup-where = Где должна работать языковая модель?
setup-local = На этом компьютере
setup-local-text = Приватно: текст не покидает компьютер. Работает без интернета и без аккаунта. Одна загрузка, { $size } ГБ.
setup-online = Онлайн, с вашим ключом
setup-online-text = OpenAI, Claude, Gemini или другой сервис. Скачивать ничего не нужно, но выделенный текст отправляется в этот сервис.
setup-custom = Другой
setup-address = Адрес
setup-key = Ключ
setup-key-get = Получить ключ
setup-key-stored = Сохранён. Введите новый, чтобы заменить
setup-key-optional = Только если он нужен сервису
setup-key-remove = Удалить сохранённый ключ
setup-model = Модель
setup-models = Показать модели этого сервиса
setup-no-models = Сервис не назвал ни одной модели. Введите название сами.
setup-check = Проверить и использовать
setup-note-openai = OpenAI берёт плату за каждое использование. Подписка ChatGPT его не включает.
setup-note-claude = Anthropic берёт плату за каждое использование. Подписка Claude его не включает.
setup-note-gemini = У Google есть бесплатный тариф с дневным лимитом. Текст на бесплатном тарифе может использоваться для улучшения продуктов Google.
setup-note-custom = Любой сервис с форматом чата OpenAI: OpenRouter, Ollama, LM Studio, сервер вашей компании.
setup-back = Назад
setup-done = Готово к работе
setup-done-local = Языковая модель работает на этом компьютере. Текст остаётся здесь.
setup-done-online = Всё работает. Выделенный текст отправляется в { $service }, когда вы просите исправить или переписать его.
setup-done-keys = Выделите текст в любой программе и нажмите { $keys }.
setup-close = Закрыть
online-no-key = Сначала введите ключ.
online-wrong-key = Сервис не принимает этот ключ. Проверьте, что он скопирован целиком.
online-no-connection = Сервис не отвечает. Проверьте интернет и адрес.
online-no-credit = На счёте в сервисе закончились деньги или достигнут лимит расходов.
online-limit = Достигнут лимит сервиса. Попробуйте позже.
online-no-model = Сервис не знает такой модели или адреса.
online-busy = У сервиса сейчас неполадки. Попробуйте через минуту.
online-declined = Модель отказалась работать с этим текстом.
online-too-long = Ответ получился слишком длинным и оборвался. Выделите меньше текста.
online-insecure = Ключ можно отправлять только по https://. Иначе его могут прочитать другие в сети.
online-other = Ответ сервиса: { $error }
edit-replace = Заменить
edit-copy = Копировать

# The text in a part of the screen
screen-text-hint = Обведите текст рамкой. Esc — отмена.
screen-text-copied = Скопировано: { $text }
screen-text-busy = Буфер обмена занят другой программой. Попробуйте ещё раз.
screen-text-none = Текст здесь не найден.
screen-text-failed = Не удалось прочитать текст: { $problem }
