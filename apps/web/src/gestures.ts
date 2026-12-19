type Point = { x: number; y: number };
type View = Point & { k: number };

function fingers(a: PointerEvent, b: PointerEvent, box: DOMRect) {
  const x = (a.clientX + b.clientX) / 2 - box.left;
  const y = (a.clientY + b.clientY) / 2 - box.top;
  const distance = Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
  return { x, y, distance };
}

// The drawing moves under the fingers. A press that goes nowhere is a tap
// only if it was the sole pointer for the whole gesture.
export function panZoom(
  canvas: HTMLElement,
  view: View,
  changed: () => void,
  tapped: (event: PointerEvent) => void,
) {
  // Keep the point under the original anchor under the moving center.
  // For a wheel or button the two are the same.
  function zoomAt(factor: number, center: Point, start = view, anchor = center) {
    const k = Math.min(4, Math.max(0.1, start.k * factor));
    view.x = center.x - ((anchor.x - start.x) * k) / start.k;
    view.y = center.y - ((anchor.y - start.y) * k) / start.k;
    view.k = k;
    changed();
  }

  canvas.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      if (event.ctrlKey || event.metaKey) {
        // Trackpad pinches arrive as wheels with ctrl held.
        const box = canvas.getBoundingClientRect();
        zoomAt(Math.exp(-event.deltaY * 0.01), { x: event.clientX - box.left, y: event.clientY - box.top });
      } else {
        view.x -= event.deltaX;
        view.y -= event.deltaY;
        changed();
      }
    },
    { passive: false },
  );

  const pointers = new Map<number, PointerEvent>();
  let pinch: { start: View; anchor: Point & { distance: number } } | undefined;
  let dragging = false;

  function capture() {
    dragging = true;
    canvas.dataset.dragging = "true";
    for (const id of pointers.keys()) canvas.setPointerCapture(id);
  }

  canvas.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || pointers.size >= 2) return;
    const [first] = pointers.values();
    if (first && (first.pointerType !== "touch" || event.pointerType !== "touch")) return;
    pointers.set(event.pointerId, event);
    if (first) {
      // Measure from the start so hitting a zoom limit between the two
      // fingers' move events cannot shift the diagram.
      pinch = { start: { ...view }, anchor: fingers(first, event, canvas.getBoundingClientRect()) };
      capture();
    }
  });

  canvas.addEventListener("pointermove", (event) => {
    const previous = pointers.get(event.pointerId);
    if (!previous) return;
    const dx = event.clientX - previous.clientX;
    const dy = event.clientY - previous.clientY;
    if (!dragging && Math.hypot(dx, dy) < 4) return;
    if (!dragging) capture();
    pointers.set(event.pointerId, event);
    if (pinch) {
      const [a, b] = pointers.values();
      const center = fingers(a, b, canvas.getBoundingClientRect());
      zoomAt(center.distance / Math.max(1, pinch.anchor.distance), center, pinch.start, pinch.anchor);
    } else {
      view.x += dx;
      view.y += dy;
      changed();
    }
  });

  function end(event: PointerEvent) {
    if (!pointers.delete(event.pointerId)) return;
    pinch = undefined;
    // The remaining finger continues dragging from its last position.
    if (pointers.size) return;
    delete canvas.dataset.dragging;
    if (!dragging && event.type === "pointerup") tapped(event);
    dragging = false;
  }
  canvas.addEventListener("pointerup", end);
  canvas.addEventListener("pointercancel", end);
  canvas.addEventListener("pointerleave", end);
  canvas.addEventListener("lostpointercapture", (event) => {
    // Taking capture from a child also bubbles a loss from that child.
    if (event.target === canvas) end(event);
  });

  return zoomAt;
}
