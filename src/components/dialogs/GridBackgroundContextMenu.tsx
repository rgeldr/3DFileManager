import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { reloadAppView } from "../../lib/reloadAppView";

export type GridBackgroundMenuState = { x: number; y: number };

export function GridBackgroundContextMenu({
  menu,
  onClose,
  onRescan,
}: {
  menu: GridBackgroundMenuState | null;
  onClose: () => void;
  onRescan: () => void;
}) {
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    if (!menu) return;
    const close = () => onCloseRef.current();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    const onPointer = (event: PointerEvent) => {
      const el = document.querySelector(".grid-background-context-menu");
      if (el?.contains(event.target as Node)) return;
      close();
    };
    const onScroll = () => close();
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onPointer);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPointer);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [menu]);

  if (!menu) return null;
  const choose = (action: () => void) => {
    action();
    onClose();
  };
  return createPortal(
    <div
      className="file-context-menu grid-background-context-menu"
      style={{ left: menu.x, top: menu.y }}
      role="menu"
    >
      <button type="button" role="menuitem" onClick={() => choose(reloadAppView)}>
        Refresh (Ctrl+R)
      </button>
      <button type="button" role="menuitem" onClick={() => choose(onRescan)}>
        Rescan
      </button>
    </div>,
    document.body,
  );
}