"""Generate the Kestrel display assembly. All lengths are in metres.

The aft end is at x = -48. The top of the ship faces +Y.
Solid envelopes locate modules. Lines denote surface details and cable paths.
"""

import json
from math import cos, pi, radians, sin
from pathlib import Path

X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)
PITCH = 6
KEEL_RADIUS = 1.12
FRAME_RADIUS = 4.8
shapes = []
names = [
    "Reactor",
    "Capacitors",
    "Optical tracker",
    "Hull frames",
    "Radiators",
    "Main drives",
    "Propellant",
    "Resonance cannon",
    "Attitude jets",
    "Turret mounts",
    "Avionics",
    "Photovoltaics",
    "Radar dish",
    "Crew quarters",
    "Access galley",
    "Jump drive",
    "Exotic matter vessel",
]
notes = [
    "Aft power module",
    "2 banks of 8 cells",
    "Bow gimbal",
    "96 m hull, 99.4 m with probes",
    "4 diagonal wings, 28 panels",
    "3 engine bells",
    "6 independent tanks",
    "Twin exciters, 1 chamber, 4 focusing rings",
    "8 control pods",
    "Two triple turrets",
    "Bow probes, radome and hull aerials",
    "2 wings, 12 hinged panels",
    "4 m reflector above the forward capacitor trays",
    "4 habitats, shared transfer node",
    "29 m passage, 1 m bore",
    "Four field coils",
    "3.2 m capsule, three nested field coils",
]


def emit(part, kind, weight, **kw):
    shapes.append(dict(part=part, kind=kind, weight=weight, **kw))


def box(part, center, size, w=0.75):
    emit(part, "box", w, center=center, size=size)


def tube(part, a, b, r, end=None, w=0.68, **kw):
    emit(part, "tube", w, a=a, b=b, r=r, end=end if end is not None else r, **kw)


def ring(part, center, axis, r, inner, length, w=0.72):
    emit(part, "ring", w, center=center, axis=axis, r=r, inner=inner, length=length)


def line(part, a, b, w=0.45):
    emit(part, "line", w, a=a, b=b)


def radial(x, r, a):
    return x, r * cos(a), r * sin(a)


def angles(n, offset=0):
    return [offset + 2 * pi * i / n for i in range(n)]


# The forward pair straddles the turret foundations. The last web seats
# on the chamber outlet, before the smaller focusing rings.
INJECTOR_X, OUTLET_X = -8.6, 25.6
HOOP_PITCH = (OUTLET_X - INJECTOR_X) / 6
CONTAINMENT = tuple(round(INJECTOR_X + i * HOOP_PITCH, 6) for i in range(7))
FRAME_STATIONS = (-26, -20, -14, *CONTAINMENT)


def containment(x):
    # The hull web carries the winding and two insulated retaining flanges.
    # Keep the dorsal rim below the access tube and the aft firing line.
    inner = 3.78 if x == CONTAINMENT[-1] else 3.94
    ring(7, (x, 0, 0), X, 4.44, inner, 0.82, 0.81)
    for side in (-1, 1):
        ring(7, (x + 0.43 * side, 0, 0), X, 4.51, inner - 0.075, 0.11, 0.93)
    start = len(shapes)
    ring(7, (x, 0, 0), X, 5.14, 4.79, 0.14, 1.05)
    for side in (-1, 1):
        ring(7, (x + side * 0.24, 0, 0), X, inner + 0.035, inner - 0.11, 0.095, 0.88)
    for shape in shapes[start:]:
        shape["stage"] = 6


def frames():
    # Hoops rest on four longitudinal longerons. Tie opposite webs into the spine.
    for x in FRAME_STATIONS:
        if x in CONTAINMENT:
            containment(x)
        ring(3, (x, 0, 0), X, FRAME_RADIUS, 4.42, 0.46)
        for side in (-1, 1):
            ring(3, (x + 0.19 * side, 0, 0), X, 4.94, FRAME_RADIUS, 0.08, 0.85)
        for a in angles(8, pi / 8):
            if x < -14:
                tube(
                    3,
                    radial(x + 0.23, 4.61, a),
                    radial(x + PITCH - 0.23, 4.61, a),
                    0.095,
                )
            line(3, radial(x - 0.22, 4.8, a), radial(x + 0.22, 4.8, a))
    # Outboard service routes follow the frame contour.
    for a in angles(4, pi / 4):
        tube(3, radial(-38, 5.04, a), radial(16, 5.04, a), 0.115)
        for x in (-38, -32, -26, -20, -14, *CONTAINMENT[:5]):
            tube(3, radial(x, 4.8, a), radial(x, 4.97, a), 0.15)
    # The heavy aft thrust plate carries the three drives.
    tube(3, (-38, 0, 0), (-37.42, 0, 0), 4.8)
    for x in (-37.8, -32):
        ring(3, (x, 0, 0), X, 5.05, 4.8, 0.24)


def telescope_truss():
    # Stagger the sockets by half a quadrant on successive hoops. Each
    # pair of neighbouring sockets on one hoop shares a node on the next.
    stations = (-37.8, -32, *FRAME_STATIONS)

    def sockets(x, cardinal):
        # Split the dorsal node around the crew passage and both nodes
        # around the turret foundations. Keep the side windows unobstructed.
        if cardinal:
            top = (
                (4.36, 2.8)
                if x >= 14
                else (4.92, 1.54)
                if x in (-20, INJECTOR_X)
                else (5.02, 0)
            )
            bottom = (-4.36, 2.8) if x >= 14 else (-5.16, 0)
            flank = (0, 5.46)
            return (top, flank, flank, bottom)
        upper = (
            (3.0, 4.65)
            if x == CONTAINMENT[1]
            else (3.85, 3.65)
            if x == -26
            else (3.54, 3.94)
        )
        lower = (-4.5, 2.08) if -14 <= x <= 9 else (-3.62, 3.8)
        return (upper, upper, lower, lower)

    for side in (-1, 1):
        previous = []
        for i, x in enumerate(stations):
            nodes = [(x, y, side * z) for y, z in sockets(x, i % 2)]
            for _, y, z in dict.fromkeys(nodes):
                if side == -1 and z == 0:
                    continue
                length = (y * y + z * z) ** 0.5
                seat = (x, y * 4.65 / length, z * 4.65 / length)
                tube(3, seat, (x, y, z), 0.27, 0.19, w=0.76)
                half = 0.19 if i == 0 else 0.26
                tube(3, (x - half, y, z), (x + half, y, z), 0.21, w=0.86)
            for start, end in zip(previous, nodes):
                tube(3, start, end, 0.093, w=0.94)
            previous = nodes


