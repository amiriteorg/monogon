# An independent check of nanogon's STEP export: read each file into OpenCascade (through FreeCAD's Part module)
# and compare what that kernel finds with what nanogon reported.
#
# OpenCascade runs here as a separate program and only reads files; none of its code is in nanogon.
# Run it with FreeCAD's own Python, after tools/step_samples.sh has written the files:
#
#     freecadcmd tools/check_step.py /tmp/nanogon-step        (or FreeCAD's bin/python, with its lib on PYTHONPATH)
import FreeCAD, Part
import glob, os, re, sys

def reported(path):
    out = {}
    for line in open(path):
        m = re.match(r"(volume|area)\s+([-0-9.eE]+)", line)
        if m:
            out[m.group(1)] = float(m.group(2))
        m = re.match(r"topology\s+(\d+) vertices, (\d+) edges, (\d+) faces", line)
        if m:
            out["faces"] = int(m.group(3))
        m = re.match(r"solid\s+(\d+) shell", line)
        if m:
            out["shells"] = int(m.group(1))
    return out

bad = 0
for step in sorted(glob.glob(os.path.join(sys.argv[1], "*.step"))):
    name = os.path.basename(step)[:-5]
    want = reported(step[:-5] + ".txt")
    shape = Part.Shape()
    try:
        shape.read(step)
    except Exception as e:
        print(f"FAIL {name}: cannot read: {e}")
        bad += 1
        continue
    solids = shape.Solids
    valid = shape.isValid() and all(s.isValid() for s in solids)
    vol, area = sum(s.Volume for s in solids), shape.Area
    dv = abs(vol - want["volume"]) / max(1.0, abs(want["volume"]))
    da = abs(area - want["area"]) / max(1.0, abs(want["area"]))
    # (1e-5: OpenCascade's own integration is not much better than that on spheres with many cuts)
    ok = valid and len(solids) >= 1 and dv < 1e-5 and da < 1e-5 and len(shape.Faces) == want["faces"]
    bad += not ok
    print(f"{'ok  ' if ok else 'BAD '} {name:12s} valid={valid} solids={len(solids)} shells={len(shape.Shells)} faces={len(shape.Faces)}/{want['faces']} "
          f"volume={vol:.9f} (nanogon {want['volume']:.9f}, rel {dv:.1e}) area rel {da:.1e}")
print(f"{bad} bad of {len(glob.glob(os.path.join(sys.argv[1], '*.step')))}")
