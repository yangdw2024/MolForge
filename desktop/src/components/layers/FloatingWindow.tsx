import React, { useEffect, useRef, useState } from "react";
import { GripHorizontal, Maximize2, Minimize2, Minus, Square, X } from "lucide-react";

// 全局递增 z 计数：最后交互的浮窗永远在最上层
let nextFloatingZ = 40;

interface FloatingWindowProps {
  id: string;
  title: string;
  icon?: React.ReactNode;
  initialPos?: { x: number; y: number };
  initialSize?: { width: number; height: number };
  minWidth?: number;
  minHeight?: number;
  isOpen: boolean;
  onClose: () => void;
  children: React.ReactNode;
  headerExtra?: React.ReactNode;
}

interface FloatingBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

function clampBounds(
  b: FloatingBounds,
  minWidth: number,
  minHeight: number
): FloatingBounds {
  const vw = typeof window !== "undefined" ? window.innerWidth : 1280;
  const vh = typeof window !== "undefined" ? window.innerHeight : 800;
  const width = Math.max(minWidth, Math.min(Math.max(minWidth, vw - 24), b.width));
  const height = Math.max(minHeight, Math.min(Math.max(minHeight, vh - 60), b.height));
  const x = Math.max(8, Math.min(Math.max(8, vw - 100), b.x));
  const y = Math.max(36, Math.min(Math.max(36, vh - 72), b.y));
  return { x, y, width, height };
}

function readStoredBounds(
  id: string,
  initialPos: { x: number; y: number },
  initialSize: { width: number; height: number },
  minWidth: number,
  minHeight: number
): FloatingBounds {
  const fallback: FloatingBounds = {
    x: initialPos.x,
    y: initialPos.y,
    width: initialSize.width,
    height: initialSize.height,
  };
  if (typeof window === "undefined") return fallback;
  try {
    const raw = window.localStorage.getItem(`molforge.floating.${id}`);
    if (!raw) return clampBounds(fallback, minWidth, minHeight);
    const parsed = JSON.parse(raw) as Partial<FloatingBounds>;
    if (
      typeof parsed.x === "number" &&
      typeof parsed.y === "number" &&
      typeof parsed.width === "number" &&
      typeof parsed.height === "number"
    ) {
      return clampBounds(
        { x: parsed.x, y: parsed.y, width: parsed.width, height: parsed.height },
        minWidth,
        minHeight
      );
    }
  } catch {
    // ignore corrupt storage entry
  }
  return clampBounds(fallback, minWidth, minHeight);
}