def power():
    tube(0, (-37.42, 0, 0), (-26.23, 0, 0), 3.38)
    for x in [-36.8, -35.6, -34.4, -33.2, -32, -30.8, -29.6, -28.4, -27.2]:
        ring(0, (x, 0, 0), X, 3.89, 3.38, 0.31)
    for a in angles(12):
        tube(0, radial(-37.42, 4.15, a), radial(-26.71, 4.15, a), 0.255)
        for x in (-36.8, -32, -27.2):
            ring(0, radial(x, 4.15, a), X, 0.34, 0.255, 0.2)
    ring(0, (-26.47, 0, 0), X, 4.76, 3.38, 0.48)
    ring(0, (-32, 0, 0), X, 4.8, 4.49, 0.3)
    for a in angles(6):
        tube(3, radial(-32, 3.84, a + pi / 12), radial(-32, 4.5, a + pi / 12), 0.13)
    for sign in (-1, 1):
        for x in (-34.9, -29.1):
            box(3, (x, 0, sign * 4.83), (4.84, 2.56, 0.14), 0.93)
            box(3, (x, 0.12, sign * 4.995), (3.98, 1.95, 0.19))
            box(3, (x, 0, sign * 4.47), (0.31, 2, 0.16))
            for y in (-0.81, 0.81):
                line(3, (x - 1.98, y, sign * 5.09), (x + 1.98, y, sign * 5.09))
                tube(3, (x, y, sign * 4.55), (x, y, sign * 4.76), 0.15)
            for i in range(5):
                line(
                    3,
                    (x - 1.6 + i * 0.28, -0.5, sign * 5.09),
                    (x - 1.6 + i * 0.28, 0.5, sign * 5.09),
                )
    # Place the side trays below the centreline to expose the central slot.
    for s in (-1, 1):
        y = -2.56
        box(1, (-2, y, s * 4.58), (24, 1.69, 0.3))
        for x in CONTAINMENT[:4]:
            box(3, (x, y, s * 4.20), (0.3, 0.9, 0.46))
        for i in range(8):
            start = len(shapes)
            x = -12.5 + 3 * i
            box(1, (x, y, s * 5.27), (2.84, 1.46, 1.08))
            box(1, (x, y, s * 5.855), (2.5, 1.2, 0.09))
            for offset in (-0.38, 0, 0.38):
                line(1, (x - 1, y + offset, s * 5.9), (x + 1, y + offset, s * 5.9))
            # Number matching cells on both trays from aft to bow.
            for shape in shapes[start:]:
                shape["cell"] = i + 1
        tube(1, (-14, y + 0.95, s * 4.7), (10, y + 0.95, s * 4.7), 0.11)


TIE_STATIONS = (22.95, 27.55, 32.15, 36.75, 41.35, 45.95)


def spine():
    tube(7, (-26.23, 0, 0), (-14, 0, 0), KEEL_RADIUS)

    def spar(end, y, z, height, width, weight):
        x = (INJECTOR_X + end) / 2
        box(7, (x, y, z), (end - INJECTOR_X, height, width), weight)

    for s in (-1, 1):
        spar(47, s * 1.92, 0, 1.28, 2.42, 1)
        spar(47, s * 1.19, 0, 0.18, 1.84, 1)
        spar(20, s * 2.84, 0, 0.56, 1.55, 0.85)
        for z in (-1, 1):
            spar(22.5, s * 2.04, z * 1.35, 0.68, 0.28, 0.84)
            box(7, (29.25, s * 1.84, z * 1.28), (13.5, 0.48, 0.14), 0.74)
            for i in range(6):
                x = 21.7 + i * 3.8
                box(7, (x, s * 2.77, z * 0.81), (3.42, 0.42, 0.54), 0.78)
                line(7, (x - 1.43, s * 2.98, z * 0.8), (x + 1.43, s * 2.98, z * 0.8))
            for x in TIE_STATIONS:
                box(7, (x, s * 1.98, z * 1.4), (1.5, 0.99, 0.38), 0.94)
        box(7, (44.7, s * 2.96, 0), (4.6, 0.8, 2.64), 1)
        box(7, (45.2, s * 3.52, 0), (2.4, 0.32, 2.12), 1)
        box(7, (46.86, s * 3.54, 0), (0.56, 0.36, 1.66), 1)
        for x in CONTAINMENT[2:5]:
            tube(3, (x, s * 3.78, 0), (x, s * 4.43, 0), 0.16)
    for x in CONTAINMENT[2:5]:
        ring(7, (x, 0, 0), X, 3.78, 3.38, 0.5, 0.83)
        for s in (-1, 1):
            box(7, (x, s * 3.25, 0), (0.46, 0.3, 0.65))


def exotic_matter_vessel():
    # A spherical capsule in the open bay between the tank frame and injector.
    part = 16
    x = (-14 + INJECTOR_X) / 2
    center = (x, 0, 0)
    emit(part, "ball", 0.51, center=center, r=1.6)
    for side in (-1, 1):
        tube(part, (x + side * 1.47, 0, 0), (x + side * 2.7, 0, 0), 0.42, 0.29)
        ring(part, (x + side * 1.59, 0, 0), X, 0.58, 0.38, 0.2)
        ring(part, (x + side * 2.5, 0, 0), X, 0.52, 0.28, 0.18)
        # Four diagonal stays on each face bypass the capsule.
        for a in angles(4, pi / 4):
            tube(
                part,
                radial(x + side * 2.67, 4.56, a),
                radial(x + side * 1.91, 1.34, a),
                0.105,
            )
            tube(part, radial(x + side * 1.91, 1.34, a), (x + side * 2.02, 0, 0), 0.082)
    # Two inclined loops share lateral bearings. A third surrounds both.
    for sign in (-1, 1):
        tube(part, (x, 0, sign * 1.52), (x, 0, sign * 2.24), 0.16)
        ring(part, (x, 0, sign * 2.21), Z, 0.28, 0.15, 0.12)
        tube(part, (x, sign * 1.52, 0), (x, sign * 2.43, 0), 0.15)
        ring(part, (x, sign * 2.33, 0), Y, 0.26, 0.14, 0.14)
    live = len(shapes)
    for axis, r in [((0.8, 0.6, 0), 1.88), ((0.8, -0.6, 0), 2.14), (Z, 2.42)]:
        ring(part, center, axis, r, r - 0.14, 0.21, 0.96)
    for shape in shapes[live:]:
        shape["stage"] = 6
    # The transfer flange meets the aft face of the injection head.
    tube(part, (INJECTOR_X - 0.26, 0, 0), (INJECTOR_X, 0, 0), 0.46, 2.79)


