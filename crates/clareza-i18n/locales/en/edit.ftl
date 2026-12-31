edit-err-no-entity = instance #{ $id } does not exist in the model
edit-err-class = class unknown in the schema: { $class }
edit-err-attribute = attribute { $class }.{ $attr } does not exist in the schema
edit-err-invalid = invalid value: { $why }
edit-err-model = invalid or corrupted model: { $why }
edit-err-step = error generating the STEP file: { $why }
model-err-read = could not read the file: { $why }
model-err-ifc = invalid IFC file: { $why }
model-err-schema = unsupported schema: '{ $schema }' (supported: IFC2X3, IFC4, IFC4X3)
type-automatic = Automatic
type-automatic-tip = Keeps the type the property already has. A new property becomes short text (IfcLabel).
type-label = Short text (IfcLabel)
type-text = Long text (IfcText)
type-identifier = Identifier (IfcIdentifier)
type-boolean = Boolean (IfcBoolean)
type-logical = Logical (IfcLogical)
type-integer = Whole number (IfcInteger)
type-real = Real (IfcReal)
type-length = Length (IfcLengthMeasure)
type-area = Area (IfcAreaMeasure)
type-volume = Volume (IfcVolumeMeasure)
type-positive = Positive length (IfcPositiveLengthMeasure)
type-ratio = Ratio (IfcRatioMeasure)
edit-undo-failed = Error undoing: { $e }
edit-redo-failed = Error redoing: { $e }
edit-from-set = layer/set
edit-apply-to = Apply to { $target }
edit-step-batch-attribute = Edit { $attr } in { $target }
edit-step-batch-attribute-some = Edit { $attr } in { $target } ({ $skipped } without this attribute)
edit-type-count =
    { $total ->
        [one] { $total } type
       *[other] { $total } types
    }
reclass-keep = (keep, if there is one)
reclass-count =
    { $n ->
        [one] Reclassify { $n } element
       *[other] Reclassify { $n } elements
    }
reclass-already =
    { $n ->
        [one] { $n } is
       *[other] { $n } are
    } already { $class }
reclass-types-converted =
    { $n ->
        [one] { $n } type changes
       *[other] { $n } types change
    } too
reclass-types-copied =
    { $n ->
        [one] { $n } type is copied: other elements keep using the original
       *[other] { $n } types are copied: other elements keep using the originals
    }
reclass-psets-renamed =
    { $n ->
        [one] { $n } standard Pset
       *[other] { $n } standard Psets
    } renamed
reclass-lost =
    { $a } does not fit the new class and is lost in { $n ->
        [one] { $n } element
       *[other] { $n } elements
    }
reclass-lost-types =
    { $a } of the type does not fit the new class and is lost in { $n ->
        [one] { $n } type
       *[other] { $n } types
    }
reclass-blocked =
    { $n ->
        [one] { $n } element cannot change and stays as it is
       *[other] { $n } elements cannot change and stay as they are
    }
edit-reloading = { $name } is being reloaded from disk; edit it after it has been read.
edit-failed = Error editing the IFC: { $e }
edit-saved = Saved: { $name }
edit-saved-files =
    { $count ->
        [one] { $count } IFC file saved
       *[other] { $count } IFC files saved
    }
