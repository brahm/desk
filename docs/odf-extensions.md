# The Desk extensions to OpenDocument

Desk saves OpenDocument (ODF 1.3) and keeps what standard ODF cannot hold
in its own namespace, `desk:` (`https://brahm.com.br/ns/desk/1.0`).
Decision D-009 asks for one documented extension for every implemented
feature that ODF has no place for. This page is the catalogue: the rules,
what exists today, and what the new target still needs.

## Rules

1. Standard first. A feature uses the ODF element or attribute when one
   exists, even an awkward one. An extension is the last resort.
2. Extended conforming documents. Remove every `desk:` element and
   attribute, and the document validates against the ODF 1.3 schema
   (ODF part 3, section 3.17). `ci/validate-odf.sh` checks it with
   `ci/strip-extensions.py`.
3. A reader that ignores the extensions still shows the document. The
   standard part carries the closest thing ODF can say. A picture with
   its mask also stores the cropped fallback. A pivot table also stores
   its computed cells. So LibreOffice opens the file with a sensible
   result.
4. Desk never drops what it does not understand. Foreign elements of
   other producers are kept on a round trip where the model allows it.
   Where it does not, the import warnings list them.
5. Each extension is written down here before it is merged. Its entry
   gives the feature (inventory id), the element it sits on, its values
   and its fallback. The reader and the writer cite this page in their
   comments.
6. The namespace is versioned. A change that an older Desk would misread
   gets a new name, not a new meaning for an old one.

## Extensions that exist today

Read from `crates/desk-odf/src` on 2026-11-16, at the start of phase B1:
43 names. Each one is defined below by where it sits, what its value is,
what the standard part of the document says in its place (the fallback a
reader without Desk sees), and the rows of the parity matrices that it
serves. `ci/check-extensions.py` fails when a name used in
`crates/desk-odf/src` has no section here, or a section names one that no
longer exists.

Common forms of value:

- A **length** is an ODF length (`12pt`, `0.5cm`, `3mm`, `1in`); Desk
  writes points.
- A **percent** is a decimal number followed by `%`, as `35%` or `12.5%`.
- A **boolean** is `true` or `false`.
- **Ten-thousandths** are whole numbers where 10000 is the full width or
  height of the frame or picture they are measured in (the
  `POLYGON_SCALE` and `CONTOUR_SCALE` of the code).
- **Seconds** are a decimal number of seconds with at most three decimals
  and no trailing zeros, as `2.5`.
- A value that Desk cannot parse is ignored as if it were absent, and the
  standard part is read instead. Numbers are clamped to the ranges given
  here, against hostile files.

### Pictures and fills (`style:graphic-properties`)

These sit on the `style:graphic-properties` of the graphic style of a
`draw:frame` or shape, written by `write_graphic_properties` in
`draw.rs` and read by `graphic_properties`.

#### `desk:fill-image-mode`

- **Feature:** a picture that fills an object, sized as Pages sizes it
  (OBJ-42).
- **Value:** `scale-to-fill` (the picture covers the object and is cut to
  it, keeping its proportions) or `scale-to-fit` (the picture fits inside
  the object, keeping its proportions).
- **Fallback:** `style:repeat="stretch"`: the picture is stretched to the
  object. The other modes of Desk (original size, tile, stretch) are
  standard `style:repeat` values and need no extension.

#### `desk:fill-tint`

- **Feature:** a color laid over a picture fill (OBJ-42).
- **Value:** an ODF color, `#rrggbb`.
- **Fallback:** none; other programs show the picture without the tint.

#### `desk:fill-tint-opacity`

- **Feature:** the opacity of `desk:fill-tint` (OBJ-42).
- **Value:** a percent from 0 to 100; 100 when absent.
- **Fallback:** none.

#### `desk:mask`

- **Feature:** the mask of a picture, which can be moved and resized
  inside the frame without cutting the picture (OBJ-04).
- **Value:** four lengths separated by spaces, `x y width height`: where
  the whole picture lies, from the top left corner of the frame. `x` and
  `y` are zero or negative.
- **Fallback:** `fo:clip`, the cut that shows the same part of the
  picture; other programs show the masked picture but cannot move it in
  the mask.

#### `desk:mask-shape`

- **Feature:** a mask with a shape other than a rectangle (OBJ-04).
- **Value:** one of
  - `ellipse`;
  - `rounded R`, a rectangle with rounded corners of radius `R` points
    (0 to 10000);
  - `points X Y X Y …`, a polygon of at least three points, in
    ten-thousandths of the frame (each clamped to -10000..20000);
  - `outline PATH`, a path in ten-thousandths of the frame, in the
    commands `M`, `L`, `C` and `Z` of `draw:enhanced-path`;
  - a value of [`desk:shape`](#deskshape) (`star`, `polygon`, `arrow`,
    `double-arrow`, `balloon`).
  Absent means a rectangle.
- **Fallback:** the rectangle of `fo:clip`.

#### `desk:image-adjust`

- **Feature:** Adjust Image (OBJ-07).
- **Value:** six whole numbers from -100 to 100 separated by spaces:
  brightness, contrast, saturation, exposure, temperature and tint. Zero is
  no change. Any other count of numbers is ignored.
- **Fallback:** `draw:luminance` and `draw:contrast` carry the brightness
  and the contrast; the other four are lost to other programs.

#### `desk:image-sharpness`

- **Feature:** the sharpness of Adjust Image (OBJ-07, W110).
- **Value:** a whole number from -100 to 100: sharper above zero, softer
  below. Absent is zero.
- **Fallback:** none; other programs show the picture as it is.

#### `desk:image-levels`

- Feature: the levels of Adjust Image (OBJ-07, W110).
- Value: two whole numbers separated by a space: the value, from 0 to
  254, that becomes black, and the one above it, up to 255, that becomes
  white. Absent is `0 255`, no change. The middle of the levels is
  `draw:gamma` of ODF.
- Fallback: none; other programs show the picture as it is.

#### `desk:image-tone`

- Feature: Highlights, Shadows and De-noise of Adjust Image (OBJ-07).
- Value: three whole numbers from 0 to 100 separated by spaces, in that
  order. Zero is no change. Any other count of numbers is ignored.
- Fallback: none; other programs show the picture as it is.

#### `desk:image-enhance`

- Feature: Enhance of Adjust Image (OBJ-07), which is on or off.
- Value: the exposure and the saturation that it adds, as two whole numbers
  from -100 to 100 separated by a space. Without the attribute it is off.
- Fallback: none; other programs show the picture as it is.

#### `desk:instant-alpha`

- **Feature:** Instant Alpha, the colors removed by clicking a picture
  (OBJ-06).
- **Value:** the clicks in order, separated by commas, each as
  `x y tolerance`: `x` and `y` in ten-thousandths of the width and height
  of the picture, `tolerance` from 0 to 100. Desk reads at most 256.
- **Fallback:** none; other programs show the whole picture.

#### `desk:alpha-kept`

- **Feature:** the part of a picture that Instant Alpha keeps, as Pages
  '09 saves it in its own files, so that a document opened from Pages
  keeps it without the clicks (OBJ-06).
- **Value:** polygons separated by semicolons, each a list of `x y` pairs
  in ten-thousandths of the picture; a point is kept when it is inside by
  the even-odd rule.
- **Fallback:** none.

#### `desk:picture-frame`

- **Feature:** a picture frame of the library of Desk around an object
  (OBJ-36).
- Value: the name of the frame: `photo`, `gallery`, `classic`,
  `metal`, `tape`, `thin`, `double`, `oak`, `walnut`, `linen`, `stamp`,
  `corners`, `film` or `rounded` (`FrameStyle::name` in `desk-model`). An
  unknown name is ignored.
- **Fallback:** the stroke of the object, as `svg:stroke-color` and
  `svg:stroke-width`, when it has one; otherwise none.

#### `desk:picture-frame-scale`

- **Feature:** the thickness of the picture frame (OBJ-36).
- **Value:** a percent of the frame's own thickness; 100 when absent.
- **Fallback:** none.

#### `desk:reflection`

- **Feature:** the reflection below an object (OBJ-38).
- **Value:** a percent from 0 to 100, how opaque the reflection is where
  it starts; it fades to nothing at its end.
- **Fallback:** none; other programs show no reflection.

#### `desk:wrap-threshold`

- **Feature:** tight wrap around the visible part of a picture, by the
  alpha threshold of Pages (OBJ-17).
- **Value:** a percent from 0 to 100: how opaque a pixel must be for the
  text to go around it.
- **Fallback:** `draw:contour-polygon` on the frame, the outline Desk
  computed with that threshold, and `style:wrap-contour="true"`; a
  `draw:contour-path` with one subpath for each part when the opaque
  parts of the picture are apart (B-047).

### Lines and shadows (`style:graphic-properties`)

#### `desk:stroke-style`

Feature: which of the patterns of Desk a dashed line has (OBJ-35), or one
of the artistic lines that Desk draws as a pen or a brush would (B-044).

Value: `dotted` (Square Dots), `dashed` (Dashes), `long-dashed` (Long
Dashes) or `round-dots` (Round Dots); or `chalk`, `thick-brush`,
`chisel-pen`, `dry-brush` or `uneven-ink`. Absent, or a name Desk does not
know, means the pattern nearest to `draw:stroke-dash`, or solid with
`draw:stroke="solid"`.

Fallback: `draw:stroke="dash"` with a `draw:stroke-dash` of the same dashes
and gaps, in widths of the line; `draw:stroke="solid"` for an artistic line,
which other programs draw solid.

#### `desk:shadow-blur`

