"""Plants and rocks, seen from the isometric camera, as pixels of a material and
a tone. The client gives them the colours of a region.

Red is the material (0 leaves, 50 wood, 100 rock, 150 flowers, 200 grass) and
green is the tone, from dark to light. Two pixels are one map unit.
"""

import math
from pathlib import Path
import numpy as np
from PIL import Image

E = math.radians(28)
CE, SE = math.cos(E), math.sin(E)
L = np.array([-0.62, 0.64, 0.45])
L /= np.linalg.norm(L)
PIXELS = 2  # for each map unit along a side
FINE = PIXELS * 2  # samples for each map unit along a side
LEAF, WOOD, ROCK, FLOWER, GRASS = 0, 50, 100, 150, 200


class Scene:
    def __init__(self, wide, high, below, seed, grow=1.0):
        """Branches and clumps of leaves become `grow` times as large, and the
        leaves stay as small as they are."""
        self.w, self.h, self.below = wide, high, below
        self.grow = grow
        self.r = np.random.default_rng(seed)
        self.p = []

    def put(self, pos, nor, mat, bias=0.0, wide=0.5):
        """Points of a surface. Each covers `wide` map units around it."""
        n = len(pos)
        self.p.append(
            (
                np.asarray(pos, float),
                np.asarray(nor, float),
                np.full(n, mat),
                np.broadcast_to(bias, n).astype(float),
                np.full(n, round(wide * FINE)),
            )
        )

    def limb(self, pts, r0, r1, mat=WOOD):
        """A branch through points, thinner to its end."""
        pts = np.array(pts, float) * self.grow
        r0, r1 = r0 * self.grow, r1 * self.grow
        k = np.linspace(0, 1, len(pts))
        span = np.linalg.norm(np.diff(pts, axis=0), axis=1).sum()
        n = int(span * FINE) + 4
        t = np.linspace(0, 1, n)
        c = np.stack([np.interp(t, k, pts[:, i]) for i in range(3)], 1)
        c += np.stack(
            [np.sin(t * 9 + self.r.random() * 6), 0 * t, np.cos(t * 8)], 1
        ) * min(1.3, span / 30)
        d = np.gradient(c, axis=0)
        d /= np.linalg.norm(d, axis=1, keepdims=True) + 1e-9
        a = np.cross(d, [0.1, 0.2, 1.0])
        a /= np.linalg.norm(a, axis=1, keepdims=True) + 1e-9
        b = np.cross(d, a)
        m = max(40, int(r0 * 7))
        w = np.linspace(0, 2 * math.pi, m, endpoint=False)
        ring = (
            a[:, None] * np.cos(w)[None, :, None]
            + b[:, None] * np.sin(w)[None, :, None]
        )
        rad = (r0 + (r1 - r0) * t**0.8)[:, None, None]
        pos = (c[:, None] + ring * rad).reshape(-1, 3)
        bark = np.repeat(self.r.normal(0, 0.10, (1, m)), n, 0) + self.r.normal(
            0, 0.05, (n, m)
        )
        self.put(pos, ring.reshape(-1, 3), mat, bark.reshape(-1))

    def leaves(self, c, rad, n, whole, flat=0.75, mat=LEAF, spread=0.35):
        """A clump of leaves around `c`. `whole` is the middle of the crown."""
        c, whole = np.array(c) * self.grow, np.array(whole) * self.grow
        rad, n = rad * self.grow, int(n * self.grow**2)
        d = self.r.normal(0, 1, (n, 3))
        d /= np.linalg.norm(d, axis=1, keepdims=True)
        far = rad * (0.62 + 0.5 * self.r.random(n) ** 0.7)[:, None]
        pos = np.array(c) + d * far * [1, flat, 1]
        out = pos - np.array(whole)
        out /= np.linalg.norm(out, axis=1, keepdims=True) + 1e-9
        nor = d * 0.62 + out * 0.38 + self.r.normal(0, spread, (n, 3))
        nor /= np.linalg.norm(nor, axis=1, keepdims=True)
        # The lower part of a clump lies in its own shade.
        self.foliage(pos, nor, mat, d[:, 1] * 0.15 + self.r.normal(0, 0.05, n))

    def foliage(self, pos, nor, mat, bias, long=2.3, wide=1.05):
        """One pointed leaf at each point, hanging outwards."""
        n = len(pos)
        long = long * self.r.uniform(0.7, 1.2, n)[:, None]
        u, v = np.meshgrid(np.linspace(-1, 1, 17), np.linspace(-1, 1, 9))
        u, v = u.ravel(), v.ravel()
        turn = np.arctan2(-0.5 + 0.6 * nor[:, 1], nor[:, 0] + 1e-6)
        turn = (turn + self.r.normal(0, 0.55, n))[:, None]
        half = wide * (1 - u**2) ** 0.8 * v
        dx = np.cos(turn) * u * long - np.sin(turn) * half
        dy = np.sin(turn) * u * long + np.cos(turn) * half
        each = np.repeat(pos[:, None], len(u), 1)
        each[..., 0] += dx
        each[..., 1] += dy
        # Lighter towards its tip, and on one side of its rib.
        tone = np.asarray(bias)[:, None] + 0.05 * u + 0.035 * np.sign(v)
        self.put(
            each.reshape(-1, 3),
            np.repeat(nor, len(u), 0),
            mat,
            tone.ravel(),
            wide=0,
        )

    def blades(self, spots, high, lean=0.5, mat=GRASS, bias=0.0):
        for (x, z), hh in zip(spots, high):
            a = self.r.uniform(-1, 1) * lean
            b = self.r.uniform(-0.3, 0.3)
            t = np.linspace(0, 1, int(hh * FINE) + 2)
            pos = np.stack(
                [x + a * hh * t**1.8, hh * t * (1 - 0.12 * abs(a)), z + b * hh * t], 1
            )
            self.put(
                pos,
                np.tile([-0.3, 0.8, 0.4], (len(t), 1)),
                mat,
                (t - 0.72) * 0.75 + bias + self.r.normal(0, 0.06),
                wide=0.3,
            )

    def ring(self, n, r0, r1):
        a = self.r.uniform(0, 2 * math.pi, n)
        r = self.r.uniform(r0, r1, n)
        return np.stack([np.cos(a) * r, np.sin(a) * r], 1)

    def draw(self, line=True):
        pos, nor, mat, bias, wide = (
            np.concatenate([q[i] for q in self.p]) for i in range(5)
        )
        W, H = self.w * FINE, self.h * FINE
        x = pos[:, 0] * FINE + W / 2
        y = H - (self.below + pos[:, 1] * CE - pos[:, 2] * SE) * FINE
        z = pos[:, 1] * SE + pos[:, 2] * CE
        zz = np.full((H, W), -1e9)
        tone = np.zeros((H, W))
        mm = np.zeros((H, W), int)
        lam = 0.36 + 0.52 * np.clip(nor @ L, -0.25, 1) + bias
        most = wide.max()
        around = range(-most, most + 1)
        for dx, dy in ((i, j) for i in around for j in around):
            ok = wide**2 >= dx * dx + dy * dy
            px, py = np.floor(x[ok] + dx).astype(int), np.floor(y[ok] + dy).astype(int)
            q = (px >= 0) & (py >= 0) & (px < W) & (py < H)
            idx = np.flatnonzero(ok)[q]
            px, py = px[q], py[q]
            o = np.argsort(z[idx], kind="stable")
            idx, px, py = idx[o], px[o], py[o]
            a = np.full((H, W), -1e9)
            a[py, px] = z[idx]
            b = np.zeros((H, W))
            b[py, px] = lam[idx]
            c = np.zeros((H, W), int)
            c[py, px] = mat[idx]
            k = a > zz
            zz[k] = a[k]
            tone[k] = b[k]
            mm[k] = c[k]
        there = zz > -1e8
        occ = np.zeros((H, W))
        for dx, dy, v in (
            (-3, -3, 0.4),
            (-1, -5, 0.35),
            (-6, -6, 0.35),
            (2, -4, 0.25),
            (-2, -9, 0.3),
        ):
            behind = np.where(there, zz, -1e9)
            n = np.roll(np.roll(behind, -dy * FINE, 0), -dx * FINE, 1)
            occ += v * np.clip((n - zz - 2.5) / 3, 0, 1) * (n - zz < 60)
        tone = tone - 0.20 * np.minimum(occ, 1.2)
        if line:
            # The side away from the light is darker.
            for gone in (np.roll(there, -2, 1), np.roll(there, -2, 0)):
                tone = np.where(there & ~gone, tone - 0.10, tone)
        return self.shrink(there, zz, np.clip(tone, 0.02, 1), mm)

    def shrink(self, there, zz, tone, mm):
        """The samples of a pixel become one: the material of the nearest."""
        by = FINE // PIXELS

        def cells(a):
            h, w = a.shape[0] // by, a.shape[1] // by
            return a.reshape(h, by, w, by).swapaxes(1, 2).reshape(h, w, by * by)

        there, zz, tone, mm = (cells(a) for a in (there, zz, tone, mm))
        mat = np.take_along_axis(mm, zz.argmax(2)[..., None], 2)
        same = there & (mm == mat)
        mean = (tone * same).sum(2) / np.maximum(same.sum(2), 1)
        im = np.zeros((*mean.shape, 4), np.uint8)
        im[..., 0] = mat[..., 0]
        im[..., 1] = mean * 255
        im[..., 3] = there.mean(2) * 255
        im[~there.any(2)] = 0
        return im