edit-save-failed = Could not save { $file }: { $e }
edit-save-as-title = Save IFC model as
edit-zipped-ifc = Compressed IFC
edit-saved-as = Saved as: { $name }
edit-toggle-tip = Turn editing of IFC information on or off
edit-save-as = Save IFC as…
edit-save-tip = Save the changes directly to the IFC file (Ctrl+S)
edit-address = Address
edit-apply-address = Apply address
edit-step-address = Edit address
edit-apply-attributes = Apply attributes
edit-step-attributes = Edit attributes
edit-type-missing = Type (required attribute missing)
edit-apply-type = Apply to the type
edit-apply-type-tip = Changes the IfcTypeObject (affects the elements that share this type)
edit-step-type = Edit element type
edit-pick-container = (choose a container)
edit-containment = Containment
edit-containment-tip = IfcRelContainedInSpatialStructure (products in a storey or space)
edit-aggregation = Aggregation
edit-aggregation-tip = IfcRelAggregates (e.g. an IfcSpace in a storey)
edit-keep-position = Keep the 3D position (adjust the placement)
edit-move = Move element
edit-step-move = Move in the spatial structure
edit-scope = Scope:
edit-scope-this = This one only
edit-scope-this-tip = Makes a copy: other elements that share the Pset or the type are not changed
edit-scope-shared = Shared/Type
edit-scope-shared-tip = Edits the shared Pset, or the one in the IfcTypeObject, directly
edit-property-remove = Remove property
edit-value-apply = Apply value
edit-step-value = Edit { $pset }.{ $prop }
edit-step-remove-property = Remove { $pset }.{ $prop }
edit-pset-remove = Remove Pset
edit-step-remove = Remove { $name }
edit-new-property = New property
edit-pset-hint = e.g. Pset_WallCommon
edit-property-hint = e.g. FireRating
edit-property-add = Add property
edit-step-add-property = Add { $pset }.{ $prop }
edit-material-rename = Rename:
edit-material-this-tip = Changes the material in this element only (the others are not affected)
edit-material-model = In the model
edit-material-model-tip = Renames the IfcMaterial itself, in the whole model
edit-from-type = from type
edit-material-remove-tip = Remove the material from this element
edit-material-rename-tip = Apply the new material name
edit-step-material = Edit material: { $new_name }
edit-step-material-remove = Remove material { $name }
edit-material-pick = Existing material…
edit-material-hint = e.g. Stainless steel / Concrete C30
edit-category = Category
edit-category-hint = (optional, e.g. Metal)
edit-material-assign = Assign material
edit-material-replace = Replace
edit-step-material-assign = Assign material { $name }
edit-material-add-tip = Keeps the current materials and adds this one
edit-step-material-add = Add material { $name }
edit-class-remove = Remove classification
edit-step-class-remove = Remove classification { $label }
edit-class-system-hint = e.g. OmniClass / Uniclass
edit-class-code = Code
edit-class-title = Title
edit-optional = (optional)
edit-class-add = Add classification
edit-step-class-add = Add classification { $code }
edit-system-remove = Remove from the system
edit-step-system-remove = Remove from the system { $gname }
edit-system-add = Add to the system
edit-step-system-add = Add to the system { $name }
edit-system-hint = System name (existing or new)…
edit-batch =
    Batch editing: { $total ->
        [one] { $total } element
       *[other] { $total } elements
    } selected
edit-batch-attribute = Attribute, in batch
edit-batch-on-type = Apply to the type (IfcTypeObject)
edit-batch-on-type-tip = Edits attributes of the type (e.g. AssemblyPlace in IfcFurnitureType) of all selected elements
edit-batch-field = Field
edit-batch-pset = Property Set, in batch
edit-batch-prop = Prop.
edit-batch-set = Set ({ $total })
edit-step-batch-set =
    Set { $pset }.{ $prop } in { $total ->
        [one] { $total } element
       *[other] { $total } elements
    }
edit-batch-remove = Remove ({ $total })
edit-step-batch-remove =
    Remove { $pset }.{ $prop } from { $total ->
        [one] { $total } element
       *[other] { $total } elements
    }
edit-batch-move = Spatial location, in batch
edit-batch-move-apply =
    Move { $total ->
        [one] { $total } element
       *[other] { $total } elements
    }
edit-step-batch-move =
    Move { $total ->
        [one] { $total } element
       *[other] { $total } elements
    } in the spatial structure
edit-batch-material = Material, in batch
edit-batch-assign = Assign ({ $total })
edit-batch-assign-tip = Replaces the material of the selected elements
edit-step-batch-assign =
    Assign material { $name } to { $total ->
        [one] { $total } element
       *[other] { $total } elements
    }
