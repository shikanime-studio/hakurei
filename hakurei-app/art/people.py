"""The people of the game as models, and their sprite sheets.

Run it with the names to draw again, or without any for all of them.
"""

import math
import sys
from pathlib import Path

import numpy as np

import rig
from rig import Model, mixc, rgb, smooth, turn_x

ASSETS = Path(__file__).parent.parent / "assets" / "content"
PACKS = ASSETS.parents[2] / "packs"

SKIN = 0xE9BF9F
HY = 0.905  # middle of the head
HR = 0.095  # its half height
WHITE, INK = 0xE4DFD6, 0x2A2430


def hem(col, *bands):
    """Cloth with bands: (from, to, colour), parts of its length."""

    def paint(t, w, base):
        out = np.broadcast_to(base, t.shape + (3,)).copy()
        for a, b, c in bands:
            out[(t >= a) & (t <= b)] = rgb(c)
        return out

    return paint


def body(m, step, s):
    """The person without hair: `s` says what they wear."""
    g = s.get
    skirt, top = g("skirt", 0x883333), g("top", g("skirt", 0x883333))
    swing = {0: 0.0, 1: 1.0, 2: -1.0}[step]
    bob = 0.0 if step == 0 else -0.008
    hip, shoulder = 0.50 + bob, 0.765 + bob
    sock, shoe = g("sock", WHITE), g("shoe", 0x3A2A28)
    stride = 1.0 if g("trousers") else min(1.0, 0.45 + (g("hem", 0.17) - 0.03) * 3.4)
    for side in (-1, 1):
        f = swing * side * stride
        x = 0.042 * side
        foot = np.array([x, 0.03 + max(0, -f) * 0.035, f * 0.095])
        knee = np.array([x * 1.05, 0.26, f * 0.045 + 0.012])
        if g("trousers"):
            m.tube(
                [(x, hip, 0), knee, foot + [0, 0.03, 0]], [0.066, 0.062, 0.058], skirt
            )
        else:
            m.tube(
                [(x, hip, 0), knee, foot + [0, 0.02, -0.005]],
                [0.05, 0.037, 0.027],
                sock,
            )
        m.ball(foot + [0, -0.005, 0.022], (0.031, 0.026, 0.056), shoe, n=30)
    if not g("trousers"):
        end = g("hem", 0.17)
        m.bell(
            (0, 0),
            0.60 + bob,
            end,
            0.066,
            g("wide", 0.185),
            skirt,
            folds=g("folds", 9),
            depth=g("fold", 0.07),
            curve=0.72,
            paint=hem(skirt, *g("bands", [(0.86, 0.93, g("trim", WHITE))])),
            sway=(0, -0.015 * abs(swing)),
        )
        if g("apron"):
            m.bell(
                (0, 0.006),
                0.60 + bob,
                end + 0.09,
                0.07,
                g("wide", 0.185) * 0.93,
                g("apron"),
                folds=9,
                depth=0.05,
                curve=0.72,
                span=(-0.95, 0.95),
                paint=hem(0, (0.92, 1, 0xC9C4BD)),
            )
    # A narrow waist and natural shoulders.
    m.tube(
        [
            (0, 0.565 + bob, 0),
            (0, 0.63 + bob, 0.004),
            (0, 0.71 + bob, 0.008),
            (0, 0.775 + bob, 0),
        ],
        [0.071, 0.064, 0.080, 0.056],
        top,
        squash=0.80,
        paint=g("front"),
    )
    if g("belt"):
        m.tube(
            [(0, 0.585 + bob, 0), (0, 0.615 + bob, 0)],
            [0.074, 0.070],
            g("belt"),
            squash=0.84,
            n=20,
        )
    m.tube(
        [(0, 0.76 + bob, 0), (0, 0.84 + bob, 0.004)],
        [0.030, 0.027],
        g("collar", SKIN),
        n=20,
    )
    # Arms.
    kind = g("sleeve", "short")
    cloth = g("arm", top)
    hold = g("hold", {})
    hands = {}
    for side in (-1, 1):
        f = -swing * side * 0.8
        sh = np.array([0.083 * side, shoulder - 0.018, 0])
        el = np.array([0.122 * side, 0.625 + bob, f * 0.05 - 0.012])
        ha = np.array([0.128 * side, 0.50 + bob, f * 0.11 + 0.045])
        if side in hold:
            el, ha = (np.array(q, float) for q in hold[side])
        hands[side] = ha
        m.ball(ha, 0.022, SKIN, n=24)
        if kind == "short":
            m.tube([sh, el, ha], [0.026, 0.022, 0.017], SKIN)
            m.ball(
                sh + [0.008 * side, -0.02, 0],
                (0.044, 0.046, 0.044),
                g("puff", WHITE),
                n=40,
            )
        elif kind == "long":
            m.tube([sh, el, ha + (el - ha) * 0.18], [0.040, 0.032, 0.030], cloth)
            m.ball(ha + (el - ha) * 0.2, 0.030, g("cuff", WHITE), n=24)
        elif kind == "wide":
            m.tube([sh, el], [0.037, 0.036], cloth)
            d = ha - el
            drop = np.array([0, -0.055, 0])
            m.tube(
                [el - d * 0.1, el + d * 0.5 + drop * 0.4, ha + drop * 0.7],
                [0.036, 0.052, 0.066],
                cloth,
                squash=0.6,
                paint=lambda t, b: np.where(
                    (t > 0.90)[..., None], rgb(g("cuff", 0xB03A34)), b
                ),
                cap=False,
            )
        elif kind == "loose":
            # Sleeves tied on below bare shoulders.
            m.tube([sh, el], [0.027, 0.024], SKIN)
            d = ha - el
            drop = np.array([0, -0.05, 0])
            top_ = sh + (el - sh) * 0.45
            m.tube(
                [top_, el + drop * 0.2, ha + drop * 0.7],
                [0.031, 0.047, 0.066],
                cloth,
                squash=0.6,
                paint=lambda t, b: np.where(
                    ((t > 0.90) | (t < 0.07))[..., None], rgb(g("cuff", 0xB03A34)), b
                ),
                cap=False,
            )
    return bob, hands