- **Feature:** the blur of the shadow of an object (OBJ-37).
- **Value:** a length, the radius of the blur.
- **Fallback:** `draw:shadow`, `draw:shadow-offset-x`,
  `draw:shadow-offset-y`, `draw:shadow-color` and `draw:shadow-opacity`
  give a sharp shadow. Desk also reads `loext:shadow-blur`, which
  LibreOffice writes for the same thing.

#### `desk:shadow-kind`, `desk:shadow-perspective`, `desk:shadow-curvature`

- Feature: the contact and curved shadows of Pages 15.4 (OBJ-37,
  B-098).
- Value: `desk:shadow-kind` is `drop`, `contact`, a shadow on the
  ground at the foot of the object, or `curved`, the shadow of an object
  whose foot curls; absent, the kind of the parent style, or a drop
  shadow.
  `desk:shadow-perspective` is how far above the ground a contact shadow
  is seen from, an angle in degrees (`10deg`); `desk:shadow-curvature`
  is how far the foot of a curved shadow bends, a percentage of half the
  height of the object from `-100%` to `100%`, its middle rising below
  zero. A curved shadow falls as far as it is blurred, besides its offset.
- Fallback: the drop shadow of the other attributes of the shadow.

### Object styles (`style:graphic-properties` of a named style)

#### `desk:object-style`

- Feature: object styles, the presets of shapes, lines, text boxes,
  pictures and movies (MOD-04).
- On: the `style:graphic-properties` of a named graphic style in
  `office:styles`.
- Value: the kind of object it is a style of: `shape`, `line`,
  `text-box`, `image` or `movie`.
- Fallback: the style is an ordinary graphic style, which objects
  still use by `draw:style-name`.

#### `desk:default-object-style`

- **Feature:** the object style that new objects of a kind take (MOD-04).
- **On:** the same element as `desk:object-style`.
- **Value:** a boolean; `false` when absent.
- **Fallback:** none; other programs use their own defaults.

#### `desk:text-box-paragraph-style`

- Feature: how an object style sets the text of a shape or a text box
  (B-300), and so how the text of new text boxes is set, as Set as Default
  Text Box Appearance of Pages 15.4 does (PXV-10). The rest of it is
  standard ODF on the same style: `fo:padding` and
  `draw:textarea-vertical-align` in its graphic properties, and the
  formatting of the text in its `style:paragraph-properties` and
  `style:text-properties`. A style that says nothing of the text has none
  of them. The default text box style has `style:wrap` and
  `style:run-through` too, once the document has set them.
- On: the same element as `desk:object-style`, of a style of shapes or
  text boxes.
- Value: the name of the paragraph style of the text.
- Fallback: other programs give new text boxes their own text.

### Master pages (`style:graphic-properties`)

#### `desk:master-pages`

- **Feature:** an object of a section master that shows on the first page
  only, or on left pages only (EST-19, EST-21).
- **Value:** `first` or `left`. Absent means every page of the section.
- **Fallback:** the object is on the master page, so other programs show
  it on every page that uses it.

### Gradients (`draw:gradient`)

#### `desk:gradient-stop`

- **Feature:** advanced gradients with more than two colors (OBJ-41).
- **On:** an element, zero or more children of `draw:gradient` in
  `office:styles`, in order of `svg:offset`.
- **Value:** the element carries `svg:offset` (0 to 1, where the color
  is along the gradient) and the three attributes below.
- **Fallback:** `draw:start-color` and `draw:end-color` of the gradient
  are its first and last colors, so other programs draw a two-color
  gradient.

#### `desk:color`

- **On:** `desk:gradient-stop`.
- **Value:** an ODF color, `#rrggbb`.

#### `desk:opacity`

- **On:** `desk:gradient-stop`.
- **Value:** a percent from 0 to 100; 100 when absent.

#### `desk:blend`

- **On:** `desk:gradient-stop`.
- **Value:** a number from 0 to 1: where between this color and the next
  the two are blended half and half; 0.5 when absent.

#### `desk:start-opacity` and `desk:end-opacity`

- Feature: how opaque each color of a gradient of two colors is (OBJ-41).
- On: `draw:gradient`.
- Value: a percent from 0 to 100; 100 when absent. An advanced gradient has
  `desk:opacity` in its stops instead.
- Fallback: other programs draw both colors opaque.

### Drawing objects (`draw:` elements)

#### `desk:origin`

- **Feature:** what the copies of one object share, which Magic Move of
  Desk Slides matches from slide to slide (IOP-33).
- **On:** any drawing object (`draw:frame`, `draw:custom-shape`,
  `draw:connector` and the others written by `write_draw_object`).
- **Value:** sixteen hexadecimal digits, an identifier that a copy keeps.
- **Fallback:** none; other programs match by their own rules.

#### `desk:pin`

- Feature: the place in a paragraph where an object that moves with the text
  is pinned. Text added before it takes the object down (OBJ-01, D-200).
  ODF measures such an object from the top of the paragraph, or from the
  line of a character. LibreOffice reads the sign of that second place the
  other way round, so Desk does not write it.
- On: a drawing object with `text:anchor-type="paragraph"` in the body of a
  text document, as `write_draw_object` writes it.
- Value: how many characters of the paragraph are before the pin, and how far
  the line of the pin is from the top of the paragraph, as a length. The line
  of a pin is the last one that starts before it.
- Fallback: `svg:y` holds the place from the top of the paragraph, measured
  when the file is saved, so other programs show the object where it is. When
  the paragraph goes on to the page of the object, the place is from the first
  line there, and a program that measures from the top of the paragraph shows
  the object higher. An object with no `desk:pin` keeps its place from the top
  of its paragraph.

#### `desk:moved-from`

- Feature: where a floating object was before a tracked change
  moved or resized it, which rejecting the change puts it back to, as
  Pages '09 tracked it (W148, REV-01, D-003). ODF tracks changes of
  text only.
- On: a drawing object fixed on a page or anchored to a paragraph
  of the body, as `write_draw_object` writes it.
- Value: words apart: the `text:id` of the `text:changed-region` of
  the change, a `text:format-change` that no text marks, one for all
  the objects the change moved; `page` and the page from 1, or
  `paragraph` and the index of the paragraph in the body from 0, with
  the paragraphs that deletions took counted where they were; and the
  `x`, `y`, width and height of the frame there, as lengths, as Desk
  keeps the frame (from the left edge of the paper for an object of a
  paragraph). After them comes the `desk:pin` that the object had there, if
  it had one.
- Fallback: the object where it is, as if the change were
  accepted; other programs read the region as a change that holds no
  text, and leave it out.

#### `desk:shape`

- **Feature:** the shapes of Desk with settings that the user changes
  with handles: stars, regular polygons, arrows, balloons and drawn paths
  (OBJ-08, OBJ-09, OBJ-11).
- **On:** `draw:enhanced-geometry` of a `draw:custom-shape` whose
  `draw:type` is `non-primitive`.
- **Value:** a kind followed by numbers, separated by spaces:
  - `star POINTS INNER`: 3 to the maximum number of sides; `INNER` the
    inner radius in ten-thousandths of the outer one;
  - `polygon SIDES`;
  - `arrow HEAD TAIL` and `double-arrow HEAD TAIL`: the length of the
    head and the thickness of the tail, in ten-thousandths;
  - `balloon RADIUS LEFT TOP RIGHT BOTTOM X Y BASE`: the corner radius in
    points, the edges of the body and the point of the tail in
    ten-thousandths of the frame, and how wide the tail is where it leaves
    the body, in ten-thousandths of the width of the body. Desk wrote
    `balloon RADIUS BOTTOM X` before, with the tail below and a sixth of
    the width wide, and still reads it;
  - `path closed` or `path open`: a shape drawn with the pen, whose
    points are those of the enhanced path;
  - `path compound`: a shape of several parts, as combining shapes
    (W113) and Divide Path (W114) leave it, each part a subpath of the
    enhanced path that starts with `M`, and ends with `Z` when it is
    closed; a closed part inside another goes the other way around, as a
    hole. Desk reads at most 4096 parts.
- **Fallback:** `draw:enhanced-path` draws the same outline, so other
  programs show the shape, without its handles.

#### `desk:bend`

- Feature: a connection line whose middle handle was moved (OBJ-31).
- On: `draw:connector`.
- Value: a length. Of a curve (`draw:type="curve"`), how far the middle
  of the line is pulled aside, to the left of the way from the start to the
  end; negative to the right. Of a line with corners
  (`draw:type="standard"`), how far the piece in the middle is from halfway
  between the ends, to the right or down the page; negative to the left or
  up. Of a line with corners in four pieces, which `svg:d` says, how far the
  handle is from the corner in the middle, along the line; negative before
  it.
- Fallback: `svg:d` draws the line, so other programs show it as it is,
  without the handle.

#### `desk:slide`

- Feature: a connection line whose middle handle was moved (OBJ-31).
- On: `draw:connector`.
- Value: a length. Of a curve, how far its middle is from halfway on the way
  from the start to the end; negative toward the start. Of a line with
  corners in three pieces, how far the handle is from the middle of its
  piece, to the right or down the page; negative to the left or up.
- Fallback: that of `desk:bend`.

#### `desk:start-offset`, `desk:end-offset`

- Feature: how far a connection line keeps from the objects it joins
  (OBJ-31).
- On: `draw:connector`.
- Value: a length, zero or more, from the outline of the object to the
  end of the line. Absent, the line touches the object.
- Fallback: `svg:x1` to `svg:y2` and `svg:d` are those of the line as it
  is drawn.

#### `desk:chart`

