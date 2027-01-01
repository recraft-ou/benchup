"""Bake editable assembly dimensions into BenchUp's stock starter projects.

Run from the repository root after editing a starter. Each coefficient is
the displacement of a vertex per unit change in the overall dimension.
Equal coefficients translate a part. Moving just one end extends it while
preserving stock thickness, joint shoulders, overhangs and cutout profiles.
The saved projects carry the rules, independent of file and part names.
"""
import collections
import gzip
import json
from pathlib import Path

# Exterior dimension handles (part names in X, Y, Z order) and minimum
# spans in mm for the existing fixed stock, joints and repeated parts.
MODELS = {
    "birdhouse": (["Roof", "Roof"], [120, 120]),
    "box": (["Lid", "Lid"], [40, 40]),
    "side-table": (["Top", "Top"], [160, 160]),
    "bookshelf": (["Top", "Side", "Side"], [80, 60, 160]),
    "wine-rack": (["Neck cradle", "Side panel", "Side panel"], [286, 100, 190]),
    "step-stool": (["Lower tread", "Base side", "Upper side"], [100, 210, 240]),
    "tool-tote": (["Base", "Base", "Handle support"], [140, 130, 175]),
    "coat-rack": (["Shelf", "Shelf"], [250, 130]),
    "workbench": (["Top", "Top", "Leg"], [300, 300, 420]),
    "armchair": (["Seat slat", "Armrest", "Back post"], [200, 210, 560]),
    "trellis-planter": (["Long panel", "End panel", "Trellis post"], [380, 160, 800]),
    "bed-frame": (["End rail", "Side rail", "Head post"], [360, 1660, 530]),
}


# Keep the boards as independent stock and joinery targets. Only their
# Outliner parents change. Single boards stay directly accessible.
GROUPS = {
    "birdhouse": {"Walls": ["Back", "Side", "Front"]},
    "box": {"Walls": ["Side", "End"]},
    "side-table": {
        "Legs": ["Leg"], "Aprons": ["Apron"], "Stretchers": ["Shelf stretcher"],
    },
    "bookshelf": {
        "Sides": ["Side"], "Base": ["Bottom", "Plinth"], "Shelves": ["Shelf"],
    },
    "wine-rack": {
        "Sides": ["Side panel"], "Neck cradles": ["Neck cradle"],
        "Bottle cradles": ["Bottle cradle"],
    },
    "step-stool": {
        "Sides": ["Upper side", "Base side"], "Rails": ["Cross rail", "Rear rail"],
        "Treads": ["Upper tread", "Lower tread"],
    },
    "tool-tote": {
        "Walls": ["End panel", "Side panel"], "Handle": ["Handle support", "Grip"],
        "Dividers": ["Long divider", "Short divider"],
    },
    "coat-rack": {
        "Brackets": ["Shelf bracket"], "Hooks": ["Peg", "Peg tip"],
    },
    "workbench": {
        "Legs": ["Leg"], "Rails": ["Rail"], "Stretchers": ["Stretcher"],
    },
    "armchair": {
        "Legs": ["Front leg", "Back post"], "Seat frame": ["Seat rail", "Side rail"],
        "Armrests": ["Armrest"], "Seat slats": ["Seat slat"], "Backrest": ["Back slat"],
    },
    "trellis-planter": {
        "Posts": ["Trellis post", "Corner post"], "Long panels": ["Long panel"],
        "End panels": ["End panel"], "Bottom cleats": ["Bottom cleat"],
        "Floor slats": ["Floor slat"], "Trellis rails": ["Trellis rail"],
        "Trellis uprights": ["Trellis upright"],
    },
    "bed-frame": {
        "Posts": ["Head post", "Foot post"], "Rails": ["Side rail", "End rail"],
        "Headboard": ["Headboard panel"], "Slat supports": ["Slat support"],
        "Center support": ["Center beam", "Center leg"], "Bed slats": ["Bed slat"],
    },
}


def group_boards(model, m):
    objects = m["objects"]
    assigned = set()
    for name, parts in GROUPS[model].items():
        ids = sorted(o["id"] for o in objects.values() if o["name"] in parts)
        assert len(ids) > 1 and assigned.isdisjoint(ids), (model, name)
        assigned.update(ids)
        # Re-baking a starter should preserve existing group IDs.
        group = next((o for o in objects.values() if o["name"] == name), None)
        if group is None:
            m["next_id"] += 1
            key = m["next_id"]
            group = objects[str(key)] = {"id": key, "name": name, "kind": "Group"}
        group["entities"] = ids