def head(m, bob, s):
    g = s.get
    y = HY + bob
    eye = rgb(g("eye", 0x503030))

    def paint(v, e, base):
        out = np.broadcast_to(base, v.shape + (3,)).copy()
        a = np.abs(v)
        # Almond eyes under a dark lid, a small mouth and warm cheeks.
        warm = np.clip(1 - np.hypot((a - 0.78) / 0.26, (e + 0.36) / 0.17), 0, 1)
        out = mixc(out, rgb(0xE08C78), (warm * 0.55)[..., None])
        x, h = (a - 0.45) / 0.215, (e + 0.09) / 0.205
        inside = np.abs(x) ** 2.2 + np.abs(h) ** 2.4 < 1
        out[inside] = rgb(0xF4ECE8)
        iris = inside & (np.hypot(x * 1.45, h * 0.92) < 1)
        light = np.clip(0.95 - 0.55 * h, 0.45, 1.5)
        out[iris] = np.clip(eye * light[iris][:, None], 0, 255)
        out[iris & (np.hypot(x * 1.5, h) < 0.45)] = eye * 0.35
        out[
            inside & (np.hypot((v - np.sign(v) * 0.45 + 0.055) / 0.055, h - 0.42) < 1)
        ] = 250
        lid = 0.13 - 0.15 * x**2 + 0.05 * x
        out[(np.abs(x) < 1.12) & (e > lid - 0.055) & (e < lid + 0.045)] = rgb(0x2C1F28)
        brow = 0.36 - 0.07 * x**2
        out[(np.abs(x) < 0.95) & (np.abs(e - brow) < 0.022)] = rgb(0x6E4C48)
        smile = -0.60 + 0.9 * a**2
        out[(a < 0.15) & (np.abs(e - smile) < 0.026)] = rgb(0xA85A50)
        out[(a < 0.035) & (np.abs(e + 0.34) < 0.03)] = rgb(0xDFA88C)
        return out

    m.ball(
        (0, y, 0.004),
        (HR * 0.86, HR, HR * 0.90),
        SKIN,
        paint=paint,
        n=220,
        flat=0.74,
    )
    m.ball(
        (0, y - HR * 0.42, 0.016),
        (HR * 0.56, HR * 0.60, HR * 0.68),
        SKIN,
        n=40,
        flat=0.74,
    )


def hair(m, bob, s):
    g = s.get
    y = HY + bob
    c = g("hair", 0x3A2A30)
    cut = g("cut", "long")
    fringe = g("fringe", 5)
    phase = g("part", 0.5)

    def strands(v, e, base):
        k = 0.5 + 0.5 * np.sin(v * 13 + 2.2 * np.sin(e * 3))
        return base * (0.86 + 0.20 * k)[..., None]

    def keep(v, e):
        low = (
            0.34
            - 0.16 * np.abs(np.sin(v * fringe * 0.5 + phase))
            - 0.95 * np.clip((np.abs(v) - 0.62) / 0.5, 0, 1)
        )
        return (e > low) | (np.abs(v) > 1.32)

    m.ball(
        (0, y + 0.006, -0.006),
        (HR * 1.05, HR * 1.10, HR * 1.10),
        c,
        keep=keep,
        paint=strands,
    )

    def streaks(t, w, base):
        k = 0.5 + 0.5 * np.sin(w * 11 + np.sin(t * 5))
        return base * (0.84 + 0.22 * k - 0.10 * t)[..., None]

    back = {
        "long": (0.47, 0.115),
        "very long": (0.20, 0.135),
        "mid": (0.68, 0.112),
        "bob": (0.795, 0.108),
        "wavy": (0.52, 0.150),
        "short": (0.835, 0.100),
    }[cut]
    span = (1.30, 2 * math.pi - 1.30)
    m.bell(
        (0, -0.012),
        y + 0.02,
        back[0] + bob,
        HR * 1.02,
        back[1],
        c,
        folds=13 if cut == "wavy" else 9,
        depth=0.09 if cut == "wavy" else 0.05,
        curve=0.55,
        span=span,
        paint=streaks,
        oval=0.92,
    )
    if cut != "short":
        for side in (-1, 1):
            end = g("lock", 0.755)
            m.tube(
                [
                    (0.070 * side, y + 0.01, 0.040),
                    (0.082 * side, y - 0.07, 0.045),
                    (0.072 * side, end + bob, 0.052),
                ],
                [0.018, 0.022, 0.006],
                c,
                n=40,
                m=24,
            )


def bow(m, at, size, c, back=False, tail=0.0):
    x, y, z = at
    for side in (-1, 1):
        m.tube(
            [
                (x, y, z),
                (x + size * 0.55 * side, y + size * 0.28, z),
                (x + size * side, y + size * 0.18, z - 0.01),
            ],
            [size * 0.12, size * 0.34, size * 0.30],
            c,
            squash=0.45,
            n=40,
        )
        if tail:
            m.sheet(
                (x, y, z - 0.005),
                (x + 0.03 * side, y, z - 0.005),
                (x + (0.05 + tail * 0.35) * side, y - tail, z - 0.02),
                (x + (tail * 0.25) * side, y - tail, z - 0.02),
                c,
            )
    m.ball((x, y + size * 0.05, z + 0.008), size * 0.17, c, n=24)


