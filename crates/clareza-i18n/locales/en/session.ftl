session-section-count =
    { $count ->
        [one] { $count } section plane
       *[other] { $count } section planes
    }
close-count =
    { $count ->
        [one] Close { $count } model
       *[other] Close { $count } models
    }
session-already-open =
    { $n ->
        [one] { $file } is already open.
       *[other] { $n } files are already open.
    } To read from the disk again, use “Reload from disk” in the Models panel.
session-empty-folder = { $file }: the folder has no .ifc, .ifczip or .ids files
session-problem-not-opened = { $path }: not opened
session-not-opened = not opened
session-problem-ids = { $path }: IDS not found
session-ids-not-found = IDS not found
session-opened-without = Session opened without: { $problems }
session-missing = Models not found
session-missing-note = The session { $session_name } uses files that are no longer where they were saved.
session-ignore = Ignore
session-ignore-tip = Opens the rest without it. It stays in the session, which asks for it again next time.
session-drop = Remove
session-drop-tip = Takes the file out of the session when you save it. The file itself is not deleted.
session-locate = Locate…
session-cancel-open = Cancel opening
session-search = Looking for the session files…
session-search-note = A computer that does not answer can take almost a minute.
session-servers = Files on another computer
session-servers-note = The session { $session_name } looks for files on another computer in the network. When it is contacted, Windows identifies you to it. Continue only if you know this computer.
session-servers-remember = Do not ask again for this computer
session-servers-allow = Contact
session-servers-skip = Open without them
session-locate-title = Locate { $name }
session-file = Clareza session
session-file-name = session
session-current-view = Current view
session-saved-with-edits = Session saved, but there are edits not yet written to the IFC files, and they are not part of the session. Use "Save IFC" to keep them.
session-save-failed = Could not save the session: { $e }
session-view-name = View { $number }
session-save-view = Save view { $name }
session-update-view = Update view { $name }
session-view-missing =
    View "{ $view }": { $count ->
        [one] { $count } element does
       *[other] { $count } elements do
    } not exist in the open models
session-views-need-model = Open a model to save views.
session-keep-view-tip = Keep the current view
session-view-name-hint = View name…
session-views-note = Keeps the camera, section, hidden/isolated elements and selection.
session-no-views = No saved views.
session-go-to-view = Go back to this view
session-update-tip = Update with the current view
session-rename-view = Rename view { $name }
session-delete-view = Delete view { $name }
session-perspective = Perspective
session-section-box = Section box
session-isolated-count = { $count } isolated
session-hidden-count = { $count } hidden
discard-close-models = Closing the models
discard-close-model = Closing the model
discard-reload = Reloading the model from disk
discard-clean = Opening the cleaned file in place of the model
discard-revision = Replacing the earlier revision with the new one
discard-close-all = Closing all models
discard-open = Opening other files
discard-exit = Exiting Clareza
discard-title = Unsaved changes
discard-what = { $what } discards the changes in:
discard-issues = •  Project issues
discard-rules = •  Project rules
discard-others = •  Clashes, views or selection sets
discard-files = •  The list of files in the session
discard-save-ifc = Saving writes the edits to the IFC file itself.
discard-save-session = Saving writes the session, which keeps everything that is not in the IFC.
discard-save-both = Saving writes the edits to the IFC file itself and the rest to the session.
discard-discard = Discard changes
discard-wait = Wait until the models are read to save the session
close-title = Close models
close-all = All models
close-unsaved =
    { $path }
    Has unsaved changes
close-note = The files stay on your computer.
file-not-found = file not found
file-elsewhere = it is on another computer ({ $server }), which was not contacted; to allow it: --allow-server { $server }
session-only-one = only one session can be open at a time
session-none-to-save = there is no session to save
session-invalid = invalid session: { $e }
session-not-ours = this is not a Clareza session file
session-newer = version { $v } session (this version reads up to { $max })
disk-changed = { $name } was saved by another window or program after it was opened here. Nothing was written, so that what is in it is not lost. Open it again, or save with another name.
disk-title = The file changed on the disk
disk-about = Another window or program saved this after you opened it here:
disk-hint = Saving over it throws away what was saved there. With another name, you keep both.
disk-over = Save over it
disk-elsewhere = Save with another name…
