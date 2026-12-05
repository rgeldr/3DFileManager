import * as THREE from "three";
import { TrackballControls } from "three/addons/controls/TrackballControls.js";

export type PreviewPreset = "front" | "top" | "side" | "iso";

export type PreviewFrame = {
  radius: number;
  cameraPosition: THREE.Vector3;
  cameraNear: number;
  cameraFar: number;
  target: THREE.Vector3;
  cameraUp: THREE.Vector3;
};

export function previewRadius(size: THREE.Vector3): number {
  return Math.max(size.x, size.y, size.z, 1) * 0.6;
}

/**
 * One −90° turn about X so a Z-up mesh stands in three.js Y-up.
 * Applied to every inspector mesh. 3MF specifies Z-up, and print STLs usually
 * are too. OBJ does not record an up axis, so the same turn is used for all
 * three formats; a Y-up OBJ will lie on its side.
 */
export function applyPrintUpAxis(group: THREE.Object3D): void {
  group.rotation.x = -Math.PI / 2;
}

export function framePreviewGroup(group: THREE.Object3D, camera: THREE.PerspectiveCamera): PreviewFrame {
  const box = new THREE.Box3().setFromObject(group);
  const size = box.getSize(new THREE.Vector3());
  const center = box.getCenter(new THREE.Vector3());
  group.position.sub(center);
  const radius = previewRadius(size);
  const cameraPosition = new THREE.Vector3(radius, radius * 0.75, radius);
  camera.position.copy(cameraPosition);
  camera.near = radius / 100;
  camera.far = radius * 40;
  camera.updateProjectionMatrix();
  camera.lookAt(0, 0, 0);
  const target = new THREE.Vector3(0, 0, 0);
  return {
    radius,
    cameraPosition: cameraPosition.clone(),
    cameraNear: camera.near,
    cameraFar: camera.far,
    target: target.clone(),
    cameraUp: camera.up.clone(),
  };
}

const PRESET_UP = {
  front: new THREE.Vector3(0, 1, 0),
  top: new THREE.Vector3(0, 0, -1),
  side: new THREE.Vector3(0, 1, 0),
  iso: new THREE.Vector3(0, 1, 0),
};

export function cameraPresetUp(preset: PreviewPreset): THREE.Vector3 {
  return PRESET_UP[preset].clone();
}

type TrackballMotion = {
  _lastAngle: number;
  _movePrev: THREE.Vector2;
  _moveCurr: THREE.Vector2;
  _zoomStart: THREE.Vector2;
  _zoomEnd: THREE.Vector2;
  _panStart: THREE.Vector2;
  _panEnd: THREE.Vector2;
};

export function settlePreviewMotion(controls: TrackballControls): void {
  const motion = controls as TrackballControls & TrackballMotion;
  motion._lastAngle = 0;
  motion._movePrev.copy(motion._moveCurr);
  motion._zoomStart.copy(motion._zoomEnd);
  motion._panStart.copy(motion._panEnd);
}

export function cameraPresetPosition(preset: PreviewPreset, radius: number): THREE.Vector3 {
  switch (preset) {
    case "front":
      return new THREE.Vector3(0, 0, radius);
    case "top":
      return new THREE.Vector3(0, radius, 0);
    case "side":
      return new THREE.Vector3(radius, 0, 0);
    case "iso":
      return new THREE.Vector3(radius, radius * 0.75, radius);
  }
}

export function applyCameraPreset(
  camera: THREE.PerspectiveCamera,
  controls: TrackballControls,
  preset: PreviewPreset,
  radius: number,
): void {
  settlePreviewMotion(controls);
  camera.up.copy(cameraPresetUp(preset));
  camera.position.copy(cameraPresetPosition(preset, radius));
  camera.lookAt(0, 0, 0);
  controls.target.set(0, 0, 0);
  controls.update();
}

export function restorePreviewFrame(
  camera: THREE.PerspectiveCamera,
  controls: TrackballControls,
  frame: PreviewFrame,
): void {
  settlePreviewMotion(controls);
  camera.up.copy(frame.cameraUp);
  camera.position.copy(frame.cameraPosition);
  camera.near = frame.cameraNear;
  camera.far = frame.cameraFar;
  camera.updateProjectionMatrix();
  camera.lookAt(frame.target);
  controls.target.copy(frame.target);
  controls.update();
}

export function createPreviewControls(camera: THREE.Camera, domElement: HTMLElement): TrackballControls {
  const controls = new TrackballControls(camera, domElement);
  controls.staticMoving = false;
  // Normalized drag already spans the small preview, so stay near the default speed.
  // A higher damping factor stops the glide sooner than three.js's 0.2 default.
  controls.dynamicDampingFactor = 0.3;
  controls.rotateSpeed = 1.2;
  return controls;
}