def lathe(m, c, prof, col, tilt=0.0, paint=None, oval=1.0, n=90, squeeze=0.0):
    """A hat: (radius, height) from the brim to the top."""
    prof = np.array(prof, float)
    n, wide = int(n * rig.DENSE), int(160 * rig.DENSE)
    k = np.linspace(0, 1, len(prof))
    t = np.linspace(0, 1, n)
    r, h = smooth(t, k, prof[:, 0]).clip(0.0005), smooth(t, k, prof[:, 1])
    w = np.linspace(-math.pi, math.pi, wide)
    p = np.stack(
        [
            r[:, None] * np.sin(w),
            np.broadcast_to(h[:, None], (n, wide)),
            r[:, None] * np.cos(w) * oval,
        ],
        2,
    )
    if tilt:
        p = turn_x(p, tilt)
    tt = np.broadcast_to(t[:, None], (n, wide))
    m.add(p + np.array(c), paint(tt, rgb(col)) if paint else col, two=True)


def mob_cap(m, bob, c, ribbon):
    y = HY + bob
    m.ball((0, y + 0.066, -0.012), (0.102, 0.062, 0.100), c)
    lathe(m, (0, y + 0.040, -0.008), [(0.098, 0.012), (0.120, 0.0), (0.098, -0.010)], c)
    lathe(m, (0, y + 0.050, -0.008), [(0.105, 0.0), (0.106, 0.012)], ribbon, n=20)
    bow(m, (0.075, y + 0.058, 0.075), 0.045, ribbon)


def stick(m, a, b, r, c):
    m.tube([a, b], [r, r], c, n=60, m=20)


