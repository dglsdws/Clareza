### Settings window.

settings = Settings
settings-reset = Restore defaults
settings-reset-tip = Only the options on this page

## Identification

settings-identity = Identification
settings-identity-note = Your name signs issues and comments. Company and logo go in the report header.
settings-your-name = Your name
settings-your-name-hint = Your name or email
settings-company = Company
settings-company-hint = Company, agency or office
settings-logo = Logo
settings-logo-pick = Choose image…
settings-logo-formats = PNG or JPEG
settings-logo-title = Company logo
settings-logo-filter = Image
settings-logo-unreadable = The image could not be read

## Checks

settings-checks = Checks
settings-checks-note = Starting values for new tests. Tests already in the session do not change.
settings-hard = Clash: in plan
settings-hard-tip = Smallest overlap width that counts as a clash
settings-hard-vertical = Clash: in height
settings-hard-vertical-tip = Overlap height that counts as a clash
settings-soft = Minimum clearance (soft)
settings-soft-tip = A shorter distance is reported as a clash
settings-duplicates = Duplicates
settings-duplicates-tip = Largest gap between two identical shapes
settings-compare = Revision comparison
settings-compare-tip = Difference in position or shape that does not count as a change
settings-ids-folder = IDS folder
settings-ids-folder-pick = Choose folder…
settings-ids-folder-tip = Where the window for opening IDS rules starts
settings-ids-folder-title = IDS rules folder
settings-servers = Computers in the network
settings-servers-note = Where a session can look for files without asking.

## Appearance

settings-view = Appearance
settings-view-note = Interface and 3D view.
settings-colors = Interface colors
settings-colors-base = Background
settings-colors-base-tip = Panel background. The text adjusts to stay readable
settings-colors-accent = Accent
settings-colors-accent-tip = Active buttons, selection and highlights
settings-scale = Interface size
settings-scale-tip = Also with Ctrl + and Ctrl −; Ctrl 0 goes back to 100%
settings-background = 3D view background
settings-background-other = Another color
settings-ghost = X-Ray opacity
settings-graphics = Graphics
settings-gpu = Use the GPU (recommended)
settings-gpu-tip = On: the strongest graphics card, for a smoother 3D view. Off: the integrated one, if there is one, which saves battery
settings-gpu-restart = Applies the next time Clareza opens.
settings-gpu-in-use = In use: { $name }
settings-gpu-only = The only one on this computer: { $name }
settings-menu = Show in the applications menu

# Color themes.
theme-dark = Dark
theme-graphite = Graphite
theme-night-blue = Night blue
theme-light = Light
theme-sand = Sand
theme-high-contrast = High contrast

# 3D view backgrounds.
background-blue-gray = Blue gray
background-white = White
background-gray = Gray
background-dark = Dark

## Navigation

settings-navigation = Navigation
settings-navigation-note = Mouse in the 3D view, Fly and Walk.
settings-orbit-speed = Orbit speed
settings-zoom-speed = Zoom speed
settings-wheel = Mouse wheel
settings-wheel-invert = Reverse the zoom direction
settings-eye-height = Eye height
settings-eye-height-tip = In Walk
settings-field-of-view = Field of view
settings-field-of-view-tip = In Fly and Walk
settings-mouse-orbit = Orbit
settings-mouse-orbit-how = Right button, or Shift + middle button
settings-mouse-pan = Pan
settings-mouse-pan-how = Middle button, or Shift + right button
settings-mouse-zoom = Zoom
settings-mouse-zoom-how = Mouse wheel, towards the cursor
settings-mouse-fit = Fit all
settings-mouse-fit-how = Double-click with the middle button
settings-mouse-area = Select by area
settings-mouse-area-how = Drag with the left button

## Language

