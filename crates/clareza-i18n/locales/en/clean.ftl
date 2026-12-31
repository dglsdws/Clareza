clean-reread-failed = the cleaned file could not be read back: { $e }
clean-crashed = the cleaning was stopped by an internal error
clean-safe = Safe cleaning
clean-empty = Empty properties and sets
clean-empty-tip = Properties with no value (or only spaces) and the sets left with none.
clean-types = Unused types
clean-types-tip = Types with no elements, together with their sets. Library types stay.
clean-materials = Unused materials and styles
clean-materials-tip = Materials and styles that no element or type refers to.
clean-orphans = Orphan entities
clean-orphans-tip = Entities that nothing in the file uses: export leftovers.
clean-merge = Merge identical geometry
clean-merge-tip = Points, profiles and solids written several times are saved only once. The shape, position and color of the elements do not change.
clean-merge-materials = Merge identical materials and styles
clean-merge-materials-tip = Materials, layers, styles and colors written several times are saved only once. Only those that are the same in everything, also in their data.
clean-merge-properties = Merge identical properties
clean-merge-properties-tip = The same property with the same value, in several sets, is saved only once. Each set keeps all its properties.
clean-storeys = Empty storeys
clean-storeys-tip = Storeys with nothing in them, with their data. Levels used only as a reference also leave.
clean-choice = By choice
clean-ids-title = Properties outside the IDS
clean-ids = Keep only what the IDS requires
clean-ids-tip = Each rule applies to its own elements: a property stays if any rule of that element mentions it.
clean-ids-none = Load an IDS file in the Check tab
clean-ids-uncovered = Also in elements without a rule
clean-ids-uncovered-tip = When off, elements that no property rule applies to stay as they are. When on, they lose all their properties.
clean-ids-quantities = Include quantities (Qto)
clean-by-name = Remove sets by name
clean-no-sets = The model has no property sets.
clean-ids-kept = What the loaded IDS files require is kept.
clean-filter-sets = Filter sets
clean-software = From software
clean-software-tip = Check the sets outside the buildingSMART standard (names without Pset_ or Qto_)
clean-software-none = All the sets in this model are standard ones
clean-none = None
clean-preview = Preview
clean-calculating = Calculating…
clean-nothing-options = Nothing to clean with these options.
clean-size = Size
clean-entities = Entities
clean-sets-kept = { $n } checked sets stay, only with what the IDS requires
clean-saved = Saved: { $file }
clean-verified = Checked
clean-verified-tip =
    The cleaned file was read back and compared with the original:
    { $objects } objects kept, { $shapes } identical geometries,
    no new integrity errors or IDS failures.
clean-rejected = Failed the final check
clean-verifying = Checking against the original…
clean-save = Save cleaned file…
clean-save-tip = Writes a new file. To replace the original, choose its name.
clean-save-wait = Available when the final check ends with no problems
clean-nothing = Nothing to clean
clean-replace = Open in place of the current one
clean-replace-tip = Replaces the open model with { $file }
clean-save-title = Save cleaned file
clean-compressed = Compressed IFC
clean-save-open = { $model } is open: choose another name for the cleaned file.
clean-save-failed = Could not save { $file }: { $e }
clean-bad-objects =
    { $n ->
        [one] { $n } object
       *[other] { $n } objects
    } missing
clean-bad-shapes =
    { $n ->
        [one] { $n } geometry
       *[other] { $n } geometries
    } changed
clean-bad-errors =
    { $n ->
        [one] { $n } new integrity error
       *[other] { $n } new integrity errors
    }: { $code }
clean-bad-ids = IDS rule with more failures: { $name }
clean-line-props =
    { $n ->
        [one] empty property
       *[other] empty properties
    }
clean-line-sets =
    { $n ->
        [one] empty set
       *[other] empty sets
    }
clean-line-by-name =
    { $n ->
        [one] set removed by name
       *[other] sets removed by name
    }
clean-line-not-ids =
    { $n ->
        [one] property not required by the IDS
       *[other] properties not required by the IDS
    }
clean-line-types =
    { $n ->
        [one] unused type
       *[other] unused types
    }
clean-line-materials =
    { $n ->
        [one] unused material
       *[other] unused materials
    }
clean-line-styles =
    { $n ->
        [one] unused style item
       *[other] unused style items
    }
clean-line-orphans =
    { $n ->
        [one] orphan entity
       *[other] orphan entities
    }
clean-line-dependents =
    { $n ->
        [one] dependent of the items above
       *[other] dependents of the items above
    }
clean-line-merged =
    { $n ->
        [one] repeated geometry merged
       *[other] repeated geometries merged
    }
clean-line-merged-materials =
    { $n ->
        [one] repeated material or style merged
       *[other] repeated materials and styles merged
    }
clean-line-merged-properties =
    { $n ->
        [one] repeated property merged
       *[other] repeated properties merged
    }
clean-line-storeys =
    { $n ->
        [one] empty storey
       *[other] empty storeys
    }
clean-bad-data =
    { $n ->
        [one] { $n } object
       *[other] { $n } objects
    } with other data
clean-bad-lost =
    { $n ->
        [one] { $n } object
       *[other] { $n } objects
    } lost data nobody asked to remove
clean-no-set = The model has no set { $names }.
clean-told = From { $before } to { $after } ({ $change }).
clean-file = { $stem } - cleaned.{ $ext }
clean-set-tip = { $elements } elements, { $props } distinct properties
clean-set-standard = Name from the buildingSMART standard
clean-set-own = Outside the buildingSMART standard
clean-err-unreadable =
    the file has { $n ->
        [one] { $n } instance
       *[other] { $n } instances
    } that could not be read; fix it before cleaning (see the integrity check)
clean-err-step = could not generate the STEP file: { $e }
clean-original = { $stem } - original.{ $ext }
clean-copy-failed = Could not keep a copy of { $file }, and nothing was changed: { $e }
clean-over-title = Replace the original?
clean-over-about = The cleaned file takes the place of { $file }, and the model is opened again. Undo (Ctrl+Z) does not bring back what was removed.
clean-over-changed = Another program changed this file after it was opened. Without a copy, that change is lost.
clean-over-keep = Keep a copy of the original in the same folder
clean-over-go = Replace
clean-over-done = Cleaned: { $file }
clean-over-done-copy = Cleaned: { $file }. The original is in { $copy }