- Feature: everything Desk keeps of a chart: its type, data, series,
  axes with their reference lines (W144), minor steps and the angle of
  their labels (B-087), the look of its gridlines, tick marks (also the minor ones), error bars and
  other lines, its background, its border and its shadows, the format of its numbers and the sums of
  its stacks (B-123), the shape of 3D bars (B-086), labels and styles
  (the GRF rows), the controls and the data set shown of an interactive
  chart (W141), and the text of its title, legend, axes and value labels when
  each is formatted apart (B-013), with its lines, background and shadow (T121). In an
  older file, `axes` is not there: the names of the axes, the second value axis and the
  reference lines are in the text of the labels.
- On: the `draw:object` of a frame that holds a chart.
- Value: the chart of `desk-model` (`desk_model::Chart`) as JSON,
  written with `serde_json`. Desk reads it back first; when it is absent
  or cannot be read, Desk reads the `chart:` object of the package.
- Fallback: the chart object of the package (`Object N/content.xml`,
  ODF chart) has the same data and the look that ODF has a place for (B-352). Other
  programs draw it. A type without an equivalent goes as the nearest one, and an
  interactive chart as a static one with all its data sets.
- Not in the fallback: shadows, reference lines, sums of stacks, the lights and the gaps of
  a scene in 3D, rounded corners and leader lines. A bubble shows its size by its area
  there, and a mark with a picture has one color.
- Fallback of the cells: the table of the object has columns for the sizes of the bubbles.
  It also has them for the amounts that each point has of its own for its error bars, up and
  down (B-354).
- Pictures: those that fill the background and the series are the standard
  `draw:fill-image` elements `Chart_Object_N_0`, `Chart_Object_N_1` and so on, by
  the folder of the object and in the order of the JSON, which has no data of
  theirs (B-123). Their files are in `Object N/Pictures`, as LibreOffice finds the
  pictures of a chart in its folder alone. In an older file they are in `Pictures`.
- Numbers: the format of a number is `format`. Beside it are the decimals, the
  separator of thousands and the parentheses of before it, for an older Desk (B-123).
- Cells: in a spreadsheet, `cells` names the cells that a chart shows, as formulas name
  them: those of the categories, and the name and the values of each series (T117). The data
  beside it are what the cells had when the file was saved, for an older Desk.
- Fallback of the cells of a sheet: the chart object names them by the grid of the sheet, so
  that other programs change the chart with the cells (B-357). Its table keeps the values,
  and an `svg:desc` says where those of each range start, as LibreOffice does. The object
  has the values alone when a table is in no grid or a cell is gone. So it does when a point
  has error amounts of its own, which LibreOffice loses beside the cells of a sheet.
- Without the attribute: a chart whose object names cells of a sheet shows them, by the table
  of Desk that has them (B-357). When no table has the cells of a series, the chart keeps the
  values of its object. A pie of more than 1,000 slices keeps them too.
- Symbols: a series has the symbol of its line or its points, and `area_symbol` for that of
  an area, which is None in an older file. A size of 0 is the automatic one (T126, D-254).
- One series: `symbol_fill` is the fill of its symbol, that of the series when it is
  absent. `no_line` hides the line that joins its points. An outline of width 0 is none.
  No Fill is a transparent color. The
  `point_color` of an older file is not read, as no row ever set it (T126, D-256).
- Slices: each has the name and the format of its own label. `pie.series_names` and
  `pie.percentages` say it for all of them, in a new chart and in an older file, until the
  label of one changes (T128, D-255).
- Versioning: a field added to the model is read as its default from
  an older file. A field removed or changed in meaning gets a new
  attribute name (rule 6).

#### `desk:thread`

- **Feature:** a thread of text boxes of Pages with one box in it, which
  shows its number on the box and that other boxes can be added to
  (PXV-13, W091). Threads of several boxes are the standard links of
  `draw:chain-next-name`; Desk also writes the attribute on the first box
  of those, so that taking the others out keeps it in a thread.
- **On:** `draw:text-box`.
- **Value:** a boolean. Absent means the box is in a thread only when it
  is linked with others.
- **Fallback:** none needed; the box shows the same text, without the
  number of its thread.

#### `desk:media-start`, `desk:media-stop`, `desk:poster-time`

- **Feature:** the trim and the poster frame of a movie or a sound
  (OBJ-19).
- **On:** `draw:plugin`.
- **Value:** seconds. `desk:media-start` is where it starts (0 when
  absent), `desk:media-stop` where it stops (the end when absent),
  `desk:poster-time` where the poster frame was taken (0 when absent).
- **Fallback:** the whole file plays from its start; the poster frame
  is the `draw:image` beside the plugin.

#### `desk:repeat`

- **Feature:** how a movie or a sound repeats (OBJ-19).
- **On:** `draw:plugin`.
- **Value:** `loop` or `back-and-forth`. Absent means it plays once.
- **Fallback:** `draw:param` `Loop` is `true` for both, which other
  programs play as a loop.

#### `desk:duration`

- **Feature:** the length of a movie or a sound, kept so that Desk can
  lay out the trim controls before it decodes the file (OBJ-18).
- **On:** `draw:plugin`.
- **Value:** seconds.
- **Fallback:** none needed; other programs read the length from the
  file.

#### `desk:file-name`

- Feature: the name of the file that a picture, a movie, a sound or a 3D
  object came from, which the File row of the Inspector shows (B-124).
- On: `draw:plugin`, `desk:gallery-image` and the first `draw:image` of a
  frame.
- Value: the name, with no folder. Desk reads what follows the last `/`, at
  most 255 characters, and no control character.
- Fallback: none; the package gives the file a name of its own.

#### `desk:latex`

- **Feature:** the LaTeX that an equation was written in, which Edit
  Equation of Pages 15.4 shows again (W104, PXV-22).
- **On:** the `draw:object` of an equation, whose object of
  `application/vnd.oasis.opendocument.formula` holds its MathML, as
  LibreOffice Math writes it.
- **Value:** the LaTeX, as written.
- **Fallback:** the MathML, which other programs show and edit; an
  equation without the attribute is edited as MathML.

#### `desk:captions`

- Feature: the title and the caption of an object, which the Style tab of
  Pages 15.4 turns on, above or below it (W122, PXV-24).
- On, in a text: a `draw:frame` with a `draw:text-box` that Desk writes
  around the object, as LibreOffice writes a caption. It holds the
  paragraphs of the title, a paragraph that holds the object as a
  character (`as-char`), then those of the caption. The frame takes the
  anchor, the place, the margin and the wrap of the object, and starts
  higher by about the height of the title. Its height is the least one
  (`fo:min-height`). The object keeps its size, its style, its own `svg:x`
  and `svg:y`, which Desk reads back, and its `draw:transform` when it is
  rotated. Its style puts it on the line, where LibreOffice shows it.
- On, in a slide, a sheet and a group: a `draw:g` with the object, as it is
  with no title, and a `draw:frame` with a `draw:text-box` for the title and
  one for the caption. LibreOffice shows no object in a text there.
- Value: the parts of the text of the frame, or the objects of the group, in
  order, separated by spaces: `title=N`, `object` and `caption=N`, where N is
  the number of paragraphs. `object title=1` is a title below the object. A
  last `title-below` keeps the position of a title turned off. A value that
  does not match what is there, a paragraph of the object with other than one
  object, or a title or a caption with an object or a note, makes the frame an
  ordinary text box and the group an ordinary group.
- One turned off keeps its text, after the others, as `title-off=N` or
  `caption-off=N`: its paragraphs have a style whose text is hidden
  (`text:display="none"`), and its frame in a group has
  `drawooo:display="none"`, the attribute of LibreOffice for an object that
  does not show, as ODF has none. The objects of master pages and page templates are
  written as those of a text.
- Fallback: the title, the object and the caption, as a caption made in
  LibreOffice shows. Until 25 December 2026 Desk wrote the frame in every
  document, and reads it still.

#### `desk:gallery`

- **Feature:** the image gallery of Pages 15.4: several pictures in one
  frame, shown one at a time and stepped through with arrows, each with
  its description and, when asked, its own caption (W111, PXV-23).
- **On:** an element, a child of `draw:frame`, after its `draw:image`.
- **Value:** the element carries `desk:shown` and `desk:each-caption`,
  and holds one `desk:gallery-image` for each picture, in order. Desk
  reads at most 1000 pictures.
- **Fallback:** the `draw:image` of the frame is the picture shown, as a
  PNG when it is an SVG or a HEIC one, so other programs show the
  gallery as that picture, with its caption.

#### `desk:gallery-image`

- **On:** an element, a child of `desk:gallery`.
- **Value:** the element carries `xlink:href`, the path of the picture in
  the package, and `desk:description`; when the gallery gives each
  picture its own caption, it holds the `text:p` of that caption. The
  caption of the picture shown is that of the object (`desk:captions`).
  A picture that Desk cannot read is left out.

#### `desk:image-scale`

- Feature: the size of a picture in the frame of its gallery, as the slider
  under the gallery sets it (PXV-23, B-124).
- On: `desk:gallery-image`.
- Value: a percent, where the picture covers the frame at 100, to 300 at the
  most. Under the one that shows the whole picture, Desk shows it whole.
  Absent is 100 (D-171).
- Fallback: none; other programs show the whole picture.

#### `desk:image-x`, `desk:image-y`

- Feature: the place of the picture in the frame of its gallery.
- On: `desk:gallery-image`.
- Value: how far the middle of the picture is to the right of the middle of
  the frame, and below it, in percent of the width and of the height of the
  frame. A picture stays inside the frame where it is smaller than it, and
  covers it where it is larger. Absent is 0.