def chamber_ends():
    # Aft injection head at the vessel transfer flange.
    back = INJECTOR_X
    tube(7, (back, 0, 0), (back + 1.37, 0, 0), 2.79, 3.64, inner=1.91, inner_end=2.12)
    ring(7, (back + 0.1, 0, 0), X, 3.48, 2.67, 0.20, 0.94)
    ring(7, (back + 1.41, 0, 0), X, 3.82, 2.12, 0.18, 0.94)
    for a in angles(12, pi / 12):
        tube(7, radial(back + 0.14, 3.26, a), radial(back + 1.35, 3.63, a), 0.095)

    # The outlet contracts into the back of the first focusing ring.
    tube(7, (25.87, 0, 0), (26.94, 0, 0), 3.76, 3.23, inner=3.4, inner_end=2.96)
    ring(7, (25.85, 0, 0), X, 3.86, 3.34, 0.16, 0.96)
    for a in angles(12, pi / 12):
        line(7, radial(25.93, 3.74, a), radial(26.85, 3.29, a), 0.62)

    # The two exciter units sit above the side banks. Show the power path
    # from the capacitor bus through the insulators to the injection head.
    live = len(shapes)
    ring(7, (back + 1.56, 0, 0), X, 2.49, 2.09, 0.14, 1)
    ring(7, (25.72, 0, 0), X, 3.65, 3.37, 0.14, 1)
    for side in (-1, 1):
        z = side * 5.24
        y = -1.33
        for x in (back + 0.09, back + 2.31):
            tube(7, (x, -1.61, side * 4.7), (x, y, z), 0.145)
            ring(7, (x, y, z), X, 0.39, 0.23, 0.17, 0.9)
        tube(7, (back - 0.16, y, z), (back + 2.56, y, z), 0.26)
        for i in range(2):
            for j in range(5):
                x = back + 0.36 + i * 1.18 + j * 0.125
                ring(7, (x, y, z), X, 0.36, 0.25, 0.065, 0.76)
        box(7, (back + 1.2, y, z), (0.46, 0.71, 0.72))
        for dx in (-0.13, 0.13):
            tube(
                7,
                (back + 1.2 + dx, y, z),
                (back + 1.2 + dx, y, side * 3.04),
                0.092,
                w=0.92,
            )
    for shape in shapes[live:]:
        shape["stage"] = 1


def resonance_cannon():
    # Faceted covers leave windows onto the windings at each truss station.
    stations = TIE_STATIONS[1:-1]
    for stage, x in enumerate(stations, 1):
        start = len(shapes)
        ring(7, (x, 0, 0), X, 3.54, 3.13, 1.12, 0.78)
        for dx in (-0.61, 0.61):
            ring(7, (x + dx, 0, 0), X, 3.68, 3.07, 0.12, 0.9)
        ring(7, (x, 0, 0), X, 2.52, 2.34, 0.34, 0.88)
        for a in angles(6, pi / 6):
            tube(7, radial(x, 2.49, a), radial(x, 3.16, a), 0.086)
        for a in angles(8, pi / 8):

            def cover(u, a=a):
                return [
                    radial(u, r, a + da)
                    for r, da in [
                        (3.51, -0.21),
                        (3.92, -0.16),
                        (3.92, 0.16),
                        (3.51, 0.21),
                    ]
                ]

            emit(7, "loft", 0.92, base=cover(x - 0.72), top=cover(x + 0.72))
            for i in range(9):
                b = a + 0.23 + i * 0.04
                line(
                    7,
                    radial(x - 0.55, 3.55, b),
                    radial(x + 0.55, 3.55, b + 0.012),
                    0.48,
                )
        for shape in shapes[start:]:
            shape["stage"] = stage
        box(7, (x, 1.38, -3.72), (0.76, 0.72, 0.52))
    for y in (1.23, 1.53):
        tube(7, (stations[0], y, -3.94), (stations[-1], y, -3.94), 0.085)

    # Recess the inner rings within the existing bow end plates.
    start = len(shapes)
    for x, outer, inner, width in (
        (47.56, 3.82, 3.48, 0.88),
        (47.48, 2.98, 2.76, 0.54),
        (47.36, 2.18, 1.94, 0.38),
    ):
        ring(7, (x, 0, 0), X, outer, inner, width, 1)
    for a in angles(6, pi / 6):
        tube(7, radial(47.36, 2.12, a), radial(47.68, 3.55, a), 0.085)
        tube(7, radial(47.74, 3.57, a), radial(47.74, 3.12, a), 0.19, 0.14)
        ring(7, radial(47.74, 3.14, a), radial(0, 1, a), 0.17, 0.105, 0.12)

    for shape in shapes[start:]:
        shape["stage"] = 5

    # The survey conversion added one optical boom on the starboard side.
    for x in (stations[1], stations[-1]):
        tube(7, (x, -1.42, 3.49), (x, -1.42, 4.95), 0.1)
        tube(7, (x - 0.6, -1.42, 3.49), (x, -1.42, 4.83), 0.055)
        ring(7, (x, -1.42, 4.95), X, 0.16, 0.08, 0.32)
    tube(7, (31.7, -1.42, 4.95), (46.4, -1.42, 4.95), 0.084)
    tube(7, (46.3, -1.42, 4.95), (47.27, -1.42, 4.95), 0.18, 0.33)
    ring(7, (47.38, -1.42, 4.95), X, 0.36, 0.26, 0.26)


def tanks():
    # Six independent pressure vessels with short frustum segments for the domes.
    for a in angles(6, pi / 6):

        def at(x, a=a):
            return radial(x, 2.88, a)

        tube(6, at(-24.4), at(-15.6), 1.25)
        for s in (-1, 1):
            x = -20 + s * 4.4
            for j in range(5):
                t = j * pi / 10
                v = (j + 1) * pi / 10
                tube(
                    6,
                    at(x + s * 1.25 * sin(t)),
                    at(x + s * 1.25 * sin(v)),
                    1.25 * cos(t),
                    max(0.08, 1.25 * cos(v)),
                    0.47,
                )
            tube(6, at(x + s * 1.25), at(x + s * 1.37), 0.08)
            ring(6, at(-20 + s * 3.22), X, 1.36, 1.25, 0.18)
            tube(
                3, radial(-20 + s * 3.22, 4.22, a), radial(-20 + s * 5.83, 4.57, a), 0.1
            )
            for t in (-0.41, 0.41):
                line(6, radial(x, 4.06, a + t * 0.18), radial(-20, 4.06, a + t * 0.18))
        ring(6, at(-20), X, 1.38, 1.25, 0.33)
        tube(3, radial(-20, 4.24, a), radial(-20, 4.43, a), 0.16)


