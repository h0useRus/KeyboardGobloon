# Keyboard Gobloon — English (default). Every key must exist in every lang/*.ftl.

# Tray icon menu
tray-enabled = Enabled
tray-settings = Settings…
tray-exit = Exit

# Settings tabs (behind the gear)
tab-general = General
tab-hotkeys = Hotkeys
tab-about = About

# General tab
general-autostart = Start with Windows
general-auto-switch = Fix words typed in the wrong layout
general-auto-switch-tip = When a word ends, Keyboard Gobloon retypes it in the right layout and switches to it. Pause right after undoes it. Works for languages with a language pack (English, Russian).
general-language = Language
general-theme = Theme
general-accent = Accent colour
general-accent-reset = Back to the Gobloon green
general-language-system = Windows' language
theme-system = System
theme-system-tip = Light or dark, as set in Windows
theme-light = Light
theme-dark = Dark

# Hotkeys tab
hotkeys-intro = Click a key and press the new combination. Esc cancels, Backspace clears. A modifier pressed alone, such as Right Ctrl, works as a tap.
action-switch-layout = Switch the layout
action-convert-last = Fix the last word
action-convert-selection = Fix the selected text
action-change-case = Change the case of the selection
action-toggle-enabled = Turn Keyboard Gobloon on or off
switch-system = Windows: { $keys }
keys-none = Not set
keys-press = Press the keys…
keys-record = Click and press the new keys
keys-moved = { $keys } was used by “{ $action }”: it moved here.

# About tab
about-text = Fixes text typed in the wrong keyboard layout.
about-alpha = alpha
about-created = Made by { $name }
about-support = Support the project
about-support-tip = Contribute via PayPal
about-website = Website
about-source = Source code
about-issues = Report a bug
about-releases = Releases
about-license = Free and open source under the MIT license.

# Notes in the footer
status-autostart-failed = Could not change starting with Windows.
status-pack-downloaded = { $name } downloaded.
status-pack-failed = { $name } could not be downloaded: { $error }
status-pack-deleted = { $name } deleted.
status-pack-none = There is no language pack for { $name } yet.
status-catalog-failed = Could not load the list of language packs: { $error }

# Panel: header, footer
panel-settings = Settings
panel-back = Back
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

# Caps Lock / Num Lock overlay
lock-caps-on = Caps Lock on
lock-caps-off = Caps Lock off
lock-num-on = Num Lock on
lock-num-off = Num Lock off
general-lock-overlay = Show Caps Lock and Num Lock on screen
general-lock-overlay-tip = For a moment after you press Caps Lock or Num Lock, a small box shows whether it is now on or off.
general-lock-corner = Lock keys box
corner-top-left = Top left
corner-top-center = Top centre
corner-top-right = Top right
corner-bottom-left = Bottom left
corner-bottom-center = Bottom centre
corner-bottom-right = Bottom right