W, H, BELOW = 96, 136, 26
# Trees stand high over a person, who is 48 units tall.
TREE = (152, 190, 32)
GROW = 1.4


def foot(s, n=16, r=(4, 13)):
    s.blades(s.ring(n, *r), s.r.uniform(3, 8, n), bias=-0.08)


def broad(i):
    s = Scene(*TREE, 100 + i, GROW)
    r = s.r
    tall = [58, 66, 50, 72, 62][i]
    lean = [3, -5, 6, 1, -3][i]
    big = [1, 0.92, 1.08, 0.86, 1.0][i]
    fork = np.array([lean * 0.5, tall * 0.42, 0])
    top = np.array([lean, tall, 0])
    s.limb([(0, -2, 0), (lean * 0.1, tall * 0.2, 0), fork], 4.4, 3.0)
    for a in np.linspace(0, 2 * math.pi, 5, endpoint=False) + r.random():
        s.limb(
            [
                (0, 3, 0),
                (math.cos(a) * 6, 0, math.sin(a) * 5),
                (math.cos(a) * 9, -2, math.sin(a) * 8),
            ],
            2.0,
            0.6,
        )
    n = [8, 7, 9, 7, 8][i]
    whole = top - [0, 8, 0]
    spots = [top + [0, 5, 0]]
    for j in range(n):
        a = j * 2.4 + r.uniform(-0.4, 0.4)
        up = r.uniform(-20, 4)
        out = (
            big * (22 + up * 0.35) * r.uniform(0.72, 1.12)
            if up > -14
            else big * r.uniform(17, 24)
        )
        spots.append(top + [math.cos(a) * out, up, math.sin(a) * out * 0.85])
    for c in spots:
        s.limb([fork, (fork + c) / 2 + [0, -3, 0], c], 1.9, 0.6)
        s.leaves(c, r.uniform(9, 14) * big, int(520 * big), whole)
        # Twigs that stick out of the outline.
        for _ in range(4):
            d = r.normal(0, 1, 3)
            d /= np.linalg.norm(d)
            s.leaves(c + d * r.uniform(9, 14) * [1, 0.7, 1], r.uniform(3, 5), 60, whole)
    foot(s)
    return s.draw()