def jump_drive():
    # Four insulated arcs. Leave the upper passage and lower firing lane open.
    x = -22.5
    part = 15

    def pt(a, r, dx=0):
        return radial(x + dx, r + 5.0, radians(a))

    def sector(a, b, inner, outer, half, w):
        def section(angle):
            return [
                pt(angle, r, dx)
                for r, dx in (
                    (inner, -half),
                    (outer, -half),
                    (outer, half),
                    (inner, half),
                )
            ]

        emit(part, "loft", w, base=section(a), top=section(b))

    for start in range(0, 360, 90):
        for i in range(14):
            a = start + 10 + i * 5
            sector(a, a + 5, 5.96, 7.28, 0.67, 0.64)
            # Exposed winding between the two retaining rails.
            for r in (5.93, 7.24):
                sector(a, a + 5, r, r + 0.17, 0.91, 0.84)
            for j in range(4):
                t = a + 0.6 + j * 1.25
                for side in (-1, 1):
                    line(
                        part, pt(t, 6.10, side * 0.674), pt(t, 7.24, side * 0.674), 0.52
                    )
            for r in (6.27, 6.4, 6.95, 7.08):
                for side in (-1, 1):
                    line(part, pt(a, r, side * 0.682), pt(a + 5, r, side * 0.682), 0.43)
        for t in (12, 30, 45, 60, 78):
            a = start + t
            sector(a - 1.8, a + 1.8, 5.78, 7.56, 1.0, 0.9)
            for side in (-1, 1):
                tube(part, pt(a, 6.66, side), pt(a, 6.66, side * 1.09), 0.137)
        # Each coil spans the two tank frames on paired open trusses.
        for t in (30, 60):
            a = start + t
            for frame, side in [(-26, -1), (-20, 1)]:
                root = radial(frame, 4.63, radians(a))
                socket = pt(a, 5.98, side * 0.69)
                tube(part, root, socket, 0.195, 0.135)
                tube(part, radial(frame, 4.64, radians(a + side * 8)), socket, 0.092)
                # Cables run alongside the main strut.
                for d in (-2.3, 2.3):
                    tube(
                        part,
                        radial(frame, 4.66, radians(a + d)),
                        pt(a + d, 6.04, side * 0.54),
                        0.052,
                    )
            tube(part, pt(a, 5.88, -0.81), pt(a, 5.88, 0.81), 0.24)


def wings():
    # Keep the hinges fixed. Extend the panel frames and coolant lines together.
    half_width = 1.68
    pitch = 2.2
    rail = half_width + 0.06
    tip = 7 + 7 * pitch
    x = -32
    for angle in angles(4, pi / 4):

        def point(dx, r, offset=0, a=angle):
            return (x + dx, r * cos(a) - offset * sin(a), r * sin(a) + offset * cos(a))

        def panel(dx, r, offset, width, height, depth, w=0.75):
            def face(depth_at):
                return [
                    point(dx + u * width / 2, r + v * height / 2, depth_at)
                    for u, v in [(-1, -1), (1, -1), (1, 1), (-1, 1)]
                ]

            emit(
                4,
                "loft",
                w,
                base=face(offset - depth / 2),
                top=face(offset + depth / 2),
            )

        panel(0, 5.52, 0, 1.36, 1.35, 1.31)
        tube(4, point(-0.96, 6.55), point(0.96, 6.55), 0.43)
        for sign in (-1, 1):
            tube(
                4,
                point(sign * 0.43, 4.25, sign * 0.23),
                point(sign * 0.43, 5, sign * 0.23),
                0.1,
            )
            tube(4, point(sign * 0.58, 6.8), point(sign * rail, 7.2), 0.09)
            tube(4, point(sign * rail, 7), point(sign * rail, tip), 0.085)
            tube(
                4,
                point(sign * 0.56, 6.85, -0.14),
                point(sign * 0.56, tip - 0.05, -0.14),
                0.095,
            )
            for j in range(7):
                r = 7 + pitch * j
                tube(
                    4,
                    point(sign * 0.56, r, -0.14),
                    point(sign * (rail - 0.07), r, -0.14),
                    0.061,
                )
                panel(sign * (rail - 0.08), r, -0.09, 0.16, 0.27, 0.17)
        for i in range(7):
            r = 7 + pitch * (i + 0.5)
            panel(0, r, 0, 2 * half_width, pitch - 0.05, 0.09, 0.83)
            for d in (-0.046, 0.046):
                for j in range(-5, 6):
                    line(
                        4,
                        point(j * half_width / 6, r - pitch / 2 + 0.04, d),
                        point(j * half_width / 6, r + pitch / 2 - 0.04, d),
                        0.23,
                    )
                for j in range(-3, 4):
                    line(
                        4,
                        point(-half_width, r + j * (pitch / 2 - 0.04) / 4, d),
                        point(half_width, r + j * (pitch / 2 - 0.04) / 4, d),
                        0.21,
                    )


def drives():
    for a in angles(3, pi):

        def at(x, a=a):
            return radial(x, 2.55, a)

        tube(5, at(-48), at(-46), 1.92, 1.62, inner=1.82, inner_end=1.52)
        tube(5, at(-46), at(-43.6), 1.62, 0.73, inner=1.52, inner_end=0.63)
        ring(5, at(-47.9), X, 2, 1.92, 0.2)
        tube(5, at(-43.6), at(-42.4), 0.73, 1.09)
        tube(5, at(-42.4), at(-38), 1.09)
        for x in [-42, -41.6, -41.2, -38.5]:
            ring(5, at(x), X, 1.35, 1.09, 0.2)
        for t in angles(8, a):
            _, y, z = at(0)
            line(
                5,
                (-47.86, y + 1.9 * cos(t), z + 1.9 * sin(t)),
                (-46, y + 1.62 * cos(t), z + 1.62 * sin(t)),
            )
            line(
                5,
                (-46, y + 1.62 * cos(t), z + 1.62 * sin(t)),
                (-43.6, y + 0.73 * cos(t), z + 0.73 * sin(t)),
            )
        tube(5, radial(-41.1, 3.8, a), radial(-38, 4.17, a), 0.32)
        ring(5, at(-40), X, 1.21, 1.09, 0.47)
        for t in angles(4, a + pi / 4):
            _, y, z = at(0)
            tube(
                5,
                (-41.1, y + 1.25 * cos(t), z + 1.25 * sin(t)),
                (-38, y + 1.62 * cos(t), z + 1.62 * sin(t)),
                0.1,
            )


TURRET_X = 22.0


def turret_foundation(side):
    # The fixed barbette bears on the spine and spans three hull frames.
    def at(x, height, z=0):
        return (x, side * height, z)

    box(9, at(TURRET_X, 3.04), (5.4, 0.20, 2.18))
    box(9, at(TURRET_X, 3.24), (5.4, 0.24, 2.96))
    tube(9, at(TURRET_X, 3.36), at(TURRET_X, 4.86), 1.98, 1.79)
    ring(9, at(TURRET_X, 3.47), Y, 2.14, 1.94, 0.22)
    box(9, at(TURRET_X, 5.02), (4.76, 0.38, 4.12))
    tube(9, at(TURRET_X, 5.21), at(TURRET_X, 5.67), 1.85, 1.59)
    ring(9, at(TURRET_X, 5.73), Y, 1.66, 0.94, 0.12)
    ring(9, at(TURRET_X, 5.85), Y, 1.51, 1.02, 0.12)

    for sign in (-1, 1):
        z = sign * 1.87
        box(9, at(TURRET_X, 4.26, z), (12.32, 0.42, 0.34))
        for h in (4.04, 4.48):
            box(9, at(TURRET_X, h, z), (12.32, 0.09, 0.49))
        # Tie the girders to the last hoop and the two forward truss chords.
        for x in (TURRET_X - 6, TURRET_X, TURRET_X + 6):
            tube(9, at(x, 4.62 - (x - 16) / 37.5, sign * 1.04), at(x, 4.25, z), 0.19)
            box(9, at(x, 4.25, z), (0.54, 0.68, 0.56))
        for direction in (-1, 1):
            # Triangular cheek plates link each deck corner to the longeron.
            outline = [
                (TURRET_X + direction * dx, h)
                for dx, h in [
                    (1.04, 3.27),
                    (2.42, 3.27),
                    (4.72, 4.1),
                    (4.72, 4.45),
                    (2.26, 4.85),
                    (1.04, 4.85),
                ]
            ]
            emit(
                9,
                "loft",
                0.82,
                base=[at(x, h, z - sign * 0.31) for x, h in outline],
                top=[at(x, h, z) for x, h in outline],
            )
            tube(
                9,
                at(TURRET_X + direction * 2.28, 3.42, z),
                at(TURRET_X + direction * 5.94, 4.21, z),
                0.155,
            )
            box(9, at(TURRET_X + direction * 1.92, 4.69, z), (0.37, 0.36, 0.42))


