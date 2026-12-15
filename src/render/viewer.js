const board = document.querySelector("svg");
const connection = document.querySelector("#connection");
const connections = board.querySelector("#connections");
const tip = board.querySelector("#connection-tip");
const tipBox = tip.querySelector("rect");
const tipLines = [...tip.querySelectorAll("text")];
let hovered;
let tipWidthLimit;
let tipPointer;
let selected;
let intraTarget;
function clearIntra() {
  intraTarget?.classList.remove("intra-hover");
  intraTarget = null;
}
function hideTip() {
  hovered = null;
  tipPointer = null;
  tip.setAttribute("visibility","hidden");
}
function showTip(edge, clientX, clientY) {
  const matrix = board.getScreenCTM();
  if (!matrix || matrix.is2D === false) { hideTip(); return }
  const inverse = matrix.inverse();
  if (!Number.isFinite(inverse.a)) { hideTip(); return }
  const bounds = board.getBoundingClientRect(), viewport = window.visualViewport;
  const vx = viewport?.offsetLeft ?? 0, vy = viewport?.offsetTop ?? 0;
  const left = Math.max(bounds.left,vx) + 5;
  const top = Math.max(bounds.top,vy,document.querySelector("header")?.getBoundingClientRect().bottom ?? vy) + 5;
  const right = Math.min(bounds.right,vx+(viewport?.width ?? innerWidth)) - 5;
  const bottom = Math.min(bounds.bottom,vy+(viewport?.height ?? innerHeight)) - 5;
  const limit = Math.floor(right-left-20);
  if (limit < 12 || bottom-top < 28) { hideTip(); return }
  function position(x,y) {
    const m = inverse.translate(x,y);
    tip.setAttribute("transform","matrix("+[m.a,m.b,m.c,m.d,m.e,m.f].join(" ")+")");
  }
  position(clientX,clientY);
  if (hovered !== edge || tipWidthLimit !== limit) {
    hovered = edge;
    tipWidthLimit = limit;
    const from = edge.dataset.source;
    const to = edge.dataset.target;
    const measure = text => {
      tipLines[0].textContent = text;
      return tipLines[0].getComputedTextLength();
    };
    const action = edge.matches(".build.output") ? edge.dataset.action : "→";
    const destination = action + " " + to;
    const full = from + " " + destination;
    const rows = [];
    const labels = measure(full) <= limit ? [full] : [from, destination];
    for (let text of labels) {
      while (measure(text) > limit && text.length > 1) {
        let low = 1, high = text.length;
        while (low+1 < high) {
          const mid = Math.floor((low+high)/2);
          if (measure(text.slice(0,mid)) <= limit) low = mid;
          else high = mid;
        }
        rows.push(text.slice(0,low));
        text = text.slice(low);
      }
      rows.push(text);
    }
    while (tipLines.length < rows.length) {
      const line = tipLines[0].cloneNode(false);
      tip.appendChild(line);
      tipLines.push(line);
    }
    let width = 0;
    tipLines.forEach((line,index) => {
      line.textContent = rows[index] ?? "";
      line.setAttribute("y",18+18*index);
      width = Math.max(width,line.getComputedTextLength());
    });
    tipBox.setAttribute("width",Math.ceil(width) + 20);
    tipBox.setAttribute("height",28+(rows.length-1)*18);
  }
  const width = tipBox.width.baseVal.value, height = tipBox.height.baseVal.value;
  if (height > bottom-top) { hideTip(); return }
  const x = clientX+14+width <= right ? clientX+14 : clientX-width-14;
  const y = clientY+14+height <= bottom ? clientY+14 : clientY-height-14;
  position(Math.max(left,Math.min(x,right-width)),Math.max(top,Math.min(y,bottom-height)));
  tipPointer = {x:clientX,y:clientY};
  tip.setAttribute("visibility","visible");
}
board.addEventListener("pointermove", event => {
  const edge = event.target.closest("a.edge")
    || edgeForLink(event.target.closest("a.callee-link,a.construct-link"));
  if (!edge || event.pointerType === "touch") { hideTip(); return }
  showTip(edge,event.clientX,event.clientY);
});
new ResizeObserver(() => {
  if (!tipPointer) return;
  const {x,y} = tipPointer;
  const hit = document.elementFromPoint(x,y);
  const edge = hit?.closest("a.edge") || edgeForLink(hit?.closest("a.callee-link,a.construct-link"));
  if (edge) showTip(edge,x,y); else hideTip();
}).observe(board);
board.addEventListener("pointerleave",hideTip);
window.addEventListener("scroll",hideTip);
window.addEventListener("resize",hideTip);

