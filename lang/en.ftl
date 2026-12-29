# Keyboard Gobloon — English (default). Every key must exist in every lang/*.ftl.

# Tray icon menu
tray-enabled = Enabled
tray-settings = Settings…
tray-exit = Exit

# Panel: tabs
tab-home = Home
tab-hotkeys = Hotkeys
tab-words = Words
tab-apps = Apps
tab-general = General
tab-about = About

# General tab
general-autostart = Start with Windows
general-admin = Work in administrators' windows too
general-admin-tip = Windows keeps normal programs from typing into programs that run as administrator, such as an administrator's terminal. This runs Keyboard Gobloon's tray program with administrator rights, from a copy in Program Files that other programs cannot change. Windows asks you now, and once after each update. The window for fixing text and prompts, and pasting as Markdown, JSON or a file, still do not work there.
general-auto-switch = Fix words typed in the wrong layout
general-auto-switch-tip = When a word ends, Keyboard Gobloon retypes it in the right layout and switches to it. Pause right after undoes it. Works for languages with a language pack.
general-fix-typos = Fix typos as you type
general-fix-typos-tip = When a word ends and is not in the dictionary, Keyboard Gobloon fixes a slip of a finger (a neighbouring key, two keys swapped, a key missed or doubled) when the right word is clear. Pause right after puts the word back. Works for languages with a language pack.
general-fix-case = Fix slips of Shift and Caps Lock
general-fix-case-tip = Shift held too long (THis) and Caps Lock left on (tHIS) become This as the word ends, and Caps Lock is turned off. Pause right after puts the word back. Works for languages with a language pack.
general-capitals = Start sentences with a capital letter
general-capitals-tip = The first word after a full stop, ! or ? gets its capital letter as it ends. The first word after Enter or a click stays as typed. Pause right after puts it back. Works for languages with a language pack.
general-language = Language
general-theme = Theme
general-accent = Accent colour
general-accent-reset = Back to the Gobloon green
general-accent-windows = Use Windows' accent colour
general-language-system = Windows' language
theme-system = System
theme-system-tip = Light or dark, as set in Windows
theme-light = Light
theme-dark = Dark

# Hotkeys tab
hotkeys-intro = Click a key and press the new combination. Esc cancels, Backspace or a right click clears: an action without keys is off. A modifier pressed alone, such as Right Ctrl, works as a tap.
action-switch-layout = Switch the layout
action-convert-last = Fix the last word
action-convert-selection = Fix the selected text
action-change-case = Change the case of the selection
action-transliterate = Transliterate the selection (привет ↔ privet)
action-edit-text = Fix or reword the selected text
action-optimize-prompt = Improve the selected prompt for an AI assistant
action-translate = Translate the selected text
action-screen-text = Copy the text in a part of the screen
action-fix-typo = Fix the typo in the last word
action-paste-plain = Paste as plain text
action-paste-markdown = Paste as Markdown
action-paste-json = Paste as JSON
action-paste-txt-file = Paste as a .txt file
action-paste-html-file = Paste as an .html file
action-paste-png-file = Paste as a .png file
action-paste-image-text = Paste the text in a picture
action-toggle-enabled = Turn Keyboard Gobloon on or off
switch-system = Windows: { $keys }
keys-none = Not set
keys-press = Press the keys…
keys-record = Click and press the new keys
keys-clear = Right-click to clear
keys-moved = { $keys } was used by “{ $action }”: it moved here.

# Apps tab
apps-intro = Here words stay as you typed them: nothing is fixed by itself. The hotkeys still work.
apps-full-screen = Full-screen programs
apps-full-screen-tip = Games, videos and anything else that covers the whole screen, taskbar included. A maximized window does not count.
apps-remote = Remote desktops and virtual machines
apps-remote-tip = Remote Desktop, Hyper-V, VMware, VirtualBox, TeamViewer, AnyDesk and others: the computer on the other side has a layout of its own.
apps-list = Your programs
apps-none = None yet
apps-add = Add a program
apps-add-tip = Lists the programs that are open now
apps-add-none = No other programs are open
apps-remove = Remove: fix words here again

words-own = Your words
words-own-intro = Never fixed: names, slang, terms. Typed in the wrong layout, they are recognised like any other word.
words-own-hint = A word
words-own-none = None yet
words-replace = Replacements
words-replace-intro = Typed for you when the word ends. Pause right after puts back what you typed.
words-from-hint = omw
words-to-hint = on my way
words-symbols = Symbols: ©, ™, → and others
words-replace-none = None yet
words-add = Add
words-remove = Remove

