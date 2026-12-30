"""Buildings and landmarks as 3D models, rendered from the isometric camera.

Each model gives two pictures. In the first one red is the material and green is
the tone, from dark to light, so that the client can give it the colours and the
light of a region. The second one tells how the model turns: red to the right,
green up and blue to the viewer. Lanterns light it by that.

A cell is 1 along x (to the lower right) and y (to the lower left). Heights are
in map units, as they show on the screen. Two pixels are one map unit.

Everything has the size it needs beside a person, who is `PERSON` units tall.
"""

import math
from pathlib import Path

import numpy as np
from PIL import Image

PIXELS = 2  # for each map unit along a side
FINE = PIXELS * 2  # samples for each map unit along a side
PERSON = 48.0
UP = 1 / (32 * math.sqrt(2) * math.cos(math.radians(30)))  # cells in a unit
# From the upper left, over the front left wall.
SUN = np.array([-0.52, 0.42, 0.74])
SUN /= np.linalg.norm(SUN)
VIEW = np.array([1, 1, math.sqrt(2) * math.tan(math.radians(30))])
VIEW /= np.linalg.norm(VIEW)
RIGHT = np.array([1, -1, 0]) / math.sqrt(2)
ABOVE = np.cross(VIEW, RIGHT) * -1
ABOVE *= np.sign(ABOVE[2])

# The materials, in the order that src/buildings.rs has their colours.
(PLASTER, TIMBER, STONE, PAPER, ROOF, RIDGE, LACQUER, BLACK, WHITE, WOOD, GOLD) = range(
    11
)
STEP = 20  # between two materials


