# The raw data of the models, for scripts and extensions.

data-setup = Model setup
data-setup-about = How each open model was set up: schema (the IFC version), length_to_m (how many meters a unit of length of the file has), units (by type, such as units.PRESSUREUNIT, with symbol, to_si, the factor to the SI unit, and plus, what is added to a temperature), site (latitude, longitude and elevation), true_north (a direction [x, y, z]), map (position in the map coordinates) and grid (the axes, with name, start and end).
data-entities = IFC entities
data-entities-about = Any entity of the file, as it was written: id, class, guid, name and attributes, with the names of the IFC standard and in the units of the file. An attribute that points to another entity comes as {"{"} id, class {"}"}, and its id serves for the next question; a value that carries its own type comes as {"{"} type, value {"}"}. What is not filled in is left out.
data-geometry = Geometry
data-geometry-about = The shape of the elements, as seen on the screen, in meters. Each item has meshes, with color, points ([x, y, z]) and triangles (three positions in points, from 1), and lines, for those made only of lines. problems says what could not be drawn. Up to 250,000 triangles at a time.
data-axes = Axes and sections
data-axes-about = The line that each element follows and its section, to calculate beams, columns, pipes and ducts. Everything is in meters. axis is the line and length its length; axis_from says whether it is the axis in the file (ifc) or the way of the solid (body), which is only used for beams, columns, piles, bars and segments of pipes, ducts and cables. sections has each section, with class, name, sizes (the measures the file gives by name), area, shapes (outline and holes, in its plane), path (the way of its center, before the cuts) and start (where its plane is). from says whether it is from the body or only from the material. placement is where the element is and its directions. A shape made only of faces has no section.
data-connections = Connections
data-connections-about = What each element is connected to, as the file declares it. Each of the connections has the other element (id, guid, class, name), relation (the class of the IFC relationship), relation_id, side and other_side (the part each one plays in it), and, between pipes and equipment, port, other_port, at (the point, when the file places the port) and flow (SOURCE, SINK or SOURCEANDSINK). It includes ports, structure, openings and what fills them, coverings, space boundaries, parts and place. ports lists the ports of the element, with at, way, flow and free (not connected to any other).

data-arg-elements = GlobalIds or ids of the file (#123). Any entity can be cited, even one without geometry.
data-arg-class = In place of elements: all those of an IFC class, with its subtypes (IfcBeam, IfcFlowSegment, IfcElement…).
data-arg-model = Only of this model, when more than one is open.
data-arg-offset = How many to skip, to ask for a long list in parts.
data-arg-limit = How many to bring at most; next_offset says where the rest starts.
data-arg-used-by = Also brings, in used_by, the entities that point to each one, with the attribute they do it with.

data-elements-or-class = Say elements or class (only one).
data-no-class = There is no class “{ $class }” in IFC.
data-too-many = That is { $n } items, and up to { $max } fit at a time. Use limit and offset, or ask for fewer.
data-too-large = After { $n } items the answer is already too large. Use limit and offset, or ask for fewer.
data-too-many-triangles = That is { $n } triangles, and up to { $max } fit at a time. Ask for fewer elements.
