issue-name-elements =
    { $name } ({ $n ->
        [one] { $n } element
       *[other] { $n } elements
    })
issue-code-places =
    { $code } ({ $n ->
        [one] { $n } occurrence
       *[other] { $n } occurrences
    }) — { $name }
issue-create-many = Create { $count } issues
issue-need-author = Say who is creating it
issue-need-title = Give it a title
issue-bad-due = Due date in the format { $format }
issue-one-for-all = One issue for all
issue-one-each = One for each ({ $n })
issue-title = Title
issue-title-each = From each result: "{ $title }"…
issue-status = Status
issue-priority = Priority
issue-due = Due date
issue-assignee = Assignee
issue-labels = Labels
issue-labels-hint = Separated by commas
issue-description-each = The data of each result (elements, measurements, reasons).
issue-view = View
issue-attach-current = Attach the current view (camera, section, hidden elements and selection)
issue-attach-elements = Attach a view and an image of the elements
issue-no-3d = No 3D element to show
issue-created-by = Created by
issue-you-hint = Your name or email
issue-no-clash = No clashes found
issue-no-element = No elements found
issue-created = Issue { $title } created.
issue-created-many = { $n } issues created.
issue-create-step = Create issue { $title }
issue-stage = Stage
issue-no-due = No due date
issue-person-hint = Name or email
issue-new = New
issue-import = Import
issue-import-tip = Bring in issues and replies from a BCF file
issue-export = Export
issue-export-tip = Write a BCF file to send
issue-shots = Creating the images of the views: { $n } to go
issue-empty = No issues. Create one by hand, from a clash, from an IDS or integrity failure, or import a BCF.
issue-none-shown = No issue matches the filters.
issue-show-open = Open ({ $open })
issue-show-closed = Done ({ $closed })
issue-show-closed-tip = Resolved and closed
issue-show-all = All
issue-all-types = All types
issue-all-people = All assignees
issue-search = Search the issues…
issue-back = Back to the list
issue-keep = Keep
issue-delete-tip = Delete this issue
issue-server-id = No. { $id } on the server
issue-view-n = View { $n }
issue-go-view = Go to the view
issue-select-tip = Select the elements in the whole model and fit them in the view
issue-attach = Attach view
issue-attach-tip = Add the current view to this issue
issue-late = Overdue
issue-created-info = Created by { $who } on { $date }
issue-changed-info = Changed by { $who } on { $date }
issue-attachments = Attachments
issue-document = document
issue-save-document = Save…
issue-comments = Comments ({ $n })
issue-comment-hint = Write a comment…
issue-comment-view = With the current view
issue-comment = Comment
issue-comment-need = Write the comment and give your name
issue-you = You:
issue-step-field = { $field } of issue { $title }
issue-step-delete = Delete issue { $title }
issue-step-comment = Comment on the issue
issue-step-view = Add view to the issue
issue-missing-elements =
    Issue: { $n ->
        [one] { $n } element
       *[other] { $n } elements
    } of the issue { $n ->
        [one] does
       *[other] do
    } not exist in the open models
issue-reframed = Issue: the saved camera is far from the model (other coordinates); the elements were fitted in the view instead
issue-missing =
    Issue: { $missing ->
        [one] { $missing } element does
       *[other] { $missing } elements do
    } not exist in the open models
issue-import-bcf = Import BCF
issue-step-import = Import { $files }{ $mark }
issue-import-title = BCF import
issue-import-counts =
    { $added } new, { $updated } updated, { $same } unchanged. { $comments ->
        [one] { $comments } new comment
       *[other] { $comments } new comments
    }.
issue-conflicts = Changed here and in the file: check which one stays
issue-from-here = From here: { $value }
issue-from-file = From the file: { $value }
issue-step-flip = Change the BCF choice in the issue
issue-warnings = Warnings
issue-export-bcf = Export BCF
issue-export-about = All the issues go into a single file, with views, images and comments.
issue-export-all = All ({ $total })
issue-export-filtered = Only those that pass the filters of the panel ({ $filtered })
issue-version = Version
issue-version-21 = BCF 2.1 (recommended)
issue-more-warnings =
    … and { $n ->
        [one] { $n } more warning
       *[other] { $n } more warnings
    }
issue-export-n = Export { $n }…
issue-exported =
    { $n ->
        [one] { $n } issue
       *[other] { $n } issues
    } and { $views ->
        [one] { $views } view
       *[other] { $views } views
    } in { $file }
issue-from-ids = From: IDS { $file } · { $specification }
issue-from-rule = From: rule { $group } · { $rule }
issue-from-integrity = From: integrity · { $code }
issue-from = From:
issue-from-gone = a clash that is no longer in the list
issue-see-clash = See in the Clashes tab
issue-go-view-3d = Go to this view in 3D
issue-unassigned = Unassigned
bcf-old = BCF 1.0 is not supported: export it again as BCF 2.1 or 3.0
bcf-too-big = Part of the content was left out: it is too big for a BCF
bcf-empty = the file has no BCF issues (no markup.bcf)
bcf-no-markup = could not read markup.bcf
bcf-no-topic = markup.bcf without a Topic
bcf-no-guid = issue without a GUID
bcf-no-document = "{ $title }": the document { $file } is not in the file
bcf-not-in-file = is not in the file
bcf-bad-view = "{ $title }": view { $file }: { $e }
bcf-no-image = "{ $title }": the image { $image } is not in the file
bcf-bad-guid = "{ $title }": invalid GUID
bcf-no-author = not given
bcf-attachment = attachment
bcf-untitled = Untitled
bcf-no-camera = "{ $title }": the view has no camera and BCF 3.0 requires one; only the image was written
bcf-err-zip = not a valid BCF (zip) file: { $e }
bcf-many-elements = "{ $title }": the view refers to { $n } elements; above { $max }, other programs may take long to open it
issue-status-open = Open
issue-status-progress = In progress
issue-status-resolved = Resolved
issue-status-closed = Closed
issue-status-none = No status
issue-status-active = Active
issue-status-reopened = Reopened
issue-priority-low = Low
issue-priority-normal = Normal
issue-priority-high = High
issue-priority-critical = Critical
issue-type-missing = Missing information
issue-type-question = Question
issue-type-pending = To do
issue-due-today = Today
issue-due-in = In { $n } days
issue-n-duplicates = { $n } duplicates
issue-n-clashes = { $n } clashes
issue-text-storey = Storey: { $storey }
issue-too-many = At most { $max } at a time: filter first
issue-more-results =
    … and { $n ->
        [one] { $n } more result
       *[other] { $n } more results
    }