- Fallback: none.

#### `desk:shown`

- **On:** `desk:gallery`.
- **Value:** the index of the picture shown, from 0; the last picture
  when it is past the end.

#### `desk:each-caption`

- **On:** `desk:gallery`.
- **Value:** a boolean: whether each picture has a caption of its own,
  rather than one for all. Absent is `false`.

#### `desk:description`

- **On:** `desk:gallery-image`.
- **Value:** the description of the picture, for those who cannot see
  it (Image Description). Absent is none.

#### `desk:drawing`

- **Feature:** a drawing of Pages 15.4: lines drawn freehand with a pen,
  a pencil or a crayon, and the areas they close filled, as one object
  that is drawn on again and animated (W117, PXV-26).
- **On:** a `draw:g` that Desk writes for the drawing, which holds a
  `draw:custom-shape` for each line or fill, in the order they were
  drawn: an open path through the points of a line, with the colour and
  the width of its line, and a closed path around a fill, filled with
  its colour. The group takes the anchor, the wrap and the style of the
  drawing; the paths are turned as the drawing is, which Desk reads back
  when all of them are turned alike, and a flip is in their points.
- **Value:** the tool of each path, in order, separated by spaces:
  `pen`, `pencil`, `crayon` or `fill`. A value with a tool Desk does not
  know, or with more or fewer tools than the group has paths, or a path
  that is not one Desk writes, makes the group an ordinary group. Desk
  reads at most 5000 paths of 20000 points each.
- **Fallback:** the group of paths, which other programs show as the
  lines of the drawing, each in its colour and width, drawn solid.

#### `desk:animation-duration`

- **On:** the `draw:g` of a drawing (`desk:drawing`).
- **Value:** seconds, from 0.1 to 60: how long the animation of the
  drawing takes, its lines drawn again in their order. Absent is a
  drawing that is not animated.
- **Fallback:** none needed; other programs show the drawing whole.

#### `desk:animation-repeat`

- **On:** the `draw:g` of a drawing.
- **Value:** a boolean: whether the animation starts again when it ends
  (Loop). Absent is `false`.

#### `desk:turn`

- Feature: a group that is turned or flipped as one object (OBJ-30,
  OBJ-34). ODF turns each shape, and a `draw:g` has no transform.
- On: the `draw:g` of a group. Its objects are written where they show,
  each with its own `draw:transform` and `style:mirror`.
- Value: how far the group is turned counterclockwise, in degrees, then
  `horizontal`, `vertical` or both when it is flipped, separated by
  spaces. Absent is a group that is not turned.
- Fallback: none needed; other programs show the objects in the same
  places, in a group that is not turned.

3D objects (W116, PXV-25) need no extension. Desk keeps one as a movie
is kept: a `draw:frame` with a `draw:plugin` whose `xlink:href` is the
file in the package (`Models/`) and whose `draw:mime-type` is that of
the format, `model/vnd.usdz+zip` for USDZ and `model/gltf-binary`
for glTF, which is kept as one GLB with its buffers and pictures; the `draw:param`s `Yaw`,
`Pitch` and `Roll` say how far it is turned, in degrees, the roll about
the axis toward the viewer after the other two (absent is 0), and the `svg:desc` of the
frame is its description. A `draw:image` after the plugin is a PNG of
the model as it is turned, which other programs show and print. The
animation of a model is in its file; playing it changes nothing in the
document.

### Tables (`table:table`)

#### `desk:table`

- Feature: everything Desk keeps of a table: cells with their values,
  formulas and formats, merged cells, styles, headers and footers, and
  options that ODF tables cannot hold (the TAB rows).
- On: `table:table`.
- Value: the table of `desk-model` (`desk_model::Table`) as JSON,
  written with `serde_json`. Desk reads it back first; when it is absent
  or cannot be read, Desk reads the standard table. A text with looks of
  its own in a cell (B-317) has only its letters there: Desk reads the
  looks from the paragraphs of the `table:table-cell`, where a paragraph
  or a span that names no style looks as its cell.
- Fallback: the standard table, with its columns, rows, cells, values
  and formulas in OpenFormula, which other programs show and compute.
  The format of each cell is a data style of the standard, which writes
  the value there as in Desk; D-223 lists what has none.
  The title of a table (PXV-15), shown, centered and outlined, is among
  the options it keeps; other programs show the table without it. The
  lock of a table (PXV-16) is the standard `style:protect` of its frame.
  A cell that a tracked change changed (W148, REV-05, D-003) keeps, under
  `tracked`, what it held, its format and its style before the change,
  with `change`, the number in the `desk:change-name` `c<number>` of
  the `text:changed-region` of the change, a `text:format-change` that
  no text marks, one for each cell, and `others`, true when authors other
  than that of the change changed it after; other programs show the
  cell as it is now, as if the change were accepted, and leave the
  region out. The pictures, shapes and equations in a cell (W106) are
  not in the JSON: each is a `draw:frame` anchored `as-char`, in a
  `text:p` of its own after the text of the `table:table-cell`, as ODF
  1.3 holds them, and Desk reads them from there into the cell.
  A cell with a control (T088, T089, D-225) has the format of its
  control in the JSON: `Checkbox`, `Rating`, `Slider` and `Stepper` with
  their range, or `PopUp` with its items. For other programs it has its
  value, `true` or `false`, a number or the item chosen, and a
  `table:content-validation` of the standard: the items of a pop-up menu
  as a list, which LibreOffice shows as a menu, and the range of the
  other numbers. A cell of another program with such a list opens as a
  pop-up menu.
  The rules of conditional highlighting (T090, D-226) are under `rules` of
  each cell: `kind`, the values it looks at, `condition` and `style`. In a
  spreadsheet other programs have them as the `style:map`s of the style of
  the cell, with a common style named Highlight and a number for each look.
  The condition is `cell-content()` or `cell-content-is-between()` with a
  number, or else `is-true-formula()` with the test as a formula. LibreOffice
  takes the whole look from the first that holds, and dates, lengths of time
  and true or false for numbers. Desk reads the same conditions back from a
  file with no JSON, and leaves out those that are none of its tests.
  A cell of another table (B-348, D-286) is an operand `Of` with the name of the
  sheet, or none, the name of the table and the cell. In the condition it is a
  cell of its sheet, as `[$Sheet2.B5]`. A Desk from before it reads the table
  from the cells of ODF.
  The lines of the look of a table (T065, D-227) are under `lines` of its
  `style`: seven of them, each with its `border` and whether it is `shown`.
  The rows keep the lines `above`, `left` and `below` of their cells: `true`
  for that of the look, `null` for none, or a border of their own, and an empty
  list when all are of the look. `lines_in_look` says that a file has them so.
  In a file without it each cell has its lines, and Desk finds those of the
  look. Other programs have the borders of each cell in its standard style.
  The fill of a cell (TAB-22, D-228) is `fill`, in the `style` of the cell: a
  `Color`, a `Gradient`, an `Advanced` gradient or an `Image` with its `mode` and
  its `tint`. The picture is not in the JSON: it is the `style:background-image`
  of the standard style of the cell, where Desk reads it again. That of a cell
  before a tracked change is a `draw:fill-image` with the name of the change. For other programs a
  gradient is its first color, the background color of that style.
- Versioning: as for `desk:chart`.

#### `desk:paragraph-style-name`, `desk:text-style-name`

- Feature: the look of a whole cell (B-317, D-210), which is a paragraph
  style of the document, or none, with what is set over it for the
  paragraphs and the letters of the cell.
- On: `table:table-cell`. They are absent when the cell sets nothing.
- Value: the names of a style of the family `paragraph` and of one of the
  family `text`, automatic or common. The cell looks as a paragraph with
  one span that names them.
- Fallback: the standard style of the cell has the letters and the
  alignment. When more than letters are set, each `text:p` of the cell
  names the whole look too, and Desk takes it away again on reading.

### The table styles (`table:table-template`)

#### `desk:default-table-style`

- Feature: the table style that new tables take, as Set as Default Style for
  New Tables of Numbers '09 chooses it (NEST-05).
- On: the `table:table-template` of the style, in `office:styles`.
- Value: `true`; absent on the others. With none, new tables take the first
  style.
- Fallback: none; other programs use their own defaults.

### The tables of a sheet (`table:named-range`)

#### `desk:template-name`

- Feature: the table style that a table of a sheet follows (NEST-01).
- On: the `table:named-range` of the table (below).
- Value: the `table:name` of a `table:table-template` of the document. A
  table on a page or a slide says it with the standard
  `table:template-name` of its `table:table`, which a part of the grid of a
  sheet has not.
- Fallback: the cells keep the whole look of the table.

#### `desk:table`, `desk:x`, `desk:y` and `desk:z-index`

<!-- prose: ok: the labels Feature, On, Value, Fallback and Versioning are the form of every entry of this page -->
- **Feature:** several free tables on a sheet of Desk Tables, each with
  its name, its place on the sheet and all that `desk:table` keeps of it
  (SF-13).
<!-- prose: ok: the labels Feature, On, Value, Fallback and Versioning are the form of every entry of this page -->
- **On:** a `table:named-range` of the `table:named-expressions` of the
  `office:spreadsheet`, one for each table, with the name of the table.