settings-language = Language
settings-language-note = Interface texts and how numbers and dates are written. The models do not change.
settings-language-label = Language
settings-language-auto = Automatic (system)
settings-decimals = Decimals
settings-decimals-auto = Automatic (by language)
settings-decimals-comma = Comma: { $example }
settings-decimals-point = Point: { $example }
settings-decimals-tip = Also used in reports and in CSV. When typing, both are accepted
settings-dates = Dates
settings-dates-tip = Used on screen and in reports. The due date of an issue is typed in this format
settings-translate = For translators
settings-translate-note = Uses the .ftl files in a folder, so you can see a translation before it is part of Clareza. Name the folder after the language, such as "es" or "fr".
settings-translate-pick = Choose folder…
settings-translate-title = Folder with the translation
settings-translate-reload = Reload
settings-translate-failed = The folder could not be read, or it has no .ftl files
settings-translate-problems =
    { $count ->
        [one] 1 problem in the files:
       *[other] { $count } problems in the files:
    }

## Units

settings-units = Units
settings-units-note = How measures are shown and typed. The models and the results of the checks do not change.
settings-units-model = From the model
settings-units-model-tip = Each value in the unit of its file
settings-units-imperial = Imperial
settings-units-preset-tip = Fills in the list below. Each unit can be changed afterwards
settings-units-property = For a single property, such as the slope of a roof, right-click its value and choose Unit. That choice is saved in the session.

## Updates

settings-updates = Updates
settings-updates-note = Clareza lets you know when there is a new version. It does not update itself.
settings-updates-when = Look for a new version
settings-updates-open = Every time Clareza opens
settings-updates-daily = Once a day, when opening
settings-updates-never = Never
settings-updates-installed = Installed version
settings-updates-now = Check now
settings-updates-how = Only the number of the latest version is read from the Clareza site. Nothing about you or your models is sent. To update, install the new version over this one: your settings, scripts and extensions are kept.
update-available = Clareza { $version } is available
update-installed = You have version { $version }.
update-download = Open download page
update-later = Not now
update-current = This is the latest version.
update-failed = Could not check now.

## MCP

settings-mcp-note = Talk to your AI program about the models open here.
settings-mcp-enabled = Enable MCP server
settings-mcp-about = Local server (stdio). Free: query the models and results and change the view. Scripts follow the same permissions. With your permission: change the project (checks, issues, clashes, rules and saved views), use files (folder by folder), change the models (each change is reviewed) and save the IFC files.
settings-mcp-retry = Try again
settings-mcp-connect = How to connect
settings-mcp-paste = Paste this into the MCP settings of your AI program, then restart it.
settings-mcp-less = Without asking
settings-mcp-less-note = Applies to any connected AI program, even after you close Clareza. Only you can change this.
settings-mcp-project = Change the project
settings-mcp-project-note = Does not ask the first time. Ctrl+Z undoes what it changes, except closing or reloading files.
settings-mcp-files = Use files in any folder
settings-mcp-files-note = Lists, opens and writes new files without asking about the folder. Existing files are not replaced, except the open session. Another computer on the network still asks.
settings-mcp-model = Change the models
settings-mcp-model-note = Applies changes directly, without review. They stay in memory and Ctrl+Z undoes them.
settings-mcp-save = Save the IFC files
settings-mcp-save-note = Writes directly to the destination below. Asks only if another file is already there.
settings-mcp-save-copy = To a copy with the same name, in this folder next to the file:
settings-mcp-save-own = To the file itself
settings-mcp-save-risk = The contents of the file are replaced: once you close the program, this cannot be undone.
settings-mcp-allowed-project = Can change the project until the program closes
settings-mcp-allowed-folders = Can use these folders until the program closes
settings-mcp-subfolders = And subfolders
settings-mcp-log = AI requests
settings-mcp-log-empty = None since the program opened.
settings-mcp-view-script = View script
settings-mcp-failed = Could not start: { $error }
settings-mcp-missing = The clareza program is missing next to this one
settings-mcp-move = Clareza is open from a temporary place. Move it to the Applications folder and open it from there to connect an AI.
# Folder name: no \ / : * ? " < > |
settings-mcp-copies = Edited