def controls():
    for x in (-37, 16):
        for s in (-1, 1):
            for k in (-1, 1):
                p = (x, s * 4.4, k * 4.4)
                tube(3, (x, 3.54 * s, 3.54 * k), (x, 4 * s, 4 * k), 0.19)
                box(8, p, (1.58, 0.85, 0.85))
                # Bias Y jets away from the panel planes. Opposite pods
                # cancel lateral thrust when they fire in pairs.
                cant = radians(22)
                for off in (-0.4, 0.4):
                    tube(
                        8,
                        (x + off, s * 4.80, k * 4.4),
                        (
                            x + off,
                            s * (4.80 + 0.60 * cos(cant)),
                            k * (4.4 + 0.60 * sin(cant)),
                        ),
                        0.105,
                        0.27,
                    )
                    # Forward Z jets also clear the lateral solar wings.
                    z_cant = cant if x > 0 else 0.0
                    tube(
                        8,
                        (x + off, s * 4.4, k * 4.80),
                        (
                            x + off,
                            s * (4.4 + 0.60 * sin(z_cant)),
                            k * (4.8 + 0.60 * cos(z_cant)),
                        ),
                        0.105,
                        0.27,
                    )
    for s in [-1, 1]:
        turret_foundation(s)
        moving = len(shapes)
        # A broad rear bustle and sloped face surround the three gun positions.
        start = len(shapes)
        y = s * 6.82
        lower = [(2.03, 1.12), (2.38, 1.52), (4.73, 1.52), (5.43, 1.09)]
        upper = [(2.19, 0.99), (2.48, 1.32), (4.47, 1.32), (4.94, 0.98)]

        def profile(plan, height, slope=0, s=s):
            outline = plan + [(x, -z) for x, z in reversed(plan)]
            return [(x, s * (height - slope * (x - 2.19)), z) for x, z in outline]

        foot = profile(lower, 5.91)
        shoulder = profile(lower, 6.24)
        roof = profile(upper, 7.53, 0.055)
        emit(9, "loft", 0.89, base=foot, top=shoulder)
        emit(9, "loft", 0.96, base=shoulder, top=roof)
        emit(9, "loft", 0.76, base=roof, top=profile(upper, 7.60, 0.055))
        # Rangefinder hoods, access covers and seams on the roof.
        for side in (-1, 1):
            tube(9, (2.94, s * 6.98, side * 1.34), (2.94, s * 6.98, side * 1.76), 0.22)
            ring(9, (2.94, s * 6.98, side * 1.74), Z, 0.25, 0.22, 0.11)
            box(9, (3.02, s * 7.56, side * 0.74), (0.68, 0.15, 0.47))
            for x in (3.51, 4.15):
                h = s * (7.6 - 0.055 * (x - 2.19))
                line(9, (x, h, 0), (x, h, side * 1.32))
            for j in range(6):
                x = 2.51 + j * 0.15
                line(9, (x, s * 6.51, side * 1.48), (x, s * 6.91, side * 1.42))
        tube(9, (3.88, s * 7.44, 0), (3.88, s * 7.61, 0), 0.32)
        ring(9, (3.88, s * 7.6, 0), Y, 0.35, 0.32, 0.065)
        tube(9, (5.48, y, -1.05), (5.48, y, 1.05), 0.36)
        for z in (-1.01, 1.01):
            ring(9, (5.48, y, z), Z, 0.39, 0.36, 0.09)
        for shape in shapes[start:]:
            shape["joint"] = 1 if s > 0 else 2
        start = len(shapes)
        # Scale each barrel about the hinge, keeping the spacing of the three bores.
        scale = 0.88
        for z in (-0.72, 0, 0.72):

            def station(x, y=y, z=z, scale=scale):
                return (5.48 + scale * (x - 5.48), y, z)

            tube(9, station(5.48), station(6.07), 0.31 * scale, 0.235 * scale)
            tube(9, station(6.07), station(7.56), 0.215 * scale, 0.175 * scale)
            tube(
                9,
                station(7.56),
                station(11.34),
                0.158 * scale,
                0.115 * scale,
                inner=0.077 * scale,
                inner_end=0.077 * scale,
            )
            for x, r in [(5.97, 0.246), (6.17, 0.211), (7.48, 0.176), (11.25, 0.115)]:
                ring(9, station(x), X, (r + 0.024) * scale, r * scale, 0.095 * scale)
        for shape in shapes[start:]:
            shape["joint"] = 3 if s > 0 else 4
        # The original gunhouse drawing uses the central frame as its datum.
        for shape in shapes[moving:]:
            for key in ("a", "b", "center"):
                if key in shape:
                    x, h, z = shape[key]
                    shape[key] = (x + TURRET_X - 4, h, z)
            for key in ("base", "top"):
                if key in shape:
                    shape[key] = [(x + TURRET_X - 4, h, z) for x, h, z in shape[key]]


