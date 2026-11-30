import type { Redaction, Shape } from "../../bindings";
import styles from "../ImageEditor.module.css";
import type { Size } from "./crop";
import { arrowHead, coords } from "./marks";

type Props = { size: Size; shapes: Shape[]; redactions: Redaction[] };

const percent = (part: number, whole: number) => `${(part / whole) * 100}%`;

/** Shapes and redaction boxes over the preview, drawn in full-resolution pixels. */
export default function MarkLayer({ size, shapes, redactions }: Props) {
  return (
    <>
      <svg
        aria-hidden
        className={styles.marks}
        viewBox={`0 0 ${size.width} ${size.height}`}
        preserveAspectRatio="none"
      >
        {shapes.map((shape, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: marks are only appended or undone.
          <ShapeView key={index} shape={shape} />
        ))}
      </svg>
      {redactions.map(({ area, style }, index) => (
        <div
          // biome-ignore lint/suspicious/noArrayIndexKey: marks are only appended or undone.
          key={index}
          aria-hidden
          className={`${styles.redaction} ${styles[style]}`}
          style={{
            left: percent(area.x, size.width),
            top: percent(area.y, size.height),
            width: percent(area.width, size.width),
            height: percent(area.height, size.height),
          }}
        />
      ))}
    </>
  );
}

function ShapeView({ shape }: { shape: Shape }) {
  const stroke = {
    stroke: shape.color,
    strokeWidth: shape.size,
    strokeLinecap: "round",
    strokeLinejoin: "round",
    fill: "none",
  } as const;
  const { kind } = shape;
  switch (kind.type) {
    case "text": {
      const [x, y] = coords(kind.at);
      return (
        <text
          x={x}
          y={y}
          fontSize={shape.size}
          fill={shape.color}
          dominantBaseline="text-before-edge"
          className={styles.markText}
        >
          {kind.text}
        </text>
      );
    }
    case "rectangle": {
      const [x1, y1] = coords(kind.from);
      const [x2, y2] = coords(kind.to);
      const points = `${x1},${y1} ${x2},${y1} ${x2},${y2} ${x1},${y2}`;
      return <polygon points={points} {...stroke} />;
    }
    case "arrow": {
      const head = arrowHead(kind.from, kind.to, shape.size);
      const [x1, y1] = coords(kind.from);
      if (!head) return <Dot x={x1} y={y1} shape={shape} />;
      return (
        <>
          <line
            x1={x1}
            y1={y1}
            x2={head.base[0]}
            y2={head.base[1]}
            {...stroke}
          />
          <polygon points={head.corners.join(" ")} fill={shape.color} />
        </>
      );
    }
    case "freehand": {
      const [first] = kind.points;
      if (kind.points.length === 1 && first) {
        const [x, y] = coords(first);
        return <Dot x={x} y={y} shape={shape} />;
      }
      const points = kind.points.map((point) => coords(point).join(","));
      return <polyline points={points.join(" ")} {...stroke} />;
    }
  }
}

function Dot({ x, y, shape }: { x: number; y: number; shape: Shape }) {
  return <circle cx={x} cy={y} r={shape.size / 2} fill={shape.color} />;
}
