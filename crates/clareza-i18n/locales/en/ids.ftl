ids-load-title = Load IDS 1.0 rules
ids-folder-title = Load a folder of IDS rules
ids-invalid-files =
    { $n ->
        [one] { $n } invalid IDS file
       *[other] { $n } invalid IDS files
    } (e.g. { $first })
ids-passed = Passed (IDS)
ids-failed = Failed (IDS)
ids-load-tip = Load one or more .ids files
ids-folder-tip = Load every .ids file in a folder
ids-remove-all = Remove all IDS rules
ids-empty =
    No IDS rules loaded.
    Click IDS… / Folder… or drag .ids files to the window.
ids-ready =
    { $n ->
        [one] { $n } IDS file ready
       *[other] { $n } IDS files ready
    }. Open one or more IFC models to check.
ids-color-button = Color
ids-color = Color by status
ids-color-tip = Color elements in 3D by Passed / Failed / Not applicable
ids-isolate-tip = Isolate in 3D all the elements that failed
ids-focus = Focus: { $spec_name }
ids-focus-clear = Go back to considering all specifications
ids-remove-file = Remove this IDS file
ids-color-one = Color this specification
ids-element-tip = Click to go to the element in 3D (right-click: create issue)
ids-element-passed = IDS: Passed ({ $n })
ids-element-failed = IDS: { $failed } failed · { $passed } passed
ids-element-ok = Meets all the specifications that apply to it.
ids-err-read = could not read { $file }: { $e }
ids-audit-version = unknown ifcVersion: { $versions }
ids-audit-prohibited = a prohibited specification (maxOccurs=0) cannot have requirements
ids-audit-entity-clash = the required entity { $entity } never matches the applicability ({ $schema })
ids-audit-datatype = unknown dataType in { $schema }: { $dt }
ids-audit-property = property ({ $dt })
ids-audit-case = the entity name has to be in upper case: "{ $n }"
ids-audit-entity = entity does not exist in { $schema }: "{ $n }"
ids-audit-no-entity = no entity in { $schema } matches { $wanted }
ids-audit-predefined = predefined type "{ $v }" does not exist for { $n }
ids-audit-attribute = attribute { $n }
ids-audit-inverse = an inverse attribute cannot be checked: { $n }
ids-audit-derived = a derived attribute cannot be checked: { $n }
ids-audit-no-attribute = attribute does not exist in { $schema }: { $n }
ids-audit-complex = { $what } is not a simple value (object, list or select)
ids-audit-pattern = { $what }: a pattern is only valid for text
ids-audit-bounds = { $what }: numeric limits on a value that is not a number
ids-audit-value = { $what }: "{ $s }" is not a valid value for the type
ids-facet-attribute = attribute { $name } = { $v }
ids-facet-attribute-filled = attribute { $name } filled in
ids-facet-classification = classification
ids-facet-property = property { $pset }.{ $prop }
ids-facet-material = material { $v }
ids-facet-any-material = any material
ids-any-relation = any relationship
ids-facet-part = part of { $entity } ({ $rel })
ids-facet-typed = { $name } of type { $kind }
ids-err-root = it is not an IDS file (root element <{ $name }>)
ids-err-no-info = IDS without <info>
ids-err-no-title = IDS without <title>
ids-err-no-specs = IDS without <specifications>
ids-err-spec = specification { $n }: { $e }
ids-err-empty = IDS without specifications
ids-err-no-name = without a name
ids-err-no-version = without ifcVersion
ids-err-no-applicability = without <applicability>
ids-err-min = invalid minOccurs: { $v }
ids-err-max = invalid maxOccurs: { $v }
ids-err-no-facets = applicability without facets
ids-err-cardinality = invalid cardinality: { $c }
ids-err-child = <{ $tag }> without <{ $name }>
ids-err-part-entity = <partOf> without <entity>
ids-err-facet = unknown facet <{ $other }>
ids-err-entity-name = <entity> without <name>
ids-err-no-value = <{ $tag }> without a value
ids-err-limit = invalid limit in <{ $tag }>: { $v }
ids-err-length = invalid length in <{ $tag }>: { $v }
ids-value-one-of = one of [{ $list }]
ids-value-pattern = pattern /{ $p }/
ids-value-length =
    { $l ->
        [one] { $l } character
       *[other] { $l } characters
    }
ids-value-min-length =
    at least { $l ->
        [one] { $l } character
       *[other] { $l } characters
    }
ids-value-max-length =
    up to { $l ->
        [one] { $l } character
       *[other] { $l } characters
    }
ids-value-total-digits =
    at most { $n ->
        [one] { $n } digit
       *[other] { $n } digits
    }
ids-value-fraction-digits =
    at most { $n ->
        [one] { $n } digit
       *[other] { $n } digits
    } after the decimal point
ids-value-bad-pattern = invalid pattern /{ $pattern }/: { $e }
ids-value-too-many-patterns = the patterns of this file take up too much memory
ids-skipped = does not apply to { $schema } (ifcVersion: { $versions })
ids-prohibited-count =
    { $n ->
        [one] { $n } element
       *[other] { $n } elements
    } applicable to a prohibited specification
ids-should-not-exist = should not exist
ids-none-applicable = no applicable element (the specification is required)
ids-prohibited = prohibited: { $facet }
ids-why-class = is { $class }, expected { $want }
ids-why-no-predefined = no predefined type (expected { $want })
ids-why-predefined = predefined type "{ $found }", expected { $want }
ids-why-no-attribute = does not have the attribute { $name }
ids-why-attribute-missing = { $name } not filled in
ids-why-attribute = { $name } = { $c }, expected { $want }
ids-why-not-simple = { $name } is not a simple value that can be compared
ids-why-attribute-empty = attribute { $name } is empty
ids-why-no-pset = without the set { $pset }
ids-why-no-property = { $pset } without the property { $prop }
ids-why-kind = { $label }: a { $kind } property cannot be checked
ids-why-property-empty = { $label } is empty
ids-untyped = untyped
ids-why-datatype = { $label } is { $got }, expected { $dt }
ids-why-value = { $label } = { $found }, expected { $want }
ids-kind-reference = reference
ids-kind-complex = complex
ids-kind-composite = composite
ids-why-no-classification = without classification
ids-no-system = (no system)
ids-want-system = system { $system }
ids-want-code = code { $code }
ids-why-classification = classification { $found }; expected { $want }
ids-why-no-material = without material
ids-why-material = materials [{ $found }], expected { $want }
ids-why-not-part = is not part of anything ({ $rel })
ids-why-part = is part of [{ $found }], expected { $want }
ids-attribute-blank = is empty
ids-attribute-unknown = is unknown (UNKNOWN)
ids-attribute-empty-list = is an empty list
ids-facet-of-system = of system { $system }
ids-facet-filled = filled in
ids-no-relation = no relationship
