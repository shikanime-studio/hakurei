"""Small lit models, turned into pictures.

Every part is a surface sampled densely as points. The points are turned, seen
from the height of the isometric camera, kept where nearest, and lit. No picture or model of anybody else is used.

Units: 1.0 is a grown person from the feet to the top of the head. x is right,
y is up and z is where the person looks.
"""

import math
import numpy as np

ELEV = math.radians(27)
DENSE = 1.0  # more points for a nearer picture
FINE = 3  # samples for each pixel along a side
LIGHT = np.array([-0.58, 0.62, 0.53])
LIGHT = LIGHT / np.linalg.norm(LIGHT)
SHADE, SUN = np.array([34, 26, 58.0]), np.array([255, 232, 196.0])


SPOTS = [
    (x, y) for x in (-2, -1, 0, 1, 2) for y in (-2, -1, 0, 1, 2) if x * x + y * y < 6
]


def rgb(c):
    return np.array([(c >> 16) & 255, (c >> 8) & 255, c & 255], float)


def mixc(a, b, t):
    return a * (1 - t) + b * t


class Model:
    def __init__(self):
        self.parts = []

    def add(self, pos, col, flat=0.0, keep=None, two=False):
        """A grid of points (n, m, 3) and its colour, one or one for each point."""
        du = np.gradient(pos, axis=0)
        dv = np.gradient(pos, axis=1)
        n = np.cross(du, dv)
        l = np.linalg.norm(n, axis=2, keepdims=True)
        n = n / np.maximum(l, 1e-9)
        # Outwards from the middle of the part, unless it is a thin sheet.
        if not two:
            c = pos.reshape(-1, 3).mean(0)
            s = np.sign(((pos - c) * n).sum(2, keepdims=True))
            s[s == 0] = 1
            n = n * s
        col = np.broadcast_to(rgb(col) if isinstance(col, int) else col, pos.shape)
        ok = np.ones(pos.shape[:2], bool) if keep is None else keep
        ok &= l[..., 0] > 1e-12
        self.parts.append(
            (pos[ok], n[ok], col[ok], np.full(ok.sum(), flat), np.full(ok.sum(), two))
        )

    # ---- surfaces
    def ball(self, c, r, col, keep=None, paint=None, n=90, tilt=0.0, flat=0.0):
        """An ellipsoid. `keep` and `paint` get the direction from its middle."""
        n = int(n * DENSE)
        u, v = np.meshgrid(
            np.linspace(0, math.pi, n),
            np.linspace(-math.pi, math.pi, 2 * n),
            indexing="ij",
        )
        d = np.stack([np.sin(u) * np.sin(v), np.cos(u), np.sin(u) * np.cos(v)], 2)
        p = d * np.broadcast_to(np.array(r, float), 3)
        if tilt:
            p = turn_x(p, tilt)
        k = keep(v, math.pi / 2 - u) if keep else None
        cc = paint(v, math.pi / 2 - u, rgb(col)) if paint else col
        self.add(p + np.array(c), cc, keep=k, flat=flat)

    def tube(self, pts, rad, col, n=70, m=40, squash=1.0, paint=None, cap=True):
        """A round limb through `pts`, as wide as `rad` at each of them."""
        n, m = int(n * DENSE), int(m * DENSE)
        pts = np.array(pts, float)
        rad = np.array(rad, float)
        t = np.linspace(0, 1, n)
        k = np.linspace(0, 1, len(pts))
        c = np.stack([smooth(t, k, pts[:, i]) for i in range(3)], 1)
        r = np.interp(t, k, rad)
        d = np.gradient(c, axis=0)
        d /= np.linalg.norm(d, axis=1, keepdims=True) + 1e-9
        a = np.cross(d, [0.02, 0.03, 1.0])
        a /= np.linalg.norm(a, axis=1, keepdims=True) + 1e-9
        b = np.cross(d, a)
        w = np.linspace(0, 2 * math.pi, m)
        ring = (
            a[:, None] * np.cos(w)[None, :, None]
            + b[:, None] * np.sin(w)[None, :, None] * squash
        )
        p = c[:, None] + ring * r[:, None, None]
        n_ = ring / np.linalg.norm(ring, axis=2, keepdims=True)
        cc = (
            paint(np.broadcast_to(t[:, None], p.shape[:2]), rgb(col))
            if paint
            else np.broadcast_to(rgb(col), p.shape)
        )
        self.parts.append(
            (
                p.reshape(-1, 3),
                n_.reshape(-1, 3),
                cc.reshape(-1, 3),
                np.zeros(n * m),
                np.zeros(n * m, bool),
            )
        )
        for e, s in ((0, -1), (-1, 1)):
            if not cap and e == -1:
                self.ball(
                    c[e] - d[e] * 0.004,
                    (r[e] * 0.9, r[e] * 0.5, r[e] * 0.6),
                    0x4A3A44,
                    n=24,
                )
            if cap and r[e] > 0.012:
                self.ball(
                    c[e], r[e] * 0.98, col if not paint else int_of(cc[e, 0]), n=24
                )

    def bell(
        self,
        top,
        y0,
        y1,
        r0,
        r1,
        col,
        folds=0,
        depth=0.0,
        curve=1.0,
        paint=None,
        sway=(0, 0),
        oval=0.86,
        span=None,
        n=90,
        m=260,
    ):
        """Cloth that hangs from height `y0` to `y1` and widens from `r0` to `r1`."""
        n, m = int(n * DENSE), int(m * DENSE)
        t, w = np.meshgrid(
            np.linspace(0, 1, n),
            np.linspace(*(span or (-math.pi, math.pi)), m),
            indexing="ij",
        )
        r = r0 + (r1 - r0) * t**curve
        r = r * (1 + depth * t * np.cos(w * folds + 0.6)) if folds else r
        p = np.stack(
            [
                top[0] + r * np.sin(w) + sway[0] * t**1.5,
                y0 + (y1 - y0) * t,
                top[1] + r * np.cos(w) * oval + sway[1] * t**1.5,
            ],
            2,
        )
        nx = np.stack(
            [
                np.sin(w),
                np.full_like(w, (r1 - r0) / max(y0 - y1, 1e-3) * 0.8),
                np.cos(w) * 1.1,
            ],
            2,
        )
        if folds:
            f = depth * folds * t * np.sin(w * folds + 0.6) * 0.9
            nx = nx + np.stack([np.cos(w) * f, 0 * f, -np.sin(w) * f], 2)
        nx /= np.linalg.norm(nx, axis=2, keepdims=True)
        cc = paint(t, w, rgb(col)) if paint else np.broadcast_to(rgb(col), p.shape)
        self.parts.append(
            (
                p.reshape(-1, 3),
                nx.reshape(-1, 3),
                cc.reshape(-1, 3),
                np.zeros(n * m),
                np.full(n * m, True),
            )
        )

    def sheet(self, a, b, c, d, col, bend=(0, 0, 0), n=60, paint=None, keep=None):
        """A thin sheet between four corners, a b along the top and d c below."""
        n = int(n * DENSE)
        a, b, c, d = (np.array(q, float) for q in (a, b, c, d))
        u, v = np.meshgrid(np.linspace(0, 1, n), np.linspace(0, 1, n), indexing="ij")
        p = (1 - u)[..., None] * ((1 - v)[..., None] * a + v[..., None] * b) + u[
            ..., None
        ] * ((1 - v)[..., None] * d + v[..., None] * c)
        p = p + np.array(bend) * (np.sin(u * math.pi) * np.sin(v * math.pi))[..., None]
        k = keep(u, v) if keep else None
        self.add(p, paint(u, v, rgb(col)) if paint else col, two=True, keep=k)

    # ---- picture
    def render(self, yaw, wide=128, high=192, rows=128.0, foot=176):
        """A picture seen while looking `yaw` radians to the viewer's right."""
        pos, nor, col, flat, two = (
            np.concatenate([q[i] for q in self.parts]) for i in range(5)
        )
        c, s = math.cos(yaw), math.sin(yaw)

        def spin(p):
            return np.stack(
                [p[:, 0] * c + p[:, 2] * s, p[:, 1], -p[:, 0] * s + p[:, 2] * c], 1
            )

        pos, nor = spin(pos), spin(nor)
        view = np.array([0, math.sin(ELEV), math.cos(ELEV)])
        face = nor @ view
        nor = np.where(((face < 0) & two.astype(bool))[:, None], -nor, nor)
        face = nor @ view
        k = rows * FINE / math.cos(ELEV) * 0.93
        sx = np.round(wide * FINE / 2 + pos[:, 0] * k).astype(int)
        sy = np.round(
            foot * FINE - (pos[:, 1] * math.cos(ELEV) - pos[:, 2] * math.sin(ELEV)) * k
        ).astype(int)
        depth = pos @ view
        ok = (
            (sx >= 0)
            & (sy >= 0)
            & (sx < wide * FINE)
            & (sy < high * FINE)
            & (face > -0.15)
        )
        sx, sy, depth, nor, col, flat = (
            sx[ok],
            sy[ok],
            depth[ok],
            nor[ok],
            col[ok],
            flat[ok],
        )
        order = np.argsort(depth, kind="stable")
        W, H = wide * FINE, high * FINE
        img = np.zeros((H, W, 3))
        z = np.full((H, W), -9.0)
        nn = np.zeros((H, W, 3))
        ff = np.zeros((H, W))
        # Every point covers its neighbours too, so that no holes show.
        for dx, dy in SPOTS:
            x, y = np.clip(sx[order] + dx, 0, W - 1), np.clip(sy[order] + dy, 0, H - 1)
            zz = np.full((H, W), -9.0)
            zz[y, x] = depth[order]
            ii = np.zeros((H, W, 3))
            ii[y, x] = col[order]
            n2 = np.zeros((H, W, 3))
            n2[y, x] = nor[order]
            f2 = np.zeros((H, W))
            f2[y, x] = flat[order]
            better = zz > z
            ff[better] = f2[better]
            z[better] = zz[better]
            img[better] = ii[better]
            nn[better] = n2[better]
        cover = z > -8
        lam = np.clip(nn @ LIGHT, 0, 1)
        # Parts close behind others lie in their shade.
        occ = np.zeros((H, W))
        for dx, dy, w in (
            (-7, -9, 0.5),
            (-3, -13, 0.5),
            (6, -10, 0.35),
            (-15, -15, 0.3),
        ):
            zz = np.roll(np.roll(np.where(cover, z, -9), -dy, 0), -dx, 1)
            occ += w * ((zz - z > 0.035) & (zz - z < 0.6))
        t = 0.30 + 0.78 * lam + 0.10 * nn[..., 1] - 0.34 * np.minimum(occ, 1)
        # Faces keep some light, or nobody could read them.
        lum = np.maximum(t, ff)

        # Reduce to pixels.
        def shrink(a):
            return a.reshape(high, FINE, wide, FINE, -1).sum((1, 3))

        w = cover[..., None].astype(float)
        cnt = shrink(w)
        safe = np.maximum(cnt, 1)
        grey = img.mean(2, keepdims=True)
        img = img * 0.86 + grey * 0.14
        alb = shrink(img * w) / safe
        lit = (shrink(lum[..., None] * w) / safe)[..., 0]
        zz = (shrink(np.where(cover, z, 0)[..., None]) / safe)[..., 0]
        part = cnt[..., 0] / FINE**2
        solid = part > 0.5
        q = np.clip(lit, 0.05, 1.05)
        # Cloth and skin turn from light to shade in a short way, as in a drawing.
        q = q + 0.07 * np.sin((q - 0.62) * 9.0)
        out = np.zeros((high, wide, 3))
        dark = np.clip(0.80 - q, 0, 1)[..., None]
        bright = np.clip(q - 0.80, 0, 1)[..., None]
        out = alb * (1 - dark * 1.0) + SHADE * dark * 0.72
        out = out * (1 - bright * 1.1) + SUN * bright * 1.1
        # A soft dark line where one part ends in front of another, and outside.
        pad = np.pad(np.where(solid, zz, -9), 1, constant_values=-9)
        near = pad[1:-1, 1:-1]
        line = np.zeros_like(solid, float)
        for dy, dx, o in ((0, 1, 0.45), (1, 0, 0.55), (0, -1, 0.3), (-1, 0, 0.22)):
            other = pad[1 + dy : pad.shape[0] - 1 + dy, 1 + dx : pad.shape[1] - 1 + dx]
            line = np.maximum(line, o * (other < -8))
            line = np.maximum(line, 0.42 * ((other - near > 0.07) & (other > -8)))
        out = out * (1 - line[..., None]) + np.array([26, 18, 40.0]) * line[..., None]
        rgba = np.zeros((high, wide, 4), np.uint8)
        rgba[..., :3] = np.clip(out, 0, 255)
        rgba[..., 3] = part * 255
        rgba[part == 0] = 0
        return rgba


def int_of(c):
    r, g, b = (int(x) for x in c)
    return r << 16 | g << 8 | b


def turn_x(p, a):
    c, s = math.cos(a), math.sin(a)
    return np.stack(
        [p[..., 0], p[..., 1] * c - p[..., 2] * s, p[..., 1] * s + p[..., 2] * c], -1
    )


def smooth(t, k, v):
    if len(k) < 3:
        return np.interp(t, k, v)
    # Catmull-Rom through the points.
    i = np.clip(np.searchsorted(k, t, "right") - 1, 0, len(k) - 2)
    f = (t - k[i]) / (k[i + 1] - k[i])
    P = np.concatenate([[2 * v[0] - v[1]], v, [2 * v[-1] - v[-2]]])
    a, b, c, d = P[i], P[i + 1], P[i + 2], P[i + 3]
    return 0.5 * (
        2 * b
        + (c - a) * f
        + (2 * a - 5 * b + 4 * c - d) * f**2
        + (3 * b - a - 3 * c + d) * f**3
    )