def pine(i):
    s = Scene(*TREE, 200 + i, GROW)
    r = s.r
    tall = [88, 100, 74, 94][i]
    wide = [21, 19, 20, 23][i]
    lean = [1, -3, 2, 3][i]
    s.limb([(0, -2, 0), (lean * 0.5, tall * 0.5, 0), (lean, tall, 0)], 3.4, 0.7)
    y = 15.0
    while y < tall:
        f = (y - 12) / (tall - 12)
        reach = 1.12 * wide * (1 - f) ** 1.05 * r.uniform(0.78, 1.12) + 1.5
        k = max(5, int(12 * (1 - f)) + 3)
        turn = r.random() * 6
        for j in range(k):
            a = turn + j * 2 * math.pi / k + r.uniform(-0.2, 0.2)
            rr = reach * r.uniform(0.72, 1.1)
            n = int((rr * 11 + 14) * s.grow**2)
            t = r.random(n) ** 0.7
            side = r.normal(0, 1, n) * (1.0 + 2.0 * t * (1 - t * 0.5))
            drop = -rr * 0.42 * t**1.4 + r.normal(0, 0.7, n) - np.abs(side) * 0.3
            x = lean * y / tall + math.cos(a) * rr * t - math.sin(a) * side
            z = math.sin(a) * rr * t + math.cos(a) * side
            nor = np.stack(
                [
                    math.cos(a) * 0.7 + r.normal(0, 0.25, n),
                    0.55 + r.normal(0, 0.25, n),
                    math.sin(a) * 0.7 + r.normal(0, 0.25, n),
                ],
                1,
            )
            nor /= np.linalg.norm(nor, axis=1, keepdims=True)
            s.foliage(
                np.stack([x, y + drop, z], 1) * s.grow,
                nor,
                LEAF,
                (t - 0.8) * 0.55 - 0.04 + r.normal(0, 0.05, n),
                long=2.6,
                wide=0.55,
            )
        y += r.uniform(5.0, 7.5) * (1 - f * 0.45)
    foot(s, 12, (3, 10))
    return s.draw()


