import * as THREE from "three";
import { TrackballControls } from "three/addons/controls/TrackballControls.js";

export type PreviewPreset = "front" | "top" | "side" | "iso";

export type PreviewFrame = {
  radius: number;
  cameraPosition: THREE.Vector3;
  cameraNear: number;
  cameraFar: number;
  target: THREE.Vector3;
};

export function previewRadius(size: THREE.Vector3): number {
  return Math.max(size.x, size.y, size.z, 1) * 0.6;
}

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
  camera.lookAt(0, 0, 0);
  const target = new THREE.Vector3(0, 0, 0);
  return {
    radius,
    cameraPosition: cameraPosition.clone(),
    cameraNear: camera.near,
    cameraFar: camera.far,
    target: target.clone(),
  };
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

type PreviewControlsTarget = {
  target: THREE.Vector3;
  update: () => void;
};

export function applyCameraPreset(
  camera: THREE.PerspectiveCamera,
  controls: PreviewControlsTarget,
  preset: PreviewPreset,
  radius: number,
): void {
  camera.position.copy(cameraPresetPosition(preset, radius));
  camera.lookAt(0, 0, 0);
  controls.target.set(0, 0, 0);
  controls.update();
}

export function restorePreviewFrame(
  camera: THREE.PerspectiveCamera,
  controls: PreviewControlsTarget,
  frame: PreviewFrame,
): void {
  camera.position.copy(frame.cameraPosition);
  camera.near = frame.cameraNear;
  camera.far = frame.cameraFar;
  camera.lookAt(frame.target);
  controls.target.copy(frame.target);
  controls.update();
}

export function createPreviewControls(camera: THREE.Camera, domElement: HTMLElement): TrackballControls {
  const controls = new TrackballControls(camera, domElement);
  controls.staticMoving = false;
  controls.dynamicDampingFactor = 0.15;
  controls.rotateSpeed = 2.5;
  return controls;
}