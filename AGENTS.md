# Persistent options and settings

Every future user-facing option, setting, tool choice, and expandable section throughout the app must remember its last state across reloads and app restarts. This applies to toolbars, menus, dialogs, and panels as well as the right sidebar. Persistence is part of implementing a control, not a separate follow-up task.

- Use the shared preferences in `crates/benchup-app/src/sidebar.rs`. Put display options in the serialized `DisplaySettings`; put other user preferences in `InspectorPreferences` and include them in capture/restore.
- Dock sidebar sections as described in Sidebar sections below, and use `inspector_section` for disclosures inside them. For custom `CollapsingHeader` disclosures, use `restored_header_open` and `remember_section`; for `CollapsingState`, use `restore_section` and `remember_section`. Supply a stable, unique key. Keys must not depend on display titles, section order, or docked/floating layout.
- Keep preference loading compatible with older saved data using defaults for added fields. Preserve existing section order and append new sections.
- Keep model-specific state, such as tag visibility and entity assignments, in the document; do not apply those values to unrelated projects.
- Save changes through `persist_inspector_changes` so preferences survive immediate reloads, without requiring a model edit or waiting for framework autosave.
- Add regression coverage for newly persisted controls, defaults, and restoration where appropriate, including changes saved without a model edit.

# Website URLs

Keep all public website URLs under `https://zerobuck3d.github.io/benchup/`. Do not synchronize README or website links with the checkout repository, GitHub Pages configuration, or custom domains.

# Commit signing

Sign every commit. If signing fails, resolve the signing error before committing.

# Release workflow

Whenever the user asks to deploy, treat it as a request to push a new version tag and follow this release workflow. Unless the user specifies a version or bump type, increment the patch version.

Whenever the user asks to push a new version tag:

1. Prepare user-facing release notes for the new version in `assets/release-notes.json` first, using the changes since the previous release. Keep releases newest first, preserve older entries, and include the version, release date, title, and categorized changes. This file powers Help → Release notes and the GitHub Release description.
2. Update the workspace version and lockfile as needed. Check release metadata with `python3 scripts/desktop_release.py version --tag vX.Y.Z`, and preview the published text with `python3 scripts/desktop_release.py notes --tag vX.Y.Z`.
3. Do not start local builds, compilation commands, tests, packaging-helper tests, or benchmarks for a deploy request. This includes `cargo build`, `cargo run`, `cargo check`, `cargo test`, and `trunk build`. Desktop and browser builds, tests, and packaging belong in GitHub Actions, using `.github/workflows/build.yml` and `.github/workflows/pages.yml`.
4. Reuse the existing README and website screenshots on deployment. Regenerate screenshots only when the user explicitly requests a refresh; screenshots are not a release prerequisite.
   - When a screenshot refresh is requested, use `python3 -B scripts/capture_readme_desktop.py` with an existing desktop executable, without compiling. Capture the example project as a 1920 × 1080 JPEG and visually verify that all modals and popups are closed. Keep the README and GitHub Pages screenshot (`assets/screenshots/benchup.jpg`) synchronized, including the visible image and Open Graph, Twitter, and structured-data references in `site/index.html` with its actual dimensions. Verify that `scripts/stage_site.py` copies the image into the published site.
5. Commit and push release notes, version changes, and other changes intended for that release. Deployment sends these changes to GitHub; it must not start another local build or test run.
6. After the release files have been pushed successfully, create and push the matching version tag. Never push the tag before its release notes and release changes.
7. For every deploy request, monitor the tag’s **Build releases** run and the subsequent **Deploy GitHub Pages** run through completion. Track the release version and commit across retries. Give progress updates while work continues.
8. If a deployment job fails, inspect the failed steps and logs. Follow automatic infrastructure retries and retry transient failures as needed. For code or workflow failures, fix the cause, sign and push the necessary commits, and run the affected pipeline on the corrected revision. Keep builds and tests in GitHub Actions. If the fix requires a new tagged build, repeat the release workflow with the next patch version and preserve published tags. If only Pages failed, retry the website deployment for the intended release.
9. Continue monitoring and fixing failures until deployment succeeds. Verify that the GitHub Release is public with the expected desktop and WebAssembly packages and that the live website serves the intended version. Report the final version and links to the release and workflow runs. If progress requires access, approval, or an external action you cannot perform, report the specific blocker and what remains unverified. Resume when unblocked.

# Compilation checks

Trunk output is saved to `/tmp/ketchup-trunk.log` (started with `trunk serve 2>&1 | tee /tmp/ketchup-trunk.log`). Read this file for the compilation check.

Only at the end of each change, immediately before reporting completion, check the currently running BenchUp process, if one exists, and its associated compiler or development-server output for new compilation errors. Perform this check once per fix, not during intermediate edits. Use the existing process and logs; do not start a new build just for this check. If the output is unavailable, report that the check could not be completed.

