const board = document.querySelector("svg");
const connection = document.querySelector("#connection");
const tip = board.querySelector("#connection-tip");
const tipBox = tip.querySelector("rect");
const tipLines = [...tip.querySelectorAll("text")];
let hovered;
let tipWidthLimit;
let tipPointer;
let selected;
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
  const edge = event.target.closest("a.edge");
  if (!edge || event.pointerType === "touch") { hideTip(); return }
  showTip(edge,event.clientX,event.clientY);
});
new ResizeObserver(() => {
  if (!tipPointer) return;
  const {x,y} = tipPointer;
  const edge = document.elementFromPoint(x,y)?.closest("a.edge");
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
if (connection) {
  board.addEventListener("pointerover", event => {
    const edge = event.target.closest(".edge");
    if (!edge) { connection.textContent = ""; return }
    connection.textContent = edge.dataset.heading;
  });
  board.addEventListener("pointerleave", () => { connection.textContent = "" });
}
if ("scrollRestoration" in history) history.scrollRestoration = "manual";
board.addEventListener("mousedown", event => {
  if (event.button === 0 && event.target.closest("a.edge")) event.preventDefault();
});
board.addEventListener("click", e => {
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