# ------------------------------------------------------------------ the people
def reimu(m, st):
    R = 0xB3302C
    s = dict(
        skirt=R,
        top=R,
        sleeve="loose",
        arm=WHITE,
        cuff=R,
        collar=WHITE,
        hair=0x2C2126,
        eye=0x5A2F26,
        cut="long",
        lock=0.70,
        hold={1: ((0.13, 0.64, 0.05), (0.13, 0.585, 0.12))},
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    bow(m, (0, HY + b + 0.085, -0.055), 0.155, R, tail=0.09)
    bow(m, (0, 0.735 + b, 0.068), 0.040, 0xD8B24A)
    for q in (-1, 1):
        m.tube(
            [(0.083 * q, 0.80 + b, 0.047), (0.080 * q, 0.765 + b, 0.05)],
            [0.023, 0.023],
            R,
            n=20,
        )
    x, y, z = h[1]
    stick(m, (x, y - 0.12, z), (x + 0.01, y + 0.26, z + 0.03), 0.009, 0x7A5232)
    for q in (-1, 1):
        m.sheet(
            (x, y + 0.26, z + 0.03),
            (x + 0.045 * q, y + 0.25, z + 0.03),
            (x + 0.07 * q, y + 0.10, z + 0.04),
            (x + 0.02 * q, y + 0.10, z + 0.04),
            0xF2EFE8,
        )


def marisa(m, st):
    K = 0x2D2A36
    s = dict(
        skirt=K,
        top=K,
        apron=0xDCD8D0,
        sleeve="short",
        puff=WHITE,
        hair=0xC9A44C,
        eye=0x8A6424,
        cut="wavy",
        shoe=0x241F28,
        hold={1: ((0.14, 0.62, 0.02), (0.15, 0.53, 0.09))},
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    y = HY + b + 0.052
    lathe(
        m,
        (0, y, -0.01),
        [
            (0.205, -0.02),
            (0.15, 0.002),
            (0.098, 0.014),
            (0.090, 0.055),
            (0.055, 0.12),
            (0.022, 0.185),
            (0.002, 0.20),
        ],
        K,
        tilt=-0.16,
        paint=lambda t, c: np.where(
            ((t > 0.36) & (t < 0.48))[..., None], rgb(0xE6E2DA), c
        ),
    )
    x, yy, z = h[1]
    stick(m, (x + 0.02, 0.05, z - 0.10), (x - 0.01, 0.86, z + 0.05), 0.011, 0x76502F)
    m.tube(
        [
            (x + 0.02, 0.20, z - 0.07),
            (x + 0.025, 0.12, z - 0.085),
            (x + 0.03, 0.01, z - 0.11),
        ],
        [0.018, 0.052, 0.062],
        0xB08D4C,
    )


def cirno(m, st):
    B = 0x3C66A8
    s = dict(
        skirt=B,
        top=B,
        sleeve="short",
        trim=0xDFE8EE,
        hair=0x6FA9C9,
        eye=0x2F5FA8,
        cut="bob",
        hem=0.24,
        shoe=0x35507A,
        sock=SKIN,
        lock=0.80,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    bow(m, (0, HY + b + 0.075, -0.06), 0.125, 0x2F5796)
    bow(m, (0, 0.745 + b, 0.066), 0.032, 0xB3302C)
    for q in (-1, 1):
        for a, l in ((0.95, 0.20), (0.25, 0.24), (-0.45, 0.19)):
            d = np.array([math.cos(a) * q, math.sin(a), -0.30])
            o = np.array([0.05 * q, 0.68 + b, -0.10]) + d * 0.07
            m.tube(
                [o, o + d * l * 0.45, o + d * l],
                [0.006, 0.030, 0.002],
                0xA9DCEC,
                squash=0.6,
                m=12,
            )


def bat_wings(m, b, c, size=1.0):
    for q in (-1, 1):
        o = np.array([0.03 * q, 0.70 + b, -0.075])
        tip = o + np.array([0.33 * q, 0.13, -0.10]) * size
        m.sheet(
            o + [0, 0.05, 0],
            tip,
            tip + [0.02 * q, -0.20 * size, 0],
            o + [0.05 * q, -0.10, -0.02],
            c,
            bend=(0, 0.02, -0.05),
            keep=lambda u, v: u < 0.62 + 0.38 * np.abs(np.cos(v * math.pi * 1.5)),
        )
        m.tube(
            [o + [0, 0.05, 0], o + (tip - o) * 0.55 + [0, 0.05, 0], tip],
            [0.014, 0.011, 0.006],
            0x3A2030,
        )


def remilia(m, st):
    W, R = 0xD9C3C6, 0xA22B3C
    s = dict(
        skirt=W,
        top=W,
        sleeve="short",
        puff=W,
        trim=R,
        belt=R,
        hair=0x8B97BD,
        eye=0xB01C30,
        cut="bob",
        shoe=R,
        fringe=6,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    bat_wings(m, b, 0x4A2A3C)
    mob_cap(m, b, W, R)
    bow(m, (0, 0.745 + b, 0.066), 0.036, R)


def meiling(m, st):
    G = 0x3D6F53
    s = dict(
        skirt=G,
        top=G,
        sleeve="short",
        puff=WHITE,
        trim=0xC79A3C,
        hair=0x9C3626,
        eye=0x3A6C86,
        cut="long",
        hem=0.14,
        wide=0.155,
        apron=None,
        shoe=INK,
        sock=WHITE,
    )
    b, h = body(m, st, s)
    m.sheet(
        (-0.035, 0.57 + b, 0.075),
        (0.035, 0.57 + b, 0.075),
        (0.05, 0.17, 0.155),
        (-0.05, 0.17, 0.155),
        0xD6D0C4,
    )
    head(m, b, s)
    hair(m, b, s)
    m.ball((0, HY + b + 0.078, -0.01), (0.110, 0.042, 0.105), G)
    m.ball((0, HY + b + 0.082, 0.092), 0.018, 0xD8B24A, n=20)
    for q in (-1, 1):
        m.tube(
            [
                (0.082 * q, 0.86 + b, 0.05),
                (0.092 * q, 0.74 + b, 0.07),
                (0.085 * q, 0.62 + b, 0.085),
            ],
            [0.018, 0.021, 0.012],
            0x9C3626,
        )
        bow(m, (0.085 * q, 0.62 + b, 0.09), 0.022, INK)


def sakuya(m, st):
    B = 0x32466F
    s = dict(
        skirt=B,
        top=B,
        apron=0xE0DCD4,
        sleeve="short",
        puff=WHITE,
        hair=0xB9BCCB,
        eye=0x9A3444,
        cut="bob",
        hem=0.25,
        shoe=INK,
        lock=0.74,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    lathe(
        m,
        (0, HY + b + 0.07, 0.0),
        [(0.080, 0.0), (0.076, 0.030)],
        WHITE,
        tilt=-0.35,
        n=20,
    )
    bow(m, (0, 0.745 + b, 0.066), 0.036, 0x3D6F53)


def patchouli(m, st):
    V = 0xB29BC0
    s = dict(
        skirt=V,
        top=V,
        sleeve="long",
        cuff=0xD8CFE0,
        trim=0x7A5C94,
        hair=0x6A4C84,
        eye=0x684488,
        cut="very long",
        hem=0.05,
        wide=0.20,
        shoe=0x5A4070,
        hold={
            -1: ((-0.13, 0.63, 0.04), (-0.045, 0.60, 0.13)),
            1: ((0.13, 0.63, 0.04), (0.045, 0.60, 0.13)),
        },
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    mob_cap(m, b, 0xC4B2D0, 0x5A6FAE)
    m.ball((0.03, HY + b + 0.09, 0.085), 0.020, 0xD8B24A, n=20)
    for x0, x1 in ((-0.075, 0), (0, 0.075)):
        m.sheet(
            (x0, 0.655 + b, 0.135),
            (x1, 0.655 + b, 0.135),
            (x1, 0.56 + b, 0.165),
            (x0, 0.56 + b, 0.165),
            0x6A3232,
        )


def keine(m, st):
    B = 0x33548A
    s = dict(
        skirt=B,
        top=B,
        sleeve="short",
        puff=WHITE,
        hair=0xA9B8CC,
        eye=0x7C3A30,
        cut="long",
        hem=0.07,
        wide=0.19,
        lock=0.70,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    y = HY + b + 0.075
    lathe(m, (0, y, -0.005), [(0.072, 0), (0.076, 0.05), (0.078, 0.055)], B, n=30)
    lathe(m, (0, y + 0.055, -0.005), [(0.088, 0), (0.05, 0.022), (0.002, 0.045)], B)
    bow(m, (0, 0.745 + b, 0.066), 0.036, 0xB3302C)


def akyuu(m, st):
    s = dict(
        skirt=0xA64338,
        top=0x4D7A56,
        sleeve="wide",
        arm=0xD3AC58,
        cuff=0xE6DCC6,
        trim=0xA64338,
        belt=0x6F3A34,
        hair=0x6A5478,
        eye=0x6A4478,
        cut="bob",
        hem=0.06,
        wide=0.155,
        fold=0.04,
        collar=WHITE,
        lock=0.80,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    for a in range(5):
        m.ball(
            (
                0.070 + 0.018 * math.cos(a * 1.257),
                HY + b + 0.055 + 0.018 * math.sin(a * 1.257),
                0.066,
            ),
            0.013,
            0xE8E2EA,
            n=16,
        )


def mokou(m, st):
    s = dict(
        trousers=True,
        skirt=0xA23028,
        top=0xDAD6D0,
        sleeve="long",
        arm=0xDAD6D0,
        cuff=0xDAD6D0,
        hair=0xCFCBD8,
        eye=0xA82A20,
        cut="very long",
        shoe=0x3A2A30,
        lock=0.70,
        belt=0x8A2822,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    bow(m, (0, HY + b + 0.085, -0.055), 0.095, 0xD8D2CC)
    for q in (-1, 1):
        m.tube(
            [
                (0.045 * q, 0.77 + b, 0.05),
                (0.045 * q, 0.68 + b, 0.072),
                (0.04 * q, 0.59 + b, 0.06),
            ],
            [0.008] * 3,
            0x8A2822,
            n=30,
            m=12,
        )


def youmu(m, st):
    G = 0x3B6656
    s = dict(
        skirt=G,
        top=G,
        sleeve="short",
        puff=WHITE,
        hair=0xC3CAD0,
        eye=0x46738C,
        cut="bob",
        hem=0.24,
        shoe=INK,
        fringe=6,
        lock=0.80,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    bow(m, (0.055, HY + b + 0.08, 0.03), 0.045, INK)
    lathe(m, (0, HY + b + 0.035, 0), [(0.099, 0), (0.100, 0.012)], INK, tilt=-0.4, n=16)
    stick(m, (0.17, 0.80 + b, -0.10), (-0.20, 0.36 + b, -0.14), 0.013, 0x2F2A38)
    stick(m, (0.17, 0.80 + b, -0.10), (0.235, 0.875 + b, -0.095), 0.013, 0xB8A888)
    m.ball((-0.24, 0.80, -0.02), (0.058, 0.052, 0.052), 0xDFEAF0)
    m.tube(
        [(-0.25, 0.77, -0.03), (-0.31, 0.70, -0.07), (-0.27, 0.62, -0.10)],
        [0.044, 0.024, 0.003],
        0xDFEAF0,
    )


def yuyuko(m, st):
    B = 0x8FB0CC
    s = dict(
        skirt=B,
        top=B,
        sleeve="wide",
        arm=B,
        cuff=0xE0E6EA,
        belt=0x46608A,
        hair=0xCF93AA,
        eye=0x944A60,
        cut="mid",
        hem=0.05,
        wide=0.18,
        collar=WHITE,
        lock=0.78,
        hold={1: ((0.14, 0.64, 0.05), (0.11, 0.66, 0.14))},
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    mob_cap(m, b, B, 0xE0E6EA)
    x, y, z = h[1]
    m.sheet(
        (x - 0.10, y + 0.12, z + 0.02),
        (x + 0.10, y + 0.13, z + 0.02),
        (x + 0.012, y, z + 0.02),
        (x - 0.012, y, z + 0.02),
        0xDFB0C4,
    )


def fairy(m, st):
    s = dict(
        skirt=0xB8707E,
        top=0xB8707E,
        sleeve="short",
        hair=0xB98A4E,
        eye=0x5F7A3A,
        cut="mid",
        hem=0.26,
        shoe=0x74485A,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    bow(m, (0, HY + b + 0.075, -0.05), 0.075, WHITE)
    insect(m, b, 0xC4DCD4)


def insect(m, b, c, size=1.0):
    for q in (-1, 1):
        o = np.array([0.02 * q, 0.70 + b, -0.075])
        for up, l in ((0.62, 0.30), (-0.25, 0.22)):
            d = np.array([math.cos(up) * q, math.sin(up), -0.35]) * l * size
            m.tube([o, o + d * 0.6, o + d], [0.008, 0.062, 0.020], c, squash=0.14, n=50)


def alice(m, st):
    B = 0x44669A
    s = dict(
        skirt=B,
        top=B,
        sleeve="short",
        puff=WHITE,
        belt=0xB05A70,
        hair=0xCCAE62,
        eye=0x44689C,
        cut="bob",
        hem=0.10,
        shoe=0x5A3830,
    )
    b, h = body(m, st, s)
    m.bell(
        (0, 0), 0.80 + b, 0.70 + b, 0.05, 0.118, WHITE, curve=0.8, folds=7, depth=0.05
    )
    head(m, b, s)
    hair(m, b, s)
    lathe(
        m,
        (0, HY + b + 0.03, 0),
        [(0.099, 0), (0.100, 0.018)],
        0xA83C3C,
        tilt=-0.4,
        n=16,
    )
    m.ball((-0.24, 0.72, 0.06), 0.034, SKIN, n=24)
    m.ball(
        (-0.24, 0.735, 0.05),
        0.036,
        0xCCAE62,
        n=24,
        keep=lambda v, e: (e > 0.3) | (abs(v) > 1.3),
    )
    m.bell((-0.24, 0.06), 0.69, 0.58, 0.014, 0.045, 0xA23C38, n=30, m=60)


def sanae(m, st):
    B = 0x365F9E
    s = dict(
        skirt=B,
        top=0xDCD9D2,
        sleeve="loose",
        arm=0xDCD9D2,
        cuff=B,
        hair=0x4C8A62,
        eye=0x3A7A50,
        cut="long",
        shoe=0x4A3830,
        bands=[(0.80, 0.86, 0xDCE4EA)],
        collar=B,
        hold={1: ((0.13, 0.64, 0.05), (0.13, 0.585, 0.12))},
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    m.ball((0.062, HY + b + 0.062, 0.062), (0.022, 0.018, 0.016), 0x86B060, n=20)
    x, y, z = h[1]
    stick(m, (x, y - 0.12, z), (x + 0.01, y + 0.26, z + 0.03), 0.009, 0x7A5232)
    for q in (-1, 1):
        m.sheet(
            (x, y + 0.27, z + 0.03),
            (x + 0.05 * q, y + 0.25, z + 0.03),
            (x + 0.04 * q, y + 0.15, z + 0.04),
            (x, y + 0.13, z + 0.04),
            0xD8E0EE,
        )


def aya(m, st):
    K = 0x2C2A34
    s = dict(
        skirt=K,
        top=0xDCD9D2,
        sleeve="short",
        hair=0x2B2730,
        eye=0x9C2C26,
        cut="bob",
        hem=0.27,
        trim=0xDCD9D2,
        shoe=0xA8322C,
        lock=0.80,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    lathe(
        m,
        (0, HY + b + 0.095, 0.0),
        [(0.045, 0), (0.040, 0.04), (0.002, 0.045)],
        0xA8322C,
        n=30,
    )
    for q in (-1, 1):
        o = np.array([0.03 * q, 0.70 + b, -0.08])
        tip = o + np.array([0.30 * q, 0.14, -0.10])
        m.sheet(
            o + [0, 0.05, 0],
            tip,
            tip + [-0.02 * q, -0.22, 0],
            o + [0.03 * q, -0.12, -0.02],
            0x322E3A,
            bend=(0, 0, -0.05),
            keep=lambda u, v: u < 0.7 + 0.3 * np.abs(np.sin(v * math.pi * 3)),
        )


def nitori(m, st):
    B = 0x4680AA
    s = dict(
        skirt=0x3A6A94,
        top=B,
        sleeve="long",
        arm=B,
        cuff=0xC6D8E2,
        hair=0x62A2C0,
        eye=0x2F6488,
        cut="mid",
        hem=0.22,
        shoe=0x3C5A4A,
        lock=0.76,
        bands=[],
    )
    b, h = body(m, st, s)
    m.tube(
        [(0, 0.56 + b, -0.13), (0, 0.76 + b, -0.13)],
        [0.095, 0.090],
        0x55764A,
        squash=0.6,
    )
    head(m, b, s)
    hair(m, b, s)
    y = HY + b + 0.045
    m.ball(
        (0, y + 0.012, -0.008), (0.104, 0.070, 0.102), 0x4A8052, keep=lambda v, e: e > 0
    )
    m.ball((0, y + 0.012, 0.085), (0.070, 0.008, 0.055), 0x3C6C46, n=30)


def yuugi(m, st):
    s = dict(
        skirt=0x5A6A94,
        top=0xDCD9D2,
        sleeve="short",
        puff=0xDCD9D2,
        trim=0xA83430,
        hair=0xC9A75A,
        eye=0xA83430,
        cut="very long",
        hem=0.05,
        wide=0.17,
        hold={1: ((0.14, 0.64, 0.04), (0.16, 0.62, 0.14))},
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    m.tube(
        [
            (0, HY + b + 0.06, 0.075),
            (0, HY + b + 0.13, 0.105),
            (0, HY + b + 0.20, 0.115),
        ],
        [0.020, 0.015, 0.002],
        0xB03A34,
    )
    x, y, z = h[1]
    lathe(
        m, (x, y + 0.02, z), [(0.018, 0), (0.05, 0.012), (0.075, 0.035)], 0xA83430, n=30
    )


def satori(m, st):
    s = dict(
        skirt=0xC894A6,
        top=0x7F9FBE,
        sleeve="long",
        arm=0x7F9FBE,
        cuff=0xC8A656,
        hair=0xB086A4,
        eye=0x8C3C66,
        cut="bob",
        shoe=0xA06A80,
        trim=0xE0CCD4,
        fringe=6,
        lock=0.80,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    lathe(m, (0, HY + b + 0.03, 0), [(0.099, 0), (0.100, 0.012)], INK, tilt=-0.4, n=16)
    m.tube(
        [
            (0.06, 0.70 + b, 0.07),
            (0.14, 0.68 + b, 0.13),
            (0.09, 0.62 + b, 0.15),
            (0, 0.60 + b, 0.15),
        ],
        [0.006] * 4,
        0xA83044,
        m=10,
    )
    m.ball(
        (0, 0.64 + b, 0.13),
        0.036,
        0xC84A5C,
        n=30,
        paint=lambda v, e, c: np.where(
            (np.hypot(v, e) < 0.7)[..., None],
            np.where((np.hypot(v, e) < 0.35)[..., None], rgb(INK), rgb(0xE8DCDC)),
            c,
        ),
    )


def komachi(m, st):
    B = 0x44608C
    s = dict(
        skirt=B,
        top=0xDCD9D2,
        sleeve="short",
        puff=0xDCD9D2,
        belt=0x7A5232,
        hair=0xA83C32,
        eye=0xA83C32,
        cut="short",
        hem=0.09,
        wide=0.16,
        shoe=0x5A3E2C,
        sock=SKIN,
        hold={1: ((0.15, 0.62, 0.02), (0.16, 0.56, 0.10))},
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    for q in (-1, 1):
        m.tube(
            [
                (0.080 * q, HY + b + 0.03, 0),
                (0.145 * q, HY + b, 0.0),
                (0.150 * q, HY + b - 0.10, 0.0),
            ],
            [0.020, 0.034, 0.010],
            0xA83C32,
        )
    x, y, z = h[1]
    stick(m, (x + 0.02, 0.04, z), (x - 0.02, 1.14, z - 0.02), 0.012, 0x6F4C30)
    m.sheet(
        (x - 0.02, 1.15, z - 0.02),
        (x - 0.42, 1.02, z - 0.02),
        (x - 0.42, 1.015, z - 0.02),
        (x - 0.02, 1.07, z - 0.02),
        0xC4CED6,
        bend=(0, 0.09, 0),
    )


def rabbit_ears(m, b, c, inner, long=True):
    y = HY + b
    for q in (-1, 1):
        if long:
            m.tube(
                [
                    (0.035 * q, y + 0.07, -0.01),
                    (0.050 * q, y + 0.18, -0.01),
                    (0.070 * q, y + 0.24, 0.02),
                    (0.085 * q, y + 0.20, 0.06),
                ],
                [0.016, 0.022, 0.021, 0.008],
                c,
                squash=0.6,
            )
        else:
            m.tube(
                [
                    (0.050 * q, y + 0.075, 0.0),
                    (0.105 * q, y + 0.085, 0.01),
                    (0.125 * q, y + 0.0, 0.02),
                ],
                [0.018, 0.030, 0.018],
                c,
                squash=0.6,
            )


def reisen(m, st):
    s = dict(
        skirt=0xB98A96,
        top=0x363A58,
        sleeve="long",
        arm=0x363A58,
        hair=0xA995C4,
        eye=0xB0202C,
        cut="very long",
        hem=0.27,
        shoe=0x4A3830,
        collar=WHITE,
        trim=0xDCC4CA,
        front=None,
    )
    b, h = body(m, st, s)
    m.sheet(
        (-0.013, 0.77 + b, 0.058),
        (0.013, 0.77 + b, 0.058),
        (0.016, 0.65 + b, 0.078),
        (-0.016, 0.65 + b, 0.078),
        0xB3302C,
    )
    head(m, b, s)
    hair(m, b, s)
    rabbit_ears(m, b, 0xE0D8DA, 0)


def tewi(m, st):
    P_ = 0xD09AA6
    s = dict(
        skirt=P_,
        top=P_,
        sleeve="short",
        puff=P_,
        hair=0x2E2428,
        eye=0x8C3A30,
        cut="bob",
        hem=0.24,
        sock=SKIN,
        shoe=SKIN,
        lock=0.80,
        fringe=7,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    rabbit_ears(m, b, 0xE2DAD6, 0, False)
    m.tube([(0, 0.76 + b, 0.075), (0, 0.69 + b, 0.085)], [0.015, 0.004], 0xC8742C, n=20)


def kaguya(m, st):
    s = dict(
        skirt=0x7A2A38,
        top=0xCF8FA2,
        sleeve="wide",
        arm=0xCF8FA2,
        cuff=0xE6D2D6,
        trim=0xB8923E,
        hair=0x241E28,
        eye=0x4A3040,
        cut="very long",
        hem=0.03,
        wide=0.21,
        fringe=3,
        part=1.57,
        lock=0.66,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    for y in (0.745, 0.69):
        bow(m, (0, y + b, 0.074), 0.024, WHITE)


def eirin(m, st):
    R, B = 0xA2383A, 0x33497C
    s = dict(
        skirt=B,
        top=R,
        sleeve="short",
        puff=WHITE,
        hair=0xC4C6D0,
        eye=0x546080,
        cut="mid",
        hem=0.07,
        wide=0.17,
        shoe=INK,
    )
    b, h = body(m, st, s)
    m.bell(
        (0, 0),
        0.60 + b,
        0.068,
        0.068,
        0.174,
        R,
        folds=9,
        depth=0.07,
        curve=0.72,
        span=(-math.pi, 0),
    )
    head(m, b, s)
    hair(m, b, s)
    m.tube(
        [(0, 0.86 + b, -0.10), (0, 0.66 + b, -0.13), (0, 0.42 + b, -0.15)],
        [0.034, 0.036, 0.014],
        0xC4C6D0,
        paint=lambda t, c: c * (0.80 + 0.25 * np.abs(np.sin(t * 16)))[..., None],
    )
    m.ball((0, HY + b + 0.075, -0.01), (0.100, 0.044, 0.098), B)
    m.ball((0, HY + b + 0.082, 0.082), 0.014, 0xD8B24A, n=16)


def traveller(m, st, robe=0x808080):
    s = dict(
        skirt=robe,
        top=robe,
        sleeve="wide",
        arm=robe,
        cuff=robe,
        belt=0x4A3A36,
        hair=0x2C2428,
        eye=0x3A2C2C,
        cut="short",
        hem=0.10,
        wide=0.13,
        fold=0.05,
        shoe=0x6A4C34,
        bands=[],
        sock=0x4A4450,
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    lathe(
        m,
        (0, HY + b + 0.028, 0),
        [(0.205, -0.02), (0.10, 0.062), (0.003, 0.125)],
        0xB7975C,
        paint=lambda t, c: c * (0.86 + 0.16 * np.abs(np.sin(t * 22)))[..., None],
    )


def tane(m, st):
    """The old woman of the story: small, stooped and amused."""
    s = dict(
        sock=0x3C4668,
        skirt=0x3C4668,
        top=0x3C4668,
        sleeve="wide",
        arm=0x3C4668,
        cuff=0x2E3650,
        belt=0x9A7444,
        hair=0xAEACB4,
        eye=0x4A3A34,
        cut="short",
        hem=0.09,
        wide=0.15,
        fold=0.04,
        shoe=0x5A4030,
        bands=[],
        fringe=2,
        hold={
            1: ((0.15, 0.62, 0.02), (0.12, 0.56, 0.12)),
            -1: ((-0.14, 0.62, 0.03), (-0.16, 0.56, 0.14)),
        },
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    m.ball((0, HY + b + 0.10, -0.05), 0.042, 0xA5A3AC, n=30)
    stick(
        m, (-0.06, HY + b + 0.12, -0.05), (0.06, HY + b + 0.09, -0.05), 0.006, 0x7A4A30
    )
    m.bell(
        (0, 0),
        0.815 + b,
        0.60 + b,
        0.05,
        0.150,
        0x8A4A3C,
        curve=0.6,
        folds=6,
        depth=0.05,
        paint=hem(0, (0.90, 1, 0xC09050)),
    )
    x, y, z = h[1]
    for a, c in ((0, 0x8A5C36), (1, 0xA8743F)):
        m.tube(
            [
                (x + 0.02, y - 0.03 + a * 0.055, z - 0.03),
                (x + 0.02, y + 0.03 + a * 0.02, z - 0.03),
            ],
            [0.066, 0.066],
            c,
            squash=0.8,
            m=60,
            n=20,
        )
    x, y, z = h[-1]
    stick(m, (x, 0.02, z + 0.02), (x, y + 0.05, z), 0.012, 0x6F4C30)
    # Stooped: everything above the waist leans forward.
    out = []
    for p, n, c, f, t in m.parts:
        p = p.copy()
        k = np.clip((p[:, 1] - 0.55) / 0.4, 0, 1)
        held = (np.abs(p[:, 0]) > 0.10) & (p[:, 2] > 0.05)
        p[:, 2] += np.where(held, 0, 0.10 * k**1.4)
        p[:, 1] -= np.where(held, 0, 0.045 * k)
        out.append((p, n, c, f, t))
    m.parts = out


def momiji(m, st):
    s = dict(
        skirt=0x2C2A34,
        top=0xDCD9D2,
        sleeve="loose",
        arm=0xDCD9D2,
        cuff=0x9C3430,
        hair=0xD2D0D4,
        eye=0x9C3A2C,
        cut="bob",
        hem=0.22,
        sock=0x3A3440,
        shoe=0x8E3A30,
        lock=0.80,
        bands=[(0.80, 0.94, 0xA8322C)],
        hold={
            1: ((0.13, 0.64, 0.05), (0.14, 0.60, 0.13)),
            -1: ((-0.14, 0.64, 0.04), (-0.15, 0.60, 0.12)),
        },
    )
    b, h = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    y = HY + b
    lathe(
        m,
        (0, y + 0.095, 0.02),
        [(0.032, 0), (0.028, 0.03), (0.002, 0.034)],
        0xA8322C,
        n=24,
    )
    # A wolf's ears and tail.
    for q in (-1, 1):
        m.tube(
            [
                (0.056 * q, y + 0.07, -0.005),
                (0.074 * q, y + 0.125, -0.01),
                (0.080 * q, y + 0.165, -0.012),
            ],
            [0.030, 0.021, 0.002],
            0xD2D0D4,
            squash=0.5,
            n=30,
        )
    m.tube(
        [
            (0, 0.53 + b, -0.10),
            (0.03, 0.47 + b, -0.20),
            (0.05, 0.55 + b, -0.27),
            (0.05, 0.66 + b, -0.27),
        ],
        [0.024, 0.050, 0.052, 0.004],
        0xDCDAD8,
    )
    x, y, z = h[1]
    stick(m, (x, y - 0.05, z), (x + 0.01, y + 0.05, z + 0.02), 0.011, 0x6A3A34)
    m.sheet(
        (x - 0.012, y + 0.06, z + 0.03),
        (x + 0.032, y + 0.06, z + 0.03),
        (x + 0.050, y + 0.36, z + 0.10),
        (x + 0.020, y + 0.40, z + 0.10),
        0xB4BCC8,
    )
    x, y, z = h[-1]
    m.ball((x, y, z + 0.035), (0.085, 0.085, 0.022), 0xD8D4CC, n=50)
    m.ball((x, y, z + 0.044), (0.050, 0.050, 0.018), 0xA8322C, n=40)


def parsee(m, st):
    s = dict(
        skirt=0x3E5478,
        top=0x6E4E3C,
        sleeve="wide",
        arm=0x54443E,
        cuff=0x8A6E48,
        hair=0xC4A766,
        eye=0x2F9A50,
        cut="bob",
        hem=0.20,
        belt=0xB07A8A,
        shoe=0x4A3A44,
        lock=0.80,
        bands=[(0.80, 0.85, 0xB8923E), (0.90, 0.96, 0xB07A8A)],
        front=None,
        collar=0xB07A8A,
    )
    b, _ = body(m, st, s)
    head(m, b, s)
    hair(m, b, s)
    for q in (-1, 1):
        m.tube(
            [(0.088 * q, HY + b - 0.012, 0.0), (0.150 * q, HY + b + 0.018, -0.015)],
            [0.018, 0.002],
            SKIN,
            squash=0.5,
            n=24,
        )
    m.tube(
        [(0, 0.76 + b, 0.055), (0.02, 0.66 + b, 0.085), (0.03, 0.56 + b, 0.105)],
        [0.018, 0.016, 0.014],
        0xB07A8A,
        squash=0.5,
    )


ROBES = [0x59698F, 0x64805E, 0x8A6A90, 0x96743F, 0x4E7E7E, 0x868A96]
PEOPLE = dict(
    momiji=momiji,
    parsee=parsee,
    tane=tane,
    **{
        f"traveller{i}": (lambda m, st, r=r: traveller(m, st, r))
        for i, r in enumerate(ROBES)
    },
    reimu=reimu,
    marisa=marisa,
    cirno=cirno,
    remilia=remilia,
    meiling=meiling,
    sakuya=sakuya,
    patchouli=patchouli,
    keine=keine,
    akyuu=akyuu,
    mokou=mokou,
    youmu=youmu,
    yuyuko=yuyuko,
    fairy=fairy,
    alice=alice,
    sanae=sanae,
    aya=aya,
    nitori=nitori,
    yuugi=yuugi,
    satori=satori,
    komachi=komachi,
    reisen=reisen,
    tewi=tewi,
    kaguya=kaguya,
    eirin=eirin,
)
SMALL = dict(
    tane=0.82, cirno=0.84, fairy=0.82, remilia=0.84, tewi=0.84, satori=0.9, akyuu=0.88
)
# From the front, on towards the viewer's right.
TURNS = [math.radians(a) for a in range(0, 360, 45)]


def portrait(name, rows=450):
    """Somebody seen from nearer, 3:4, for the screens where they speak."""
    from PIL import Image

    rig.DENSE = 3.9
    m = Model()
    PEOPLE[name](m, 0)
    im = m.render(
        math.radians(24),
        wide=396,
        high=528,
        rows=rows * (0.5 + 0.5 * SMALL.get(name, 1)),
        foot=498,
    )
    return Image.fromarray(im)


def sheet(name):
    from PIL import Image

    rig.DENSE = 1.6
    rows = []
    for yaw in TURNS:
        row = []
        for step in (0, 1, 2):
            m = Model()
            PEOPLE[name](m, step)
            row.append(m.render(yaw, rows=128 * SMALL.get(name, 1.0)))
        rows.append(np.concatenate(row, 1))
    return Image.fromarray(np.concatenate(rows, 0))


def few(im):
    """Fewer steps of each colour than anybody can see, for a smaller file."""
    a = np.asarray(im) // 4 * 4 + 2
    a[..., 3] = np.round(np.asarray(im)[..., 3] / 17) * 17
    a[a[..., 3] == 0] = 0
    return a


def folder(name):
    """Where the pictures of somebody are: in a content pack, or in the game."""
    packs = [p.parent.parent for p in PACKS.glob(f"*/people/{name}.png")]
    return packs[0] if packs else ASSETS


def save(name):
    from PIL import Image

    into = folder(name)
    few_colours = sheet(name).quantize(256, method=2)
    few_colours.save(f"{into}/people/{name}.png", optimize=True)
    if not name.startswith("traveller"):
        near = Image.fromarray(few(portrait(name)))
        near.save(f"{into}/portraits/{name}.png", optimize=True)


if __name__ == "__main__":
    from multiprocessing import Pool

    with Pool(3) as p:
        p.map(save, sys.argv[1:] or list(PEOPLE))