def smooth(a, b, v):
    t = np.clip((v - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def noise(x, y, salt=0):
    """From 0 to 1, once for each whole number."""
    v = np.sin(np.floor(x) * 127.1 + np.floor(y) * 311.7 + salt * 74.7) * 43758.5453
    return v - np.floor(v)


class Model:
    def __init__(self, wide, high, origin, grow=1.0):
        """`origin` is where the middle of the ground is in the picture, from its
        upper left corner. All parts become `grow` times as large around it."""
        self.w, self.h, self.origin = wide, high, origin
        self.grow = grow
        self.dense = FINE * max(grow, 1.0)
        self.parts = []

    def grid(self, pos, mat, bias=0.0, keep=None, flip=False, bump=None):
        """A surface: points with a height, one beside the other in rows."""
        pos = np.asarray(pos, float) * self.grow
        real = pos * [1, 1, UP]
        n = np.cross(np.gradient(real, axis=0), np.gradient(real, axis=1))
        n /= np.linalg.norm(n, axis=2, keepdims=True) + 1e-12
        if flip:
            n = -n
        if bump is not None:
            n = n + bump
            n /= np.linalg.norm(n, axis=2, keepdims=True)
        shape = pos.shape[:2]
        keep = np.ones(shape, bool) if keep is None else np.broadcast_to(keep, shape)
        self.parts.append(
            (
                pos[keep],
                n[keep],
                np.broadcast_to(mat, shape)[keep],
                np.broadcast_to(bias, shape)[keep].astype(float),
            )
        )

    def box(self, a, b, mat, bias=0.0, paint=None):
        """The three sides of a box that can be seen."""
        (x0, y0, z0), (x1, y1, z1) = a, b

        def span(p, q, per):
            return np.linspace(p, q, max(2, int(abs(q - p) * per) + 2))

        cells, units = 45 * self.dense, self.dense * 1.3
        X, Y, Z = span(x0, x1, cells), span(y0, y1, cells), span(z0, z1, units)
        for kind in ("left", "right", "top"):
            if kind == "left":
                u, v = np.meshgrid(X, Z, indexing="ij")
                pos = np.stack([u, np.full_like(u, y1), v], 2)
                flip, t, s = True, u, v
            elif kind == "right":
                u, v = np.meshgrid(Y, Z, indexing="ij")
                pos = np.stack([np.full_like(u, x1), u, v], 2)
                flip, t, s = False, u, v
            else:
                u, v = np.meshgrid(X, Y, indexing="ij")
                pos = np.stack([u, v, np.full_like(u, z1)], 2)
                flip, t, s = False, u, v
            b = bias + (paint(kind, t, s) if paint else 0.0)
            self.grid(pos, mat, b, flip=flip)

    def pole(self, c, z0, z1, r0, r1, mat, bias=0.0):
        """An upright round post."""
        w, z = np.meshgrid(
            np.linspace(0, 2 * math.pi, 220),
            np.linspace(z0, z1, int((z1 - z0) * self.dense * 1.3) + 3),
            indexing="ij",
        )
        r = r0 + (r1 - r0) * (z - z0) / max(z1 - z0, 1e-6)
        pos = np.stack([c[0] + np.cos(w) * r, c[1] + np.sin(w) * r, z], 2)
        self.grid(pos, mat, bias)

    def beam(self, pts, rad, mat, bias=0.0, tall=1.0):
        """A round beam through points; `rad` in cells, `tall` its height for its
        width."""
        pts = np.array(pts, float) * [1, 1, UP]
        k = np.linspace(0, 1, len(pts))
        n = (
            int(np.linalg.norm(np.diff(pts, axis=0), axis=1).sum() * 45 * self.dense)
            + 4
        )
        t = np.linspace(0, 1, n)
        c = np.stack([np.interp(t, k, pts[:, i]) for i in range(3)], 1)
        d = np.gradient(c, axis=0)
        d /= np.linalg.norm(d, axis=1, keepdims=True) + 1e-9
        side = np.cross(d, [0, 0, 1.0])
        side /= np.linalg.norm(side, axis=1, keepdims=True) + 1e-9
        up = np.cross(side, d)
        w = np.linspace(0, 2 * math.pi, 90)
        rad = np.broadcast_to(rad, n)[:, None, None]
        ring = (
            side[:, None] * np.cos(w)[None, :, None]
            + up[:, None] * np.sin(w)[None, :, None] * tall
        )
        pos = (c[:, None] + ring * rad) / [1, 1, UP]
        self.grid(pos, mat, bias)

    def render(self):
        pos, nor, mat, bias = (
            np.concatenate([p[i] for p in self.parts]) for i in range(4)
        )
        # What turns away from the viewer is not seen, but it throws shadows.
        W, H = self.w * FINE, self.h * FINE
        sx = (self.origin[0] + (pos[:, 0] - pos[:, 1]) * 32) * FINE
        sy = (self.origin[1] + (pos[:, 0] + pos[:, 1]) * 16 - pos[:, 2]) * FINE
        real = pos * [1, 1, UP]
        depth = real @ VIEW
        lit = self.sunlight(real, nor)
        lum = 0.30 + 0.18 * nor[:, 2] + 0.66 * np.clip(nor @ SUN, 0, 1) * lit + bias

        best = np.full(H * W, -1e9)
        what = np.full(H * W, -1)
        px, py = np.floor(sx).astype(int), np.floor(sy).astype(int)
        for dx, dy in ((0, 0), (1, 0), (0, 1), (1, 1)):
            x, y = px + dx, py + dy
            ok = np.flatnonzero((x >= 0) & (y >= 0) & (x < W) & (y < H))
            at = y[ok] * W + x[ok]
            # The nearest point of each pixel is written last.
            order = np.argsort(depth[ok], kind="stable")
            own = np.full(H * W, -1)
            own[at[order]] = ok[order]
            new = own >= 0
            nearer = np.zeros(H * W, bool)
            nearer[new] = depth[own[new]] > best[new] + (1e-3 if dx or dy else 0)
            what[nearer] = own[nearer]
            best[nearer] = depth[own[nearer]]
        there = (what >= 0).reshape(H, W)
        pick = np.maximum(what, 0)
        tone = lum[pick].reshape(H, W)
        mm = mat[pick].reshape(H, W)
        nn = nor[pick].reshape(H, W, 3)
        zz = np.where(there, best.reshape(H, W), -1e9)

        # Corners and what lies close behind something else get less light.
        dim = np.zeros((H, W))
        turns = [
            (math.cos(a) * r, math.sin(a) * r) for r in (2, 5, 9) for a in range(7)
        ]
        for dx, dy in turns:
            n = np.roll(zz, (-round(dy * FINE), -round(dx * FINE)), (0, 1))
            gap = n - zz
            dim += np.clip((gap - 0.03) / 0.10, 0, 1) * (gap < 0.9)
        tone = tone - 0.30 * np.minimum(dim / len(turns) * 1.6, 1)
        # Paper has a lamp behind it.
        glow = mm == PAPER
        tone[glow] = np.clip(0.74 + bias[pick].reshape(H, W)[glow], 0, 1)

        by = FINE // PIXELS

        def cells(a):
            h, w = H // by, W // by
            return a.reshape(h, by, w, by, -1).swapaxes(1, 2).reshape(h, w, by * by, -1)

        t4, z4, l4, m4, n4 = (cells(a) for a in (there, zz, tone, mm, nn))
        t4, z4, l4, m4 = (a[..., 0] for a in (t4, z4, l4, m4))
        main = np.take_along_axis(m4, z4.argmax(2)[..., None], 2)
        same = t4 & (m4 == main)
        many = np.maximum(same.sum(2), 1)
        first = np.zeros((*many.shape, 4), np.uint8)
        first[..., 0] = main[..., 0] * STEP
        first[..., 1] = np.clip((l4 * same).sum(2) / many, 0, 1) * 255
        first[..., 3] = t4.mean(2) * 255
        n = (n4 * same[..., None]).sum(2) / many[..., None]
        turned = np.stack([n @ RIGHT, n @ ABOVE, n @ VIEW], 2)
        second = np.zeros((*many.shape, 3), np.uint8)
        second[:] = np.clip(turned * 127 + 128, 0, 255)
        first[~t4.any(2)] = 0
        second[~t4.any(2)] = 128
        return first, second

    def sunlight(self, real, nor):
        """1 where the sun reaches a point, and 0 in a shadow."""
        a = np.cross(SUN, [0, 0, 1.0])
        a /= np.linalg.norm(a)
        b = np.cross(a, SUN)
        per = 45 * 1.6
        u, v, d = real @ a * per, real @ b * per, real @ SUN
        u, v = u - u.min() + 3, v - v.min() + 3
        w, h = int(u.max()) + 5, int(v.max()) + 5
        top = np.full(w * h, -1e9)
        at = u.astype(int) + v.astype(int) * w
        np.maximum.at(top, at, d)
        lit = np.zeros(len(d))
        around = [(-1, 0), (1, 0), (0, 0), (0, -1), (0, 1)]
        for dx, dy in around:
            lit += top[at + dx + dy * w] < d + 0.05
        return lit / len(around)


# ---- halls

WALL = 66.0
DOOR = PERSON + 4
EAVES = 32


def steep(shrine):
    """How much a roof rises for each cell that it is deep."""
    return 26.0 if shrine else 19.0


def hall_size(nx, ny, shrine=False):
    """The same as `buildings::hall_size`: width, height, and how far the middle
    of the first cell lies under the upper edge."""
    rise = WALL + min(nx, ny) * steep(shrine) + (28 if shrine else 8)
    return (nx + ny) * 32 + EAVES * 2, int((nx + ny) * 16 + rise + 4), rise + 16


def roof(m, nx, ny, shrine=False):
    """Four slopes that hang through, with corners that rise, under round tiles."""
    over = 0.40
    per = 45 * FINE
    x, y = np.meshgrid(
        np.linspace(-over, nx + over, int((nx + 2 * over) * per)),
        np.linspace(-over, ny + over, int((ny + 2 * over) * per)),
        indexing="ij",
    )
    most = min(nx, ny) / 2 + over
    sides = np.stack([x + over, nx + over - x, y + over, ny + over - y])
    side = sides.argmin(0)
    two = np.sort(sides, 0)
    d, second = two[0], two[1]
    u = np.clip(d / most, 0, 1)
    rise = min(nx, ny) * steep(shrine) + 7
    low = WALL - 5
    corner = np.clip(1 - (second - d) / (0.55 * most), 0, 1)
    z = low + rise * (0.52 * u + 0.48 * u**2.1) + 9 * corner**2.2 * (1 - u) ** 2
    along = np.where(side < 2, y, x)
    # Rows of round tiles run up the slope, and each tile ends in a step.
    rows = 8.0
    f = along * rows - np.floor(along * rows)
    wave = np.sin(f * math.pi)
    lap = d * 11.0
    step = lap - np.floor(lap)
    tilt = np.cos(f * math.pi) * 0.75
    bump = np.zeros((*x.shape, 3))
    bump[..., 0] = np.where(side >= 2, -tilt, 0)
    bump[..., 1] = np.where(side < 2, -tilt, 0)
    own = noise(along * rows, lap, side)
    bias = (wave - 0.6) * 0.16 - 0.16 * (step > 0.86) + (own - 0.5) * 0.09
    bias = bias - 0.20 * (f < 0.10)
    m.grid(
        np.stack([x, y, z + wave * 1.1], 2),
        ROOF,
        bias,
        bump=bump,
    )
    # Ends of the tiles and the thick edge under them.
    edge = z[:, -1], z[-1, :]
    for k, (a, first) in enumerate(((x[:, -1], "x"), (y[-1, :], "y"))):
        s = np.linspace(-5.5, 1.0, 40)
        e, dz = np.meshgrid(edge[k], s, indexing="ij")
        t, _ = np.meshgrid(a, s, indexing="ij")
        far = np.full_like(t, (ny if first == "x" else nx) + over)
        pos = np.stack([t, far, e + dz] if first == "x" else [far, t, e + dz], 2)
        g = t * rows - np.floor(t * rows)
        round_end = (g - 0.5) ** 2 / 0.16 + (dz + 0.6) ** 2 / 5.5 < 1
        mat = np.where(round_end, RIDGE, np.where(dz > -2.4, ROOF, TIMBER))
        rafters = (dz < -2.4) & (np.abs(g - 0.5) > 0.27)
        m.grid(pos, mat, np.where(rafters, -0.26, 0.02), flip=first == "x")

    # Ridges: one along the top, and one down to each corner.
    def height(px, py):
        q = np.sort([px + over, nx + over - px, py + over, ny + over - py])
        v = min(q[0] / most, 1)
        c = max(0, 1 - (q[1] - q[0]) / (0.55 * most))
        return low + rise * (0.52 * v + 0.48 * v**2.1) + 9 * c**2.2 * (1 - v) ** 2

    half = min(nx, ny) / 2
    if nx >= ny:
        ends = (half, ny / 2), (nx - half, ny / 2)
    else:
        ends = (nx / 2, half), (nx / 2, ny - half)
    corners = [
        ((-over, -over), ends[0]),
        ((nx + over, ny + over), ends[1]),
        ((nx + over, -over), ends[1] if nx >= ny else ends[0]),
        ((-over, ny + over), ends[0] if nx >= ny else ends[1]),
    ]
    for (cx, cy), (ex, ey) in corners:
        t = np.linspace(0, 1, 24)
        pts = [(cx + (ex - cx) * i, cy + (ey - cy) * i, 0) for i in t]
        pts = [(a, b, height(a, b) + 2.6) for a, b, _ in pts]
        m.beam(pts, 0.052, RIDGE, tall=1.5)
        # The ridge ends in a raised tile.
        a, b, c = pts[1]
        ball(m, (*pts[0][:2], c + 1.5), 0.075, RIDGE, 0.05)
    a, b = ends
    top = height(*a) + 4.5
    grow = 0.14
    if nx >= ny:
        a, b = (a[0] - grow, a[1]), (b[0] + grow, b[1])
    else:
        a, b = (a[0], a[1] - grow), (b[0], b[1] + grow)
    m.beam([(*a, top), (*b, top)], 0.075, RIDGE, tall=1.7)
    m.beam([(*a, top + 5), (*b, top + 5)], 0.04, RIDGE, 0.08)
    for e in (a, b):
        m.pole(e, top - 3, top + 8, 0.10, 0.045, RIDGE, 0.05)
    if shrine:
        ornaments(m, a, b, top + 6)


def ornaments(m, a, b, z):
    """What only the roof of a shrine has: crossed boards at both ends of its
    ridge, and short logs across it."""
    a, b = np.array(a, float), np.array(b, float)
    along = (b - a) / np.linalg.norm(b - a)
    side = np.array([-along[1], along[0]])
    for end, out in ((a + along * 0.12, -along), (b - along * 0.12, along)):
        for s in (-1, 1):
            low = end - side * s * 0.17
            high = end + side * s * 0.25 + out * 0.05
            m.beam([(*low, z - 9), (*high, z + 21)], 0.032, LACQUER, tall=1.7)
            tip = end + side * s * 0.228 + out * 0.047
            m.beam([(*tip, z + 18.5), (*high, z + 21)], 0.036, GOLD, tall=1.7)
    for t in (0.28, 0.5, 0.72):
        c = a + (b - a) * t
        m.beam([(*(c - side * 0.17), z + 3), (*(c + side * 0.17), z + 3)], 0.05, TIMBER)
        for s in (-1, 1):
            p, q = c + side * s * 0.17, c + side * s * 0.19
            m.beam([(*p, z + 3), (*q, z + 3)], 0.054, GOLD)


def hall_walls(m, nx, ny, shrine=False):
    base = 0.10
    m.box(
        (-base, -base, 0),
        (nx + base, ny + base, 5),
        STONE,
        paint=lambda kind, t, s: (
            0.0
            if kind == "top"
            else -0.18 * ((t * 3 - np.floor(t * 3)) < 0.05)
            + (noise(t * 3, 0) - 0.5) * 0.14
        ),
    )
    beams = LACQUER if shrine else TIMBER
    per, units = 45 * FINE, FINE * 1.3
    for left in (True, False):
        cells = nx if left else ny
        t, z = np.meshgrid(
            np.linspace(0, cells, int(cells * per)),
            np.linspace(5, WALL - 3, int((WALL - 8) * units)),
            indexing="ij",
        )
        bay = t * 2 - np.floor(t * 2)
        number = np.floor(t * 2)
        screen = (number >= 1) & (number < cells * 2 - 1)
        screen &= (bay > 0.12) & (bay < 0.88) & (z > 8.5) & (z < DOOR)
        # Paper between thin bars.
        gx = (bay - 0.12) / 0.76 * 4
        gz = (z - 8.5) / (DOOR - 8.5) * 8
        bars = (np.abs(gx - np.round(gx)) < 0.075) | (np.abs(gz - np.round(gz)) < 0.08)
        paper = screen & ~bars
        mat = np.where(paper, PAPER, np.where(screen, TIMBER, PLASTER))
        # The lamp hangs in the middle of the room.
        warm = 0.22 - 0.34 * np.abs(bay - 0.5) - 0.006 * np.abs(z - 34)
        grain = (noise(t * 30, z / 6, 3) - 0.5) * 0.05
        bias = np.where(paper, warm, np.where(screen, -0.05, grain))
        out = np.where(paper, -0.045, np.where(screen, -0.03, 0.0))
        far = (ny if left else nx) + out
        pos = np.stack([t, far, z] if left else [far, t, z], 2)
        m.grid(pos, mat, bias, flip=left)

        def bar(t0, t1, z0, z1, thick):
            wall = ny if left else nx
            if left:
                m.box((t0, wall - 0.02, z0), (t1, wall + thick, z1), beams)
            else:
                m.box((wall - 0.02, t0, z0), (wall + thick, t1, z1), beams)

        for i in range(cells * 2 + 1):
            bar(i / 2 - 0.045, i / 2 + 0.045, 5, WALL - 3, 0.05)
        bar(0, cells, DOOR, DOOR + 3.5, 0.065)
        bar(0, cells, 5, 7.6, 0.075)


def steps(m, nx, ny):
    """Stone steps up to the front of a shrine, on both sides that show."""
    for i in range(2):
        z, out = 4.2 - i * 2.1, 0.10 + 0.13 * (i + 1)
        m.box((nx / 2 - 0.5, ny, 0), (nx / 2 + 0.5, ny + out, z), STONE, 0.05)
        m.box((nx, ny / 2 - 0.5, 0), (nx + out, ny / 2 + 0.5, z), STONE, 0.05)


def hall(nx, ny, shrine=False):
    wide, high, first = hall_size(nx, ny, shrine)
    m = Model(wide, high, (ny * 32 + EAVES, first - 16))
    hall_walls(m, nx, ny, shrine)
    if shrine:
        steps(m, nx, ny)
    roof(m, nx, ny, shrine)
    return m.render()


# ---- buildings with wings, one cell at a time

LOW, TOP = 56.0, 80.0
CELL = (64, 118)
LAP = 0.02


def wing(near, window):
    """One cell. Bit `(y + 1) * 3 + x + 1` of `near` is set where the building
    goes on at `x`, `y` from here."""

    def has(x, y):
        return bool(near >> ((y + 1) * 3 + x + 1) & 1)

    m = Model(*CELL, (32, 102))
    per, units = 45 * FINE, FINE * 1.3
    for left in (True, False):
        if has(0, 1) if left else has(1, 0):
            continue
        t, z = np.meshgrid(
            # A little under the next cell, so that no seam shows.
            np.linspace(
                -0.5 - LAP * (has(-1, 0) if left else has(0, -1)),
                0.5 + LAP * (has(1, 0) if left else has(0, 1)),
                per + 8,
            ),
            np.linspace(0, LOW, int(LOW * units)),
            indexing="ij",
        )
        row = np.floor(z / 3.1)
        brick = t * 7 + (row % 2) * 0.5
        joint = (np.abs(brick - np.round(brick)) < 0.05) | (z / 3.1 - row < 0.16)
        bias = (noise(brick + 0.5, row, 5) - 0.5) * 0.14 - 0.12 * joint
        mat = np.full(t.shape, PLASTER)
        out = np.where(joint, -0.004, 0.0)
        # A plinth and a cornice of stone go around the building.
        band = (z < 5) | (z > LOW - 6)
        mat[band] = STONE
        bias = np.where(band, -0.10 * (np.abs(t * 3 - np.round(t * 3)) < 0.02), bias)
        out = np.where(band, 0.03, out)
        if window:
            half, sill = 0.18, 13

            def arch(grow):
                high = (
                    38
                    + np.sqrt(np.clip(1 - (t / (half + grow)) ** 2, 0, 1))
                    * (half + grow)
                    / UP
                    * 0.55
                )
                return (np.abs(t) < half + grow) & (z > sill - grow * 30) & (z < high)

            frame, glass = arch(0.05), arch(0.0)
            bars = (np.abs(t) < 0.014) | (np.abs((z - sill) / 6.4 % 1) < 0.11)
            mat = np.where(frame, STONE, mat)
            mat = np.where(glass, np.where(bars, BLACK, PAPER), mat)
            bias = np.where(frame, 0.06, bias)
            bias = np.where(glass, 0.10 - 0.007 * np.abs(z - 28), bias)
            out = np.where(frame, 0.035, out)
            out = np.where(glass, np.where(bars, -0.02, -0.05), out)
        far = 0.5 + out
        pos = np.stack([t, far, z] if left else [far, t, z], 2)
        m.grid(pos, mat, bias, flip=left)

    # The roof rises from the outer edges and is flat behind them.
    over = 0.09

    def reach(x, y):
        return over if not has(x, y) else LAP

    x0, x1 = -0.5 - reach(-1, 0), 0.5 + reach(1, 0)
    y0, y1 = -0.5 - reach(0, -1), 0.5 + reach(0, 1)
    x, y = np.meshgrid(
        np.linspace(x0, x1, int((x1 - x0) * per)),
        np.linspace(y0, y1, int((y1 - y0) * per)),
        indexing="ij",
    )
    d = np.full(x.shape, 9.0)
    side = np.zeros(x.shape, int)
    for i in range(-1, 2):
        for j in range(-1, 2):
            if has(i, j):
                continue
            # How far it is to that empty cell.
            dx = np.maximum(np.maximum((i - 0.5) - x, x - (i + 0.5)), 0)
            dy = np.maximum(np.maximum((j - 0.5) - y, y - (j + 0.5)), 0)
            inside = (dx == 0) & (dy == 0)
            far = np.hypot(dx, dy)
            into = np.minimum(
                np.minimum(np.abs(x - (i - 0.5)), np.abs(x - (i + 0.5))),
                np.minimum(np.abs(y - (j - 0.5)), np.abs(y - (j + 0.5))),
            )
            far = np.where(inside, -into, far)
            new = far < d
            d = np.where(new, far, d)
            side = np.where(new, np.where(dx > dy, 1, 2), side)
    steep = 0.30
    u = np.clip((d + over) / (steep + over), 0, 1)
    z = LOW - 2 + (TOP - LOW) * (1 - (1 - u) ** 1.7)
    flat = u >= 1
    # Slates, and lead on the flat part.
    along = np.where(side == 1, y, x)
    lap = u * 7
    slate = along * 9 + (np.floor(lap) % 2) * 0.5
    line = (np.abs(slate - np.round(slate)) < 0.06) | (lap - np.floor(lap) < 0.14)
    bias = np.where(
        flat,
        -0.03 - 0.08 * (np.abs(x * 2 - np.round(x * 2)) < 0.03),
        (noise(slate + 0.5, lap, 9) - 0.5) * 0.12 - 0.13 * line,
    )
    m.grid(np.stack([x, y, z], 2), ROOF, bias)
    crest = (d > steep - 0.02) & (d < steep + 0.035)
    m.grid(np.stack([x, y, z + 2.2], 2), RIDGE, 0.04, keep=crest)
    # The gutter at the open sides.
    for left in (True, False):
        if has(0, 1) if left else has(1, 0):
            continue
        a, b = (x0, x1) if left else (y0, y1)
        t, dz = np.meshgrid(
            np.linspace(a, b, int((b - a) * per)),
            np.linspace(-3.4, 0.2, 24),
            indexing="ij",
        )
        far = np.full_like(t, 0.5 + over)
        zz = LOW - 2 + dz
        pos = np.stack([t, far, zz] if left else [far, t, zz], 2)
        m.grid(pos, RIDGE, -0.05, flip=left)
    return m.render()


# ---- landmarks, with the middle of their foot at `below` units over the edge


def stage(size, below, grow=1.0):
    return Model(*size, (size[0] / 2, size[1] - below), grow)


def torii():
    """Across the way that leads to the lower right and the upper left."""
    m = stage((180, 158), 32, 1.4)
    span = 0.92
    for s in (-1, 1):
        # Along the line that shows as level: x falls while y grows.
        c = np.array([span * s, -span * s]) * 0.72
        lean = np.array([-1, 1]) * s * 0.03
        w, z = np.meshgrid(
            np.linspace(0, 2 * math.pi, 220), np.linspace(0, 76, 420), indexing="ij"
        )
        r = 0.115 - 0.02 * z / 76
        pos = np.stack(
            [
                c[0] + lean[0] * z / 76 + np.cos(w) * r,
                c[1] + lean[1] * z / 76 + np.sin(w) * r,
                z,
            ],
            2,
        )
        m.grid(pos, np.where(z < 9, BLACK, LACQUER))
        m.pole(c, 0, 4, 0.18, 0.16, STONE)

    def across(a, b, z0, z1, lift, thick, mat, bias=0.0):
        """A beam from side to side whose ends rise, with a square section."""
        t = np.linspace(a, b, 900)
        high = lift * (np.abs(t) / max(abs(a), 1e-6)) ** 2.4
        s = np.linspace(0, 1, 60)
        q = np.array([1, 1]) / math.sqrt(2) * thick
        for part in ("front", "top"):
            tt, ss = np.meshgrid(t, s, indexing="ij")
            hh = np.interp(tt, t, high)
            if part == "front":
                z = z0 + (z1 - z0) * ss + hh
                off = np.ones_like(ss)
            else:
                z = np.full_like(ss, z1) + hh
                off = 1 - 2 * ss
            pos = np.stack([tt * 0.72 + q[0] * off, -tt * 0.72 + q[1] * off, z], 2)
            m.grid(pos, mat, bias, flip=part == "top")

    across(-1.12, 1.12, 53, 59, 0, 0.055, LACQUER)
    across(-1.30, 1.30, 72, 78, 4, 0.10, LACQUER)
    across(-1.38, 1.38, 78, 83.5, 6, 0.16, BLACK, 0.06)
    # The plate with the name of the shrine.
    across(-0.12, 0.12, 59, 72, 0, 0.09, GOLD, -0.05)
    across(-0.085, 0.085, 61, 70, 0, 0.10, BLACK)
    # A rope of straw with folded paper.
    t = np.linspace(-0.86, 0.86, 40)
    sag = 50 - 9 * (1 - (t / 0.86) ** 2)
    rope = [(a * 0.72 + 0.06, -a * 0.72 + 0.06, h) for a, h in zip(t, sag)]
    m.beam(rope, 0.06, WHITE, -0.16)
    for a in (-0.5, 0.0, 0.5):
        h = np.interp(a, t, sag)
        for k in range(3):
            shift = 0.035 * (k % 2)
            across(
                a - 0.055 + shift,
                a + 0.055 + shift,
                h - 7 - k * 4,
                h - 3 - k * 4,
                0,
                0.11,
                WHITE,
            )
    return m.render()


def donation_box():
    m = stage((48, 44), 13, 0.76)
    half = 0.38
    m.box((-half - 0.04, -half - 0.04, 0), (half + 0.04, half + 0.04, 3), WOOD, -0.12)

    def boards(kind, t, s):
        if kind == "top":
            return -0.42
        k = s / 4.6
        return (
            -0.16 * (np.abs(k - np.round(k)) < 0.07) + (noise(k + 0.5, 1) - 0.5) * 0.1
        )

    m.box((-half, -half, 3), (half, half, 20), WOOD, 0.02, boards)
    for s in (-1, 1):
        for q in (-1, 1):
            c = (s * half, q * half)
            m.box(
                (c[0] - 0.05, c[1] - 0.05, 0),
                (c[0] + 0.05, c[1] + 0.05, 22),
                WOOD,
                -0.06,
            )
    # A frame around the bars that the coins fall through.
    m.box((-half - 0.05, half - 0.04, 20), (half + 0.05, half + 0.05, 24), WOOD, 0.08)
    m.box((half - 0.04, -half - 0.05, 20), (half + 0.05, half + 0.05, 24), WOOD, 0.08)
    m.box((-half - 0.05, -half - 0.05, 20), (half + 0.05, -half + 0.04, 24), WOOD, 0.08)
    m.box((-half - 0.05, -half - 0.05, 20), (-half + 0.04, half + 0.05, 24), WOOD, 0.08)
    for i in range(6):
        x = -half + 0.10 + i * (half * 2 - 0.2) / 5
        m.box((x - 0.022, -half, 20), (x + 0.022, half, 23), WOOD, 0.14)
    m.box((-0.13, half, 7), (0.13, half + 0.03, 16), GOLD, -0.02)
    return m.render()


def lantern():
    """A stone lantern with a light in it."""
    m = stage((56, 84), 16)
    m.box((-0.24, -0.24, 0), (0.24, 0.24, 4), STONE, -0.05)
    m.box((-0.18, -0.18, 4), (0.18, 0.18, 7), STONE)
    m.pole((0, 0), 7, 27, 0.095, 0.075, STONE)
    m.pole((0, 0), 15, 18, 0.105, 0.105, STONE, 0.04)
    m.box((-0.20, -0.20, 27), (0.20, 0.20, 31), STONE, 0.04)
    m.box((-0.12, -0.12, 31), (0.12, 0.12, 43), PAPER, 0.15)
    for s in (-1, 1):
        for q in (-1, 1):
            c = (s * 0.125, q * 0.125)
            m.box(
                (c[0] - 0.03, c[1] - 0.03, 31),
                (c[0] + 0.03, c[1] + 0.03, 43),
                STONE,
                -0.05,
            )
    # A hanging roof with a ball on top.
    a = np.linspace(-0.31, 0.31, 260)
    x, y = np.meshgrid(a, a, indexing="ij")
    d = 1 - np.maximum(np.abs(x), np.abs(y)) / 0.31
    corner = np.minimum(np.abs(x), np.abs(y)) / 0.31
    z = 44 + 13 * d**1.5 + 3.2 * corner**3 * (1 - d) ** 2
    m.grid(np.stack([x, y, z], 2), STONE, 0.02)
    for left in (True, False):
        t, dz = np.meshgrid(a, np.linspace(-3, 0, 20), indexing="ij")
        e = 44 + 3.2 * (np.abs(t) / 0.31) ** 3
        far = np.full_like(t, 0.31)
        pos = np.stack([t, far, e + dz] if left else [far, t, e + dz], 2)
        m.grid(pos, STONE, -0.04, flip=left)
    ball(m, (0, 0, 60), 0.075, STONE)
    return m.render()


def ball(m, c, r, mat, bias=0.0, flat=1.0, keep=None):
    w, v = np.meshgrid(
        np.linspace(0, 2 * math.pi, 260),
        np.linspace(-math.pi / 2, math.pi / 2, 150),
        indexing="ij",
    )
    pos = np.stack(
        [
            c[0] + np.cos(w) * np.cos(v) * r,
            c[1] + np.sin(w) * np.cos(v) * r,
            c[2] + np.sin(v) * r / UP * flat,
        ],
        2,
    )
    m.grid(pos, mat, bias, keep=keep(w, v) if keep else None)


def stone():
    m = stage((52, 64), 14)
    m.box((-0.30, -0.30, 0), (0.30, 0.30, 5), STONE, -0.08)
    m.box((-0.22, -0.22, 5), (0.22, 0.22, 10), STONE, -0.02)

    def letters(kind, t, s):
        if kind == "top":
            return 0.05
        k = (s - 14) / 6.5
        row = np.floor(k)
        f = k - row
        cut = (np.abs(t) < 0.075) & (row >= 0) & (row < 4) & (f > 0.15) & (f < 0.8)
        cut &= noise(t * 26 + 40, k * 4, 2) > 0.38
        moss = 0.05 * np.sin(t * 30 + s * 0.4)
        return np.where(cut, -0.30, moss * 0.6)

    m.box((-0.145, -0.145, 10), (0.145, 0.145, 44), STONE, 0.02, letters)
    ball(m, (0, 0, 44), 0.145, STONE, 0.03, 0.45)
    return m.render()


def sign():
    m = stage((56, 60), 12)
    m.pole((0, 0), 0, 42, 0.055, 0.05, WOOD, -0.10)
    ball(m, (0, 0, 42), 0.06, WOOD, -0.06, 0.6)

    def board(z0, z1, a, b, point):
        t = np.linspace(a, b, 700)
        tt, ss = np.meshgrid(t, np.linspace(0, 1, 110), indexing="ij")
        z = z0 + (z1 - z0) * ss
        # Its end is cut to a point that shows the way.
        end = b - np.abs(ss - 0.5) * point if point > 0 else b
        begin = a + np.abs(ss - 0.5) * -point if point < 0 else a
        keep = (tt < end) & (tt > begin)
        line = np.abs((ss * 3) - np.round(ss * 3)) < 0.05
        text = (np.abs(ss - 0.62) < 0.05) | (np.abs(ss - 0.34) < 0.05)
        text &= (tt > a + 0.14) & (tt < b - 0.2) & (noise(tt * 22, ss * 3) > 0.25)
        pos = np.stack([tt * 0.72 + 0.07, -tt * 0.72 + 0.07, z], 2)
        m.grid(
            pos, np.where(text, BLACK, WOOD), -0.08 * line + 0.10, keep=keep, flip=False
        )
        tt, ss = np.meshgrid(
            t[t < b - max(point, 0) / 2], np.linspace(-1, 1, 30), indexing="ij"
        )
        pos = np.stack(
            [tt * 0.72 + 0.07 * ss, -tt * 0.72 + 0.07 * ss, np.full_like(tt, z1)], 2
        )
        m.grid(pos, WOOD, 0.12, flip=True)

    board(24, 37, -0.36, 0.50, 0.22)
    board(12, 21, -0.46, 0.28, -0.20)
    return m.render()


HALLS = [(2, 2), (3, 1), (3, 2), (4, 1)]
SHRINE = (3, 2)
LANDMARKS = dict(torii=torii, box=donation_box, lantern=lantern, stone=stone, sign=sign)
# Each shape of a wing's cell that the land has. A test of the client says which
# ones are missing.
WINGS = [
    27, 31, 54, 55, 56, 59, 61, 62, 63, 88, 91, 120, 146, 147, 150, 155, 176, 210,
    216, 217, 218, 248, 255, 304, 311, 312, 402, 432, 434, 436, 438, 440, 472, 496,
    504, 505, 507, 508, 510,
]  # fmt: skip


def main():
    out = Path(__file__).parent.parent / "assets" / "content" / "buildings"
    out.mkdir(exist_ok=True)

    def save(name, pictures):
        for picture, end in zip(pictures, ("", "_turn")):
            Image.fromarray(picture).save(out / f"{name}{end}.png")

    for nx, ny in HALLS:
        save(f"hall{nx}{ny}", hall(nx, ny))
    save("shrine", hall(*SHRINE, shrine=True))
    for name, draw in LANDMARKS.items():
        save(name, draw())
    cells = [wing(near, window) for window in (False, True) for near in WINGS]
    rows = [
        [
            np.concatenate([c[k] for c in cells[i : i + len(WINGS)]], 1)
            for i in (0, len(WINGS))
        ]
        for k in (0, 1)
    ]
    save("wings", [np.concatenate(r, 0) for r in rows])


if __name__ == "__main__":
    main()