def bare(i):
    s = Scene(*TREE, 300 + i, GROW)
    r = s.r

    def grow(p, d, length, thick, depth):
        q = p + d * length
        mid = (p + q) / 2 + r.normal(0, length * 0.09, 3)
        s.limb([p, mid, q], thick, thick * 0.62)
        if depth == 0:
            return
        for _ in range(2 if depth < 3 else 3):
            e = d + r.normal(0, 0.55, 3)
            e[1] = max(e[1], 0.12)
            e /= np.linalg.norm(e)
            grow(q, e, length * r.uniform(0.62, 0.82), thick * 0.6, depth - 1)

    grow(
        np.array([0, -2, 0.0]),
        np.array([[0.12, 0.99, 0], [-0.2, 0.97, 0.1], [0.05, 0.99, -0.1]][i]),
        [27, 24, 30][i],
        4.2,
        4,
    )
    foot(s, 9)
    return s.draw()


def bamboo(i):
    s = Scene(*TREE, 400 + i, GROW)
    r = s.r
    for x, z in s.ring(7 + i % 2 * 2, 2, 22) * [1, 0.8]:
        tall = r.uniform(78, 112)
        bend = r.uniform(-9, 9)
        n = int(tall * 6 * s.grow)
        t = np.linspace(0, 1, n)
        for dx in (-1.0, -0.2, 0.8):
            pos = np.stack([x + bend * t**2.2 + dx, tall * t, np.full(n, z)], 1)
            joint = (pos[:, 1] % 11) < 1.0
            s.put(
                pos * s.grow,
                np.tile([dx * 0.8 - 0.1, 0.1, 0.5], (n, 1)),
                LEAF,
                np.where(joint, 0.14, -0.08) - (dx > 0) * 0.10 - (1 - t) * 0.10,
            )
        for _ in range(13):
            h = r.uniform(0.45, 1.0)
            c = np.array([x + bend * h**2.2, tall * h, z]) * s.grow
            a = r.uniform(0, 6.3)
            out = r.uniform(5, 10)
            for _ in range(7):
                b = a + r.normal(0, 0.5)
                m = 40
                u = np.linspace(0.2, 1, m)
                q = out * r.uniform(0.7, 1.2)
                s.put(
                    np.stack(
                        [
                            c[0] + math.cos(b) * q * u,
                            c[1] - q * 0.55 * u**2 + r.normal(0, 1.5),
                            c[2] + math.sin(b) * q * u,
                        ],
                        1,
                    ),
                    np.tile([-0.2, 0.8, 0.4], (m, 1)),
                    LEAF,
                    r.normal(-0.06, 0.12),
                )
    foot(s, 14, (4, 24))
    return s.draw()


def blob(s, c, size, seed, moss=0.55):
    """A rock with broken faces and moss on its top."""
    n = 260
    u, v = np.meshgrid(
        np.linspace(0.02, math.pi / 2 + 0.25, n),
        np.linspace(0, 2 * math.pi, n * 2),
        indexing="ij",
    )
    d = np.stack([np.sin(u) * np.cos(v), np.cos(u), np.sin(u) * np.sin(v)], 2)
    r = np.random.default_rng(seed)
    k = r.normal(0, 1, (13, 3))
    k[:, 1] = np.abs(k[:, 1]) * 0.8
    k /= np.linalg.norm(k, axis=1, keepdims=True)
    far = r.uniform(0.62, 1.0, 13)
    # Cut by planes: the nearest one is the face.
    q = np.clip(d @ k.T, 1e-3, None)
    hit = far / q
    face = hit.argmin(2)
    rad = np.minimum(hit.min(2), 1.12)
    pos = d * rad[..., None] * size + np.array(c)
    nor = k[face]
    rough = r.normal(0, 0.045, face.shape)
    p = pos.reshape(-1, 3)
    nn = nor.reshape(-1, 3)
    s.put(p, nn, ROCK, rough.reshape(-1) - 0.02)
    top = (nn[:, 1] > 0.62) & (
        np.sin(p[:, 0] * 0.45 + seed)
        + np.cos(p[:, 2] * 0.5 + seed * 2)
        + r.normal(0, 0.5, len(p))
        > 1.4 - moss * 2
    )
    q = p[top] + nn[top] * 0.7
    s.put(q, nn[top] + r.normal(0, 0.25, q.shape), GRASS, r.normal(-0.06, 0.08, len(q)))


