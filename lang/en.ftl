# Keyboard Gobloon — English (default). Every key must exist in every lang/*.ftl.

# Tray icon menu
tray-enabled = Enabled
tray-settings = Settings…
tray-exit = Exit

# Settings tabs (behind the gear)
tab-general = General
tab-hotkeys = Hotkeys
tab-languages = Languages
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
hotkeys-intro = Click an action's keys and press the new ones; Esc cancels. A modifier pressed and released alone, such as Right Ctrl, works as a tap.
action-switch-layout = Switch the layout
action-convert-last = Fix the last word
action-convert-selection = Fix the selected text
action-change-case = Change the case of the selected text
action-toggle-enabled = Turn Keyboard Gobloon on or off
switch-system = Windows: { $keys }
keys-none = Not set
keys-press = Press the keys…
keys-record = Click and press the new keys
keys-clear = Remove the hotkey
keys-cancel = Cancel
keys-moved = { $keys } was used by “{ $action }”: it moved here.
keys-reset = Restore the default hotkeys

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

# Languages tab
languages-intro = Language packs let Keyboard Gobloon spot words typed in the wrong layout. English and Russian come with the app; download the others here. A pack works when Windows has a keyboard layout for its language.
languages-included = Included
languages-installed = Version { $version }
languages-download = Download
languages-update = Update to the new version
languages-delete = Delete
languages-no-layout = Windows has no { $name } keyboard layout: add one in the Windows settings to use this pack.
languages-loading = Loading the list of languages…
languages-offline = Could not load the list of languages: { $error }
languages-retry = Try again

# Notes in the footer
status-autostart-failed = Could not change starting with Windows.
status-pack-downloaded = { $name } downloaded.
status-pack-failed = { $name } could not be downloaded: { $error }
status-pack-deleted = { $name } deleted.

# Panel: header, footer
panel-settings = Settings
panel-back = Back
panel-usage = Keyboard Gobloon: { $mem } MB · CPU { $cpu } %
panel-usage-tip = What the background app uses (memory, and CPU over the last second). This panel uses { $panel } MB while open, and nothing once closed.
panel-no-app = Keyboard Gobloon is not running: nothing is fixed while you type. Settings changed here apply when it starts.
panel-start = Start Keyboard Gobloon
panel-starting = Starting Keyboard Gobloon…

# Panel: home view
home-enabled = Keyboard Gobloon is on
home-enabled-tip = Off, it fixes nothing and its hotkeys rest (except the one that turns it on)
home-layouts = Keyboard layouts
home-no-layouts = No keyboard layouts found.
home-pack-ready = Auto-switch
home-pack-ready-tip = A language pack is installed: words typed in the wrong layout are fixed.
home-pack-off = Pack installed
home-pack-off-tip = A language pack is installed; automatic switching is turned off.
home-pack-get = Get pack
home-pack-get-tip = Download this language's pack to fix words typed in the wrong layout
home-hotkeys = Hotkeys
home-edit = Change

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