const natural = board.viewBox.baseVal;
const resetButton = document.querySelector("#zoom-reset");
let scale = 1;
let pinchStart;
function sizeDiagram(next) {
  if (!(next > 0) || !Number.isFinite(next * Math.max(natural.width,natural.height))) return;
  board.style.width = natural.width * next + "px";
  board.style.height = natural.height * next + "px";
  scale = next;
  if (resetButton) {
    resetButton.textContent = (scale * 100).toLocaleString(undefined,{maximumSignificantDigits:3}) + "%";
  }
}
function zoomAt(next, x = innerWidth/2, y = innerHeight/2) {
  const before = board.getBoundingClientRect();
  const fx = before.width ? Math.max(0,Math.min(1,(x - before.left)/before.width)) : .5;
  const fy = before.height ? Math.max(0,Math.min(1,(y - before.top)/before.height)) : .5;
  hideTip();
  sizeDiagram(next);
  const after = board.getBoundingClientRect();
  window.scrollBy(after.left + fx * after.width - x,after.top + fy * after.height - y);
}
window.addEventListener("wheel", event => {
  if (!event.ctrlKey && !event.metaKey) return;
  event.preventDefault();
  if (pinchStart !== undefined) return;
  const units = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? innerHeight : 1;
  zoomAt(scale * Math.exp(-event.deltaY * units * .01),event.clientX,event.clientY);
},{passive:false});
window.addEventListener("gesturestart", event => {
  event.preventDefault();
  pinchStart = scale;
},{passive:false});
window.addEventListener("gesturechange", event => {
  event.preventDefault();
  if (pinchStart !== undefined) zoomAt(pinchStart * event.scale,event.clientX,event.clientY);
},{passive:false});
window.addEventListener("gestureend", event => {
  event.preventDefault();
  pinchStart = undefined;
},{passive:false});
window.addEventListener("keydown", event => {
  if (event.altKey || event.defaultPrevented) return;
  if (!["+","=","-","0"].includes(event.key)) return;
  event.preventDefault();
  zoomAt(event.key === "0" ? 1 : event.key === "-" ? scale / 1.25 : scale * 1.25);
});
document.querySelector("#zoom-in")?.addEventListener("click",() => zoomAt(scale * 1.25));
document.querySelector("#zoom-out")?.addEventListener("click",() => zoomAt(scale / 1.25));
resetButton?.addEventListener("click",() => zoomAt(1));

