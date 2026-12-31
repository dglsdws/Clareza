report-issues-table = Open ones, in a table
report-issues-all = All, with image and comments
report-include = Include
report-leave-out = Do not include
report-totals-only = Totals only
report-main-problems = Main problems
report-all-problems = All problems
report-show-open = Open
report-show-approved = Open and accepted
report-show-new = New ones only
report-coordination = Coordination
report-full = Full
report-summary-about = Only the totals of each check, in a few pages
report-coordination-about = The main problems from rules, IDS, clashes and duplicates, plus the issues
report-full-about = Every section with all the problems. It can get quite long
report-canceled = The report was canceled in the window.
report-chosen = { $n } selected
report-identity = Identification
report-project = Project
report-project-hint = Name of the building or project
report-notes = Notes
report-notes-hint = Shown at the start of the report
report-no-company = no name or logo
report-change = Change…
report-change-tip = Name, company and logo are in Settings
report-sections = Sections
report-all-disciplines = All disciplines
report-all-storeys = All storeys
report-listed = Listed problems
report-up-to = Main ones: up to
report-up-to-tip = Per check, in the sections set to “Main problems”
report-preset-tip = Right-click to delete
report-preset-delete = Delete preset
report-preset-save = Save preset
report-preset-save-tip = Keeps the sections, the kind of problem and the number of them to use in other projects
report-from-check =
    Check from { $date }, with { $listed } { $listed ->
        [one] problem
       *[other] problems
    } listed
report-check-first = The check will run first, because there is no current one yet
report-long =
    Long report: about { $n } { $n ->
        [one] page
       *[other] pages
    } in PDF. Filter it or lower the level of the sections.
report-open = Open in the browser
report-generate = Generate report…
report-reading = Reading the files…
report-generate-title = Generate report
report-html = HTML page
report-file-name = { $base } - report { $day }.html
report-models-changed = The models changed during the check. Try again.
report-read-failed = Could not read the files.
report-logo-failed = Could not read the logo { $path }: { $e }
report-stale = The check is no longer the current one.
report-write-failed = Could not write { $path }: { $e }
report-title = Check report
report-made-by = Made with Clareza { $version } on { $date }.
report-placeless =
    { $count ->
        [one] { $n } problem
       *[other] { $n } problems
    } with no identified storey, left out of the totals.
report-placeless-check =
    { $count ->
        [one] { $n } problem
       *[other] { $n } problems
    } with no storey, outside the filter
report-checks-warned =
    { $count ->
        [one] { $n } check with warnings
       *[other] { $n } checks with warnings
    }
report-checks-failed =
    { $count ->
        [one] { $n } failed check
       *[other] { $n } failed checks
    }
report-new =
    { $count ->
        [one] { $n } new problem
       *[other] { $n } new problems
    }
report-persist =
    { $count ->
        [one] { $n } persists
       *[other] { $n } persist
    }
report-resolved =
    { $count ->
        [one] { $n } resolved
       *[other] { $n } resolved
    }
report-accepted =
    { $count ->
        [one] { $n } accepted
       *[other] { $n } accepted
    }
report-late =
    { $count ->
        [one] { $n } overdue
       *[other] { $n } overdue
    }
report-issue-count =
    { $count ->
        [one] { $n } issue
       *[other] { $n } issues
    }
report-print = Print or save as PDF
report-checked-on = Checked on
report-compared-with = Compared with the run of
report-first-run = first run
report-author = Prepared by
report-sources = Data sources
report-only-disciplines = Only the disciplines: { $names }.
report-only-storeys = Only the storeys: { $names }.
report-only-new = The lists show only the new problems; the totals count them all.
report-only-totals = Totals only, without the list of problems: { $names }.
report-not-here = Not in this report: { $names }.
report-no-problems = No problems in what was checked
report-tile-failed = Failed
report-tile-passed = Passed
report-tile-not-checked = Not checked
report-unknown = { $n } from files that are not open now
report-since = Since the run of { $date }: { $facts }.
report-section = Section
report-status = Status
report-checks = Checks
report-file = File
report-schema = Schema
report-check = Check
report-reason = Reason
report-checked = Checked
report-resolved-col = Resolved
report-element = Element
report-problem = Problem
report-no-storey = no storey
report-by-storey = By storey: { $list }
report-tag-accepted = accepted
report-tag-warning = warning
report-showing = Showing { $n } of { $total }.
report-adjusted = {""}, adjusted by hand
report-unsaved = with edits not saved to the file
report-no-issues = No issues in the session.
report-none-open = None open.
report-showing-open = Showing { $n } of { $total } open ones.
report-fact-assignee = Assignee: { $who }
report-fact-due = Due date: { $date }
report-issue-view = View of the issue
report-overdue = { $date } (overdue)
report-not-checked = What was not checked
report-all-checked = All the checks were done.
report-modified = Modified on
report-hash-about = The SHA-256 identifies the exact contents of each file: another file, or the same one after a change, has a different code.
report-changed = changed on disk after the check: the code below is of the new file
report-unreadable = the file could not be read
report-what = What was checked
report-used = Rules and tolerances used
report-ignores = Ignores: { $what }
report-issues-n =
    { $n } { $n ->
        [one] issue
       *[other] issues
    }
report-problems-n =
    { $n } { $n ->
        [one] problem
       *[other] problems
    }
report-with-logo = {""} · with logo
report-hint = The result of “Check all” in an HTML file, which the browser prints or saves as PDF
