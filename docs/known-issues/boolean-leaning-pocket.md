# Known issue: solid booleans fail on a leaning wall with a pocket

`Model::boolean_solids` (`crates/benchup-core/src/solids.rs`, BSP in `csg.rs`) rejects some valid inputs with
**"The result cannot form a valid closed solid at this precision"**. It shows up in the Union, Intersect, Trim and Split
tools, in the app and in the agent tools (`union`, `intersect`, `trim`, `split`). Found 2026-12-06 while cutting a
Scandinavian saddle-notch (dalaknut) corner; not fixed.

## Reproduce

```sh
python3 docs/known-issues/boolean-leaning-pocket/repro.py target/release/benchup
```

It draws two logs from `lower_log.jsonl` and `upper_log.jsonl` (both closed: `check_model` reports no open solid), then
tries all four operations; each fails. Both logs also work on their own with a plain box (checked with `trim`).

- **lower log:** a 152.4 x 220 mm log profile (flat top, 45 deg bottom bevels, a 50.8 x 12.7 mm groove along the
  underside), 5.9 m long, uncut.
- **upper log:** the same profile, 6.7 m long, crossing the lower log at right angles. Where it crosses, its lower half
  is cut to a trapezoid tongue whose two sides lean 12.7 mm over 110 mm (about 6.6 deg), with a pocket cut into the
  tongue's underside, 55 mm high and 119 mm long.

## What was ruled out

| Variation | Result |
| --- | --- |
| tongue with leaning walls, **no pocket** | works; result identical to build123d (30 faces, 4.1436 m2) |
| tongue with the pocket, **vertical walls** (lean 0) | works |
| tongue with the pocket, lean 6 mm or 12.7 mm | fails |
| a pocketed box inside a box (no lean) | works |
| shorter logs (0.4 m, 1.5 m) | fails the same way |
| pocket end 1 mm short of or 1 mm past the other log's face; pocket top 160 mm; pocket wider than the tongue | fails |
| upper log shifted 0.001 / 0.01 / 0.1 mm | fails ("details smaller than the model precision" at 0.001) |

So it is not coincident faces, the length, or the pocket size: it needs the leaning planes together with the
pocket, and the error comes from the check that validates each result piece (`next.solid_volume(id)` in `boolean_solids_in_scope`); I did not find the underlying cause.

## Workaround

Trim with the tongue only (no pocket), then `union` the bump as a separate pad: 5 mm embedded in the floor and 0.5 mm
inside the leaning walls so no faces coincide. The result matched the exact boolean (same 30 faces, same area).