<!-- prose: ok: the labels Feature, On, Value, Fallback and Versioning are the form of every entry of this page -->
- **Value:** `desk:table`, the table as on a `table:table` (above).
  `desk:x` and `desk:y`, lengths: where the top left corner of the table
  is on the sheet. `desk:z-index`, a whole number from 0: the place of
  the table among the objects of the document, from back to front, as
  `draw:z-index` gives that of the shapes of the sheet.
  A named range has no place for what any object may have: the lock, the
  title and the caption, the link, what the copies share, and the
  `xml:id` that a connector names. When a table has any of these, a
  `draw:rect` without fill or line stands for it among the
  `table:shapes`, of its size and with a `draw:z-index` equal to the
  `desk:z-index`, in the frame of `desk:captions` when it has a title or
  a caption. Desk reads the two as one table. The cells hold their
  objects as those of a `table:table` do.
<!-- prose: ok: the labels Feature, On, Value, Fallback and Versioning are the form of every entry of this page -->
- **Fallback:** the cells of the tables in the grid of their sheet, one
  table below the other with an empty row between two of them, and the
  named range of each over its cells. Other programs show and compute
  those cells, and the title and the caption of a table as text where the
  table is on the sheet of Desk. A file with no `desk:table` on its named ranges is read as
  one of another program: the cells each sheet uses become one table at
  the top left of the sheet.
<!-- prose: ok: the labels Feature, On, Value, Fallback and Versioning are the form of every entry of this page -->
- **Versioning:** as for `desk:chart`.

### Text: paragraphs and characters (`style:text-properties`)

#### `desk:tracking`

- **Feature:** the spacing of letters as Pages measures it (FMT-10).
- **Value:** a whole number, the spacing in thousandths of the font size;
  negative is tighter.
- **Fallback:** `fo:letter-spacing`, the same spacing as a length for the
  font size of the style. When `desk:tracking` is absent, Desk derives it
  from `fo:letter-spacing`.

#### `desk:shadow-opacity`

- **Feature:** the opacity of the shadow of text (FMT-03).
- **Value:** a percent from 0 to 100; 100 when absent.
- **Fallback:** `fo:text-shadow`, an opaque shadow.

#### `desk:hyphenate`

- **Feature:** a paragraph that allows hyphens, kept when the document
  does not hyphenate (TXT-09).
- **Value:** a boolean.
- **Fallback:** `fo:hyphenate`, which then says `false`, so that other
  programs do not hyphenate a document that Desk shows without hyphens.
  When the document hyphenates, Desk writes `fo:hyphenate` alone.

#### `desk:title-case`

- **Feature:** Title Case, which leaves the short words that join others
  in lower case, beside Start Case, which capitalizes every word (FMT-07,
  W054, PXV-05).
- **Value:** a boolean, written beside `fo:text-transform="capitalize"`:
  `true` for Title Case, `false` for Start Case.
- **Fallback:** `fo:text-transform="capitalize"`, which capitalizes every
  word. Without `desk:title-case`, Desk reads `capitalize` as Start Case,
  as other programs mean it; a document that an older Desk saved with
  Title Case reads as Start Case.

#### `desk:text-fill`

- **Feature:** a gradient or a picture that fills the letters in place of
  their color: the Gradient Fill and Image Fill of the text color of
  Pages (PXV-04, W052).
- **Value:** `gradient`, `bitmap` or `none`; `none` takes away a fill
  that the style of the text has.
- **Fallback:** `fo:color`, which Desk keeps beside it, so that other
  programs show the letters in that color.

#### `desk:text-fill-gradient-name`

- **Feature:** the gradient that fills the letters (PXV-04).
- **Value:** the name of a `draw:gradient` of `office:styles`, the
  gradients that objects fill with, with the `desk:gradient-stop` of an
  advanced gradient.
- **Fallback:** as `desk:text-fill`.

#### `desk:text-fill-image-name`

- **Feature:** the picture that fills the letters (PXV-04).
- **Value:** the name of a `draw:fill-image` of `office:styles`.
- **Fallback:** as `desk:text-fill`.

#### `desk:text-fill-image-mode`

- **Feature:** how the picture that fills the letters is sized to them
  (PXV-04).
- **Value:** `scale-to-fill`, `scale-to-fit`, `stretch`, `original-size`
  or `tile`; `scale-to-fill` when absent.
- **Fallback:** as `desk:text-fill`.

#### `desk:text-fill-image-scale`

- Feature: the size at which the picture that fills the letters repeats
  (B-124-shapes-and-lines AC-53).
- Value: a percent of the picture's own size, from 1 to 1000; 100 when
  absent. A fill of an object or of a page has the standard
  `draw:fill-image-width` and `draw:fill-image-height` in its place.
- Fallback: as `desk:text-fill`.

#### `desk:text-fill-tint`

- **Feature:** a color laid over the picture that fills the letters
  (PXV-04).
- **Value:** an ODF color, `#rrggbb`.
- **Fallback:** as `desk:text-fill`.

#### `desk:text-fill-tint-opacity`

- **Feature:** the opacity of `desk:text-fill-tint` (PXV-04).
- **Value:** a percent from 0 to 100; 100 when absent.
- **Fallback:** as `desk:text-fill`.

#### `desk:text-fill-page`

- **Feature:** "Apply gradient to entire page" of Pages 15.4: the
  gradient of `desk:text-fill` runs across the whole page rather than
  the text that has it (W052).
- **Value:** `true` or `false`; `false` when absent.
- **Fallback:** as `desk:text-fill`.

#### `desk:text-outline`

- Feature: the line around the letters of outlined text, with its width,
  its style and its color, and whether the letters keep their fill
  (B-125-text-panes AC-7).
- Value: four words: a length, or `auto` for a hundredth of the size of the
  text; a style, as `desk:drop-cap-border-style`; `#rrggbb`, or `text` for
  the color of the letters; and `filled` or `hollow`. It is written only
  when the outline is another than that of ODF.
- Fallback: `style:text-outline`, true for a hollow outline, which other
  programs draw as a fine line around empty letters. They show the letters
  of a filled one without the line.

### Text: the border of a paragraph

The lines are the standard `fo:border-top`, `fo:border-bottom`,
`fo:border-left` and `fo:border-right` of the paragraph properties, with
`fo:padding-top` and the others for the offset.

#### `desk:text-align`

- Feature: a cell aligned by what it holds over a paragraph style that
  says otherwise (B-317, D-210).
- On: the `style:paragraph-properties` of the styles of the text of a cell.
- Value: `auto`, the only one: text sits at the start of its direction and
  numbers at the end.
- Fallback: `fo:text-align`, the start of the direction.

#### `desk:border-rounded`

- Feature: the rounded corners of a border around a paragraph
  (B-125-text-panes AC-15).
- On: the `style:paragraph-properties` that have the border.
- Value: `true` or `false`; `false` when absent. It is written only when
  the corners are rounded.
- Fallback: other programs draw the border with square corners.

### Text: drop caps (`style:drop-cap`)

The drop cap is the standard `style:drop-cap` of the paragraph
properties, with its `style:length`, `style:lines` (the whole height of
the letters, in lines) and `style:distance`. These attributes add the
options of Pages 15.4 (PXV-06), written by `paragraph_children` in
`write.rs` and read by `paragraph_properties`.

#### `desk:drop-cap-raised`

- **Feature:** a raised drop cap, whose letters rise above the first line
  of the text by some of their lines (PXV-06).
- **Value:** a whole number of lines, from 0 to one less than
  `style:lines`.
- **Fallback:** a drop cap as tall, beside the first lines.

#### `desk:drop-cap-wrap`

- **Feature:** whether the lines beside a drop cap follow the shape of
  its letters or the rectangle around them (PXV-06).
- **Value:** `shape` or `rectangle`. Without it, Desk reads `rectangle`,
  as other programs draw it.
- **Fallback:** the rectangle.

#### `desk:drop-cap-outdent`

- **Feature:** a drop cap that stands out into the margin, outside the
  indent, by a part of its width (PXV-06). At 100 % it ends at the
  indent, and the lines beside it start there.
- **Value:** a percent of the width of the letters, from 0 % to 200 %.
  Desk wrote `true` and `false` before 18 November 2026, which it reads
  as 100 % and 0 %.
- **Fallback:** the letters inside the indent.

#### `desk:drop-cap-fill`

- **Feature:** a shape behind the letters of a drop cap, a rectangle with
  rounded corners as tall as the letters would be, with the letters
  smaller in its middle and the lines beside it (PXV-06).
- **Value:** the color inside, as `#rrggbb`. The other attributes of the
  shape are read only with it.
- **Fallback:** the letters without a shape, at their full height.

#### `desk:drop-cap-border-width`

- **Feature:** the line around the shape of a drop cap (PXV-06).
- **Value:** a length; none when absent.
- **Fallback:** no line.

#### `desk:drop-cap-border-color`

- **Feature:** the color of the line around the shape of a drop cap
  (PXV-06).
- **Value:** `#rrggbb`; black when absent.
- **Fallback:** no line.

#### `desk:drop-cap-border-style`

Feature: how the line around the shape of a drop cap is drawn
(PXV-06).

Value: `solid`, or a line as `desk:stroke-style` names it (B-044); solid when
absent or not known.

Fallback: no line.

#### `desk:drop-cap-scale`

- **Feature:** how tall the letters of a drop cap are in its shape
  (PXV-06).
- **Value:** a percent of their height without the shape, from 10 % to
  100 %; 80 % when absent.
- **Fallback:** the letters at their full height.

#### `desk:drop-cap-radius`

- **Feature:** how round the corners of the shape of a drop cap are
  (PXV-06).
- **Value:** a percent of half the shorter side, from 0 % (square
  corners) to 100 %; 20 % when absent.
- **Fallback:** no shape.

#### Styles of drop caps (settings, not an attribute)