# Visual testing

Whenever you visually test BenchUp, always run a headless browser in the background. Keep the browser headless throughout the test.

# Modal actions

In every modal, place the least impactful action (usually Cancel or Close) on the right. Use the shared `Modal` shell in `crates/benchup-app/src/modal.rs`; its footer renders right to left, so declare actions from least to most impactful. For unsaved changes, the visual order is Discard changes, Save, Cancel. Apply this convention to all future modals.

# Inspector tables

All current and future right-sidebar tables use `crate::inspector_table::InspectorTable` with shared columns for headers and rows. Tables fill the available width, cells align to consistent column boundaries and are always vertically centered within each row, and inputs fill their cells. Use minimum column widths with the existing persisted horizontal scroll helpers for wide catalogs; do not introduce standalone `egui::Grid` layouts in the inspector.

- Always vertically center the contents of every table cell, including headers, text, values, and controls. This applies to all current and future tables throughout the app. Use the shared table layout’s default centering; never opt a table into top alignment. Wrapped or multiline content must remain centered relative to the tallest cell in its row.

# Sidebar sections

Whenever you implement content in a sidebar, in any stage, reuse the sidebar, section and area logic from the Design stage. All sections must use the same shared components, so every stage supports reordering, expanding and collapsing, moving sections between sidebars, and custom sidebar layouts with split areas.

- Give each stage its own section enum that implements `DockSection`, keep its layout in its own `SidebarLayout`, draw its contents through `SectionContents`, and show both sidebars with `SidebarLayout::show_stage_sidebars`, all from `crates/benchup-app/src/inspector_docking.rs`. Do not fill side panels with standalone `egui::Panel` contents or hand-built stacks of `inspector_section` disclosures.
- Save each stage's layout in its own `InspectorPreferences` field, such as `cut_list_sidebar`, restored with `SidebarLayout::restore_stage` and captured with `saved()`, so that a stage's layout never changes Design's or another stage's. Section keys must be unique across the app. Add new sections at the end of `DockSection::SECTIONS` with a default side, and keep retired variants for older saved layouts, as Design does with `Fasteners`.
- Keep the sidebar widths shared with Design through `left_inspector_width` and `inspector_width`. Docked sidebars have no fixed footer, so place actions inside the section they belong to or in its header menu.

# Project names

- “BenchUp” (formerly “KetchUp” / “Ketchup app”) refers to the existing Rust desktop/WebAssembly client at this repository root.
- “Ketchup Server” refers to the separate PHP repository at `/home/dcoulombe/dev/ketchup-server`. When the user names Ketchup Server, scope the work to that directory and read `/home/dcoulombe/dev/ketchup-server/AGENTS.md`.

# Application language

English is the source language for all user-facing application text, even when the user requests features or changes in any language. Display text in the user's selected application language through the existing translation system. This includes section titles, menus, controls, tooltips, notifications, and errors. Preserve stable internal preference keys and saved-project compatibility when translating visible text.

- Every new or changed user-facing label must be translatable. Use the existing `tr!` message lookup with a stable catalog key instead of hard-coded display text.
- Reuse an existing message key when appropriate; otherwise add the English source message to `assets/i18n/en_US.json` and corresponding translations to every supported language catalog in `assets/i18n/`. Keep named placeholders and plural forms consistent across catalogs.

# PDF export header

All PDF exports, current and future, must use the shared header in `crates/benchup-app/src/pdf_header.rs`, based on Time & Cost Estimates: the bundled BenchUp logo and brand, report type, project name, generation date, and separator on every page. Keep body content below `body_top`; preserve page size, orientation, readability and existing transparency. Do not introduce a separate PDF header implementation.

# GPU viewport rendering

Always prioritize GPU rendering for anything displayed in the viewport. This is a standing requirement for existing viewport optimizations and every future viewport feature, on both desktop and web.

- Prefer retained GPU buffers, instancing, shaders, and cached render passes for geometry, edges, shadows, grids, selection and hover highlights, endpoint handles, previews, guides, gizmos, text, and other viewport overlays.
- Handle camera projection, visual clipping, shading, and repeated drawing on the GPU wherever supported. Update uniforms, interaction textures, and small geometry deltas instead of rebuilding or projecting the entire scene on the CPU each frame.
- Keep CPU work focused on authoritative model operations, topology, layout, and preparing incremental GPU data. Avoid generating large per-frame CPU meshes or individual UI shapes for dense viewport geometry and overlays.
- Preserve the GPU path when adding tools, display modes, and editing previews. Use a CPU fallback only when correctness or backend limitations require it; keep its cost bounded and document the reason.
- Verify viewport changes on large scenes such as Rooftop, including interaction and selection costs, using hardware GPU rendering on the relevant desktop and browser backends. Follow the existing build and compilation-check rules when validating changes.
