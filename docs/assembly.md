# Assembly

[Documentation](README.md) · [Controls](controls.md)

Press **4** to open **Assembly**. A blank project opens with an empty viewport. Create parts in **Design**, then return to **Assembly** to fit hardware.

## Add, edit and remove assemblies

- **In project** lists each saved assembly, including separate rows for a handle and hinges attached to the same lid. The hardware total, linked hole count and CSV reflect saved fittings.
- Choose **+** beside **Assemblies** to open the searchable library. Choose a handle, square knob or hinges, or set up a door, drawer or shelf. You can click a step title to navigate. **Add assembly** in **Placement** saves the assembly and its linked holes together. It appears immediately under **In project**. **Cancel** leaves the project unchanged.
- Choose **Edit** on a saved row to open **Placement** with its current settings. Click **Model** or **Parts** to change the product or boards. Choose **Apply** to update that assembly and its linked holes, or **Cancel** to leave the project unchanged.
- Choose **Remove** on a saved row. Review the hardware, linked holes and motion that will be removed. Choose **Remove from project** to confirm. The wood and other assemblies stay in place. Use **Undo** to restore the assembly.

Use **Hardware** and **Drilling** above the viewport to switch between the model and the drill template. The camera views, **Interact**, **Orbit** and **Position** appear only in the model. When a template covers multiple mounting faces, choose a face in the inspector. Switching views preserves the active edit.

## Open a lid vertically

Open **Box with lid** and press **4**. The starter includes two rear hinges. Choose **Interact** and click the lid to open it to 90°. The minimum box width is 84 mm to fit both hinges. Drilling is off so you can resize the box first. To add the holes, select the hinges, choose **Edit**, enable **Create linked holes in Shaping** and choose **Apply**.

To fit a new lid in your own project, select a horizontal board and choose **+** beside **Assemblies**, then **Lift a lid**.

1. In **Model**, choose a hinge.
2. In **Parts**, check the lid and select the fixed panel directly below the desired hinge edge. Hover over a wall or its card to identify it. Selecting the back panel lifts the front of the lid.
3. In **Placement**, set the travel limit to **90°**, choose the hinge quantity and adjust the distance from each end. Clear **Create linked holes in Shaping** if you only want the hardware. Choose **Add assembly**.

With **Interact**, a light tint and hand cursor identify the part under the pointer. Click the lid to open or close it, or drag it up and down to adjust the angle. Choose **Orbit** to rotate the view. Choose **Edit** on the saved row to change the hinge placement. You can also use the steps under **Configuration** to adjust the opening and hinges, inspect the drilling template and check clearance. For changes made in the sidebar, use **Apply** or **Cancel** in the inspector.

The guide uses boards aligned with the model axes and a fixed panel directly below the chosen edge. The four edge choices describe the closed box in the model’s front view. Orbiting does not change them.

## Fit hardware

Drag the 3D preview to orbit, Shift-drag to pan, and scroll to zoom. Double-click to reset the preview. The fit icon appears on the product preview after you change the view. The product and the project each remember their own viewing angle and zoom. These controls also work in the catalog editor.

The **Model** step shows the selected hardware on its own. Choose **Manage hardware** to open Settings over the wizard. Close Settings to return to the same step. In **Parts**, hover over a board in the preview to find it in the list, or hover over a row to locate the board in 3D. Click either to select it. In **Placement**, the coral outline and arrow show the selected mounting face, cabinet front or hinge edge. Exposed hardware appears solid. The portions behind the wood appear translucent with dashed edges. A curve or line shows the travel limit. Changing the price updates the estimate. Cancel to leave the project unchanged.

1. Make each board a separate part in Design. Group the drawer front, box and sides so they travel together. Make linked instances unique before cutting mounting holes.
2. Click **+** beside **Assemblies**. Search by model or finish, or choose a task from the illustrated menu. Under **Model**, select a product and click **Continue**.
3. In **Parts**, select a piece for each position. A green check on a tab confirms the assignment. A handle needs just one piece, so you can select it directly from the list or the model. If you choose **Continue** or click **Placement** with missing parts, a warning marks each unassigned position and the first one opens. For hinges, choose the fixed panel. For slides and pins, select both side panels. Use the drawer group as the sliding part.
4. In **Placement**, choose the **Mounting face** for a handle or the cabinet front direction for other hardware. The templates assume vertical Z and boards aligned with the model axes. Choose the mounting edge and adjust the dimensions in millimetres. Check the unit price in the project currency.
5. Choose **Add assembly**, then **Drilling** in the viewport. Switch between parts in the inspector and hover over a hole to see its size and offsets from the upper left. Verify every template against the actual hardware before machining.
6. To change its model, parts or placement, choose **Edit** on its row under **In project**. Choose **Apply** to accept changes or **Cancel** to leave the fitting as it was.