def bow_sensors():
    # Instrument pallet bridges the upper truss, above the open rail channel.
    box(10, (44.65, 4.39, 0), (5.8, 0.48, 2.64))
    for side in (-1, 1):
        for x in (42.25, 46):
            box(10, (x, 4.01, side * 1.04), (0.44, 0.34, 0.36))
        box(10, (43.15, 5.04, side * 0.71), (2.38, 0.84, 1.08))
        box(10, (43.15, 5.03, side * 1.31), (1.98, 0.62, 0.15))
        for j in range(9):
            u = 42.4 + j * 0.18
            line(10, (u, 4.81, side * 1.39), (u, 5.25, side * 1.39), 0.44)

    # Slim parallel booms clear the forward optical aperture on both sides.
    for side in (-1, 1):
        z = side * 1.54
        box(10, (43.94, 5.01, side * 1.45), (0.54, 1.61, 0.46))
        for h, tip in ((4.42, 49.1), (5.01, 51.4), (5.60, 49.85)):
            tube(10, (44.21, h, z), (44.65, h, z), 0.13, 0.097)
            tube(10, (44.65, h, z), (46.72, h, z), 0.069, 0.05, w=0.82)
            ring(10, (46.68, h, z), X, 0.078, 0.05, 0.078)
            tube(10, (46.72, h, z), (tip, h, z), 0.046, 0.012, w=0.94)

    # The tracker looks down +X from the bow pallet.
    tube(2, (45.6, 4.63, 0), (45.6, 4.82, 0), 0.92)
    ring(2, (45.6, 4.74, 0), Y, 1.01, 0.92, 0.16)
    for side in (-1, 1):
        box(2, (45.6, 5.45, side * 0.85), (0.65, 1.26, 0.21))
        tube(2, (45.6, 5.87, side * 0.71), (45.6, 5.87, side * 1.06), 0.31)
    # Short optical bench with a recessed objective and offset guide camera.
    box(2, (45.62, 5.87, 0), (1.42, 1.26, 1.42))
    box(2, (46.39, 5.87, 0), (0.12, 1.17, 1.34))
    for y, z, r in [(5.87, -0.17, 0.46), (6.14, 0.44, 0.175), (5.68, 0.44, 0.13)]:
        ring(2, (46.58, y, z), X, r, r * 0.81, 0.26)
        tube(2, (46.45, y, z), (46.53, y, z), r * 0.81)
        ring(2, (46.55, y, z), X, r * 0.74, r * 0.67, 0.04)
    for i in range(6):
        x = 45.13 + i * 0.16
        line(2, (x, 6.5, -0.52), (x, 6.5, 0.52))

    # Seat the larger sphere between the aerials and tray, below the gun line.
    box(10, (40.92, 4.13, 0), (0.68, 0.24, 2.36))
    tube(10, (40.92, 4.25, 0), (40.92, 4.81, 0), 0.48, 0.34)
    ring(10, (40.92, 4.77, 0), Y, 0.435, 0.34, 0.11)
    emit(10, "ball", 0.56, center=(40.92, 5.62, 0), r=0.91)

    # The crossmember carries a longitudinal strip on the ship centreline.
    box(10, (38.5, 4.15, 0), (2.44, 0.14, 0.28))
    for x, tip in [(37.42, 5.78), (38.5, 6.38), (39.58, 5.78)]:
        tube(10, (x, 4.22, 0), (x, 4.53, 0), 0.105, 0.075)
        tube(10, (x, 4.53, 0), (x, 5.25, 0), 0.054, 0.037)
        tube(10, (x, 5.25, 0), (x, tip, 0), 0.037, 0.009, w=0.93)


def radar_dish():
    # Rotate the pedestal onto the side of the forward capacitor bay.
    start = len(shapes)
    tube(10, (10, 4.74, 0), (10, 5.2, 0), 0.52)
    tube(10, (10, 5.2, 0), (10, 6.55, 0), 0.34, 0.23)
    tube(10, (9.52, 6.42, 0), (10.48, 6.42, 0), 0.23)
    axis = (0, 0.8, 0.6)

    def point(h, r=0, a=0):
        return (
            10 + r * cos(a),
            6.42 + 0.8 * h - 0.6 * r * sin(a),
            0.6 * h + 0.8 * r * sin(a),
        )

    def depth(r):
        return 0.35 + r * r / 6

    tube(10, point(0), point(depth(0.32)), 0.29, 0.36)
    for i in range(6):
        r = 0.32 + i * 0.28
        tube(
            10,
            point(depth(r)),
            point(depth(r + 0.28)),
            r + 0.04,
            r + 0.32,
            inner=r,
            inner_end=r + 0.28,
            w=0.48,
        )
    ring(10, point(depth(2)), axis, 2.07, 2, 0.075)
    for a in angles(12):
        tube(10, point(0.26, 0.29, a), point(depth(2), 2.03, a), 0.026)
    for a in angles(3):
        tube(10, point(depth(2), 2.02, a), point(1.92, 0.115, a), 0.031)
    tube(10, point(1.78), point(2.1), 0.18, 0.115)

    for shape in shapes[start:]:
        shape["part"] = 12
        for key in ("a", "b", "axis", "center"):
            if key in shape:
                x, y, z = shape[key]
                shape[key] = (x, -z, y) if key == "axis" else (x - 9, 2.03 - z, y)

    # Span the bay under the dish.
    box(
        12,
        ((CONTAINMENT[1] + CONTAINMENT[2]) / 2, 2.03, 4.42),
        (HOOP_PITCH + 0.16, 0.54, 0.38),
    )
    box(12, (1, 2.03, 4.71), (1.32, 1.06, 0.22))


def hull_aerials():
    # A few stepped sockets make the fine tips legible against open space.
    def lance(base, axis, length):
        def at(d):
            return tuple(u + d * v for u, v in zip(base, axis))

        tube(10, base, at(0.29), 0.26, 0.20, w=0.85)
        tube(10, at(0.29), at(0.86), 0.146, 0.113)
        ring(10, at(0.81), axis, 0.154, 0.113, 0.095)
        tube(10, at(0.86), at(length), 0.091, 0.012, w=1.18)

    # The upper probes seat on the aft bulkhead face and its rim.
    lance((-38, 4.51, 0), (-1, 0, 0), 5.92)
    lance((-37.8, 5.04, 0), Y, 4.05)

    # Keep the lower outboard probe clear of the nozzle.
    y, z, x = -4.1, 2.37, -40.28
    tube(10, (-37.94, y, z), (x, y, z), 0.18, 0.149)
    tube(10, (-38, y * 0.8, z * 0.8), (x + 0.49, y, z), 0.085)
    box(10, (x, y, z), (0.64, 0.46, 0.46))
    lance((x - 0.28, y, z), (-1, 0, 0), 47.52 + x - 0.28)
    a = radians(-23)
    lance(radial(-26, 4.74, a), radial(0, 1, a), 3.87)
    a = radians(202)
    lance(radial(CONTAINMENT[0], 4.74, a), radial(0, 1, a), 2.42)
    lance((31, 4.22, -1.04), (0, 0, -1), 3.58)


def foredeck():
    for s in (-1, 1):
        # Lateral PV wings on separate hinges, between the radiator planes.
        y = -s * 1.32
        for offset in (-0.64, 0.64):
            tube(11, (CONTAINMENT[4], y, s * 4.47), (13 + offset, y, s * 6.05), 0.135)
        box(11, (13, y, s * 6.18), (1.6, 0.73, 0.53))
        tube(11, (11.05, y, s * 6.68), (14.95, y, s * 6.68), 0.265)
        for x in (11.46, 14.54):
            ring(11, (x, y, s * 6.68), X, 0.37, 0.265, 0.42)
            tube(11, (x, y, s * 6.96), (x, y, s * 19), 0.068)
        for row in range(6):
            z = s * (8 + row * 2)
            box(11, (13, y, z), (3.96, 0.06, 1.91), 0.83)
            for j in range(-3, 4):
                x = 13 + j * 0.5
                line(11, (x, y + 0.03, z - 0.95), (x, y + 0.03, z + 0.95), 0.36)
            for j in (-0.48, 0, 0.48):
                line(11, (11.02, y + 0.03, z + j), (14.98, y + 0.03, z + j), 0.33)
            for x in (11.4, 14.6):
                box(11, (x, y, z - s), (0.4, 0.19, 0.21))


