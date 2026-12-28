# One-sided CNC preparation

Open **CNC** from **Cut list** or the top bar. To prepare a subset, select the boards in Design or Cut list before opening CNC, then enable **Selection only**. An empty selection gives an empty batch. Neighbouring parts still participate in joinery and profile evaluation.

In **3D view**, drag to orbit the batch, click a board to inspect it, or double-click empty space to reset the view. The highlighted body matches the drawing and operations. Picking a body hidden by the search clears the filter. The viewing angle is saved separately from Design.

Press **Ctrl+F** or **Cmd+F** to search **Parts** by name, object number (for example, `#186`) or CNC mark. Design, Cut list and CNC share the search field. Filtering rows keeps the batch unchanged. Right-click a row to copy the part ID or finished dimensions, or select the source object in Design.

Each row represents one connected body in one occurrence. Select a row to inspect its dimensions, stock, grain, local axes and operations. The numbered markers on the drawing match the rows in **Operations**. Hover over a row to highlight its path. On crowded drawings some markers are hidden to keep the geometry visible. Expand **Reference frame** for the origin and axes in project space. Dimensions, markers and colors appear only in the preview.

A confirmed model drill uses its circular diameter. For an inferred opening, choose **Confirm inferred diameter** to use an exact circle or **Keep polygon** to retain its straight segments. Save the project to keep these decisions.

Check the ready count at the bottom of the right sidebar before choosing **Export CNC ZIP**. The batch retains excluded parts for review. Only ready parts have vector files. Resolve stock discrepancies, invalid solids, failed features or cuts requiring another setup in the model. A batch with no ready parts contains reports only.

## Exchange format v1

- `job.json` identifies the project, selection, occurrences, body marks, source and evaluated face IDs, joint members, stock and operations. The mark combines an object ID and a body ordinal. Use marks within the same batch. Re-export after editing the model.
- `operations.csv` links each operation to its part and layer. Filter by `exported` before importing. Depth is positive down from face A. Dimensions and coordinates are in millimetres, regardless of display units.
- `setup.pdf` lists marks, reference frames, dimensions, operation depths and warnings.
- `parts/*.dxf` uses millimetres, closed polylines and circles. Each layer encodes the face, role and depth. For example, `A_POCKET_D6MM` identifies a 6 mm pocket.
- `parts/*.svg` uses the same names for groups and has a physical size at 1:1. Its downward Y coordinate equals part height minus local Y.

Viewed from face A, X points right and Y points up. The manifest origin is the lower-left corner of the bounding box on face B. The three axes are unit vectors in project space. Face A lies at local Z equal to the finished thickness. The first two size components give the vector canvas dimensions.

Use the vectors as nominal geometry in external CAM. Check import scale, orientation, stock, tool offsets and operation depths there. BenchUp generates no machine commands.
