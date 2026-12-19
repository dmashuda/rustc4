import assert from "node:assert/strict";
import { test } from "node:test";
import { panZoom } from "./src/gestures.ts";

function setup() {
  const canvas = new EventTarget();
  canvas.dataset = {};
  canvas.getBoundingClientRect = () => ({ left: 10, top: 40 });
  const captured = [];
  canvas.setPointerCapture = (id) => captured.push(id);
  const view = { x: 20, y: 10, k: 1 };
  const taps = [];
  panZoom(canvas, view, () => {}, (event) => taps.push(event.pointerId));

  function send(type, pointerId, clientX, clientY, pointerType = "touch") {
    canvas.dispatchEvent(Object.assign(new Event(type), { pointerId, clientX, clientY, pointerType, button: 0 }));
  }
  return { canvas, view, captured, taps, send };
}

test("pinch keeps the same diagram point under a moving midpoint, then one finger pans", () => {
  const { view, captured, taps, send } = setup();
  send("pointerdown", 1, 60, 100);
  send("pointerdown", 2, 100, 100);
  assert.deepEqual(captured, [1, 2]);
  // The midpoint starts at (70, 60) on the canvas, over (50, 50) in the diagram.
  send("pointermove", 2, 130, 120);
  send("pointermove", 1, 50, 120);
  assert.deepEqual(view, { x: -20, y: -20, k: 2 });
  send("pointerup", 2);
  send("pointermove", 1, 55, 110);
  send("pointerup", 1);
  assert.deepEqual(view, { x: -15, y: -30, k: 2 });
  assert.deepEqual(taps, []);
});

test("adding a finger during a drag starts from the panned view", () => {
  const { view, taps, send } = setup();
  send("pointerdown", 1, 30, 60);
  send("pointermove", 1, 40, 80);
  send("pointerdown", 2, 120, 80);
  send("pointermove", 1, 60, 80);
  send("pointermove", 2, 100, 80);
  assert.deepEqual(view, { x: 50, y: 35, k: 0.5 });
  send("pointercancel", 1);
  send("pointermove", 2, 110, 90);
  send("pointerup", 2);
  assert.deepEqual(view, { x: 60, y: 45, k: 0.5 });
  assert.deepEqual(taps, []);
});

test("pinching through either zoom limit and back restores the original view", () => {
  const { view, send } = setup();
  send("pointerdown", 1, 30, 60);
  send("pointerdown", 2, 80, 60);
  send("pointermove", 2, 300, 60);
  assert.equal(view.k, 4);
  send("pointermove", 2, 30, 60);
  assert.equal(view.k, 0.1);
  send("pointermove", 2, 80, 60);
  assert.deepEqual(view, { x: 20, y: 10, k: 1 });
});

test("two fingers, cancellation and lost capture never count as taps", () => {
  const { canvas, taps, send } = setup();
  send("pointerdown", 1, 60, 100);
  send("pointerdown", 2, 80, 100);
  send("pointerup", 1);
  send("pointerup", 2);
  send("pointerdown", 3, 60, 100);
  send("pointerdown", 4, 80, 100);
  send("pointercancel", 4);
  send("lostpointercapture", 3);
  assert.equal(canvas.dataset.dragging, undefined);
  send("pointerdown", 5, 60, 100);
  send("pointermove", 5, 62, 101);
  send("pointerup", 5);
  assert.deepEqual(taps, [5]);
});

test("mouse drag and Ctrl-wheel still pan and zoom", () => {
  const { canvas, view, taps, send } = setup();
  send("pointerdown", 1, 30, 60, "mouse");
  send("pointermove", 1, 40, 70, "mouse");
  send("pointerup", 1, 40, 70, "mouse");
  assert.deepEqual(view, { x: 30, y: 20, k: 1 });
  assert.deepEqual(taps, []);
  canvas.dispatchEvent(Object.assign(new Event("wheel"), { ctrlKey: true, deltaY: -200, clientX: 50, clientY: 70 }));
  assert.deepEqual(view, { x: 0, y: -10, k: 4 });
});