edit-batch-add = Add ({ $total })
edit-step-batch-add =
    Add material { $name } to { $total ->
        [one] { $total } element
       *[other] { $total } elements
    }
edit-batch-system = System and classification, in batch
edit-batch-link = Add to system
edit-step-batch-link =
    Add { $total ->
        [one] { $total } element
       *[other] { $total } elements
    } to the system { $name }
edit-batch-system-hint = System name…
edit-batch-class-hint = e.g. OmniClass
edit-batch-classify =
    Classify { $total ->
        [one] { $total } element
       *[other] { $total } elements
    }
edit-step-batch-classify =
    Classify { $total ->
        [one] { $total } element
       *[other] { $total } elements
    } as { $code }
edit-bad-boolean = Invalid boolean value: "{ $raw }" (use yes/no or true/false)
edit-bad-logical = Invalid logical value: "{ $raw }" (use yes/no or true/false/unknown)
edit-bad-integer = Invalid whole number: "{ $raw }"
edit-bad-number = Invalid number: "{ $raw }"
edit-missing-tip = { $name }: required attribute missing ($) in the IFC file
edit-missing-pick = (missing: choose one!)
edit-empty = (empty)
edit-yes = Yes (T)
edit-no = No (F)
edit-unknown = Unknown (U)
reclass-search = Search classes (IfcWall, wall…)
reclass-none = No class found.
reclass-new = New class
reclass-pick = Choose a class…
reclass-object-type = Type description (ObjectType)
reclass-psets = Rename standard Psets
reclass-psets-tip = E.g. Pset_BuildingElementProxyCommon becomes Pset_WallCommon. The properties do not change.
reclass-button = Reclassify ({ $n })
reclass-nothing = No element to change
reclass-user-defined = USERDEFINED needs the type description
reclass-step = { $label } as { $class }
edit-err-guid = GlobalId identifies the element between revisions and cannot be edited
edit-err-derived = derived attribute { $class }.{ $attr } cannot be edited
edit-err-attr-count = #{ $entity_id } ({ $class }) has { $found } attributes, expected { $expected }
edit-err-required = required attribute { $attr_name } cannot be empty ($)
edit-err-enum = { $attr_name }: expected a value of the enumeration { $name }
edit-err-enum-value = { $attr_name }: "{ $upper }" does not belong to { $name }
edit-err-type = { $attr_name }: type { $name } cannot be edited directly as a simple attribute
edit-err-reference = { $attr_name }: a reference or list attribute cannot be edited directly
edit-err-angle = { $attr_name }: "{ $s }" is not a valid angle. Write it as 23° 33' 1.5" S or -23.5504
edit-err-address = an address needs at least one of: internal location, street, postal box, town, region, postal code or country
edit-err-address-purpose = with the purpose USERDEFINED, fill in UserDefinedPurpose
edit-err-contact = an address of this kind needs at least one of: telephone, fax, pager, email, web page or messaging ID
edit-err-role = a role needs the field Role
edit-err-role-own = with the role USERDEFINED, fill in UserDefinedRole
edit-err-person = a person needs a family name or a given name (from IFC4 on, the identification is also enough)
edit-err-coordinates = the coordinates must be numbers, and the scale greater than zero
edit-err-latitude = the latitude goes from -90 to 90 degrees and the longitude from -180 to 180
edit-err-crs = the coordinate system needs a name, such as EPSG:31983
edit-err-new-georef = this file has no georeference: to create one, give the coordinate system, the easting and the northing
edit-err-other-georef = this file is placed on the map in a way that Clareza does not change
edit-err-rigid = the georeference of this file (IfcRigidOperation) only moves: it takes neither rotation nor scale
edit-err-no-context = the file has no geometric context
edit-err-no-site = the file has no IfcSite
edit-err-header = the { $record } of the header does not have all its fields
edit-err-integer = { $attr_name }: invalid whole number "{ $s }"
edit-err-want-integer = { $attr_name }: expected a whole number
edit-err-nan = { $attr_name }: invalid number (NaN/infinite)
edit-err-ambiguous = { $attr_name }: "{ $s }" is ambiguous: write { $thousands } (thousands) or { $decimal } (decimal)
edit-err-number = { $attr_name }: invalid number "{ $s }"
edit-err-want-number = { $attr_name }: expected a number
edit-err-boolean = { $attr_name }: invalid boolean "{ $s }"
edit-err-want-boolean = { $attr_name }: expected a boolean
edit-err-binary = { $attr_name }: binary attributes are not supported
edit-err-arg-count = #{ $id } ({ $class }) has { $found } argument(s), the schema asks for { $expected }; fix the file before editing
edit-err-material-name = the material name cannot be empty
edit-err-material-set = the element uses a set of layers, profiles or constituents: use "Replace" or edit the material inside the set
edit-err-not-material = #{ $material_id } is not an IfcMaterial
edit-err-material-unlinked = material #{ $material_id } is not associated with this element
edit-err-material-in-set = the material is part of a set of layers, profiles or constituents: remove the whole set ("Remove all") or change the material
edit-err-material-type = the material comes from the type of the element: remove it in the type or assign another material to the occurrence
edit-err-names = the names of the Property Set and of the property cannot be empty
edit-err-last-property = the set #{ $pset_id } would be left empty, but it is also used by #{ $other } ({ $class }); remove the whole set instead of the last property
edit-err-does-not-fit = "{ $text }" does not fit { $ty }
edit-err-not-value-type = { $ifc_type } is not a property value type in { $schema }
edit-err-value-does-not-fit = "{ $v }" does not fit { $name }
edit-err-value-ambiguous = "{ $t }" is ambiguous: write { $thousands } (thousands) or { $decimal } (decimal)
edit-err-value-number = "{ $t }" is not a valid number for { $ty } (use only the number, without a unit)
edit-err-value-integer = "{ $t }" is not a valid whole number for { $ty }
edit-err-value = "{ $t }" is not a valid value for { $ty } (use Yes/No or true/false)
reclass-err-used = used in #{ $id } { $by }.{ $attr }, which does not accept { $class }
reclass-err-target = { $class } cannot be used as the target class
reclass-err-predefined = "{ $p }" is not a PredefinedType of { $class }
reclass-err-source = { $class } cannot be reclassified
reclass-err-blocked = #{ $id } cannot become { $class }: { $why }
edit-err-system-name = the system name cannot be empty
edit-err-not-group = #{ $group_id } is not an IfcGroup/IfcSystem
edit-err-code = the classification code cannot be empty
edit-err-into-itself = an element cannot be moved into itself
edit-err-not-spatial = #{ $target_container_id } ({ $class }) is not an element of the spatial structure
edit-err-cannot-contain = #{ $target_container_id } ({ $class }) cannot contain elements: choose a site, building, storey or space
edit-err-dup-class = #{ $id } is not an element of the building
edit-err-dup-inside = one is a part of the other
edit-err-dup-part = it has parts, such as { $name }, and they cannot pass to another file
edit-err-dup-parts = both have parts, such as { $name }: remove the copies of the parts first
edit-err-dup-group = it is in { $name }, and this cannot pass to another file
edit-err-dup-hole = it has a hole with something in it or is in one, { $name }, and this cannot pass to another file
edit-err-dup-link = it is connected to { $name }, and this cannot pass to another file
edit-err-cycle = this move would create a loop in the spatial structure
value-set-point = reference value: { $value }
value-thickness = { $name } (thickness { $thickness }{ $unit })
edit-err-without = { $class } without { $attr }
edit-class-code-hint = e.g. 2C.10
edit-empty-null = (empty / $)
edit-empty-clears = (empty = clears it, $)