def bow_trusses():
    # Join the two rail cheeks on both sides of the open channel.
    for z in (-1.4, 1.4):
        for i, x in enumerate(TIE_STATIONS):
            tube(7, (x, -1.98, z), (x, 1.98, z), 0.16, w=1)
            if i:
                y = 1.98 if i % 2 else -1.98
                tube(7, (TIE_STATIONS[i - 1], y, z), (x, -y, z), 0.117, w=0.9)

    # Keep the outer chords on the upper and lower rails.
    for side in (-1, 1):
        for flank in (-1, 1):

            def node(i, side=side, flank=flank):
                return (16 + 3.75 * i, side * (4.62 - 0.10 * i), flank * 1.04)

            tube(3, node(0), node(8), 0.116, w=0.83)
            for j in range(4):
                foot = (19.75 + 7.5 * j, side * 2.56, flank * 1.04)
                tube(3, node(j * 2), foot, 0.087, w=0.78)
                tube(3, foot, node(j * 2 + 2), 0.087, w=0.78)
            box(3, (46, side * 3.59, flank * 1.04), (0.48, 0.47, 0.37))
        for i in (2, 4, 6, 8):
            x = 16 + 3.75 * i
            y = side * (4.62 - 0.1 * i)
            tube(3, (x, y, -1.04), (x, y, 1.04), 0.093)


# Two inline pairs share a transverse transfer node between their end caps.
HABITAT_STATIONS = (-14.5, -5.5)
HABITAT_HEIGHT = 8.08
HABITAT_OFFSET = 1.36
HABITAT_HALF = 3.10
GALLEY_HEIGHT = 5.92


def crew_quarters():
    part = 13
    y = HABITAT_HEIGHT
    half = HABITAT_HALF
    mid = sum(HABITAT_STATIONS) / 2
    for x in HABITAT_STATIONS:
        outer = -1 if x < mid else 1
        for side in (-1, 1):
            z = side * HABITAT_OFFSET
            tube(part, (x - half, y, z), (x + half, y, z), 1.17, w=0.92)
            for sign in (-1, 1):

                def end(dx, x=x, z=z, sign=sign):
                    return (x + sign * (half + dx), y, z)

                ring(part, end(-0.12), X, 1.23, 1.17, 0.15, 0.88)
                ring(part, end(-0.29), X, 1.195, 1.17, 0.055, 0.54)
                if sign != outer:
                    # Taper to a berthing collar, leaving a central passage.
                    tube(part, end(0), end(0.42), 1.17, 0.79)
                    tube(part, end(0.42), end(0.86), 0.72, inner=0.53, inner_end=0.53)
                    for d in (0.46, 0.74):
                        ring(part, end(d), X, 0.84, 0.72, 0.10, 0.92)
                    continue
                for i in range(5):
                    a, b = i * pi / 10, (i + 1) * pi / 10
                    tube(
                        part,
                        end(0.68 * sin(a)),
                        end(0.68 * sin(b)),
                        1.17 * cos(a),
                        max(0.08, 1.17 * cos(b)),
                        w=0.37,
                    )
                if sign > 0:
                    tube(part, end(0.62), end(0.72), 0.21)
                    ring(part, end(0.73), X, 0.22, 0.14, 0.065)
                else:
                    tube(part, end(0.56), end(0.71), 0.58)
                    ring(part, end(0.75), X, 0.58, 0.49, 0.10)
                    for dz in (-0.69, 0.69):
                        tube(
                            part,
                            (x - half - 0.69, y - 0.26, z + dz),
                            (x - half - 0.69, y + 0.26, z + dz),
                            0.025,
                        )
                        for dy in (-0.24, 0.24):
                            tube(
                                part,
                                (x - half - 0.47, y + dy, z + dz),
                                (x - half - 0.69, y + dy, z + dz),
                                0.03,
                            )
            # Two exterior handrails with stand-offs and a pair of viewport bays.
            for dx in (-1.54, 1.54):
                ring(part, (x + dx, y, z), X, 1.20, 1.17, 0.065, 0.56)
                for offset in (-0.51, 0.51):
                    u = x + dx + offset
                    tube(part, (u, y, z + side * 1.1), (u, y, z + side * 1.20), 0.18)
                    ring(part, (u, y, z + side * 1.21), Z, 0.19, 0.135, 0.055)
                for h in (-0.52, 0.52):
                    tube(
                        part,
                        (x + dx - 1.18, y + h, z + side * 1.18),
                        (x + dx + 1.18, y + h, z + side * 1.18),
                        0.029,
                        w=0.57,
                    )
                    for k in (-1.11, 1.11):
                        tube(
                            part,
                            (x + dx + k, y + h, z + side * 1.02),
                            (x + dx + k, y + h, z + side * 1.18),
                            0.036,
                        )
            # Frame feet transfer the longer modules' loads to existing hoops.
            for sign, foot in zip(
                (-1, 1), (-20, -14) if outer < 0 else CONTAINMENT[:2]
            ):
                tube(
                    part,
                    (foot, 4.04, side * 2.3),
                    (x + sign * (half - 0.12), y - 1.12, z + side * 0.4),
                    0.115,
                )

    # One cross passage links both longitudinal runs. Its outer ends carry hatches.
    tube(part, (mid, y, -2.28), (mid, y, 2.28), 0.82, inner=0.55, inner_end=0.55)
    for side in (-1, 1):
        for d in (0.86, 2.16):
            ring(part, (mid, y, side * d), Z, 0.89, 0.82, 0.12)
        tube(part, (mid, y, side * 2.28), (mid, y, side * 2.39), 0.68)
        ring(part, (mid, y, side * 2.40), Z, 0.65, 0.5, 0.10)
        for a in angles(8):
            u, v = mid + 0.58 * cos(a), y + 0.58 * sin(a)
            tube(part, (u, v, side * 2.44), (u, v, side * 2.49), 0.034, w=0.52)
    tube(part, (mid, y + 0.5, 0), (mid, y + 1.23, 0), 0.63)
    ring(part, (mid, y + 1.2, 0), Y, 0.76, 0.63, 0.15)
    ring(part, (mid, y + 1.31, 0), Y, 0.68, 0.5, 0.09)


