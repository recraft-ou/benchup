# One-sided CNC preparation

Open **CNC** from **Cut list** or the top bar. To prepare a subset, select the boards in Design or Cut list before opening CNC, then enable **Selection only**. An empty selection gives an empty batch. Neighbouring parts still participate in joinery and profile evaluation.

CNC starts on **All sheets** and remembers the chosen view. The assembly, part list and inspector surround a common layout. The first layout is a suggestion. Moving, locking or arranging pieces, editing stock or changing the batch saves a plan in the project. Reopening older projects requires no migration.

In **3D view**, use the arrows in the upper right to spread the assembly apart or put it back together. Drag to orbit, click a board to inspect it, or double-click empty space to reset the view. Picking a body hidden by the search clears the filter. The camera and exploded view are independent of Design. Neither changes the model.

Press **Ctrl+F** or **Cmd+F** to search **Parts** by name, object number (for example, `#186`) or CNC mark. Design, Cut list and CNC share the search field. Filtering rows keeps the batch unchanged. Right-click a row to copy the part ID or finished dimensions, or select the source object in Design.

Each row represents one connected body in one occurrence. Hover over a row, a part on a sheet or a part in the 3D preview to highlight the same body in all three views. This leaves the current selection unchanged. **Operations** and **Reference frame** stay below **Sheet layout** when switching tabs. Select a row to inspect its dimensions, stock, grain, local axes and operations. Consecutive operations of the same type, depth and diameter share a row in **Operations**. Hover over an operation to highlight its path. On crowded drawings some markers are hidden to keep the geometry visible. Expand **Reference frame** for the origin and axes in project space. Dimensions, markers and colors appear only in the preview.

A confirmed model drill uses its circular diameter. For an inferred opening, choose **Confirm inferred diameter** to use an exact circle or **Keep polygon** to retain its straight segments. Save the project to keep these decisions.

## Planning a batch

- **Batch** chooses which occurrences are included. Filtering the list is independent of this choice. Set edge margin and part spacing separately. Check the machine travel in X and Y against the usable area for one setup. A larger sheet requires a different setup or smaller blanks. CNC does not tile a sheet across multiple setups.
- **Sheet** edits the current blank. The plus button adds another one. Duplicate copies its stock without the pieces. Removing a sheet sends its pieces back to the unplaced list. The preview uses the actual width and length of the stock, including narrow boards. It falls back to 1220 × 2440 mm when no usable stock dimensions exist. Check the actual material and thickness before exporting. A source model warning still needs to be resolved in Design.
- **Selection** edits the lower-left position and rotation. Sheet X goes right and Y goes up. Use Shift-click to select several parts, V to lock or unlock, R to rotate and the arrow keys to move by 1 mm (Shift for 10 mm). Respect grain constrains the local grain axis to the sheet’s vertical direction. Moving a part to another sheet never mirrors it.
- Drag between sheets or use **Move to**. Hold Alt during a drag to suppress snapping. Double-click a sheet to focus it. As in Drawings, use Ctrl+wheel or pinch to zoom at the cursor, wheel to scroll, Shift+wheel to scroll horizontally, and drag the background or middle mouse button to pan. **Fit page** recenters the current view with space above the sheet headings. Use **All sheets** or Escape to return to the overview. Open **Layout display** in the tool rail to change grid snapping, grid spacing and overlays. Undo and redo within CNC operate on the layout.
- The initial layout and area percentages use the rectangular bounds of each part.
- **Batch check** links each problem to its part. Positions outside the margins, overlaps, insufficient spacing, grain conflicts, incompatible stock, excess machine travel and unfinished geometry prevent a sheet export. An empty sheet produces no vectors. Choose **By part** to keep the original independent export, including reports for excluded geometry. Parts explicitly left out of the batch have no output.

## Managing sheets

Each sheet shows its material name, catalog swatch and finished thickness. Materials with identical dimensions can require separate sheets. Use the arrows and sheet picker above the canvas. Right-click a sheet, even over a part, or open **…** in the sheet header to view its material, thickness and size. The menu can show sheet settings, add a new sheet, duplicate its blank, trim it or remove it. **Trim sheet to parts** cuts unused stock from the top and right, preserving the edge margin, lower-left origin and all positions. It changes the planned blank size, so use it only when preparing a smaller blank or an offcut. **Fit page** only changes the view.

**Remove sheet** requires confirmation. Affected parts stay in the project, lose their placement locks and return to **Unplaced**. Removing the last sheet leaves the plan empty until you add stock. **Batch** can apply **Trim all sheets to parts** as a single undoable edit. It also offers **Remove empty sheets** when there are unused blanks. Undo restores sheet formats and placements together.

For example, **Box with lid** uses four 12 mm white oak walls, a 6 mm birch plywood bottom and a 17 mm black walnut lid. Each material and finished thickness needs its own blank. The CNC plan keeps these separate even if their outlines would fit on a single board.

**Batch**, **Batch check** and **Export CNC ZIP** stay in the right sidebar footer while the inspector scrolls.

## Sheet exchange format v2

Choose DXF, SVG or both and optionally include reports. Each used sheet has files named `sheets/S01.dxf` and/or `sheets/S01.svg`. Paths and drill centres are transformed into sheet coordinates. The sheet origin is the lower left, with the SVG Y coordinate inverted using the sheet height. Markers and hatching are never exported.

The manifest keeps local part geometry, lists the sheet definitions and adds a zero-based `sheet_index`, `offset_mm` and counterclockwise `rotation_deg` to each occurrence. The offset is the lower-left corner of the rotated bounding box. The CSV and setup report give drill centres in sheet coordinates. The model reference frame remains available in the report.

## Exchange format v1

- `job.json` identifies the project, selection, occurrences, body marks, source and evaluated face IDs, joint members, stock and operations. The mark combines an object ID and a body ordinal. Use marks within the same batch. Re-export after editing the model.
- `operations.csv` links each operation to its part and layer. Filter by `exported` before importing. Depth is positive down from face A. Dimensions and coordinates are in millimetres, regardless of display units.
- `setup.pdf` lists marks, reference frames, dimensions, operation depths and warnings.
- `parts/*.dxf` uses millimetres, closed polylines and circles. Each layer encodes the face, role and depth. For example, `A_POCKET_D6MM` identifies a 6 mm pocket.
- `parts/*.svg` uses the same names for groups and has a physical size at 1:1. Its downward Y coordinate equals part height minus local Y.

Viewed from face A, X points right and Y points up. The manifest origin is the lower-left corner of the bounding box on face B. The three axes are unit vectors in project space. Face A lies at local Z equal to the finished thickness. The first two size components give the vector canvas dimensions.

Use the vectors as nominal geometry in external CAM. Check import scale, orientation, stock, tool offsets and operation depths there. BenchUp generates no machine commands.