def rock(i):
    s = Scene(W, H, BELOW, 500 + i)
    r = s.r
    big = [(24, 30, 19), (21, 44, 17), (26, 24, 20), (18, 36, 16)][i]
    blob(s, (0, -3, -2), big, 40 + i)
    for j, (x, z) in enumerate([(-19, 8), (17, 9), (4, 15)][: 2 + i % 2]):
        blob(s, (x, -2, z), np.array([9, 10, 8]) * r.uniform(0.7, 1.15), 60 + i * 5 + j)
    foot(s, 20, (12, 25))
    return s.draw()


def bush(i):
    s = Scene(W, H, BELOW, 600 + i)
    r = s.r
    for _ in range(5 + i):
        c = np.array([r.uniform(-15, 15), r.uniform(5, 13), r.uniform(-9, 9)])
        s.leaves(c, r.uniform(6, 10), 260, (0, 2, 0))
    foot(s, 18, (12, 23))
    return s.draw()


def tuft(i):
    s = Scene(W, H, BELOW, 700 + i)
    r = s.r
    for x, z in s.ring([2, 3, 1, 4][i], 3, 18):
        n = r.integers(7, 13)
        s.blades(
            np.stack([x + r.normal(0, 2.2, n), z + r.normal(0, 1.6, n)], 1),
            r.uniform(4, 11, n),
            bias=0.02,
        )
    return s.draw(False)


def flowers(i):
    s = Scene(W, H, BELOW, 800 + i)
    r = s.r
    n = [13, 9, 17, 11][i]
    spots = np.stack([r.normal(0, 11, n), r.normal(0, 8, n)], 1)
    s.blades(spots + r.normal(0, 2, spots.shape), r.uniform(3, 7, n), bias=-0.04)
    for x, z in spots:
        h = r.uniform(3, 8)
        s.blades([(x, z)], [h], lean=0.1, bias=-0.1)
        for dx, dy in ((0, 0), (1, 0), (0, 1), (-1, 0), (0, -1))[: r.integers(3, 6)]:
            s.put(
                [(x + dx, h + 1 + dy, z + 1)],
                [(-0.3, 0.7, 0.5)],
                FLOWER,
                0.06 + (dx < 0 or dy > 0) * 0.14 - (dx > 0 or dy < 0) * 0.12,
                wide=0.75,
            )
    return s.draw(False)


def great(i):
    """The old cherry tree of the netherworld."""
    s = Scene(272, 282, 38, 900, 1.3)
    r = s.r
    top = np.array([4, 122, 0.0])
    s.limb([(0, -3, 0), (-4, 26, 0), (3, 56, 0)], 14, 8.5)
    for a in np.linspace(0, 2 * math.pi, 8, endpoint=False):
        s.limb(
            [
                (0, 8, 0),
                (math.cos(a) * 17, 1, math.sin(a) * 14),
                (math.cos(a) * 28, -4, math.sin(a) * 22),
            ],
            5,
            1,
        )
    fork = np.array([3, 52, 0.0])
    whole = top - [0, 24, 0]
    for j in range(30):
        a = j * 2.4
        f = (j + 0.5) / 30
        out = 74 * math.sqrt(f) * r.uniform(0.85, 1.1)
        c = np.array(
            [
                math.cos(a) * out,
                134 - 58 * f**1.5 + r.uniform(-7, 7),
                math.sin(a) * out * 0.8,
            ]
        )
        if j % 2 == 0:
            s.limb([fork, (fork + c) / 2 + [0, 7, 0], c], 5.5, 1)
        s.leaves(c, r.uniform(13, 20), 1050, whole)
        for _ in range(5):
            d = r.normal(0, 1, 3)
            d /= np.linalg.norm(d)
            s.leaves(
                c + d * r.uniform(13, 21) * [1, 0.7, 1], r.uniform(3, 6), 80, whole
            )
    foot(s, 44, (14, 34))
    return s.draw()


SHEETS = dict(
    broad=(broad, 5),
    pine=(pine, 4),
    bare=(bare, 3),
    bamboo=(bamboo, 4),
    rock=(rock, 4),
    bush=(bush, 3),
    tuft=(tuft, 4),
    flowers=(flowers, 4),
    great=(great, 1),
)
if __name__ == "__main__":
    out = Path(__file__).parent.parent / "assets" / "content" / "plants"
    for name, (draw, count) in SHEETS.items():
        sheet = np.concatenate([draw(i) for i in range(count)], 1)
        Image.fromarray(sheet).save(out / f"{name}.png")
