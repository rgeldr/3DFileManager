import * as THREE from "three";
import { TrackballControls } from "three/addons/controls/TrackballControls.js";
import { describe, expect, it, vi } from "vitest";
import {
  applyPrintUpAxis,
  cameraPresetPosition,
  createPreviewControls,
  framePreviewGroup,
  previewRadius,
  restorePreviewFrame,
  applyCameraPreset,
  cameraPresetUp,
  settlePreviewMotion,
  type PreviewFrame,
} from "./previewTrackball";

type TrackballMotion = TrackballControls & {
  _lastAngle: number;
  _lastAxis: THREE.Vector3;
  _movePrev: THREE.Vector2;
  _moveCurr: THREE.Vector2;
  _zoomStart: THREE.Vector2;
  _zoomEnd: THREE.Vector2;
  _panStart: THREE.Vector2;
  _panEnd: THREE.Vector2;
};

function motionOf(controls: TrackballControls): TrackballMotion {
  return controls as TrackballMotion;
}

function controlsFor(camera: THREE.PerspectiveCamera): TrackballControls {
  return createPreviewControls(camera, document.createElement("canvas"));
}

function leaveInertia(controls: TrackballControls) {
  const motion = motionOf(controls);
  motion._lastAngle = 0.4;
  motion._lastAxis.set(0, 1, 0);
  motion._movePrev.set(0, 0);
  motion._moveCurr.set(0.2, -0.1);
  motion._zoomStart.set(0, 0);
  motion._zoomEnd.set(0, 0.4);
  motion._panStart.set(0, 0);
  motion._panEnd.set(0.2, 0.1);
}

function expectDirection(camera: THREE.PerspectiveCamera, x: number, y: number, z: number) {
  const direction = new THREE.Vector3();
  camera.getWorldDirection(direction);
  expect(direction.x).toBeCloseTo(x);
  expect(direction.y).toBeCloseTo(y);
  expect(direction.z).toBeCloseTo(z);
}

describe("previewTrackball framing", () => {
  it("previewRadius scales with bbox extent", () => {
    expect(previewRadius(new THREE.Vector3(2, 4, 6))).toBeCloseTo(6 * 0.6);
    expect(previewRadius(new THREE.Vector3(0, 0, 0))).toBeCloseTo(0.6);
  });

  it("framePreviewGroup centers at origin and places the camera at a finite distance", () => {
    const group = new THREE.Group();
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(2, 4, 2));
    mesh.position.set(10, -3, 5);
    group.add(mesh);
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 100);

    const frame = framePreviewGroup(group, camera);

    const box = new THREE.Box3().setFromObject(group);
    const center = box.getCenter(new THREE.Vector3());
    expect(center.x).toBeCloseTo(0);
    expect(center.y).toBeCloseTo(0);
    expect(center.z).toBeCloseTo(0);
    expect(frame.target.x).toBeCloseTo(0);
    expect(frame.target.y).toBeCloseTo(0);
    expect(frame.target.z).toBeCloseTo(0);
    expect(camera.position.length()).toBeGreaterThan(0);
    expect(frame.radius).toBeCloseTo(previewRadius(new THREE.Vector3(2, 4, 2)));
    expect(camera.near).toBeCloseTo(frame.radius / 100);
    expect(camera.far).toBeCloseTo(frame.radius * 40);
    expect(frame.cameraUp.x).toBeCloseTo(0);
    expect(frame.cameraUp.y).toBeCloseTo(1);
    expect(frame.cameraUp.z).toBeCloseTo(0);
    const near = camera.near;
    const far = camera.far;
    expect(camera.projectionMatrix.elements[10]).toBeCloseTo((far + near) / (near - far));
    expect(camera.projectionMatrix.elements[14]).toBeCloseTo((2 * far * near) / (near - far));
  });
});