def motion(model, part, index, size, lo, point):
    """Return X, Y and Z weights. Coordinates are in mm."""
    x, y, z = point
    width, depth, _ = size
    # Most frames have stock fixed to the near or far end on each axis.
    dx, dy, dz = int(x > width / 2), int(y > depth / 2), 0
    if model == "birdhouse":
        if part == "Front" and 1 < x < 159:
            dx = 0.5  # Keep the entrance round and centered.
    elif model == "bookshelf":
        dz = int(z > 1000 and part != "Shelf")
    elif model == "wine-rack":
        if part == "Side panel":
            dz = int(z > 0)
        else:
            # Preserve each curved bottle seat. Move the three columns together.
            if 20 < x < 320:
                dx = (1 + 2 * round((x - 72) / 98)) / 6
            dz = 0.75 if lo[2] > 100 else 0.25
    elif model == "step-stool":
        # Both risers grow equally. Keep the rails against the tread undersides.
        dy = 0 if y < 100 else 1 if y > 350 else 235 / 455
        dz = 0 if z == 0 else 0.5 if z <= 195 else 1
    elif model == "tool-tote":
        if part == "Short divider":
            dx = (index + 1) / 3
            dy = 0.5 if y > 50 else 0
        if part in ("Long divider", "Handle support", "Grip"):
            dy = 0.5
        if part == "Handle support":
            dz = int(z > 12)
        elif part == "Grip":
            dz = 1
    elif model == "coat-rack":
        if part in ("Peg", "Peg tip"):
            dx = (index + 0.5) / 5
            dy = 1
    elif model == "workbench":
        dz = int(z >= 750)
    elif model == "armchair":
        dz = int(z > 0)
        if part == "Seat slat":
            # Six slats grow equally, keeping the five 8 mm slots.
            dy = (5 - index + int(y > lo[1])) / 6
    elif model == "trellis-planter":
        if part == "Floor slat":
            dx = (index + int(x > lo[0])) / 7
        if part == "Trellis upright":
            dx = (index + 1) / 6
        if part == "Trellis rail":
            dz = (index + 1) / 5
        elif part in ("Trellis post", "Trellis upright"):
            dz = int(z > 390)
    elif model == "bed-frame":
        if part in ("Center beam", "Center leg"):
            dx = 0.5
        if part == "Center leg":
            dy = 0.75 if lo[1] > 1000 else 0.25
        if part == "Bed slat":
            dy = (14 - index) / 14
        # The mattress platform, base rails and footboard stay put.
        if part == "Head post":
            dz = int(z > 0)
        if part == "Headboard panel":
            dz = (z - 380) / (920 - 380)
    return dx, dy, dz


def bake(model, handles, minimum):
    path = Path("assets/start") / (model + ".bup")
    doc = json.loads(gzip.decompress(path.read_bytes()))
    m = doc["model"]
    vertices = {int(k): v["position"] for k, v in m["vertices"].items()}
    edges = {int(k): (v["a"], v["b"]) for k, v in m["edges"].items()}
    parts = collections.defaultdict(list)
    for obj in sorted(m["objects"].values(), key=lambda o: o["id"]):
        board = [e for e in obj["entities"] if e in edges]
        if board:
            parts[obj["name"]].append(board)

    def ids(board):
        return sorted({v for e in board for v in edges[e]})

    def coord(v, axis):
        return vertices[v][axis]

    def handle(board, axis):
        # Prefer a long, exposed edge on the front, top or right side.
        def score(e):
            a, b = (vertices[v] for v in edges[e])
            return (round(abs(a[axis] - b[axis]), 6), a[0] - a[1] + a[2], -e)
        return max(board, key=score)

    rules = {}
    if model == "bookshelf":
        boards = parts["Bottom"] + parts["Shelf"] + parts["Top"]
        faces = [(min(vertices[v][2] for v in ids(b)), max(vertices[v][2] for v in ids(b)))
                 for b in boards]
        gap = (faces[-1][0] - faces[0][1] - sum(b - a for a, b in faces[1:-1])) / (len(boards)-1)
        bottom = faces[0][1] + gap
        for board, (a, b) in zip(boards[1:-1], faces[1:-1]):
            for v in ids(board):
                vertices[v][2] = round(vertices[v][2] + bottom - a, 12)
            bottom += b - a + gap
        rules[handle(boards[2], 0)] = {"equal_spacing": [handle(b, 2) for b in boards]}

    limits = [(min(vertices, key=lambda v: coord(v, i)), max(vertices, key=lambda v: coord(v, i)))
              for i in range(3)]
    size = [round((vertices[b][i] - vertices[a][i]) * 1000, 6) for i, (a, b) in enumerate(limits)]
    moves = [collections.defaultdict(list) for _ in handles]
    for name, boards in parts.items():
        for index, board in enumerate(boards):
            points = {v: tuple(round(t * 1000, 6) for t in vertices[v]) for v in ids(board)}
            lo = tuple(map(min, zip(*points.values())))
            for v, point in points.items():
                weights = motion(model, name, index, size, lo, point)
                for axis, table in enumerate(moves):
                    if not weights[axis]:
                        continue
                    delta = [0, 0, 0]
                    delta[axis] = weights[axis]
                    if model == "birdhouse" and axis == 1 and point[2] > 100:
                        delta[2] = 0.25  # Follow the roof pitch at the rear.
                    table[tuple(delta)].append(v)

    lengths = {}
    for axis, part in enumerate(handles):
        variable = ["Width", "Depth", "Height"][axis]
        if model == "bed-frame" and axis == 2:
            variable = "Headboard height"
        lengths[variable] = round(size[axis] / 1000, 9)
        edge = handle(parts[part][-1 if part in ("Side", "Side panel", "Head post", "Leg",
                                                 "Upper side", "Base side", "Back post",
                                                 "Trellis post", "Handle support") else 0], axis)
        assert edge not in rules
        rules[edge] = {"overall": {
            "variable": variable, "axis": axis, "limits": limits[axis],
            "minimum": minimum[axis] / 1000,
            "moves": list(moves[axis].items()),
        }}
    group_boards(model, m)
    m["constraints"] = rules
    m["length_variables"] = lengths
    path.write_bytes(gzip.compress(json.dumps(doc, separators=(",", ":"), ensure_ascii=False).encode(), mtime=0))


if __name__ == "__main__":
    for key, (handles, minimum) in MODELS.items():
        bake(key, handles, minimum)
