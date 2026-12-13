"""Measure the visible SVG in its own coordinate system, excluding legends and evidence."""
import itertools
import re


def segments(path):
    tokens = iter(re.findall(r"[a-zA-Z]|-?\d+(?:\.\d+)?", path))
    x = y = 0
    for cmd in tokens:
        ox, oy = x, y
        value = float(next(tokens))
        if cmd.upper() in ("M", "L"):
            x, y = value, float(next(tokens))
            if cmd.islower():
                x, y = x + ox, y + oy
        elif cmd.upper() == "H":
            x = value + (ox if cmd.islower() else 0)
        elif cmd.upper() == "V":
            y = value + (oy if cmd.islower() else 0)
        else:
            raise ValueError(cmd)
        if cmd.upper() != "M" and (x, y) != (ox, oy):
            assert x == ox or y == oy, path
            yield (min(x, ox), min(y, oy), max(x, ox), max(y, oy))


def overlap(a, b):
    dx = min(a[2], b[2]) - max(a[0], b[0])
    dy = min(a[3], b[3]) - max(a[1], b[1])
    return dx, dy


def audit(page):
    doc = page.evaluate("""() => {
        const all=q=>Array.from(document.querySelectorAll(q));
        const box=e=>{const b=e.getBBox();return [b.x,b.y,b.x+b.width,b.y+b.height]};
        const vb=document.documentElement.viewBox.baseVal;
        return {legends:all("g[data-legend]").map(box),view:[vb.x,vb.y,vb.x+vb.width,vb.y+vb.height],
          nodes:all('g[data-node]').map(n=>[n.dataset.node,box(n.querySelector('rect')),
              Array.from(n.querySelectorAll('text')).map(box)]),
          paths:all('path.signal').map(p=>[p.dataset.net??p.querySelector('title').textContent.split(' → ')[0],
              p.dataset.source,p.dataset.target,p.getAttribute('d')])}
    }""")
    view, nodes, paths = doc["view"], doc["nodes"], doc["paths"]
    rects = {name: rect for name, rect, _ in nodes}
    labels = [(rect, text) for _, rect, texts in nodes for text in texts]
    edges = [(net, src, dst, list(segments(d))) for net, src, dst, d in paths]
    runs = [(net, s) for net, _, _, lines in edges for s in lines]
    collisions = overlaps = crossings = wire_text = 0
    for (net, a), (other, b) in itertools.combinations(runs, 2):
        if net == other:
            continue
        dx, dy = overlap(a,b)
        if dx > 0 and dy == 0 or dx == 0 and dy > 0:
            overlaps += 1
        # Count distinct interacting segment pairs at interior transverse crossings.
        if a[0] == a[2]:
            a,b = b,a
        if a[1] == a[3] and b[0] == b[2] and a[0] < b[0] < a[2] and b[1] < a[1] < b[3]:
            crossings += 1
    def enters(s, r):
        dx,dy = overlap(s,r)
        return dx > 0 and r[1] < s[1] < r[3] or dy > 0 and r[0] < s[0] < r[2]
    for _,src,dst,lines in edges:
        assert src in rects and dst in rects
        for s in lines:
            collisions += sum(enters(s,r) for k,r in rects.items() if k not in (src,dst))
            wire_text += sum(enters(s,t) for _,t in labels)
    extents = list(rects.values()) + [s for _,s in runs] + doc["legends"]
    margins = [min(r[0] for r in extents)-view[0],min(r[1] for r in extents)-view[1],
               view[2]-max(r[2] for r in extents),view[3]-max(r[3] for r in extents)]
    return dict(nodes=len(nodes), paths=len(paths), aspect=round((view[2]-view[0])/(view[3]-view[1]),2),
                node_collisions=sum(min(overlap(a,b))>0 for a,b in itertools.combinations(rects.values(),2)),
                label_collisions=sum(min(overlap(a,b))>0 for (_,a),(_,b) in itertools.combinations(labels,2)),
                escaped_labels=sum(not(r[0]<=t[0]<=t[2]<=r[2] and r[1]<=t[1]<=t[3]<=r[3]) for r,t in labels),
                wire_node=collisions, wire_label=wire_text, shared_foreign_track=overlaps,
                crossings=crossings, bends=sum(len(lines)-1 for *_,lines in edges),
                wire_length=sum(x2-x+y2-y for _,(x,y,x2,y2) in runs), margins=margins)
