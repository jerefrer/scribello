import math, sys
out = sys.argv[1]
CREAM = "#fbf3e8"
STROKE = 23
base = 636

# Waveform: a voice-like burst, soft rounded peaks, amplitude rising then fading.
pts = []
x0, x1 = 196, 430
lam = 80.0
for i in range(0, 400):
    x = x0 + (x1 - x0) * i / 399
    env = math.exp(-((x - 312) / 74) ** 2)
    y = base - 135 * env * math.cos(2 * math.pi * (x - 312) / lam)
    pts.append((x, y))
wave = "M" + " L".join(f"{x:.1f} {y:.1f}" for x, y in pts)
# Calms into handwriting: a cursive loop, then on to the quill's nib.
nib = (606, 634)
script = (
    f" C 456 636, 482 664, 518 648"
    f" C 556 634, 576 592, 554 576"
    f" C 530 562, 508 592, 526 626"
    f" C 546 662, 580 654, {nib[0]} {nib[1]}"
)
line = f'<path d="{wave}{script}" fill="none" stroke="{CREAM}" stroke-width="{STROKE}" stroke-linecap="round" stroke-linejoin="round"/>'

# Quill along an axis from the nib up and to the right.
tip = (850, 236)
ax, ay = tip[0] - nib[0], tip[1] - nib[1]
L = math.hypot(ax, ay)
ux, uy = ax / L, ay / L          # along the quill
nx, ny = -uy, ux                 # across (left side of the axis)
def P(u, w):                     # u in [0,1] along, w across (px); the quill bows slightly
    w = w - 40 * math.sin(math.pi * u * 0.9)
    return (nib[0] + ux * u * L + nx * w, nib[1] + uy * u * L + ny * w)
def vane(u, side):
    s = 0.2
    if u <= s: return 0
    t = (u - s) / (1 - s)
    width = (98 if side > 0 else 64) * math.sin(math.pi * t ** 0.72) ** 0.7 * (1 - 0.25 * t ** 6)
    return side * width
left = [P(u, vane(u, 1)) for u in [i / 60 for i in range(61)]]
right = [P(u, vane(u, -1)) for u in [i / 60 for i in range(61)]][::-1]
feather_pts = left + right
feather = "M" + " L".join(f"{x:.1f} {y:.1f}" for x, y in feather_pts) + " Z"
# Nib and shaft.
n0 = P(0, 0); n1 = P(0.21, 10); n2 = P(0.21, -10)
nibpath = f"M{n0[0]:.1f} {n0[1]:.1f} L{n1[0]:.1f} {n1[1]:.1f} L{n2[0]:.1f} {n2[1]:.1f} Z"
s0 = P(0.2, 0); s1 = P(0.93, 0)
shaft = f'<path d="M{s0[0]:.1f} {s0[1]:.1f} L{s1[0]:.1f} {s1[1]:.1f}" stroke="#c4602f" stroke-width="8" stroke-linecap="round"/>'
# Two notches in the vane, like the photo's barbs.
cuts = ""
for u, side in [(0.42, 1), (0.6, 1), (0.78, 1), (0.52, -1), (0.72, -1)]:
    edge = vane(u, side)
    a = P(u, edge * 1.05); b = P(u - 0.085, edge * 0.42); c = P(u - 0.03, edge * 1.05)
    cuts += f'<path d="M{a[0]:.1f} {a[1]:.1f} L{b[0]:.1f} {b[1]:.1f} L{c[0]:.1f} {c[1]:.1f} Z" fill="url(#bg)"/>'
shade_pts = [P(u, vane(u, 1)) for u in [i / 60 for i in range(61)]] + [P(u, vane(u, 1) * 0.55) for u in [i / 60 for i in range(60, -1, -1)]]
shade = "M" + " L".join(f"{x:.1f} {y:.1f}" for x, y in shade_pts) + " Z"
quill = '<g transform="translate(601.2 248.2) scale(0.6)">' + '<g transform="translate(0.000000,660.000000) scale(0.100000,-0.100000)"\nfill="#fbf3e8" >\n<path d="M3720 6286 c-217 -84 -532 -243 -705 -357 -582 -382 -1116 -896\n-1520 -1464 -104 -147 -223 -339 -261 -420 -77 -167 -176 -559 -222 -885 -9\n-65 -9 -65 -11 40 -1 135 13 288 44 468 14 79 25 146 25 150 0 3 -20 -26 -45\n-66 -93 -149 -292 -573 -343 -732 -37 -114 -81 -303 -107 -459 -38 -236 -48\n-389 -41 -636 l7 -220 -142 -425 c-142 -425 -142 -425 -196 -480 -49 -52 -53\n-59 -53 -104 0 -54 -31 -218 -60 -317 -20 -65 -20 -65 -55 -61 -35 4 -35 4\n-35 -88 0 -84 2 -92 18 -85 9 3 43 14 75 23 57 15 60 18 82 69 38 85 144 232\n227 314 78 77 78 77 78 152 0 65 6 93 44 196 60 163 89 213 172 297 80 81 127\n110 332 206 169 78 291 153 370 225 45 40 54 54 45 64 -9 9 -33 7 -115 -9 -57\n-12 -125 -24 -153 -27 l-50 -5 55 20 c101 37 294 137 400 208 150 100 249 183\n376 314 149 154 289 357 232 336 -199 -74 -633 -199 -687 -198 -9 0 34 21 94\n47 256 109 549 275 722 410 215 167 464 471 630 768 124 221 148 287 107 293\n-11 2 -82 -22 -156 -52 -178 -72 -609 -207 -653 -206 -5 1 28 16 75 36 156 63\n433 208 565 295 255 169 386 332 544 675 86 188 136 322 163 435 21 91 20 119\n-6 119 -9 0 -113 -37 -233 -81 -120 -45 -225 -84 -233 -86 -8 -3 33 23 91 59\n158 95 307 204 375 274 118 121 175 280 274 763 30 148 35 196 24 225 -10 25\n-70 19 -164 -18z m-1092 -1313 c-365 -406 -634 -769 -902 -1216 -373 -624\n-652 -1190 -894 -1812 -151 -389 -277 -723 -332 -880 -62 -175 -90 -243 -123\n-300 -19 -33 -51 -90 -71 -127 -33 -61 -68 -104 -54 -66 4 8 24 80 47 159 40\n144 257 800 324 979 163 438 393 951 602 1345 335 630 690 1142 1154 1665 98\n110 362 390 368 390 3 0 -51 -62 -119 -137z"/>\n</g>' + '</g>'

svg = f'''<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#d0703b"/>
      <stop offset="1" stop-color="#9a4320"/>
    </linearGradient>
    <linearGradient id="shine" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#fff" stop-opacity="0.16"/>
      <stop offset="0.5" stop-color="#fff" stop-opacity="0"/>
    </linearGradient>
    <clipPath id="sq"><rect x="100" y="100" width="824" height="824" rx="185"/></clipPath>
  </defs>
  <g clip-path="url(#sq)">
    <rect x="100" y="100" width="824" height="824" fill="url(#bg)"/>
    <rect x="100" y="100" width="824" height="824" fill="url(#shine)"/>
    {line}
    {quill}
  </g>
</svg>
'''
open(out, "w").write(svg)