const columns = (board.dataset.columns || "").split(",").filter(Boolean).map(Number);
const cardWidth = Number(board.dataset.cardWidth || 500);
const roots = (board.dataset.roots || "").split(",").filter(Boolean).map(Number);
const fileNodes = [];
for (const el of board.querySelectorAll(".source-file")) {
  const idx = Number(el.dataset.fileIdx);
  fileNodes[idx] = {
    el,
    fill: board.querySelector('.file-fill[data-file-idx="' + idx + '"]'),
    outline: el.querySelector(":scope > .file-outline"),
    paths: [...el.querySelectorAll(":scope > .file-path")],
    start: Number(el.dataset.startCol),
    end: Number(el.dataset.endCol),
    inset: Number(el.dataset.inset),
    heading: Number(el.dataset.heading),
    children: (el.dataset.children || "").split(",").filter(Boolean).map(Number),
    cards: (el.dataset.cards || "").split(",").filter(Boolean).map(Number),
    top: 0,
    bottom: 0,
  };
}
const maxInset = fileNodes.reduce((m, f) => Math.max(m, f ? f.inset : 16), 16);
const cardNodes = [];
for (const el of board.querySelectorAll(".card")) {
  const idx = Number(el.dataset.cardIdx);
  const methods = [...el.querySelectorAll(".method-definition")];
  for (const m of methods) m.dataset.liveY = m.dataset.baseY;
  cardNodes[idx] = {
    el,
    col: Number(el.dataset.col),
    baseHeight: Number(el.dataset.baseHeight),
    outline: el.querySelector(":scope > .outline"),
    methods,
    x: 0,
    y: 0,
    height: Number(el.dataset.baseHeight),
  };
}
const edgeNodes = [...board.querySelectorAll("a.edge")];
const edgeByPair = new Map();
for (const edge of edgeNodes) {
  const key = edge.dataset.fromMethod + "\0" + edge.dataset.toTarget;
  if (!edgeByPair.has(key) || edge.dataset.edgeKind === "call") edgeByPair.set(key, edge);
}
const expanded = new Set();
let linkedEdge = null;
function clearLinkedEdge() {
  linkedEdge?.classList.remove("highlighted");
  linkedEdge = null;
}
function edgeForLink(callee) {
  if (!callee) return null;
  const method = callee.closest(".method-definition");
  return method ? edgeByPair.get(method.id + "\0" + callee.dataset.definition) || null : null;
}

function detour(costs, top, bottom) {
  const at = target => {
    let found = costs[0];
    for (const c of costs) if (c.y <= target) found = c;
    return found;
  };
  const topLine = at(top), bottomLine = at(bottom);
  const topCost = topLine.a * top + topLine.b;
  const bottomCost = bottomLine.a * bottom + bottomLine.b;
  const sw = Math.trunc((top + bottom + bottomCost - topCost) / 2);
  const byY = new Map();
  for (const c of costs) if (c.y < top || c.y >= bottom) byY.set(c.y, c);
  byY.set(top, {y: top, a: 1, b: topCost - top});
  byY.set(sw, {y: sw, a: -1, b: bottomCost + bottom});
  byY.set(bottom, {y: bottom, a: bottomLine.a, b: bottomLine.b});
  return [...byY.values()].sort((p, q) => p.y - q.y);
}

function crossings(first, last, sy, ty, clearance) {
  const count = Math.abs(last - first) + 1;
  const lo = Math.min(first, last), hi = Math.max(first, last);
  const obstacles = Array.from({length: count}, () => []);
  for (const card of cardNodes) {
    if (card && card.col >= lo && card.col <= hi) {
      obstacles[Math.abs(first - card.col)].push([card.y, card.y + card.height]);
    }
  }
  for (const file of fileNodes) {
    if (!file) continue;
    for (let c = file.start; c < file.end; c++) {
      if (c >= lo && c <= hi) {
        obstacles[Math.abs(first - c)].push([file.top, file.top + file.heading + 16]);
        obstacles[Math.abs(first - c)].push([file.bottom - 18, file.bottom]);
      }
    }
  }
  let costs = [{y: -1e9, a: -1, b: sy}, {y: sy, a: 1, b: -sy}];
  const colBlocks = [], choices = [];
  for (const ranges of obstacles) {
    ranges.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    const blocks = [];
    for (const [top, bottom] of ranges) {
      const prev = blocks[blocks.length - 1];
      if (prev && prev[1] >= top) prev[1] = Math.max(prev[1], bottom);
      else blocks.push([top, bottom]);
    }
    const decisions = [];
    for (let i = 0; i < blocks.length; i++) {
      const [t0, b0] = blocks[i];
      const before = i > 0 ? Math.trunc((t0 - blocks[i - 1][1]) / 2) : clearance;
      const after = i + 1 < blocks.length ? Math.trunc((blocks[i + 1][0] - b0) / 2) : clearance;
      const top = t0 - Math.min(clearance, before);
      const bottom = b0 + Math.min(clearance, after);
      const nextCosts = detour(costs, top, bottom);
      const sw = Math.trunc((top + bottom + (function(){
        let fl = costs[0], bl = costs[0];
        for (const c of costs) { if (c.y <= top) fl = c; if (c.y <= bottom) bl = c; }
        return (bl.a * bottom + bl.b) - (fl.a * top + fl.b);
      })()) / 2);
      costs = nextCosts;
      decisions.push([top, bottom, sw]);
    }
    colBlocks.push(blocks);
    choices.push(decisions);
  }
  let y = ty;
  const levels = [];
  for (let i = choices.length - 1; i >= 0; i--) {
    const dec = choices[i], blocks = colBlocks[i];
    const hit = dec.find(d => d[1] > y);
    if (hit && hit[0] < y) y = y <= hit[2] ? hit[0] : hit[1];
    let above = y - 16, below = y + 16;
    for (const b of blocks) if (b[1] <= y) above = b[1] + 8;
    for (const b of blocks) if (b[0] >= y) { below = b[0] - 8; break; }
    levels.push([y, Math.max(above, y - 16), Math.min(below, y + 16)]);
  }
  return levels.reverse();
}