describe("previewTrackball presets", () => {
  const radius = 6;

  it("cameraPresetPosition returns axis-aligned directions scaled by radius", () => {
    const top = cameraPresetPosition("top", radius);
    expect(top.x).toBeCloseTo(0);
    expect(top.y).toBeCloseTo(radius);
    expect(top.z).toBeCloseTo(0);

    const front = cameraPresetPosition("front", radius);
    expect(front.x).toBeCloseTo(0);
    expect(front.y).toBeCloseTo(0);
    expect(front.z).toBeCloseTo(radius);

    const side = cameraPresetPosition("side", radius);
    expect(side.x).toBeCloseTo(radius);
    expect(side.y).toBeCloseTo(0);
    expect(side.z).toBeCloseTo(0);

    const iso = cameraPresetPosition("iso", radius);
    expect(iso.x).toBeCloseTo(radius);
    expect(iso.y).toBeCloseTo(radius * 0.75);
    expect(iso.z).toBeCloseTo(radius);
  });

  it("applyCameraPreset snaps an upright view and the next update does not keep gliding", () => {
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 100);
    const controls = controlsFor(camera);
    leaveInertia(controls);
    camera.up.set(1, 0, 0);
    camera.position.set(1, 2, 3);

    applyCameraPreset(camera, controls, "top", radius);
    expect(camera.position.x).toBeCloseTo(0);
    expect(camera.position.y).toBeCloseTo(radius);
    expect(camera.position.z).toBeCloseTo(0);
    expect(camera.up.x).toBeCloseTo(0);
    expect(camera.up.y).toBeCloseTo(0);
    expect(camera.up.distanceTo(cameraPresetUp("top"))).toBeCloseTo(0);
    expect(controls.target.length()).toBeCloseTo(0);
    expectDirection(camera, 0, -1, 0);

    controls.update();
    expect(camera.position.x).toBeCloseTo(0);
    expect(camera.position.y).toBeCloseTo(radius);
    expect(camera.position.z).toBeCloseTo(0);
    expect(camera.up.z).toBeCloseTo(-1);
    expectDirection(camera, 0, -1, 0);

    applyCameraPreset(camera, controls, "front", radius);
    expect(camera.up.y).toBeCloseTo(1);
    expectDirection(camera, 0, 0, -1);
    expect(camera.position.z).toBeCloseTo(radius);

    applyCameraPreset(camera, controls, "side", radius);
    expect(camera.up.y).toBeCloseTo(1);
    expectDirection(camera, -1, 0, 0);
    expect(camera.position.x).toBeCloseTo(radius);

    applyCameraPreset(camera, controls, "iso", radius);
    expect(camera.position.distanceTo(cameraPresetPosition("iso", radius))).toBeCloseTo(0);
    expect(camera.up.y).toBeCloseTo(1);
    controls.dispose();
  });

  it("restorePreviewFrame returns the framed pose, including up, after a roll", () => {
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 10000);
    const controls = controlsFor(camera);
    const frame: PreviewFrame = {
      radius,
      cameraPosition: new THREE.Vector3(radius, radius * 0.75, radius),
      cameraNear: radius / 100,
      cameraFar: radius * 40,
      target: new THREE.Vector3(0, 0, 0),
      cameraUp: new THREE.Vector3(0, 1, 0),
    };
    leaveInertia(controls);
    camera.up.set(0, 0, 1);
    camera.position.set(4, 1, -2);
    camera.near = 1;
    camera.far = 2;
    camera.updateProjectionMatrix();

    restorePreviewFrame(camera, controls, frame);
    expect(camera.position.distanceTo(frame.cameraPosition)).toBeCloseTo(0);
    expect(camera.up.y).toBeCloseTo(1);
    expect(camera.up.z).toBeCloseTo(0);
    expect(controls.target.length()).toBeCloseTo(0);
    expect(camera.near).toBeCloseTo(frame.cameraNear);
    expect(camera.far).toBeCloseTo(frame.cameraFar);
    expect(camera.projectionMatrix.elements[10]).toBeCloseTo(
      (frame.cameraFar + frame.cameraNear) / (frame.cameraNear - frame.cameraFar),
    );

    controls.update();
    expect(camera.position.distanceTo(frame.cameraPosition)).toBeCloseTo(0);
    expect(camera.up.y).toBeCloseTo(1);
    controls.dispose();
  });
});

describe("previewTrackball up-axis", () => {
  it("applyPrintUpAxis applies a single -90° rotation around X", () => {
    const group = new THREE.Group();
    applyPrintUpAxis(group);
    expect(group.rotation.x).toBeCloseTo(-Math.PI / 2);
    expect(group.rotation.y).toBeCloseTo(0);
    expect(group.rotation.z).toBeCloseTo(0);
  });

  it("stands a Z-up mesh upright in Y without a per-format exception", () => {
    const group = new THREE.Group();
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 4));
    mesh.geometry.translate(0, 0, 2);
    group.add(mesh);
    applyPrintUpAxis(group);
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 100);
    framePreviewGroup(group, camera);
    const size = new THREE.Box3().setFromObject(group).getSize(new THREE.Vector3());
    expect(size.y).toBeCloseTo(4);
    expect(size.x).toBeCloseTo(1);
    expect(size.z).toBeCloseTo(1);
    const center = new THREE.Box3().setFromObject(group).getCenter(new THREE.Vector3());
    expect(center.length()).toBeCloseTo(0);
  });
});

describe("settlePreviewMotion", () => {
  it("clears leftover glide so the next update keeps the camera pose", () => {
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 100);
    const controls = controlsFor(camera);
    leaveInertia(controls);
    camera.position.set(2, 3, 4);
    settlePreviewMotion(controls);
    const motion = motionOf(controls);
    expect(motion._lastAngle).toBe(0);
    expect(motion._movePrev.distanceTo(motion._moveCurr)).toBeCloseTo(0);
    expect(motion._zoomStart.distanceTo(motion._zoomEnd)).toBeCloseTo(0);
    expect(motion._panStart.distanceTo(motion._panEnd)).toBeCloseTo(0);
    controls.update();
    expect(camera.position.x).toBeCloseTo(2);
    expect(camera.position.y).toBeCloseTo(3);
    expect(camera.position.z).toBeCloseTo(4);
    controls.dispose();
  });
});

describe("createPreviewControls", () => {
  it("returns TrackballControls tuned for a small preview pane", () => {
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 100);
    const element = document.createElement("canvas");
    const controls = createPreviewControls(camera, element);
    expect(controls.staticMoving).toBe(false);
    expect(controls.dynamicDampingFactor).toBeCloseTo(0.3);
    expect(controls.rotateSpeed).toBeCloseTo(1.2);
    controls.dispose();
  });

  it("removes its window key listeners on dispose", () => {
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 100);
    const element = document.createElement("canvas");
    const add = vi.spyOn(window, "addEventListener");
    const remove = vi.spyOn(window, "removeEventListener");
    const controls = createPreviewControls(camera, element);
    const calls = add.mock.calls as unknown as [string, EventListener][];
    const keydown = calls.find((call) => call[0] === "keydown")?.[1];
    const keyup = calls.find((call) => call[0] === "keyup")?.[1];
    expect(keydown).toEqual(expect.any(Function));
    expect(keyup).toEqual(expect.any(Function));
    controls.dispose();
    expect(remove).toHaveBeenCalledWith("keydown", keydown);
    expect(remove).toHaveBeenCalledWith("keyup", keyup);
    add.mockRestore();
    remove.mockRestore();
  });
});