The styles of drop caps of a document (PXV-06) are not part of its
content, so Desk keeps them where applications keep their own settings:
the `DropCapStyles` item of the `DeskTextSettings` set in `settings.xml`,
written only when they are not the six of a new document. Each line is
one style, in the order of the menu, as words of a name, `=` and a value:
`lines`, `characters`, `raised`, `wrap` (`shape` or `rectangle`),
`distance`, `outdent` (a percent), `weight` (100 to 900) and `color` of
the letters, and, for a style with a shape, `fill`, `border`,
`border-color`, `border-style` (named as `desk:drop-cap-border-style`
names it), `scale` and `radius`. Other programs
ignore the item; Desk reads a document without it with the six styles.

#### Chart styles (settings, not an attribute)

The chart styles of a document (W080) are not part of its content
either, so Desk keeps them in the `ChartStyles` item of the
`DeskTextSettings` set in `settings.xml`, written only when they are not
the twelve of a new document. Each line is one style, in the order of the
pictures, as a JSON object with `name` and `look`. The look is a chart as
`desk:chart` writes one, with no data, and only what a style gives is read
from it (D-271). A chart has the name of its style as `follows` in
`desk:chart`. A line of an older file has `fills`, the fills of the series,
and `text`, the text of the chart, in place of the look. It has no name, and
its place gives it one. Other programs ignore the item; Desk reads a document
without it, or with no line it can read, with the twelve styles.

#### Custom cell formats (settings, not an attribute)

The custom formats of the cells of a document (PXV-18, TAB-31), which
the Data Format menu lists by name, are kept in the `CustomFormats` item
of the `DeskTextSettings` set in `settings.xml`, written only when there
is one. Each line is one format, in the order of the menu, as a JSON
object with `name` and `pattern`, the pattern in the syntax of
spreadsheets that `desk:table` keeps for a cell. What that syntax has no
sign for is a tag: `[Hundreds]`, `[Thousands]`, `[Millions]`, `[Billions]`,
`[Trillions]` and `[Percent]` for a scale whose letter is not written,
`[$` with a sign and `]` for a currency, and `[Text]` before a format of
text that leaves the text of the cell out. A `*` with a space is the
flexible space, and a rule is a test before its format, as `[<0]`. A cell keeps its own
copy of its format in `desk:table`, so a format renamed or deleted in the
menu stays on the cells that have it. Other programs ignore the item, and
read the format of each cell from its data style, which has the name in
`number:title`.

#### Author colours (settings, not an attribute)

The colour each author chose for their comments and highlights (W150),
View > Author Color in Desk Writer as in Pages 15.4, is kept in the
`AuthorColors` item of the `DeskTextSettings` set in `settings.xml`,
written only when an author chose one. Each line is one author, as a
JSON object with `author`, the name as comments carry it in `dc:creator`,
and `color`, one of `yellow`, `green`, `blue`, `pink`, `purple`, `teal`,
`orange`, `red`, `brown` and `gray-blue`. An author without a line takes
the colours no author chose, in the order of the menu: the user first,
which is yellow unless someone chose it, then the others by name, an
order that saving and opening again keeps.
Other programs ignore the item and colour comments their own way.

#### Bookmark suggestions (settings, not an attribute)

The paragraph styles whose paragraphs a link to a bookmark suggests
(W101), Manage Bookmark Suggestions of Pages 15.4, are kept in the
`BookmarkSuggestions` item of the `DeskTextSettings` set in
`settings.xml`, written once they are chosen: the name of each style, one
a line, as the style is named in `styles.xml`; an empty item when none
is. A document without the item suggests the paragraphs of Heading 2 and
Heading 3, as a new document of Pages does. Other programs ignore it.

#### Tracking paused (settings, not an attribute)

Whether the tracking of changes is paused (W148), as the Pause switch of
the change tracking bar leaves it in Desk Writer as in Pages 15.4, is
kept in the `TrackingPaused` item of the `DeskTextSettings` set in
`settings.xml`, written only when it is. ODF has only on and off:
`text:track-changes` of `text:tracked-changes` says `true` while changes
are tracked and `false` while tracking is paused, so that other programs
make changes as they are then, as Desk does, and keep those already
tracked. Other programs ignore the item, and a file they save tracks
changes again or not as their own setting says.

#### Markup view (settings, not an attribute)

How tracked changes show (W148, REV-04), as View > Change Markup of
Desk Writer and the review toolbar of Pages 15.4 set it, is kept in the
`DeskMarkupView` item of the view settings in `settings.xml`, beside the
zoom and the outline: `without-deletions` hides the text deleted, and
`final` shows the text as if every change were accepted, without marks.
It is written only when it is not the markup, which is what a file
without it shows. Other programs ignore the item and show changes as
their own setting says.

### Text: lists (`text:list-level-style-image`, `text:list-level-style-number`)

#### `desk:tiered`

- Feature: the numbers of the first level of a list are tiered (LST-05). The
  switch shows it, and the levels made under it go on so.
- On: `text:list-level-style-number` of the first level. The others use
  `text:display-levels`, which cannot say it where there is no level above.
- Value: `true`; without it the numbers are not tiered.
- Fallback: none; the label of the first level is the same.

#### `desk:relative-size`

- **Feature:** the size of a picture bullet relative to the text (LST-03).
- **Value:** a percent: the height of the picture as a part of the size of
  the text.
- **Fallback:** `fo:width` and `fo:height` of
  `style:list-level-properties`, the size of the picture for the text of
  the style.

#### `desk:raise`

- **Feature:** how far a picture bullet is raised from the baseline
  (LST-03).
- **Value:** a length; negative lowers it.
- **Fallback:** none; other programs set the picture on the baseline.

### Text: fields

#### `desk:pattern`

- **Feature:** the format of a date and time field, as Pages offers it
  (EST-27).