function aisleBounds(aisle) {
  const n = columns.length;
  if (aisle === 0) return [12, Math.max(16, columns[0] - maxInset - 10)];
  if (aisle < n) {
    const lo = columns[aisle - 1] + cardWidth + maxInset + 10;
    return [lo, Math.max(lo + 4, columns[aisle] - maxInset - 10)];
  }
  const lo = columns[n - 1] + cardWidth + maxInset + 10;
  return [lo, lo + 84];
}
function aisleCenter(aisle) {
  const [lo, hi] = aisleBounds(aisle);
  return Math.trunc((lo + hi) / 2);
}

function routeAll(specs) {
  const sy = specs.map(s => s.baseSy), ty = specs.map(s => s.baseTy);
  const outGroups = new Map(), inGroups = new Map();
  specs.forEach((s, i) => {
    if (!outGroups.has(s.fromKey)) outGroups.set(s.fromKey, []);
    outGroups.get(s.fromKey).push(i);
    if (!inGroups.has(s.toKey)) inGroups.set(s.toKey, []);
    inGroups.get(s.toKey).push(i);
  });
  function spread(group, base, card, out, oppY, oppCard) {
    if (group.length <= 1) return;
    group.sort((a, b) => oppY[a] - oppY[b] || oppCard(a).col - oppCard(b).col || a - b);
    const count = group.length, span = Math.min((count - 1) * 4, 24);
    const lo = card.y + 4, hi = Math.max(lo, card.y + card.height - 4);
    group.forEach((w, pos) => {
      const off = Math.trunc(-span / 2) + Math.trunc(pos * span / (count - 1));
      out[w] = Math.max(lo, Math.min(hi, base + off));
    });
  }
  for (const grp of outGroups.values()) {
    spread(grp, sy[grp[0]], specs[grp[0]].src, sy, ty, i => specs[i].dst);
  }
  for (const grp of inGroups.values()) {
    spread(grp, ty[grp[0]], specs[grp[0]].dst, ty, sy, i => specs[i].src);
  }
  const bases = specs.map((s, i) => {
    const src = s.src, dst = s.dst, y0 = sy[i], y1 = ty[i];
    const sx = src.x + cardWidth, tx = dst.x;
    if (dst.col === src.col + 1) {
      if (y0 === y1) return {pts: [[sx, y0], [tx, y1]], verts: [], horiz: []};
      const mid = Math.trunc((sx + tx) / 2);
      return {pts: [[sx, y0], [mid, y0], [mid, y1], [tx, y1]], verts: [[1, src.col + 1]], horiz: []};
    }
    const forward = src.col < dst.col;
    const first = forward ? src.col + 1 : src.col;
    const last = forward ? dst.col - 1 : dst.col;
    const levels = crossings(first, last, y0, y1, 12);
    let lane = aisleCenter(src.col + 1), y = y0;
    const pts = [[sx, y0]], verts = [], horiz = [];
    let pLo = -1e9, pHi = 1e9;
    for (let step = 0; step < levels.length; step++) {
      const [nextY, cLo, cHi] = levels[step];
      if (nextY !== y) {
        if (pLo <= pHi && pts.length >= 2) horiz.push([pts.length - 1, pLo, pHi]);
        pLo = cLo; pHi = cHi;
        const aisle = step === 0 ? src.col + 1
          : (forward ? first + step : first - (step - 1));
        verts.push([pts.length, aisle]);
        pts.push([lane, y], [lane, nextY]);
        y = nextY;
      } else {
        pLo = Math.max(pLo, cLo); pHi = Math.min(pHi, cHi);
      }
      const col = forward ? first + step : first - step;
      lane = aisleCenter(forward ? col + 1 : col);
    }
    if (pLo <= pHi && pts.length >= 2 && y !== y0) horiz.push([pts.length - 1, pLo, pHi]);
    if (y !== y1) {
      const entryX = aisleCenter(dst.col);
      verts.push([pts.length, dst.col]);
      pts.push([entryX, y], [entryX, y1]);
    }
    pts.push([tx, y1]);
    return {pts, verts, horiz};
  });
  const byAisle = new Map();
  bases.forEach((b, wIdx) => {
    for (const [ptIdx, aisle] of b.verts) {
      const yLo = Math.min(b.pts[ptIdx][1], b.pts[ptIdx + 1][1]);
      const yHi = Math.max(b.pts[ptIdx][1], b.pts[ptIdx + 1][1]);
      if (!byAisle.has(aisle)) byAisle.set(aisle, []);
      byAisle.get(aisle).push([yLo, yHi, wIdx, ptIdx]);
    }
  });
  for (const [aisle, segs] of byAisle.entries()) {
    const [loX, hiX] = aisleBounds(aisle), midX = (loX + hiX) / 2;
    segs.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    const ends = [], intervals = [], stubs = [], assigned = [];
    for (const [yLo, yHi, wIdx, ptIdx] of segs) {
      let t = ends.findIndex(e => e + 6 <= yLo);
      if (t < 0) { t = ends.length; ends.push(yHi); intervals.push([]); stubs.push([]); }
      else ends[t] = yHi;
      intervals[t].push([yLo, yHi]);
      const pts = bases[wIdx].pts;
      if (pts[ptIdx - 1][0] !== pts[ptIdx][0]) stubs[t].push([pts[ptIdx][1], pts[ptIdx - 1][0] > midX]);
      if (pts[ptIdx + 2][0] !== pts[ptIdx + 1][0]) stubs[t].push([pts[ptIdx + 1][1], pts[ptIdx + 2][0] > midX]);
      assigned.push([wIdx, ptIdx, t]);
    }
    const tracks = ends.length, slots = Array.from({length: tracks}, (_, i) => i);
    if (tracks > 1) {
      const cost = Array.from({length: tracks}, () => new Array(tracks).fill(0));
      for (let a = 0; a < tracks; a++) {
        for (let b = 0; b < tracks; b++) {
          if (a === b) continue;
          let pen = 0;
          for (const [ya, ra] of stubs[a]) {
            if (ra) {
              for (const [blo, bhi] of intervals[b]) if (blo < ya && ya < bhi) pen += 10;
              for (const [yb, rb] of stubs[b]) if (!rb && ya === yb) pen += 1000;
            }
          }
          for (const [yb, rb] of stubs[b]) {
            if (!rb) for (const [alo, ahi] of intervals[a]) if (alo < yb && yb < ahi) pen += 10;
          }
          cost[a][b] = pen;
        }
      }
      for (let pass = 0; pass < 6; pass++) {
        let improved = false;
        for (let p = 0; p < tracks - 1; p++) {
          const a = slots[p], b = slots[p + 1];
          if (cost[b][a] < cost[a][b]) { slots[p] = b; slots[p + 1] = a; improved = true; }
        }
        if (!improved) break;
      }
    }
    const order = new Array(tracks);
    slots.forEach((tr, sl) => { order[tr] = sl; });
    const step = Math.min((hiX - loX) / (tracks + 1), 8), center = (loX + hiX) / 2;
    for (const [wIdx, ptIdx, t] of assigned) {
      const x = Math.round(center + (order[t] - (tracks - 1) / 2) * step);
      bases[wIdx].pts[ptIdx][0] = x;
      bases[wIdx].pts[ptIdx + 1][0] = x;
    }
  }
  const hSegs = [];
  bases.forEach((b, wIdx) => {
    for (const [ptIdx, cLo, cHi] of b.horiz) {
      if (ptIdx === 0 || ptIdx + 2 >= b.pts.length) continue;
      const y = b.pts[ptIdx][1];
      const xLo = Math.min(b.pts[ptIdx][0], b.pts[ptIdx + 1][0]);
      const xHi = Math.max(b.pts[ptIdx][0], b.pts[ptIdx + 1][0]);
      if (xLo < xHi) hSegs.push([y, xLo, xHi, cLo, cHi, wIdx, ptIdx]);
    }
  });
  hSegs.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  for (let start = 0; start < hSegs.length; ) {
    let end = start + 1;
    while (end < hSegs.length && hSegs[end][0] - hSegs[end - 1][0] <= 3) end++;
    if (end - start > 1) {
      const cluster = hSegs.slice(start, end).sort((a, b) => a[1] - b[1] || a[2] - b[2]);
      const ends = [], assigned = [];
      let sLo = -1e9, sHi = 1e9, sumY = 0;
      for (const [y, xLo, xHi, cLo, cHi, wIdx, ptIdx] of cluster) {
        sLo = Math.max(sLo, cLo); sHi = Math.min(sHi, cHi); sumY += y;
        let t = ends.findIndex(e => e + 6 <= xLo);
        if (t < 0) { t = ends.length; ends.push(xHi); } else ends[t] = xHi;
        assigned.push([wIdx, ptIdx, t]);
      }
      const tracks = ends.length;
      if (tracks > 1) {
        const avgY = Math.trunc(sumY / cluster.length);
        const [lo, hi] = sLo < sHi ? [sLo, sHi] : [avgY - 5, avgY + 5];
        const step = Math.min((hi - lo) / (tracks + 1), 5), center = (lo + hi) / 2;
        for (const [wIdx, ptIdx, t] of assigned) {
          const y = Math.round(center + (t - (tracks - 1) / 2) * step);
          bases[wIdx].pts[ptIdx][1] = y;
          bases[wIdx].pts[ptIdx + 1][1] = y;
        }
      }
    }
    start = end;
  }
  return bases.map(b => {
    const out = [];
    for (const pt of b.pts) {
      const n = out.length;
      if (n && out[n - 1][0] === pt[0] && out[n - 1][1] === pt[1]) continue;
      if (n >= 2) {
        const a = out[n - 2], c = out[n - 1];
        if ((a[0] === c[0] && c[0] === pt[0]) || (a[1] === c[1] && c[1] === pt[1])) out.pop();
      }
      out.push(pt);
    }
    return out;
  });
}