def access_galley():
    # The axial tube ends before the radiator hinge. Dimensions are in metres.
    part = 14
    h = GALLEY_HEIGHT
    tube(part, (-30.4, h, 0), (-1.4, h, 0), 0.62, inner=0.5, inner_end=0.5, w=0.94)
    for x in (-30.32, -27.9, -23, -17, -11, -1.48):
        ring(part, (x, h, 0), X, 0.68, 0.62, 0.11, 0.68)
    for x in (-30.4, -1.4):
        tube(part, (x - 0.04, h, 0), (x + 0.04, h, 0), 0.51)
    # Load saddles sit on the crowns of the existing frame hoops.
    for x in (-26, -20, -14, *CONTAINMENT[:2]):
        ring(part, (x, h, 0), X, 0.73, 0.62, 0.21, 0.85)
        box(part, (x, 5.03, 0), (0.42, 0.5, 0.61))
        for side in (-1, 1):
            tube(part, (x, 4.56, side * 1.06), (x, 5.44, side * 0.48), 0.065)
    # A sealed shaft drops from the aft passage to the reactor service collar.
    x = -29.98
    tube(part, (x, 4.11, 0), (x, h - 0.25, 0), 0.54, inner=0.45, inner_end=0.45)
    for y in (4.52, 5.19):
        ring(part, (x, y, 0), Y, 0.61, 0.54, 0.12)
    # Bridge the top coolant pipe with a saddle on the two reactor ribs.
    for z in (-0.49, 0.49):
        box(part, (-30.2, 4.01, z), (1.52, 0.48, 0.27))
    box(part, (-30.2, 4.46, 0), (1.52, 0.1, 1.27))
    for z in (-0.49, 0.49):
        box(part, (-30.2, 4.33, z), (1.52, 0.2, 0.27))
    # A small service lock faces outboard at the reactor and radiator bay.
    tube(part, (-29.28, h, 0.33), (-29.28, h, 0.95), 0.57)
    ring(part, (-29.28, h, 0.97), Z, 0.61, 0.48, 0.12)
    box(part, (-29.28, 5.22, 1.02), (1.48, 0.1, 1.26))
    for dx in (-0.63, 0.63):
        tube(part, (-29.28 + dx, 5.22, 0.48), (-29.28 + dx, h, 0.48), 0.048)
        tube(part, (-29.28 + dx, 5.22, 1.58), (-29.28 + dx, 5.26, 0.48), 0.046)
    # Each pair has a common junction and two inclined transfer trunks.
    for x in HABITAT_STATIONS:
        tube(part, (x, h + 0.24, 0), (x, h + 0.86, 0), 0.61, inner=0.50, inner_end=0.50)
        for side in (-1, 1):
            dy, dz = HABITAT_HEIGHT - h, side * HABITAT_OFFSET

            def branch(t, x=x, dz=dz, dy=dy):
                return (x, h + dy * t, dz * t)

            tube(part, branch(0.31), branch(0.63), 0.55, inner=0.47, inner_end=0.47)
            ring(part, branch(0.51), (0, dy, dz), 0.61, 0.55, 0.10)


def service_detail():
    # The collars carry the service runs. Leave the spaces between frames open.
    for x in FRAME_STATIONS:
        for sign in (-1, 1):
            ring(3, (x + sign * 0.44, 0, 0), X, 4.75, 4.5, 0.42, 0.57)
            ring(3, (x + sign * 0.64, 0, 0), X, 4.85, 4.68, 0.09, 0.75)
        for a in angles(16, pi / 16):
            tube(3, radial(x - 0.61, 4.78, a), radial(x + 0.61, 4.78, a), 0.094, w=0.48)
    # Paired coolant pipes and removable access covers above the capacitor trays.
    for side in (-1, 1):
        for y in (1.3, 1.56):
            tube(3, (-25.9, y, side * 4.5), (9.9, y, side * 4.5), 0.099, w=0.52)
        for station in CONTAINMENT[:4]:
            x = station + HOOP_PITCH / 2
            box(3, (x, 0, side * 4.52), (5.14, 1.87, 0.22), 0.78)
            for i in (-1, 1):
                u = x + i * 1.16
                box(3, (u, 0, side * 4.74), (2.08, 1.55, 0.23), 0.73)
                box(3, (u, 0, side * 4.91), (1.75, 1.23, 0.11), 0.59)
                for j in range(7):
                    t = u - 0.68 + j * 0.14
                    line(3, (t, -0.42, side * 4.97), (t, 0.42, side * 4.97), 0.34)
                for y in (-0.46, 0.46):
                    line(
                        3, (u + 0.47, y, side * 4.97), (u + 0.72, y, side * 4.97), 0.55
                    )
        for x in TIE_STATIONS:
            for s in (-1, 1):
                box(7, (x, s * 1.98, side * 1.64), (1.16, 0.7, 0.11), 0.64)
                for dx in (-0.43, 0.43):
                    for dy in (-0.21, 0.21):
                        line(
                            7,
                            (x + dx - 0.06, s * 1.98 + dy, side * 1.7),
                            (x + dx + 0.06, s * 1.98 + dy, side * 1.7),
                            0.51,
                        )
        for x in range(6):
            for s in (-1, 1):
                for j in range(6):
                    t = 20.49 + x * 3.8 + j * 0.48
                    line(
                        7, (t, s * 2.99, side * 0.56), (t, s * 2.99, side * 1.06), 0.37
                    )
        # Solar cell strings on both faces.
        for sign in (-1, 1):
            for i in range(6):
                z = sign * (8 + 2 * i)
                h = -sign * 1.32 + side * 0.031
                for j in range(-7, 8):
                    xx = 13 + j * 0.25
                    line(11, (xx, h, z - 0.94), (xx, h, z + 0.94), 0.24)
    for a in angles(3, pi):
        _, y, z = radial(0, 2.55, a)
        for x, r in [(-46.16, 1.644), (-44.52, 1.071), (-43.05, 0.895)]:
            ring(5, (x, y, z), X, r + 0.072, r - 0.025, 0.112, 0.63)
        for t in angles(6, a + pi / 6):

            def at(x, r, t=t, y=y, z=z):
                return (x, y + r * cos(t), z + r * sin(t))

            tube(5, at(-42.03, 1.39), at(-38.4, 1.39), 0.076, w=0.48)
            tube(5, at(-42.03, 1.39), at(-43.54, 0.76), 0.076, w=0.48)


def generate():
    shapes.clear()
    for fn in (
        frames,
        telescope_truss,
        power,
        jump_drive,
        spine,
        exotic_matter_vessel,
        chamber_ends,
        resonance_cannon,
        tanks,
        wings,
        drives,
        controls,
        foredeck,
        bow_sensors,
        radar_dish,
        hull_aerials,
        bow_trusses,
        crew_quarters,
        access_galley,
        service_detail,
    ):
        fn()
    return {"shapes": shapes, "names": names, "notes": notes}


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[1] / "assets" / "kestrel.json"
    data = generate()

    def rounded(o):
        if isinstance(o, dict):
            return {k: rounded(v) for k, v in o.items()}
        if isinstance(o, (tuple, list)):
            return list(map(rounded, o))
        return round(o, 6) if isinstance(o, float) else o

    path.write_text(json.dumps(rounded(data), separators=(",", ":")) + "\n")
    print(f"Wrote {len(shapes)} primitives to {path}")