# About tab
about-text = Fixes text typed in the wrong keyboard layout.
about-alpha = alpha
about-created = Made by { $name }
about-support = Support development
about-support-tip = Contribute via PayPal
about-website = Website
about-source = Source code
about-issues = Report a problem
about-releases = Releases
about-license = Free and open source under the MIT license.
star-title = Do you like Keyboard Gobloon?
star-text = A star on GitHub helps other people find it. The Star button is at the top right of the page.
star-open = Star on GitHub
star-later = Next time

# The language model's download (the popup and the Home tab)
model-title = Language model
model-choose = Choose a model
model-change = Change the model
model-unset = Works on this computer, or online with your own key.
model-online = { $service }, { $model }. The text you select is sent there.
model-sub = Fixes and rewords selected text ({ $keys })
model-sub-no-keys = Set the keys for it on the Hotkeys tab
model-get = Download ({ $size } GB)
model-get-tip = Downloads the Gemma 4 model from huggingface.co and its engine, llama.cpp, from github.com
model-continue = Continue
model-pause = Pause
model-running = Downloading: { $have } of { $size } GB
model-paused = Paused: { $have } of { $size } GB
model-checking = Checking the files…
model-ready = Ready to use
model-gpu = Use the graphics card
model-gpu-tip = Several times faster, for long texts above all. The model then takes about 2 GB of the card's memory while it is loaded. Without a suitable card it runs on the processor.
model-keep = Keep loaded
model-keep-no = No
model-keep-minutes = { $minutes } minutes
model-keep-tip = After its window closes, the model stays in memory (about 3 GB) for this long, so the next text starts at once.
model-no-space = Not enough free space on the drive: it needs { $size } GB and some room to spare.
model-failed = The download stopped: { $error }
model-delete = Delete the language model
model-delete-local = Delete the language model downloaded to this computer
model-deleted = Language model deleted.
model-no-runtime = The language model needs the Microsoft Visual C++ runtime, which is not on this computer. Install it, then try again.
model-runtime-get = Download it from Microsoft

# Updates (About tab)
update-check = Check for updates
update-channel-release = Releases only
update-channel-release-tip = Updates bring final releases only, as tested as they get.
update-channel-alpha = Alpha builds too
update-channel-alpha-tip = Updates bring the newest build: alpha builds with the latest changes as soon as they are out, and final releases.
update-channel-tip = Which builds update Keyboard Gobloon
update-checking = Looking for a new version…
update-latest = You have the latest version
update-available = Version { $version } is available
update-install = Update now
update-downloading = Downloading version { $version }…
update-error = Could not check for updates
update-debug = Debug builds do not update themselves
update-install-error = Could not install the update: { $error }

# Notes in the footer
status-admin-failed = Administrator rights were not changed.
status-autostart-failed = Could not change starting with Windows.
status-accent-failed = Could not read Windows' accent colour.
status-pack-downloaded = { $name } downloaded.
status-pack-failed = { $name } could not be downloaded: { $error }
status-pack-deleted = { $name } deleted.
status-pack-none = There is no language pack for { $name } yet.
status-catalog-failed = Could not load the list of language packs: { $error }

# Panel: header, footer
panel-usage = Keyboard Gobloon: { $mem } MB · CPU { $cpu } %
panel-usage-tip = What the background app uses (memory, and CPU over the last second). This panel uses { $panel } MB while open, and nothing once closed.
panel-no-app = Keyboard Gobloon is not running: nothing is fixed while you type. Settings changed here apply when it starts.
panel-start = Start Keyboard Gobloon
panel-starting = Starting Keyboard Gobloon…
panel-not-running = Keyboard Gobloon is not running
panel-not-running-sub = Nothing is fixed while you type; changes here apply when it starts.

# Panel: home view
home-enabled-tip = Off, it fixes nothing and its hotkeys rest (except the one that turns it on)
home-no-layouts = No keyboard layouts found.
home-on = On: fixes what you type
home-off = Off: fixes nothing, its hotkeys rest
home-stopped = Not running
home-turn-on = Turn on
home-turn-off = Turn off
home-pack-included = Language pack { $version }, comes with the app
home-pack-downloaded = Language pack { $version }, downloaded
home-pack-none = No language pack
home-pack-update = Update
home-pack-delete = Delete the language pack
home-fixed = Words typed in the wrong layout are fixed
home-fixed-off = Automatic fixing is turned off
home-not-fixed = Only the hotkeys fix words in this language
home-pack-get = Get pack
home-pack-get-tip = Downloads this language's pack from the app's GitHub releases, to fix words typed in the wrong layout