function relayout() {
  hideTip();
  for (const card of cardNodes) {
    if (!card) continue;
    if (card.methods.length === 0) { card.height = card.baseHeight; continue }
    let y = Number(card.methods[0].dataset.baseY);
    for (const m of card.methods) {
      m.setAttribute("transform", "translate(0 " + y + ")");
      m.dataset.liveY = y;
      const baseH = Number(m.dataset.baseHeight);
      const toggle = m.querySelector(".code-toggle");
      const codeEl = m.querySelector(".method-code");
      if (toggle && codeEl) {
        const open = expanded.has(m.id);
        toggle.setAttribute("aria-expanded", String(open));
        const label = toggle.querySelector(".code-toggle-label");
        if (label) label.textContent = open ? "▾ Code" : "▸ Code";
        codeEl.style.display = open ? "" : "none";
        y += open ? baseH + Number(codeEl.dataset.codeHeight) + 6 : baseH;
      } else {
        y += baseH;
      }
    }
    card.height = y;
    card.outline?.setAttribute("height", y);
  }
  const skyline = new Array(Math.max(columns.length, 1)).fill(96);
  let maxRight = 750;
  function placeFile(fileIdx) {
    const f = fileNodes[fileIdx];
    let top = 0;
    for (let c = f.start; c < f.end; c++) top = Math.max(top, skyline[c]);
    top += 48;
    f.top = top;
    const content = top + f.heading;
    for (let c = f.start; c < f.end; c++) skyline[c] = content - 38;
    for (const cIdx of f.cards) {
      const card = cardNodes[cIdx];
      card.x = columns[card.col];
      card.y = skyline[card.col] + 38;
      skyline[card.col] = card.y + card.height;
      card.el.setAttribute("transform", "translate(" + card.x + " " + card.y + ")");
    }
    for (const child of f.children) placeFile(child);
    let bottom = content;
    for (let c = f.start; c < f.end; c++) bottom = Math.max(bottom, skyline[c]);
    bottom += 18;
    f.bottom = bottom;
    for (let c = f.start; c < f.end; c++) skyline[c] = bottom;
    const labelX = columns[f.start];
    const left = labelX - f.inset;
    const right = columns[f.end - 1] + cardWidth + f.inset;
    const w = right - left, h = bottom - top;
    for (const rect of [f.outline, f.fill]) {
      if (!rect) continue;
      rect.setAttribute("x", left); rect.setAttribute("y", top);
      rect.setAttribute("width", w); rect.setAttribute("height", h);
    }
    f.paths.forEach((p, i) => p.setAttribute("y", top + 25 + i * 18));
    maxRight = Math.max(maxRight, right + 112);
  }
  for (const root of roots) placeFile(root);
  const svgH = Math.max(...skyline, 96) + 72;
  board.setAttribute("width", maxRight);
  board.setAttribute("height", svgH);
  board.setAttribute("viewBox", "0 0 " + maxRight + " " + svgH);
  const bg = board.querySelector(".background");
  if (bg) { bg.setAttribute("width", maxRight); bg.setAttribute("height", svgH); }
  sizeDiagram(scale);
  const specs = edgeNodes.map(edge => {
    const src = cardNodes[Number(edge.dataset.fromCard)];
    const dst = cardNodes[Number(edge.dataset.toCard)];
    const fromEl = document.getElementById(edge.dataset.fromMethod);
    const toEl = document.getElementById(edge.dataset.toTarget);
    const isOpenCode = edge.dataset.callY !== undefined && expanded.has(edge.dataset.fromMethod);
    const localSy = isOpenCode
      ? Number(fromEl.dataset.liveY)
        + Number(fromEl.querySelector(".method-code").dataset.codeY) + Number(edge.dataset.callY)
      : Number(fromEl.dataset.liveY) + Number(fromEl.dataset.portY);
    const localTy = toEl?.classList.contains("method-definition")
      ? Number(toEl.dataset.liveY) + Number(toEl.dataset.portY)
      : Number(edge.dataset.toPortY);
    const fromKey = edge.dataset.fromCard + ":" + localSy;
    const toKey = edge.dataset.toCard + ":" + localTy;
    return {edge, src, dst, fromKey, toKey, baseSy: src.y + localSy, baseTy: dst.y + localTy};
  });
  routeAll(specs).forEach((pts, idx) => {
    if (pts.length === 0) return;
    let d = "M" + pts[0][0] + " " + pts[0][1];
    for (let i = 1; i < pts.length; i++) {
      d += pts[i][1] === pts[i - 1][1] ? " H" + pts[i][0] : " V" + pts[i][1];
    }
    specs[idx].edge.querySelector(".wire")?.setAttribute("d", d);
    specs[idx].edge.querySelector(".edge-hit")?.setAttribute("d", d);
  });
}