- **On:** `text:date`.
- **Value:** the pattern in the date symbols of Unicode (UTS #35), as
  `EEEE, d MMMM y`.
- **Fallback:** the text of the field, the date as it was formatted when
  the document was saved; `text:fixed` says whether it updates.

#### `desk:merge-sender`, `desk:single-line`, `desk:filled`, `desk:datum`

- **Feature:** the merge fields of a mail merge of Pages 15.4 (W105,
  MAL-01, MAL-07, MAL-08). Each is a `text:database-display` of the
  column named by the field, as `First Name`, in the table `Recipients`,
  or `Sender` for a sender field, of the source `Desk Mail Merge`; the
  source itself is in the settings (below).
- **On:** `text:database-display`.
- **Value:** `true` or absent. `desk:merge-sender`: a sender field,
  filled from the card of the sender, which stays a field after a merge.
  `desk:single-line`: an address written on one line, its lines joined by
  commas. `desk:filled`: the text of the field is a datum, not its name.
  `desk:datum` (a string, not `true`): the datum whole, when the text
  shows it otherwise, as an address of several lines on one line.
- **Fallback:** the field of ODF, which other programs show with the
  text Desk wrote, the datum or, without data, the name in angle
  brackets as LibreOffice writes it, and fill from a source of their own
  of the same name. Without `desk:filled`, Desk takes a text that is the
  name of the column, alone or in angle brackets, for a field without
  data. A field another program wrote keeps its source and table when
  Desk saves it again.

#### Source of a mail merge (settings, not an attribute)

Where the data of the merge fields come from (W105, MAL-04, MAL-05) is
kept in the `DeskTextSettings` set of `settings.xml`, with the names
LibreOffice gives the data source of a document:
`CurrentDatabaseDataSource` is the file of a vCard or a spreadsheet, or
the group of contacts (empty for every contact), `CurrentDatabaseCommand`
the table of a spreadsheet of several, with `CurrentDatabaseCommandType`
0, and `MergeSourceKind` is `contacts`, `vcard` or `spreadsheet`. A
document without `MergeSourceKind` has no source; other programs read
the data source by name from their own registry and find none.

What fills each merge field, as Populate With of Pages 15.4 chooses it
(B-080), is in the same set: `MergePopulateWith` holds, one per line,
the name of a merge field and the field or column of the source that
fills it, with a tab between them, for the merge fields whose own name
is not the one to look up; `MergeClosestMatch` is `false` when a merge
field whose field has no datum is left empty rather than taking that of
the closest field (Substitute closest match), and is absent otherwise.
At most 1,000 lines are read.

### Text: headers and footers (`style:header`, `style:footer`)

#### `desk:header-field`

- **Feature:** the centre and right fields of a header or footer of
  Pages 15.4, each a third of the width of the text (W096); the left
  field alone is the free header of Pages '09.
- **On:** `text:p` and `text:h` of a `style:header`, `style:footer` or
  their first and left variants, after the paragraphs of the left field:
  those of the centre field, then those of the right one.
- **Value:** `center` or `right`.
- **Fallback:** the paragraphs themselves, below those of the left field,
  centred and aligned right by their own paragraph properties: the text
  stays, stacked instead of side by side.

### Text: tables of contents (`text:table-of-content`)

#### `desk:toc-scope`

- **Feature:** which paragraphs a table of contents lists, as Insert >
  Table of Contents and the Range of the Format pane of Pages 15.4
  (W100): those of its section, or those after it up to the next table,
  To Next Occurrence, which every table of Pages '09 lists.
- **On:** `text:table-of-content`.
- **Value:** `document`, `section` or `next`.
- **Fallback:** the entries themselves, which other programs show as
  written; when they update the table, it lists the whole document, as
  `text:index-scope` says by default. A table without the attribute is
  read as one of the whole document, unless `meta:generator` says Desk
  wrote it, before tables had a range: then it lists up to the next
  table, as it did.

### Page backgrounds (`style:drawing-page-properties`, `style:master-page`)

The background of the pages of a section (W098) is the `draw:fill` of the
`style:drawing-page-properties` of the drawing page style that its master
page names in `draw:style-name`, as ODF 1.3 gives it, with
`draw:background-size="full"`. Each master page with a background also
has a page layout of its own, with `fo:background-color` beside a color
for older readers; Desk reads a `draw:fill` of the page layout too, as
older programs wrote it. A picture that fills the pages takes
`desk:fill-image-mode`, `desk:fill-tint` and `desk:fill-tint-opacity` as
a graphic style does.

#### `desk:match-previous`

- **Feature:** a section with a background of its own and the headers,
  footers and master objects of the section before: "Match previous
  section" of Pages 15.4 (W098).
- **On:** `style:master-page`.
- **Value:** a boolean.
- **Fallback:** the master page holds copies of the headers, footers and
  master objects of the section before, so other programs show the same
  pages.

### Text: comments (`office:annotation`)

A comment is the standard `office:annotation` where the text it is on
starts, with its `office:name`, `dc:creator` and `dc:date`, and the
`office:annotation-end` of that name where the text ends; its text is a
`text:p` for each line, since comments take no styles in Pages 15.4.
A highlight is an annotation whose one paragraph is empty (PXV-19).

#### `desk:parent-name`

- **Feature:** a reply in the thread of a comment (W149, REV-08).
- **On:** `office:annotation`.
- **Value:** the `office:name` of the comment it answers. The reply is an
  annotation of its own on the same text, named, with its own
  `office:annotation-end`, written after its comment. Desk also reads
  `loext:parent-name`, which LibreOffice writes the same way.
- **Fallback:** the replies are comments of their own, on the same text,
  one after the other, as a reader without the extension shows them.
  It is also written on `desk:annotation`.

#### `desk:style-name`

- **Feature:** the formatting that text had before a tracked change of
  its formatting, which rejecting the change puts back (W148, REV-01).
- **On:** `text:format-change`, in a `text:changed-region` of
  `text:tracked-changes`.
- **Value:** the name of a text style of `content.xml`, common or
  automatic, whose properties are the formatting the text between the
  marks of the region had of its own, over its paragraph, with the
  common style it had as its parent; empty when that text had no
  formatting of its own. Text whose formatting before differs is
  written in regions of its own.
- **Fallback:** the change of formatting, as LibreOffice writes it,
  without what the text was before; rejecting it there keeps the
  formatting as it is.

#### `desk:paragraph-style-name`

- **Feature:** the style and the formatting that paragraphs had before
  a tracked change of their formatting, which rejecting the change puts
  back (W148, REV-01).
- **On:** `text:format-change`, in a `text:changed-region` of
  `text:tracked-changes`, whose marks are at the start and the end of
  the text of the paragraphs it changed. Those of a paragraph that a
  tracked deletion joins to another are around the text it shows, out
  of the `text:deletion`, and those of a paragraph the deletion took
  whole are in its paragraph in the `text:deletion` (B-069).
- **Value:** the name of a paragraph style of `content.xml`, common or
  automatic, whose properties are the formatting the paragraphs had of
  their own, with the common style they had as its parent, or empty when
  that is not known. Its presence makes the region a change of
  paragraphs rather than of their text.
- **Fallback:** a change of formatting of the text of the paragraphs, as
  other programs read it, without what the paragraphs were before.

#### Changes inside deleted text (no attribute of its own)

Text that a tracked deletion took from another change, an insertion or
a change of formatting of another author, keeps that change, so that
rejecting the deletion gives the text back to it (W148, B-070). Desk
writes the `text:change-start` and `text:change-end` marks of that
change inside the paragraphs of the `text:deletion` that hold the text,
with a `text:changed-region` of its own, and reads them back from
there. A change of formatting that goes on past a break the deletion
took goes on in the next of its paragraphs, as no break is in one. An
insertion goes on past the break only when the break was in it too,
which rejecting the deletion gives back to it (B-072): reading, an
insertion open at the end of one of those paragraphs holds its break,
and one that holds the text before the break and not the break ends
before it and starts again after it. A change of formatting starts again
where the formatting before it differs, as outside a deletion. ODF lets
a deletion keep any content of a paragraph; other
programs that do not look for marks there read the text as deleted
alone, and the region as a change that holds no text.

#### `desk:change-name`

- **Feature:** the regions of one tracked change (W148, B-073). ODF
  names one `text:changed-region` for each pair of marks, so the pieces
  of a change that another interrupts, as the text of an insertion
  before and after a deletion in it, are regions of their own.
- **On:** `text:insertion`, `text:deletion` and `text:format-change`.
  Desk writes the same name on the regions of a change that has more
  than one, and reads the regions that share a name and a kind as one
  change. The region of a change of cells (REV-05) always has it, as
  the cells in `desk:table` name their change by it.
- **Fallback:** a change of its own for each region, as other programs
  read them. Regions without the name, as other programs write them,
  are changes of their own even when their author and date are the
  same, as different changes can be.

#### `desk:annotation`

- **Feature:** a comment on an object itself, as Pages 15.4 puts one on
  a selected shape, picture, text box or table (W149, REV-08), and a
  reply to the comment of a table cell (W149, TAB-27).
- **On:** any drawing object written by `write_draw_object`, as its
  child, one for the comment and one after it for each reply. ODF has
  `office:annotation` only in paragraphs and table cells. In a
  `table:table-cell`, after its `office:annotation`, one for each reply
  to it, since a cell has one `office:annotation`.
- **Value:** what an `office:annotation` holds: `dc:creator`, `dc:date`
  and a `text:p` for each line, named in `desk:name`, with the reply
  naming its comment in `desk:parent-name`.
- **Fallback:** none on an object; other programs have no comments on
  objects, and show the object without it. In a cell, other programs
  show the comment, its `office:annotation`, without the replies.

##### On a sheet itself

- Feature: a comment on the sheet itself, which Numbers 16.0 shows as
  a box over the objects (T174, D-168).
- On: `table:table`, among the first children of the table that is the
  sheet, one for each comment.
- Value: as above, without `desk:name`, as nothing replies to it. The
  box has `svg:x`, `svg:y`, `svg:width` and `svg:height`, from the top left
  corner of the sheet.
- Fallback: none. Other programs have no comment on a sheet, and show
  the sheet without it.

#### `officeooo:annotation`

- Feature: a comment on a slide itself (S158, D-168). The element is
  not of Desk: LibreOffice Impress writes its comments this way, in the
  namespace `http://openoffice.org/2009/office`, and reads them back.
- On: `draw:page`, after `presentation:notes`, one for each comment.
- Value: what an `office:annotation` holds, with `svg:x`, `svg:y`,
  `svg:width` and `svg:height` for the box. Desk reads an
  `office:annotation` in a `draw:page` too, as older programs wrote it.
- Fallback: a program without the extension shows the slide without the
  comment. The schema of ODF 1.3 has no comment in a `draw:page`, so
  `ci/strip-extensions.py` takes it off before the check.

#### `desk:name`

- **Feature:** the name of a comment on an object, which its replies
  name (W149), and the name of a page template (W095).
- **On:** `desk:annotation` and `desk:page-template`.
- **Value:** a name unique in the document for a comment, and among the
  templates for a template. Desk reads at most 256 characters of the
  name of a template, and the first template of a name.
- **Fallback:** none, as for `desk:annotation` and `desk:page-template`.

### Sections (`style:section-properties`)

Desk writes a section of Pages, which starts on a page of its own and
numbers its pages, as an ODF section with these attributes; the first
paragraph of the section also breaks the page and sets its number, so that
other programs paginate it the same way (`sections.rs` in
`desk-filters`).

#### `desk:space-before`, `desk:space-after`

- **Feature:** the space above and below a section of a text layout
  document (EST-16).
- **Value:** a length.
- **Fallback:** the space before the first paragraph and after the last.

#### `desk:new-page`

- **Feature:** a section that starts on a new page (EST-16).
- **Value:** a boolean.
- **Fallback:** `fo:break-before="page"` on the first paragraph.

#### `desk:section-start`

- **Feature:** the page a section starts on (EST-16).
- **Value:** `any` (the next page), `left` (the next left page) or
  `right` (the next right page).
- **Fallback:** a page break on the first paragraph, which starts the next
  page whatever its side.

#### `desk:first-page-different`, `desk:left-right-different`

- **Feature:** a section whose first page, or whose left and right pages,
  have their own headers, footers and master objects (EST-19).
- **Value:** a boolean.
- **Fallback:** the master page of the section, whose
  `style:header-first` and `style:header-left` hold the headers of
  first and left pages where it has them.

#### `desk:page-number-format`

- **Feature:** how the numbers of the pages of a section are written, the
  Format of Page Numbering in the Section tab of Pages 15.4 (EST-18,
  W094): a page number field in digits shows it.
- **Value:** a `style:num-format`: `1`, `i`, `I`, `a` or `A`.
- **Fallback:** a section whose format differs from that of the master
  page before it gets a master page of its own, whose page layout has the
  same `style:num-format`, which page number fields show in other
  programs. Desk reads that too, from documents of other programs.

#### `desk:hide-first-page`

- **Feature:** a section whose first page shows no header and footer:
  Hide on first page of section of Pages 15.4 (EST-19, W094).
- **Value:** a boolean.
- **Fallback:** none; other programs show the headers and footers on the
  first page too.

### Captured pages (`Desk/Captures/`)

The pages captured to insert again (EST-20), Capture Pages of Pages '09
kept by D-003, are each a text document of their own in the package, at
`Desk/Captures/1.odt`, `Desk/Captures/2.odt` and on, listed in the
manifest with the media type of a text document. Each holds the styles
of the document, an empty first section and the sections captured after
it, which keep the objects in their text, and their headers and footers
as sections of their own, and its `dc:title` is the name they go by. Its
pictures are its own: one may have the path of another picture in the
document. Its text has no tracked change and no comment; Desk takes them
out of the files of its older versions, the changes as accepted (D-275).
A package keeps at most 64. Desk reads them in the order of
their numbers, with the styles of the document of the same names; other
programs leave them out, and a package whose captured pages are lost
still opens.

### Hint of the password (`Desk/PasswordHint.txt`)

A document with a password to open (W026, DOC-08) is encrypted as ODF
1.3 has it (part 2, section 3.8): every stream but `mimetype` and the
manifest. Its hint, the Password Hint of Pages 15.4, has to be read
before the password is known, so it is a stream of its own in the clear,
`Desk/PasswordHint.txt`: plain text in UTF-8, at most 4096 bytes read,
listed in the manifest as `text/plain` and never encrypted. A document
with no hint has no such stream. Other programs ask for the password
without a hint; the stream holds nothing of the document, and the owner
chose to show it to anyone who opens the file.

### Page templates (`desk:page-templates`)

The page templates of a page layout document (W095, PXV-20), as Pages
15.4 has them, are in one `desk:page-templates` in `office:text`, after
the objects anchored to pages and before the first paragraph. ODF master
pages hold what each page shows behind its own objects, not a page to
add whose objects become those of the page, so they cannot hold one. The
objects of a page that came from a template are ordinary objects of its
page, which carry the attributes below.

#### `desk:page-templates`

- **Feature:** the page templates of a page layout document (W095).
- **On:** `office:text`, as its child; one at most.
- **Value:** a `desk:page-template` for each template, in the order of
  their list. Desk reads at most 1000.
- **Fallback:** none; other programs leave it out with the objects in
  it, and show the pages with the objects that came from templates as
  ordinary objects.

#### `desk:page-template`

- **Feature:** one page template (W095).
- **On:** `desk:page-templates`, as its child.
- **Value:** its name in `desk:name`, the pages that come from it in
  `desk:pages`, what fills its pages as a `style:drawing-page-properties`
  in it, with the attributes of a drawing page style (B-091), and its
  objects as drawing objects anchored to page 1, each with an `xml:id`
  that the objects copied from it name.
- **Fallback:** none, as for `desk:page-templates`.

#### `desk:pages`

- **Feature:** the pages whose template a page template is (W095).
- **On:** `desk:page-template`.
- **Value:** the numbers of the pages from 1, apart by spaces; numbers
  past the last page or past 10000 are ignored, and a page named by two
  templates takes the last.
- **Fallback:** none, as for `desk:page-templates`.

#### `desk:guides`

- Feature: the guides of a page template, which show on every page that
  has it (OBJ-28, W124). The guides of a page are in the settings of the
  document, and a template is no page of it.
- On: `desk:page-template`.
- Value: for each guide, `v` for one that runs down the page or `h` for
  one across it, a space, and its distance from the left or the top edge;
  the guides are apart by spaces. Desk reads at most 200 and leaves out
  one it cannot read.
- Fallback: none, as for `desk:page-templates`.

#### `desk:keep-proportions`

- Feature: Constrain Proportions of an object, by which a new width
  changes the height too (B-124). ODF 1.3 has no attribute for it.
- On: any drawing object written by `write_draw_object`, when the
  setting is not the one its kind starts with: on for an image, a movie,
  a drawing and a 3D object, and off for any other.
- Value: `true` or `false`; any other value is ignored.
- Fallback: the object as it is, whose sides another application
  resizes by its own rules.

#### `desk:placeholder`

- **Feature:** a placeholder of a page template, Define as Placeholder
  Text and Define as Media Placeholder of Pages 15.4 (W095), whose
  content a page keeps when it takes the template again.
- **On:** any drawing object written by `write_draw_object`, of a
  template or of a page.
- **Value:** `text` or `media`.
- **Fallback:** the object, with its content, as an ordinary object.

#### `desk:placeholder-tag`

- **Feature:** the tag of a placeholder, which carries its content to the
  placeholder of the same tag of another template (W095).
- **On:** an object with `desk:placeholder`.
- **Value:** the tag; Desk reads at most 256 characters.
- **Fallback:** none; the tag has no meaning without the placeholder.

#### `desk:placeholder-filled`

- **Feature:** that the text of a text placeholder was typed over, after
  which a click on it puts the cursor in its text instead of selecting
  all of it, as in Pages (INT-04).
- **On:** an object with `desk:placeholder`.
- **Value:** `true`; absent otherwise.
- **Fallback:** none; without it, a click selects all of the text again.

#### `desk:template-object`

- **Feature:** the object of the page template that an object of a page
  copies, which Reapply Page Template puts back (W095).
- **On:** a drawing object anchored to a page.
- **Value:** the `xml:id` of an object of a `desk:page-template`; one
  that names none is ignored.
- **Fallback:** the object, as an ordinary object of its page.

### Addresses of links (`xlink:href` of `text:a` and `draw:a`)

Links that only Desk follows are kept as the address of a standard link,
in a scheme of Desk, not as an attribute; a reader without Desk shows
the link and cannot follow it.

- `desk:page/N` goes to page N, counted from 1, of a page layout
  document: Link To > Page (W102, B-079). The pages have no names, so
  the edits that add, take out, move, copy and paste pages write N again
  wherever the link is; a link to a page taken out is taken away. The
  export to Word and EPUB keeps the text of such a link without the
  link. An N that is not a whole number from 1 is no link to a page, and
  is followed as an address outside the document, after asking.
- `desk:slide/N`, or `desk:slide/` with `next`, `previous`, `first`,
  `last`, `last-viewed` or `exit`, goes to a slide of a presentation,
  which only a presentation follows (IOP-32).

A link to a sheet or to a slide by its number needs none of these: ODF has
a place for it (T154, S202).

- A spreadsheet writes the address of the sheet, as `#Costs` with the
  characters of a URI escaped. The reader also takes the forms of
  LibreOffice, `#$Costs.A1` and `#'My Costs'.A1`; the cell of such an
  address is dropped, as Desk links to a whole sheet.
- A presentation writes the name of the slide, `#page3`. The link of an
  object to a slide by its place is the action of a click, an
  `office:event-listeners` with `presentation:action`. LibreOffice keeps
  all of them but `last-visited-page`, which it drops. A link of the text
  has no action in ODF, so it stays a `desk:slide/…` address. An action of
  another kind, such as one that runs a program, is not read.

## Extensions the new target needs

A first pass over [the inventory](inventory/README.md): the
features of the target that ODF 1.3 has no standard place for. Each one is
specified here, by the rules above, in the phase that implements it.

| Feature | Apps | Why ODF is not enough | Fallback in the standard part |
| --- | --- | --- | --- |
| Versions of the document (browse and restore) | All | ODF has no version history that other producers read | The current version is the document; older ones are extra streams of the package |
| Live link of a chart or table to another document | All | ODF links an object to a file, without a table and range that update | The last data, embedded |
| Object, table and chart styles as named presets of the template | All | ODF styles have no "preset gallery" order or thumbnails | Ordinary automatic styles |
| Shape library entries, combined shapes, editable freehand drawings | All | ODF keeps the resulting path, not the operation | The resulting path; a drawing as a group of paths (`desk:drawing`, above, for Writer) |
| Image gallery (several pictures in one frame, with captions) | All | No standard element | The picture shown, with its caption (`desk:gallery`, above, for Writer) |
| Captions and titles tied to an object | All | ODF captions are free text frames | A text frame around the object (`desk:captions`, above, for Writer) |
| 3D objects (models with a view angle) | All | No standard element for a model with a camera | A rendered picture |
| Text fill with gradient or image | All | ODF text properties have a colour only | The main colour |
| Drop caps beyond the ODF model, automatic fractions, phonetic guide details | Writer | ODF covers part of each | The ODF drop cap, the literal characters, ODF ruby |
| Placeholder text and media placeholders | All | ODF has a placeholder field for text only | Ordinary content |
| Replies of comments in Tables and Slides | Tables, Slides | ODF 1.3 annotations have no reply relation; Writer uses `desk:parent-name` (above) | Flat annotations, in order |
| Tracking of format and table-cell changes | Writer | ODF tracks insertions, deletions and some format changes only | The changes ODF can express |
| Several free tables on a sheet, each with its name, headers and footers | Tables | An ODF sheet is one grid | Each table as a named range of the sheet, with `desk:table` (above, SF-13) |
| Categories (grouped rows with summaries) | Tables | ODF has outline groups and subtotals, not categories | Outline groups and subtotal rows |
| Pivot tables as iWork models them | Tables | ODF data pilot tables differ in options | An ODF data pilot table, plus the computed cells |
| Interactive charts, reference lines, summary labels, rounded corners | All | ODF chart has no such properties | A static chart |
| Slide layouts with tagged placeholders, object defaults per master | Slides | ODF presentation layouts are simpler | ODF master pages and presentation classes |
| Builds and transitions that SMIL in ODF cannot name (Magic Move by word and letter, the '09 effects kept by D-003) | Slides | ODF animation names a fixed set | The nearest standard effect |
| Live video objects, animated backgrounds | Slides | No standard element | A still picture |
| Recorded presentation timing with narration | Slides | ODF holds slide timings, not a synced recording | Slide timings and the sound file |
| Presentation exit password and kiosk options | Slides | No standard place | None |

Features that are out of scope by D-004 (AI, online, paid) get no
extension now; their rows stay in the inventory.