general-layout-per-program = Remember the layout of each program
general-layout-per-program-tip = When you return to a program, the keyboard switches to the layout you last used there. A program opened for the first time keeps the current one. Forgotten when Keyboard Gobloon exits.
general-language-mark = Show the language at the text cursor when it changes
general-language-mark-tip = For a moment after the layout changes, its letters or flag show under the text cursor, as on the tray icon. In programs that do not tell where their text cursor is, it shows at the mouse pointer. Never over full-screen programs.
general-lock-overlay = Show Caps Lock and Num Lock on screen
general-lock-overlay-tip = For a moment after you press Caps Lock or Num Lock, a padlock icon shows whether it is now on (closed) or off (open).
general-lock-corner = Lock keys box
general-tray-icon = Tray icon
tray-icon-letters = Two letters
tray-icon-letters-key = Two letters on a key in the accent colour
tray-icon-flag = The country's flag (letters when there is no flag for it)
tray-icon-flag-key = The country's flag on a key in the accent colour (letters when there is no flag for it)
general-check-updates = Check for a new version on startup and install it
corner-top-left = Top left
corner-top-center = Top centre
corner-top-right = Top right
corner-bottom-left = Bottom left
corner-bottom-center = Bottom centre
corner-bottom-right = Bottom right

# The popup that edits the selected text
edit-fix = Fix
edit-rephrase = Rephrase
edit-professional = Professional
edit-friendly = Friendly
edit-shorter = Shorter
edit-prompt = Prompt
edit-prompt-for = Ready for
edit-prompt-check = Look at these before you send it: { $words }
edit-translate = Translate
edit-translate-into = Into
edit-translate-check = Compare these with the original: { $words }
language-en = English
language-ru = Russian
language-es = Spanish
language-fr = French
language-de = German
language-pl = Polish
language-ar = Arabic
language-fa = Persian
edit-working = Working on it…
edit-no-mistakes = No mistakes found.
edit-nothing-selected = Select some text first, then press the hotkey again.
edit-too-long = This text is too long. Select up to about 6,000 characters.
edit-offer = Fixing, rewording and translating need a language model, which runs on this computer: your text is never sent anywhere. It is downloaded once ({ $size } GB) and takes about 3 GB of memory while it is loaded.
edit-offer-closing = You can close this window: the download goes on.
edit-cannot-start = The language model did not start. Try again, or delete it on the Home tab and download it anew.
edit-failed = That did not work. Choose the style again to retry.
edit-private = Stays on this computer
edit-online = Sent to { $service }
setup-where = Where should the language model run?
setup-local = On this computer
setup-local-text = Private: your text never leaves this computer. Works offline and needs no account. One download of { $size } GB.
setup-online = Online, with your own key
setup-online-text = OpenAI, Claude, Gemini or another service. No download, but the text you select is sent to that service.
setup-custom = Custom
setup-address = Address
setup-key = Key
setup-key-get = Get a key
setup-key-stored = Saved. Enter a new one to replace it
setup-key-optional = Only if the service needs one
setup-key-remove = Remove the saved key
setup-model = Model
setup-models = Show the models of this service
setup-no-models = The service named no models. Type the name yourself.
setup-check = Test and use
setup-note-openai = OpenAI charges your account for each use. A ChatGPT subscription does not include it.
setup-note-claude = Anthropic charges your account for each use. A Claude subscription does not include it.
setup-note-gemini = Google offers a free tier with a daily limit. It may use text sent on the free tier to improve its products.
setup-note-custom = Any service with the OpenAI chat format: OpenRouter, Ollama, LM Studio, your company's server.
setup-back = Back
setup-done = Ready to use
setup-done-local = The language model runs on this computer. Your text stays here.
setup-done-online = It works. The text you select is sent to { $service } when you ask for a fix or a new wording.
setup-done-keys = Select some text in any program and press { $keys }.
setup-close = Close
online-no-key = Enter your key first.
online-wrong-key = The service does not accept this key. Check that all of it was copied.
online-no-connection = No answer from the service. Check the internet connection and the address.
online-no-credit = Your account with the service has no credit left, or reached its spending limit.
online-limit = The service's limit is reached. Try again later.
online-no-model = The service does not know this model or address.
online-busy = The service has problems of its own right now. Try again in a minute.
online-declined = The model declined to work on this text.
online-too-long = The answer was too long and got cut off. Select less text.
online-insecure = A key can only be sent over https://. Without it, others on the network could read the key.
online-other = The service answered: { $error }
edit-replace = Replace
edit-copy = Copy

# The text in a part of the screen
screen-text-hint = Draw a box around the text. Esc cancels.
screen-text-copied = Copied: { $text }
screen-text-busy = Another program is using the clipboard. Try again.
screen-text-none = No text found there.
screen-text-failed = The text could not be read: { $problem }
