import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { STLLoader } from "three/addons/loaders/STLLoader.js";
import { OBJLoader } from "three/addons/loaders/OBJLoader.js";
import { ThreeMFLoader } from "three/addons/loaders/3MFLoader.js";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api } from "../api";
import type { FileRow } from "../types";
import { prepareLoadedPreview } from "../lib/previewMaterials";
import { addPreviewLights, previewMeshMaterial } from "../lib/previewLights";
import {
  applyCameraPreset,
  applyPrintUpAxis,
  createPreviewControls,
  framePreviewGroup,
  restorePreviewFrame,
  type PreviewFrame,
  type PreviewPreset,
} from "../lib/previewTrackball";
import { useTheme } from "../theme/ThemeProvider";

export const PREVIEW_VIEW_PRESETS: { preset: PreviewPreset; label: string }[] = [
  { preset: "front", label: "Front view" },
  { preset: "top", label: "Top view" },
  { preset: "side", label: "Side view" },
  { preset: "iso", label: "Iso view" },
];

type PreviewViewApi = {
  reset: () => void;
  preset: (preset: PreviewPreset) => void;
};

const MESH = new Set(["stl", "obj", "3mf"]);
const IMAGE = new Set(["png", "jpg", "jpeg"]);
const TEXT_PREVIEW = new Set(["txt", "md", "scad"]);
const LIMIT = 150 * 1024 * 1024;

export function isMeshPreview(file: FileRow | null): file is FileRow {
  return !!file && MESH.has(file.ext) && file.sizeBytes <= LIMIT;
}

export function previewImage(file: FileRow): string | null {
  if (IMAGE.has(file.ext)) return convertFileSrc(file.absolutePath);
  if (file.thumbPath) return convertFileSrc(file.thumbPath);
  return null;
}

export function staticMessage(file: FileRow): string {
  if (file.ext === "pdf") return "PDF document";
  if (IMAGE.has(file.ext) || file.thumbPath) return "";
  if (!MESH.has(file.ext)) return "Preview unavailable";
  return "File is too large to preview";
}

export function disposeMaterial(material: THREE.Material) {
  const textured = material as THREE.MeshStandardMaterial;
  textured.map?.dispose();
  textured.normalMap?.dispose();
  textured.roughnessMap?.dispose();
  textured.metalnessMap?.dispose();
  textured.aoMap?.dispose();
  textured.emissiveMap?.dispose();
  material.dispose();
}

export function assignSharedMaterial(root: THREE.Object3D, material: THREE.Material) {
  const previous = new Set<THREE.Material>();
  root.traverse((child) => {
    if (!(child instanceof THREE.Mesh)) return;
    const current = child.material;
    child.material = material;
    if (Array.isArray(current)) current.forEach((item) => previous.add(item));
    else previous.add(current);
  });
  for (const item of previous) {
    if (item !== material) disposeMaterial(item);
  }
}

export function releaseScene(root: THREE.Object3D, shared: THREE.Material) {
  root.traverse((child) => {
    if (!(child instanceof THREE.Mesh)) return;
    child.geometry?.dispose();
    const materials = Array.isArray(child.material) ? child.material : [child.material];
    for (const material of materials) {
      if (material && material !== shared) disposeMaterial(material);
    }
  });
  shared.dispose();
  root.clear();
}

export function cssVar(name: string): string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  if (!value) throw new Error(`Missing theme token ${name}`);
  return value;
}

type MeshPhase = "loading" | "ready" | "error";

export function TextPreview({ fileId }: { fileId: number }) {
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    setText(null);
    void api
      .textPreview(fileId)
      .then((value) => {
        if (!cancelled) setText(value);
      })
      .catch(() => {
        if (!cancelled) setText("");
      });
    return () => {
      cancelled = true;
    };
  }, [fileId]);
  if (!text?.trim()) {
    return <p className="viewer-message">Text file</p>;
  }
  return <pre className="text-preview">{text}</pre>;
}

