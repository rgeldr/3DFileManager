import * as THREE from "three";
import { describe, expect, it, vi } from "vitest";
import {
  applyPrintUpAxis,
  cameraPresetPosition,
  createPreviewControls,
  framePreviewGroup,
  previewRadius,
  restorePreviewFrame,
  applyCameraPreset,
  type PreviewFrame,
} from "./previewTrackball";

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

  it("applyCameraPreset and restorePreviewFrame move the camera while keeping the target at the origin", () => {
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 100);
    const target = new THREE.Vector3();
    const controls = { target, update: vi.fn() };
    const frame: PreviewFrame = {
      radius,
      cameraPosition: new THREE.Vector3(radius, radius * 0.75, radius),
      cameraNear: radius / 100,
      cameraFar: radius * 40,
      target: new THREE.Vector3(0, 0, 0),
    };
    camera.position.set(1, 2, 3);

    applyCameraPreset(camera, controls, "top", radius);
    expect(camera.position.y).toBeCloseTo(radius);
    expect(target.x).toBeCloseTo(0);
    expect(controls.update).toHaveBeenCalled();

    restorePreviewFrame(camera, controls, frame);
    expect(camera.position.x).toBeCloseTo(frame.cameraPosition.x);
    expect(camera.position.y).toBeCloseTo(frame.cameraPosition.y);
    expect(camera.position.z).toBeCloseTo(frame.cameraPosition.z);
    expect(camera.near).toBeCloseTo(frame.cameraNear);
    expect(camera.far).toBeCloseTo(frame.cameraFar);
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
});

describe("createPreviewControls", () => {
  it("returns TrackballControls tuned for a small preview pane", () => {
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 100);
    const element = document.createElement("canvas");
    const controls = createPreviewControls(camera, element);
    expect(controls.staticMoving).toBe(false);
    expect(controls.dynamicDampingFactor).toBeCloseTo(0.15);
    expect(controls.rotateSpeed).toBeGreaterThan(1);
    controls.dispose();
  });
});