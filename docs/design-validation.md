# Design validation

Blank projects and templates open in **Design** with **Parts** selected. Choose **Checks** beside **Parts** at the top left of the viewport, before the camera views. A red circle with a cross appears for open errors and an amber triangle for open warnings. Hover over **Checks** in either view to see the counts. The application menu also offers **Check project**. To try an example, start a blank project, open **Checks** and choose **Insert Hall bench**.

## Inspect a finding

Dashed red edges identify boards with open findings, including notes and manual reviews. With **Select**, hover over a board to highlight all its related rows. Hover over a row or a numbered marker to highlight all boards involved in that finding. Hovering keeps your selection and its details in place.

Click an edge or face to give just that board a solid blue outline and a blue tint. Click the same board again to cycle through its findings, or click empty space to clear the highlight.

To highlight all boards involved in a finding, choose it in the list or click its number on the model. The line from each number is dashed where it passes behind another board. A number behind a board appears translucent until you hover over it.

Search by issue or affected part. Drag to orbit, Shift-drag to pan and scroll to zoom. Checks uses the same orbit origin and navigation settings as Parts. The axis compass at the bottom right shows the current orientation. Right-click the model for **X-Ray**, **Markers** and **Fit**. **Isolate** limits the view to the affected boards without changing saved visibility. In **Model**, choose **Exploded view** to separate the boards while keeping markers attached to them. Choose **Reassemble** or press Esc to return to the assembled view. The dimensioned section stays in the right sidebar.

The list groups errors, warnings and notes. For example, two apron tenons may overlap inside the same leg. The diagram shows the measured overlap. Select a correction and choose **Preview fix** to compare **Before** and **After**. The model and the sidebar diagram both show the proposed change.

- **Apply fix** records one undoable edit. **Cancel** leaves the model unchanged.
- **Revert fix** is available when the selected correction is the most recent edit. Use regular Undo and Redo for other history navigation.
- **Set aside for this project** leaves a warning or note in the report. Use **Reopen finding** to review it again.
- To edit a board by hand, click its name under **Affected parts** or return to **Parts**.

## Scope

The checks cover visible board objects, tenon interference inside a common receiver, machining failures, oversized roundovers, possible overlaps without a joint, missing stock and insufficient stock thickness. Group loose geometry into individual boards before checking it. Stock suggestions use the project definitions and workshop catalog.

Overlap warnings compare bounding boxes, so inspect rotated or shaped parts before acting. The section drawings illustrate the reported measurements. Check dimensions on the workpiece before machining. A partial scan is flagged in the report. The model shows up to 48 nearby markers at once. The list remains available when markers would overlap.

Review grain movement, fastener travel and assembly order by hand. Choose **View report** in the **Project check** footer at the bottom of the left sidebar to revisit any item, see the scope of the checks or **Save report** as a text file. Project decisions are included in the saved document.
