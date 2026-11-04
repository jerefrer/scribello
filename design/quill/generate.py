import math, sys
out = sys.argv[1]
CREAM = "#fbf3e8"
STROKE = 34
base = 636

# Waveform: a voice-like burst, soft rounded peaks, amplitude rising then fading.
pts = []
x0, x1 = 200, 470
lam = 84.0
for i in range(0, 400):
    x = x0 + (x1 - x0) * i / 399
    env = math.exp(-((x - 335) / 78) ** 2)
    y = base - 135 * env * math.cos(2 * math.pi * (x - 335) / lam)
    pts.append((x, y))
wave = "M" + " L".join(f"{x:.1f} {y:.1f}" for x, y in pts)
# Calms into handwriting: a cursive loop, then on to the quill's nib.
nib = (706, 634)
script = (
    f" C 496 636, 524 664, 566 648"
    f" C 606 634, 628 592, 604 576"
    f" C 580 562, 556 592, 574 626"
    f" C 594 662, 650 654, {nib[0]} {nib[1]}"
)
line = f'<path d="{wave}{script}" fill="none" stroke="{CREAM}" stroke-width="{STROKE}" stroke-linecap="round" stroke-linejoin="round"/>'

# Quill along an axis from the nib up and to the right.
tip = (846, 250)
ax, ay = tip[0] - nib[0], tip[1] - nib[1]
L = math.hypot(ax, ay)
ux, uy = ax / L, ay / L          # along the quill
nx, ny = -uy, ux                 # across (left side of the axis)
def P(u, w):                     # u in [0,1] along, w across (px); the quill bows slightly
    w = w - 26 * math.sin(math.pi * u)
    return (nib[0] + ux * u * L + nx * w, nib[1] + uy * u * L + ny * w)
def vane(u, side):
    s = 0.2
    if u <= s: return 0
    t = (u - s) / (1 - s)
    width = (84 if side > 0 else 58) * math.sin(math.pi * t ** 0.8) ** 0.75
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
for u, side in [(0.46, 1), (0.66, 1), (0.56, -1)]:
    edge = vane(u, side)
    a = P(u, edge * 1.05); b = P(u - 0.085, edge * 0.42); c = P(u - 0.03, edge * 1.05)
    cuts += f'<path d="M{a[0]:.1f} {a[1]:.1f} L{b[0]:.1f} {b[1]:.1f} L{c[0]:.1f} {c[1]:.1f} Z" fill="url(#bg)"/>'
quill = f'<path d="{feather}" fill="{CREAM}"/><path d="{nibpath}" fill="{CREAM}"/>{shaft}{cuts}'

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