export function Viewer({ file }: { file: FileRow | null }) {
  const { theme } = useTheme();
  const [host, setHost] = useState<HTMLDivElement | null>(null);
  const previewViewRef = useRef<PreviewViewApi | null>(null);
  const mesh = isMeshPreview(file);
  const loadKey = mesh ? `${file.id}:${file.absolutePath}:${theme}` : "";
  const [load, setLoad] = useState<{ key: string; phase: MeshPhase }>({ key: "", phase: "loading" });
  if (load.key !== loadKey) {
    setLoad({ key: loadKey, phase: "loading" });
  }
  const phase = load.key === loadKey ? load.phase : "loading";

  useEffect(() => {
    if (!mesh || !file || !host) return;

    previewViewRef.current = null;
    let disposed = false;
    const controller = new AbortController();
    const renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setPixelRatio(window.devicePixelRatio);
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(40, 1, 0.01, 10000);
    const controls = createPreviewControls(camera, renderer.domElement);
    let initialFrame: PreviewFrame | null = null;
    const material = previewMeshMaterial(cssVar("--viewer-mesh"));
    addPreviewLights(scene, camera, cssVar("--color-accent-contrast"));
    const canvas = renderer.domElement;
    canvas.draggable = false;
    const blockCanvasDrag = (event: Event) => {
      event.preventDefault();
      event.stopPropagation();
    };
    canvas.addEventListener("dragstart", blockCanvasDrag);
    host.replaceChildren(canvas);

    scene.background = new THREE.Color(cssVar("--viewer-bg"));

    const resize = () => {
      const width = host.clientWidth || 1;
      const height = host.clientHeight || 1;
      renderer.setSize(width, height, false);
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
      controls.handleResize();
    };
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(host);

    let frame = 0;
    const animate = () => {
      frame = requestAnimationFrame(animate);
      controls.update();
      renderer.render(scene, camera);
    };
    animate();

    const url = convertFileSrc(file.absolutePath);
    const activeKey = loadKey;
    void api.ensureRemoteFile(file.id).then(() => fetch(url, { signal: controller.signal }))
      .then((response) => {
        if (!response.ok) throw new Error("Could not read the file.");
        return response.arrayBuffer();
      })
      .then((buffer) => {
        if (disposed) return;
        const group = new THREE.Group();
        if (file.ext === "stl") {
          const geometry = new STLLoader().parse(buffer);
          geometry.computeVertexNormals();
          group.add(new THREE.Mesh(geometry, material));
        } else if (file.ext === "obj") {
          const loaded = new OBJLoader().parse(new TextDecoder().decode(buffer));
          assignSharedMaterial(loaded, material);
          group.add(loaded);
        } else {
          const loaded = new ThreeMFLoader().parse(buffer);
          prepareLoadedPreview(loaded, buffer, cssVar("--viewer-mesh"));
          group.add(loaded);
        }
        applyPrintUpAxis(group);
        scene.add(group);
        initialFrame = framePreviewGroup(group, camera);
        controls.target.set(0, 0, 0);
        controls.update();
        previewViewRef.current = {
          reset: () => {
            if (initialFrame) restorePreviewFrame(camera, controls, initialFrame);
          },
          preset: (preset) => {
            if (initialFrame) applyCameraPreset(camera, controls, preset, initialFrame.radius);
          },
        };
        setLoad({ key: activeKey, phase: "ready" });
      })
      .catch((err: unknown) => {
        if (disposed) return;
        if (err instanceof DOMException && err.name === "AbortError") return;
        setLoad({ key: activeKey, phase: "error" });
      });

    return () => {
      disposed = true;
      controller.abort();
      cancelAnimationFrame(frame);
      observer.disconnect();
      previewViewRef.current = null;
      controls.dispose();
      releaseScene(scene, material);
      renderer.forceContextLoss();
      renderer.dispose();
      canvas.removeEventListener("dragstart", blockCanvasDrag);
      canvas.remove();
    };
  }, [file, host, loadKey, mesh]);

  const [cacheTick, setCacheTick] = useState(0);
  useEffect(() => {
    if (!file) return;
    let cancelled = false;
    void api.ensureRemoteFile(file.id).finally(() => {
      if (!cancelled) setCacheTick((n) => n + 1);
    });
    return () => {
      cancelled = true;
    };
  }, [file?.id]);
  const imageUrl = file && !mesh && cacheTick >= 0 ? previewImage(file) : null;
  const message = !file
    ? "Select a file"
    : mesh
      ? phase === "error"
        ? "Preview unavailable"
        : phase === "loading"
          ? "Loading preview…"
          : ""
      : staticMessage(file);

  if (file && TEXT_PREVIEW.has(file.ext)) {
    return (
      <div className="viewer">
        <TextPreview fileId={file.id} />
      </div>
    );
  }

  return (
    <div className="viewer">
      {mesh && phase === "ready" ? (
        <div className="viewer-toolbar" role="toolbar" aria-label="3D preview views">
          <button type="button" className="viewer-tool" onClick={() => previewViewRef.current?.reset()}>
            Reset view
          </button>
          {PREVIEW_VIEW_PRESETS.map(({ preset, label }) => (
            <button
              key={preset}
              type="button"
              className="viewer-tool"
              aria-label={label}
              onClick={() => previewViewRef.current?.preset(preset)}
            >
              {preset === "iso" ? "Iso" : label.replace(" view", "")}
            </button>
          ))}
        </div>
      ) : null}
      <div ref={setHost} className="viewer-canvas" hidden={!mesh} />
      {imageUrl ? (
        <img
          src={imageUrl}
          alt=""
          draggable={false}
          onDragStart={(event) => {
            event.preventDefault();
            event.stopPropagation();
          }}
        />
      ) : null}
      {message ? <p className="viewer-message">{message}</p> : null}
    </div>
  );
}