With **Create linked holes in Shaping** enabled, the fitting creates regular Drill operations. Choose **Inspect in Shaping** to find them. From a linked hole, choose **Edit fitting** to return to its owner. Applying new offsets moves the hole pattern. Clearing the checkbox and applying removes the holes while keeping the fitting. Independent Drill operations remain individually editable.

### Position hardware in the viewport

Choose **Position** after **Orbit**. Use the magnet menu in the top bar to choose snap targets. The same settings apply in Design and Assembly. Drag a visible fitting directly on the model. Orbit or open the moving part first if the hardware is hidden. Drag a handle or knob across its mounting face, an end hinge along the hinge edge, a slide up or down, or a shelf pin along the depth of the shelf. Lid hinges and shelf pins keep matching offsets at both ends.

The diagram and fields in the sidebar follow the drag. Choose **Apply** to save the placement and update linked holes, or **Cancel** to restore the previous placement. To change the unit price, choose **Edit → Placement** on the fitting’s row.

### Position a handle

1. For a lid, choose **Top** for the upper surface or **Bottom** for the underside. Select **Horizontal** for left to right or **Vertical** for front to back.
2. Click or drag in the flat view below the 3D preview. The dashed guides snap each axis to the center. Drag in the 3D view to orbit.
3. For each axis, choose an edge and enter the distance to the nearest mounting hole in millimetres. For example, choose the left edge and enter **35 mm**, then click the middle button on the depth row to center the handle from front to back.
4. With the center as reference, positive offsets move the handle right and up (toward the back on a lid). Click the middle button again to reset that axis to zero.

After adding a handle or knob, select it under **In project**. In the right sidebar, **Placement** offers the same positioning controls and draggable diagram as **Edit → Placement**. Choose the mounting face and alignment, enter the offsets or drag the handle. The main viewport previews the change. On a hinged lid, use **Closed** and **Open** to check both positions. Choose **Apply** to move the hardware and its linked holes together, or **Cancel** to restore the saved placement.

For lid hinges, choose **Configuration → Hinges** to reach **Placement**. Drag either end marker to change the inset on both sides. Drawer slides and shelf pins also use symmetric end offsets. Door hinges have separate top and bottom offsets.

## Manage the hardware catalog

Choose **Manage hardware** in Assembly or open **Settings → Materials & estimates → Hardware**. Search the catalog or select a family. Use **+ Add** for a new model. The pencil edits a model and the trash icon asks for confirmation before deleting it. **Restore defaults** replaces the entire local catalog with the original nine models.

The catalog is saved on this device. Each fitting keeps a copy of its specification and price. A catalog edit or deletion leaves existing projects unchanged. To use an updated product on a placed fitting, open the fitting and choose its new catalog entry.

## Preview and cost

Assembly shows the joints, routed edges and drilled holes on each board, even if you left another board open for editing. These features move with the board during playback.

Choose the door or a drawer in **Assemblies**, then choose **Test motion**. Press **Play**, drag the moving part with **Interact** or use the slider. Choose **Orbit** to rotate the view, hold Shift while dragging to pan, or scroll to zoom. Use **Camera → Fit model to view** in the top bar to frame the current pose. The display, units, grid and sidebar controls are in the same row as in Design. **Tab** hides and restores both sidebars. The preview leaves the model in its closed position.

Playback stops at the first detected contact. The check samples visible board and pull bounds every half degree or half millimetre. Shaped parts may trigger early warnings. Fine features, other hardware and simultaneous motions may be missed. Test clearances with the actual parts.

For a hinged door, choose **Fit 90° restrictors** to apply a shorter swing and add one clip per hinge. The hardware CSV combines identical products at the same price and counts slides by the pair. In Assembly, open the project menu and choose **File → Export → Export hardware CSV**. Review costs in Estimate. Only saved fittings on visible parts contribute to the totals.