function jump(id, edgeId) {
  const destination = document.getElementById(id);
  if (!destination?.matches(".method-definition,.type-definition")) return;
  selected?.classList.remove("selected");
  selected = destination;
  destination.classList.add("selected");
  const signature = destination.querySelector(".definition-band") || destination;
  signature.scrollIntoView({block:"center",inline:"center",behavior:"instant"});
  if (connection) {
    connection.textContent = destination.dataset.method
      ? destination.dataset.type + "::" + destination.dataset.method : destination.dataset.type;
  }
  const wire = edgeId && document.getElementById(edgeId)?.querySelector(".wire");
  if (wire) {
    const start = wire.getPointAtLength(0).matrixTransform(wire.getScreenCTM());
    window.scrollBy(start.x - innerWidth*.64,start.y - innerHeight*.45);
  }
}
board.addEventListener("pointerover", event => {
  const intra = event.target.closest("a.intra-link");
  if (intra) {
    const dest = document.getElementById(intra.dataset.definition);
    if (dest !== intraTarget) { clearIntra(); intraTarget = dest; intraTarget?.classList.add("intra-hover"); }
  } else {
    clearIntra();
  }
  const calleeEdge = edgeForLink(event.target.closest("a.callee-link,a.construct-link"));
  if (calleeEdge !== linkedEdge) {
    clearLinkedEdge();
    linkedEdge = calleeEdge;
    linkedEdge?.classList.add("highlighted");
  }
  const edge = event.target.closest(".edge") || linkedEdge;
  if (edge && connections && connections.lastElementChild !== edge) connections.appendChild(edge);
  if (connection) connection.textContent = edge ? edge.dataset.heading : "";
});
board.addEventListener("focusin", event => {
  const intra = event.target.closest("a.intra-link");
  clearIntra();
  if (intra) {
    intraTarget = document.getElementById(intra.dataset.definition);
    intraTarget?.classList.add("intra-hover");
  }
  clearLinkedEdge();
  linkedEdge = edgeForLink(event.target.closest("a.callee-link,a.construct-link"));
  if (linkedEdge) {
    linkedEdge.classList.add("highlighted");
    if (connections && connections.lastElementChild !== linkedEdge) {
      connections.appendChild(linkedEdge);
    }
    if (connection) connection.textContent = linkedEdge.dataset.heading;
  }
});
board.addEventListener("focusout", () => {
  clearIntra();
  clearLinkedEdge();
});
board.addEventListener("pointerleave", () => {
  clearIntra();
  clearLinkedEdge();
  hideTip();
  if (connection) connection.textContent = "";
});
if ("scrollRestoration" in history) history.scrollRestoration = "manual";
board.addEventListener("mousedown", event => {
  if (event.button === 0 && event.target.closest("a.edge,.code-toggle")) event.preventDefault();
});
board.addEventListener("keydown", e => {
  const toggle = e.target.closest(".code-toggle");
  if (!toggle || (e.key !== "Enter" && e.key !== " ")) return;
  e.preventDefault();
  const id = toggle.dataset.methodId;
  if (expanded.has(id)) expanded.delete(id); else expanded.add(id);
  relayout();
});
board.addEventListener("click", e => {
  const toggle = e.target.closest(".code-toggle");
  if (toggle) {
    const id = toggle.dataset.methodId;
    if (expanded.has(id)) expanded.delete(id); else expanded.add(id);
    relayout();
    return;
  }
  const link = e.target.closest("a[data-definition]");
  if (!link || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
  e.preventDefault();
  const id = link.dataset.definition;
  const edgeId = link.classList.contains("edge") ? link.id : "";
  if (location.hash !== "#" + id) {
    history.replaceState({x:scrollX,y:scrollY,id:selected?.id,scale},"",location.href);
    history.pushState({id,edgeId,scale},"","#"+id);
  }
  jump(id,edgeId);
});
function restore() {
  const state = history.state || {}, hash = location.hash.slice(1);
  sizeDiagram(state.scale || 1);
  if (state.id || hash.startsWith("def-")) jump(state.id || hash,state.edgeId);
  else {
    selected?.classList.remove("selected");
    selected = null;
    if (connection) connection.textContent = "";
  }
  if (typeof state.x === "number") window.scrollTo(state.x,state.y);
}
window.addEventListener("popstate",restore);
if (history.state?.scale || location.hash.startsWith("#def-")) requestAnimationFrame(restore);