export const FloatingWindow: React.FC<FloatingWindowProps> = ({
  id,
  title,
  icon,
  initialPos = { x: 80, y: 80 },
  initialSize = { width: 440, height: 480 },
  minWidth = 320,
  minHeight = 240,
  isOpen,
  onClose,
  children,
  headerExtra,
}) => {
  const [bounds, setBounds] = useState<FloatingBounds>(() =>
    readStoredBounds(id, initialPos, initialSize, minWidth, minHeight)
  );
  const [isMinimized, setIsMinimized] = useState(false);
  const [isMaximized, setIsMaximized] = useState(false);
  const [zIndex, setZIndex] = useState(30);

  const dragRef = useRef<{ startX: number; startY: number; origX: number; origY: number } | null>(null);
  const resizeRef = useRef<{
    axis: "x" | "y" | "xy" | "left";
    startX: number;
    startY: number;
    origX: number;
    origW: number;
    origH: number;
  } | null>(null);

  const saveBounds = (next: FloatingBounds) => {
    try {
      window.localStorage.setItem(`molforge.floating.${id}`, JSON.stringify(next));
    } catch {
      // ignore storage quota errors
    }
  };

  // 每次打开都提升到最上层并钳制到当前视口（hook 必须在早退之前无条件调用）
  useEffect(() => {
    if (isOpen) {
      setZIndex(nextFloatingZ++);
      setBounds((prev) => clampBounds(prev, minWidth, minHeight));
    }
  }, [isOpen, minWidth, minHeight]);

  // 响应窗口尺寸变化防止浮窗飞出可视区域
  useEffect(() => {
    const onResize = () => {
      setBounds((prev) => clampBounds(prev, minWidth, minHeight));
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [minWidth, minHeight]);

  if (!isOpen) return null;

  const bringToFront = () => {
    setZIndex(nextFloatingZ++);
  };

  const resetBounds = () => {
    const next = clampBounds(
      { x: initialPos.x, y: initialPos.y, width: initialSize.width, height: initialSize.height },
      minWidth,
      minHeight
    );
    setBounds(next);
    saveBounds(next);
  };

  const handleDragStart = (e: React.MouseEvent) => {
    e.preventDefault();
    bringToFront();
    dragRef.current = {
      startX: e.clientX,
      startY: e.clientY,
      origX: bounds.x,
      origY: bounds.y,
    };

    const onMove = (ev: MouseEvent) => {
      if (!dragRef.current) return;
      const dx = ev.clientX - dragRef.current.startX;
      const dy = ev.clientY - dragRef.current.startY;
      setBounds((prev) =>
        clampBounds(
          {
            ...prev,
            x: dragRef.current!.origX + dx,
            y: dragRef.current!.origY + dy,
          },
          minWidth,
          minHeight
        )
      );
    };

    const onUp = () => {
      dragRef.current = null;
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      setBounds((curr) => {
        saveBounds(curr);
        return curr;
      });
    };

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const handleResizeStart = (axis: "x" | "y" | "xy" | "left") => (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    bringToFront();
    if (isMaximized) setIsMaximized(false);
    resizeRef.current = {
      axis,
      startX: e.clientX,
      startY: e.clientY,
      origX: bounds.x,
      origW: bounds.width,
      origH: bounds.height,
    };

    const onMove = (ev: MouseEvent) => {
      if (!resizeRef.current) return;
      const dw = ev.clientX - resizeRef.current.startX;
      const dh = ev.clientY - resizeRef.current.startY;
      setBounds((prev) =>
        clampBounds(
          {
            ...prev,
            x: resizeRef.current!.axis === "left" ? resizeRef.current!.origX + dw : prev.x,
            width:
              resizeRef.current!.axis === "left"
                ? resizeRef.current!.origW - dw
                : resizeRef.current!.axis !== "y"
                  ? resizeRef.current!.origW + dw
                  : prev.width,
            height:
              resizeRef.current!.axis !== "x" && resizeRef.current!.axis !== "left"
                ? resizeRef.current!.origH + dh
                : prev.height,
          },
          minWidth,
          minHeight
        )
      );
    };

    const onUp = () => {
      resizeRef.current = null;
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      setBounds((curr) => {
        saveBounds(curr);
        return curr;
      });
    };

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  return (
    <div
      onMouseDown={bringToFront}
      className="absolute flex flex-col rounded-2xl border backdrop-blur-2xl overflow-hidden select-none shadow-2xl"
      style={{
        left: isMaximized ? 12 : bounds.x,
        top: isMaximized ? 44 : bounds.y,
        width: isMaximized ? "calc(100% - 24px)" : isMinimized ? 240 : bounds.width,
        height: isMaximized ? "calc(100% - 60px)" : isMinimized ? 38 : bounds.height,
        zIndex,
        backgroundColor: "color-mix(in srgb, var(--bg-secondary) 92%, transparent)",
        borderColor: "var(--border-subtle)",
        boxShadow: "var(--shadow-modal)",
      }}
    >
      {/* Title Bar / Drag Handle (double-click to reset position & size) */}
      <div
        onMouseDown={isMaximized ? undefined : handleDragStart}
        onDoubleClick={() => {
          setIsMaximized(false);
          resetBounds();
        }}
        className={`h-[38px] shrink-0 px-3 flex items-center justify-between border-b ${isMaximized ? "" : "cursor-grab active:cursor-grabbing"}`}
        style={{ borderColor: "var(--border-subtle)", backgroundColor: "color-mix(in srgb, var(--bg-primary) 55%, transparent)" }}
        title="拖拽移动浮窗，双击恢复默认位置与尺寸"
      >
        <div className="flex items-center gap-2 text-[12px] font-semibold truncate" style={{ color: "var(--text-primary)" }}>
          <GripHorizontal size={14} style={{ color: "var(--text-muted)" }} />
          {icon}
          <span className="truncate">{title}</span>
        </div>

        <div className="flex items-center gap-1.5" onMouseDown={(e) => e.stopPropagation()}>
          {headerExtra}
          <button
            type="button"
            onClick={() => {
              setIsMinimized(false);
              setIsMaximized((v) => !v);
            }}
            className="p-1 rounded hover:bg-[var(--bg-elevated)] cursor-pointer"
            style={{ color: "var(--text-muted)" }}
            title={isMaximized ? "还原窗口" : "最大化窗口"}
          >
            {isMaximized ? <Minimize2 size={11} /> : <Maximize2 size={11} />}
          </button>
          <button
            type="button"
            onClick={() => {
              setIsMaximized(false);
              setIsMinimized(!isMinimized);
            }}
            className="p-1 rounded hover:bg-[var(--bg-elevated)] cursor-pointer"
            style={{ color: "var(--text-muted)" }}
            title={isMinimized ? "展开" : "最小化"}
          >
            {isMinimized ? <Square size={11} /> : <Minus size={11} />}
          </button>
          <button
            type="button"
            onClick={onClose}
            className="p-1 rounded hover:bg-[var(--semantic-error)] hover:text-white cursor-pointer"
            style={{ color: "var(--text-muted)" }}
            title="关闭图层"
          >
            <X size={12} />
          </button>
        </div>
      </div>

      {/* Body */}
      {!isMinimized && (
        <div className="flex-1 min-h-0 overflow-auto select-text flex flex-col">
          {children}
        </div>
      )}

      {/* Edge & Corner Resize Handles */}
      {!isMinimized && !isMaximized && (
        <>
          <div
            onMouseDown={handleResizeStart("left")}
            className="absolute left-0 top-10 bottom-3 w-1.5 cursor-ew-resize z-20 hover:bg-[var(--accent-primary)]/35 transition-colors"
            title="拖拽调整左边界宽度"
          />
          <div
            onMouseDown={handleResizeStart("x")}
            className="absolute right-0 top-10 bottom-3 w-1.5 cursor-ew-resize z-20 hover:bg-[var(--accent-primary)]/35 transition-colors"
            title="拖拽调整宽度"
          />
          <div
            onMouseDown={handleResizeStart("y")}
            className="absolute left-3 right-3 bottom-0 h-1.5 cursor-ns-resize z-20 hover:bg-[var(--accent-primary)]/35 transition-colors"
            title="拖拽调整高度"
          />
          <div
            onMouseDown={handleResizeStart("xy")}
            className="absolute right-0 bottom-0 w-3.5 h-3.5 cursor-nwse-resize z-30 hover:bg-[var(--accent-primary)]/45 transition-colors"
            title="拖拽调整宽高"
          />
        </>
      )}
    </div>
  );
};
